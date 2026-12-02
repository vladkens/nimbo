// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A text field's Text pattern: its text as ranges a client moves by character, word, line and
//! paragraph, reads, finds in, measures on screen and selects; what NVDA's and Narrator's
//! caret and review read.
//!
//! The pattern is an interface of the field's element; a range is a COM object of its own, its
//! ends byte offsets of the field's value kept across frames by the field's key and clamped to
//! its text as it is. A unit ends where the next one starts: a word takes the spaces after it,
//! a line its break. Lines are the field's visual lines ([A11yTree::layout]), or its hard lines
//! when it isn't laid out. Ported in part from AccessKit (MIT / Apache-2.0), `accesskit_windows`
//! 0.35, `text.rs` (the moves, the units' ends, the providers' methods).

use std::cell::Cell;
use std::ffi::c_void;
use std::ops::Range as Bytes;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use windows_sys::Win32::Foundation::{E_INVALIDARG, S_OK, SysStringLen};
use windows_sys::Win32::System::Com::SAFEARRAY;
use windows_sys::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows_sys::Win32::System::Variant::{VARIANT, VT_R8, VT_UNKNOWN};
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::core::{BOOL, BSTR, GUID, HRESULT};

use super::element::{Element, Out, Prop, This, Unknown, bstr, el, put, to_points, unknown, write};
use super::patterns::Pattern;
use super::{GONE, INVALID, Key, Shared, Snapshot, on_screen};
use crate::platform::windows::text::{Com, E_NOINTERFACE, IID_IUNKNOWN, iid};
use crate::scene::Rect;
use crate::text::edit::{graphemes, snap, word_range};
use crate::ui::Action;
use crate::ui::a11y::Value;
use crate::ui::textlayout::{Hit, TextLayout};

const IID_RANGE: u128 = 0x5347ad7b_c355_46f8_aff5_909033582f63;
const SLOT: usize = Pattern::Text.slot();

// MARK: Units

/// Where the units of `u` start in `s`, whose visual lines start at `lines`: 0 first, in order;
/// the whole for a format, a page or the document.
pub(super) fn starts(s: &str, lines: &[usize], u: TextUnit) -> Vec<usize> {
  let hard = || [0].into_iter().chain(s.match_indices('\n').map(|(i, _)| i + 1)).collect();
  match u {
    TextUnit_Character => [0].into_iter().chain(graphemes(s).skip(1).map(|r| r.start)).collect(),
    TextUnit_Word => {
      let (mut out, mut i) = (vec![0], 0);
      while i < s.len() {
        let r = word_range(s, i);
        if r.start > 0 && !s[r.start..].starts_with(char::is_whitespace) {
          out.push(r.start);
        }

        i = r.end.max(i + 1);
      }

      out
    }
    TextUnit_Line if !lines.is_empty() => {
      let mut out: Vec<usize> = lines.iter().copied().filter(|&l| l <= s.len()).collect();
      out.insert(0, 0);
      out.dedup();
      out
    }
    TextUnit_Line | TextUnit_Paragraph => hard(),
    _ => vec![0],
  }
}

/// The start of the unit holding `i` ([starts] `b`).
fn unit_start(b: &[usize], i: usize) -> usize {
  b[b.partition_point(|&k| k <= i).saturating_sub(1)]
}

/// The next unit's start after `i`, or the end `len`.
fn next(b: &[usize], len: usize, i: usize) -> usize {
  b.get(b.partition_point(|&k| k <= i)).copied().unwrap_or(len)
}

/// The start of the unit before `i`'s start, or 0.
fn prev(b: &[usize], i: usize) -> usize {
  b[b.partition_point(|&k| k < i).saturating_sub(1)]
}

/// `pos` moved by `count` units, back or on (accesskit `move_position`): where it lands and the
/// units moved, stopping at the text's ends.
pub(super) fn moved(b: &[usize], len: usize, mut pos: usize, count: i32) -> (usize, i32) {
  let mut n = 0;
  for _ in 0..count.unsigned_abs() {
    match count > 0 {
      true if pos < len => pos = next(b, len, pos),
      false if pos > 0 => pos = prev(b, pos),
      _ => break,
    }

    n += 1;
  }

  (pos, if count < 0 { -n } else { n })
}

/// `r` widened to the unit holding its start (accesskit `ExpandToEnclosingUnit`): the whole for
/// the document; none at the end by characters.
pub(super) fn enclose(b: &[usize], len: usize, r: Bytes<usize>, u: TextUnit) -> Bytes<usize> {
  if u == TextUnit_Character && r.start == len {
    return r;
  }

  if u == TextUnit_Document {
    return 0..len;
  }

  let start = unit_start(b, r.start);
  start..if start == len { len } else { next(b, len, start) }
}

/// `r` moved by `count` units (accesskit `Move`): back to its unit's start unless empty, on by
/// `count`, then a unit wide unless empty or at the end. A unit wide stays one: never moved onto
/// the end, where no unit is.
pub(super) fn step(b: &[usize], len: usize, r: Bytes<usize>, count: i32) -> (Bytes<usize>, i32) {
  let empty = r.is_empty();
  let from = if empty { r.start } else { unit_start(b, r.start) };
  let (mut start, mut n) = moved(b, len, from, count);
  if !empty && start == len && n > 0 {
    (start, n) = moved(b, len, from, n - 1);
  }

  if n == 0 {
    return (r, 0);
  }

  let end = if empty || start == len { start } else { next(b, len, start) };
  (start..end, n)
}

// MARK: The field

/// A field's text as a range reads it: the node, its value, its laid-out lines.
struct Field<'a> {
  s: &'a Snapshot,
  i: u32,
  text: &'a str,
  lay: Option<TextLayout<'a>>,
}

impl<'a> Field<'a> {
  fn of(s: &'a Snapshot, i: u32) -> Option<Self> {
    let Value::Text(_) = s.node(i).props.value else { return None };
    let lay = s.tree.field(i).map(|f| s.tree.layout(f));
    Some(Self { s, i, text: s.spoken(i).1, lay })
  }

  fn len(&self) -> usize {
    self.text.len()
  }

  fn starts(&self, u: TextUnit) -> Vec<usize> {
    let lines: Vec<usize> =
      self.lay.map_or(vec![], |l| (0..l.len()).map(|k| l.range(k).start).collect());
    starts(self.text, &lines, u)
  }

  /// `r` on the text as it is: inside it, on graphemes.
  fn fit(&self, r: &Bytes<usize>) -> Bytes<usize> {
    let (a, b) = (snap(self.text, r.start), snap(self.text, r.end));
    a.min(b)..b
  }

  /// The selection: from the anchor to the caret, in order.
  fn selection(&self) -> Bytes<usize> {
    let (a, c) = self.s.tree.field(self.i).map_or((0, 0), |f| f.sel);
    let (a, c) = (a as usize, c as usize);
    self.fit(&(a.min(c)..a.max(c)))
  }
}

// MARK: ITextProvider

#[repr(C)]
pub(super) struct TextVtbl {
  pub base: Unknown,
  selection: unsafe extern "system" fn(This, *mut *mut SAFEARRAY) -> HRESULT,
  visible: unsafe extern "system" fn(This, *mut *mut SAFEARRAY) -> HRESULT,
  from_child: unsafe extern "system" fn(This, *mut c_void, Out) -> HRESULT,
  from_point: unsafe extern "system" fn(This, UiaPoint, Out) -> HRESULT,
  document: unsafe extern "system" fn(This, Out) -> HRESULT,
  supported: unsafe extern "system" fn(This, *mut SupportedTextSelection) -> HRESULT,
}

pub(super) static TEXT_VTBL: TextVtbl = TextVtbl {
  base: unknown::<SLOT>(),
  selection,
  visible,
  from_child,
  from_point,
  document,
  supported,
};

/// A range of the field `e` is, its ends from `f` on the field; `None` once it is gone.
fn range(e: &Element, f: impl FnOnce(&Field) -> Bytes<usize>) -> Option<Com> {
  let k = e.key?;
  e.with(|sh, s, i| {
    let r = f(&Field::of(s, i?)?);
    Some(Range::com(Rc::downgrade(sh), sh.element(Some(k))?, k, r))
  })
}

/// A range for an out parameter, or the element gone.
fn hand(r: Option<Com>, out: Out) -> HRESULT {
  let hr = if r.is_some() { S_OK } else { GONE };
  unsafe { *out = r.map_or(null_mut(), give) };
  hr
}

/// A SAFEARRAY of the range, as the selection and the visible ranges are.
fn array(r: Option<Com>, out: *mut *mut SAFEARRAY) -> HRESULT {
  let a = r.map(|r| unsafe {
    let a = SafeArrayCreateVector(VT_UNKNOWN, 0, 1);
    // The array takes a reference of its own.
    SafeArrayPutElement(a, &0, r.ptr());
    a
  });
  write(out, a)
}

unsafe extern "system" fn selection(this: This, out: *mut *mut SAFEARRAY) -> HRESULT {
  let e = unsafe { el::<SLOT>(this) };
  array(range(e, |f| f.selection()), out)
}

/// The lines in view, as one range: a field scrolls its text.
unsafe extern "system" fn visible(this: This, out: *mut *mut SAFEARRAY) -> HRESULT {
  let e = unsafe { el::<SLOT>(this) };
  let r = range(e, |f| {
    let Some(lay) = f.lay else { return 0..f.len() };
    let view = f.s.node(f.i).rect;
    let shown = |k: &usize| {
      let y = lay.rect.y + *k as f32 * lay.line_h;
      y + lay.line_h > view.y && y < view.y + view.h
    };
    let first = (0..lay.len()).find(shown).unwrap_or(0);
    let last = (0..lay.len()).rfind(shown).unwrap_or(first);
    lay.range(first).start..lay.range(last).end
  });
  array(r, out)
}

/// A field has no children to take a range of.
unsafe extern "system" fn from_child(_: This, _: *mut c_void, out: Out) -> HRESULT {
  unsafe { *out = null_mut() };
  E_INVALIDARG
}

/// An empty range at the offset nearest screen pixel `p`.
unsafe extern "system" fn from_point(this: This, p: UiaPoint, out: Out) -> HRESULT {
  let e = unsafe { el::<SLOT>(this) };
  let sh = e.shared.upgrade();
  let r = range(e, |f| {
    let to =
      |l: TextLayout| sh.as_ref().map_or(0, |sh| l.hit(to_points(sh, p.x, p.y), Hit::Nearest));
    let at = snap(f.text, f.lay.map_or(0, to));
    at..at
  });
  hand(r, out)
}

unsafe extern "system" fn document(this: This, out: Out) -> HRESULT {
  let e = unsafe { el::<SLOT>(this) };
  hand(range(e, |f| 0..f.len()), out)
}

unsafe extern "system" fn supported(_: This, out: *mut SupportedTextSelection) -> HRESULT {
  unsafe { *out = SupportedTextSelection_Single };
  S_OK
}

// MARK: ITextRangeProvider

/// A range of a field's text: its element and key, and the bytes of its value from `start` to
/// `end`. Gone with the element: a field made again under the same key is another.
#[repr(C)]
struct Range {
  vtbl: &'static RangeVtbl,
  refs: Cell<u32>,
  shared: Weak<Shared>,
  el: Com,
  key: Key,
  start: Cell<usize>,
  end: Cell<usize>,
}

type EP = TextPatternRangeEndpoint;
type Arr = *mut *mut SAFEARRAY;

#[repr(C)]
struct RangeVtbl {
  base: Unknown,
  clone: unsafe extern "system" fn(This, Out) -> HRESULT,
  compare: unsafe extern "system" fn(This, This, *mut BOOL) -> HRESULT,
  compare_endpoints: unsafe extern "system" fn(This, EP, This, EP, *mut i32) -> HRESULT,
  expand: unsafe extern "system" fn(This, TextUnit) -> HRESULT,
  find_attribute:
    unsafe extern "system" fn(This, UIA_TEXTATTRIBUTE_ID, VARIANT, BOOL, Out) -> HRESULT,
  find_text: unsafe extern "system" fn(This, BSTR, BOOL, BOOL, Out) -> HRESULT,
  attribute: unsafe extern "system" fn(This, UIA_TEXTATTRIBUTE_ID, *mut VARIANT) -> HRESULT,
  rects: unsafe extern "system" fn(This, Arr) -> HRESULT,
  enclosing: unsafe extern "system" fn(This, Out) -> HRESULT,
  text: unsafe extern "system" fn(This, i32, *mut BSTR) -> HRESULT,
  move_by: unsafe extern "system" fn(This, TextUnit, i32, *mut i32) -> HRESULT,
  move_endpoint: unsafe extern "system" fn(This, EP, TextUnit, i32, *mut i32) -> HRESULT,
  move_to_range: unsafe extern "system" fn(This, EP, This, EP) -> HRESULT,
  select: unsafe extern "system" fn(This) -> HRESULT,
  add: unsafe extern "system" fn(This) -> HRESULT,
  remove: unsafe extern "system" fn(This) -> HRESULT,
  scroll: unsafe extern "system" fn(This, BOOL) -> HRESULT,
  children: unsafe extern "system" fn(This, Arr) -> HRESULT,
}

static RANGE_VTBL: RangeVtbl = RangeVtbl {
  base: Unknown { query: r_query, add_ref: r_add_ref, release: r_release },
  clone: r_clone,
  compare: r_compare,
  compare_endpoints: r_compare_endpoints,
  expand: r_expand,
  find_attribute: r_find_attribute,
  find_text: r_find_text,
  attribute: r_attribute,
  rects: r_rects,
  enclosing: r_enclosing,
  text: r_text,
  move_by: r_move,
  move_endpoint: r_move_endpoint,
  move_to_range: r_move_to_range,
  select: r_select,
  add: r_select,
  remove: r_remove,
  scroll: r_scroll,
  children: r_children,
};

impl Range {
  fn com(shared: Weak<Shared>, el: Com, key: Key, r: Bytes<usize>) -> Com {
    let (refs, start, end) = (Cell::new(1), Cell::new(r.start), Cell::new(r.end));
    let me = Self { vtbl: &RANGE_VTBL, refs, shared, el, key, start, end };
    Com::new(Box::into_raw(Box::new(me)).cast()).expect("a box is never null")
  }

  fn bytes(&self) -> Bytes<usize> {
    self.start.get()..self.end.get()
  }

  fn set(&self, r: Bytes<usize>) {
    self.start.set(r.start);
    self.end.set(r.end);
  }

  /// One endpoint: the start or the end.
  fn at(&self, ep: EP) -> Option<usize> {
    match ep {
      TextPatternRangeEndpoint_Start => Some(self.start.get()),
      TextPatternRangeEndpoint_End => Some(self.end.get()),
      _ => None,
    }
  }

  /// Moves one endpoint to `pos`, the other with it past it (accesskit `set_endpoint_position`).
  fn move_end(&self, ep: EP, pos: usize) {
    match ep {
      TextPatternRangeEndpoint_Start => self.set(pos..self.end.get().max(pos)),
      _ => self.set(self.start.get().min(pos)..pos),
    }
  }

  /// Runs `f` on the shared state and the field, the range fitted to its text first; `None`
  /// once the field is gone.
  fn with<R>(&self, f: impl FnOnce(&Rc<Shared>, &Field) -> Option<R>) -> Option<R> {
    let sh = self.shared.upgrade().filter(|_| !Element::of(&self.el).dead.get())?;
    let s = sh.snap.try_borrow().ok()?;
    let field = Field::of(&s, *s.index.get(&self.key)?)?;
    self.set(field.fit(&self.bytes()));
    f(&sh, &field)
  }

  /// The field's element, for an action or the enclosing element; `None` once it is dead.
  fn element(&self) -> Option<Com> {
    (!Element::of(&self.el).dead.get()).then(|| self.el.clone())
  }
}

/// The range `this` is.
unsafe fn me<'a>(this: This) -> &'a Range {
  unsafe { &*this.cast::<Range>() }
}

/// Another range of ours, of the same field; `None` for a foreign one, known by its vtable
/// before it is read as a range: every COM object starts with its vtable's pointer.
unsafe fn other<'a>(me: &Range, p: This) -> Option<&'a Range> {
  let vtbl = (!p.is_null()).then(|| unsafe { *p.cast::<*const RangeVtbl>() })?;
  let o = std::ptr::eq(vtbl, &RANGE_VTBL).then(|| unsafe { &*p.cast::<Range>() })?;
  (o.el.ptr() == me.el.ptr()).then_some(o)
}

unsafe extern "system" fn r_query(this: This, riid: *const GUID, out: Out) -> HRESULT {
  let ok = matches!(iid(unsafe { &*riid }), IID_IUNKNOWN | IID_RANGE);
  unsafe { *out = if ok { (r_add_ref(this), this).1 } else { null_mut() } };
  if ok { S_OK } else { E_NOINTERFACE }
}

unsafe extern "system" fn r_add_ref(this: This) -> u32 {
  let r = unsafe { me(this) };
  r.refs.set(r.refs.get() + 1);
  r.refs.get()
}

unsafe extern "system" fn r_release(this: This) -> u32 {
  let r = unsafe { me(this) };
  let n = r.refs.get() - 1;
  r.refs.set(n);
  if n == 0 {
    // SAFETY: made by [Range::com] with `Box::into_raw`; no reference is left.
    drop(unsafe { Box::from_raw(this.cast::<Range>()) });
  }

  n
}

/// A [Com] of a range for an out parameter, its reference moved there.
fn give(c: Com) -> *mut c_void {
  let p = c.ptr();
  std::mem::forget(c);
  p
}

unsafe extern "system" fn r_clone(this: This, out: Out) -> HRESULT {
  let r = unsafe { me(this) };
  unsafe { *out = give(Range::com(r.shared.clone(), r.el.clone(), r.key, r.bytes())) };
  S_OK
}

unsafe extern "system" fn r_compare(this: This, o: This, out: *mut BOOL) -> HRESULT {
  let r = unsafe { me(this) };
  let same = unsafe { other(r, o) }.map(|o| o.bytes() == r.bytes());
  write(out, same.or(Some(false)).map(BOOL::from))
}

unsafe extern "system" fn r_compare_endpoints(
  this: This,
  ep: EP,
  o: This,
  oep: EP,
  out: *mut i32,
) -> HRESULT {
  let r = unsafe { me(this) };
  let Some(o) = (unsafe { other(r, o) }) else { return E_INVALIDARG };
  let Some((a, b)) = r.at(ep).zip(o.at(oep)) else { return E_INVALIDARG };
  write(out, Some(a.cmp(&b) as i32))
}

unsafe extern "system" fn r_expand(this: This, u: TextUnit) -> HRESULT {
  let r = unsafe { me(this) };
  let done = r.with(|_, f| {
    r.set(enclose(&f.starts(u), f.len(), r.bytes(), u));
    Some(())
  });
  if done.is_some() { S_OK } else { GONE }
}

/// Attributes are one through a field: none differs.
unsafe extern "system" fn r_find_attribute(
  _: This,
  _: UIA_TEXTATTRIBUTE_ID,
  _: VARIANT,
  _: BOOL,
  out: Out,
) -> HRESULT {
  unsafe { *out = null_mut() };
  S_OK
}

/// The first or the last of `needle` inside `hay`, by characters, its case ignored or not.
pub(super) fn find(hay: &str, needle: &str, back: bool, fold: bool) -> Option<Bytes<usize>> {
  let low = |c: char| if fold { c.to_lowercase().next().unwrap_or(c) } else { c };
  let at = |i: usize| {
    let mut it = hay[i..].char_indices();
    for c in needle.chars() {
      let (_, h) = it.next()?;
      if low(h) != low(c) {
        return None;
      }
    }

    Some(i..it.next().map_or(hay.len(), |(k, _)| i + k))
  };
  let mut all = hay.char_indices().map(|(i, _)| i);
  if needle.is_empty() {
    return None;
  }

  if back { all.rev().find_map(at) } else { all.find_map(at) }
}

unsafe extern "system" fn r_find_text(
  this: This,
  s: BSTR,
  back: BOOL,
  fold: BOOL,
  out: Out,
) -> HRESULT {
  let r = unsafe { me(this) };
  unsafe { *out = null_mut() };
  if s.is_null() {
    return E_INVALIDARG;
  }

  let needle =
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(s, SysStringLen(s) as usize) });
  let hit = r.with(|_, f| {
    let span = r.bytes();
    Some(
      find(&f.text[span.clone()], &needle, back != 0, fold != 0)
        .map(|h| span.start + h.start..span.start + h.end),
    )
  });
  let Some(hit) = hit else { return GONE };
  if let Some(h) = hit {
    unsafe { *out = give(Range::com(r.shared.clone(), r.el.clone(), r.key, h)) };
  }

  S_OK
}

/// Whether the text is read-only; nimbo has no other attribute to tell (UIA's not-supported
/// value for the rest).
unsafe extern "system" fn r_attribute(
  this: This,
  id: UIA_TEXTATTRIBUTE_ID,
  out: *mut VARIANT,
) -> HRESULT {
  let r = unsafe { me(this) };
  let ro = r.with(|_, f| Some(!f.s.node(f.i).can(&Action::SetValue(String::new()))));
  let Some(ro) = ro else { return GONE };
  unsafe {
    *out = match id {
      UIA_IsReadOnlyAttributeId => Prop::Bool(ro).variant(),
      _ => {
        let mut v = VARIANT::default();
        let mut p = null_mut();
        UiaGetReservedNotSupportedValue(&mut p);
        let x = &mut v.Anonymous.Anonymous;
        (x.vt, x.Anonymous.punkVal) = (VT_UNKNOWN, p);
        v
      }
    }
  }

  S_OK
}

/// The range's box on each line it spans, in the field's view, on screen: left, top, width and
/// height in turn; an empty range's is its caret's.
unsafe extern "system" fn r_rects(this: This, out: Arr) -> HRESULT {
  let r = unsafe { me(this) };
  unsafe { *out = null_mut() };
  let all = r.with(|sh, f| {
    let (view, span) = (f.s.node(f.i).rect, r.bytes());
    let mut boxes = Vec::new();
    if let Some(lay) = f.lay {
      match span.is_empty() {
        true => boxes.push({
          let c = lay.caret(span.start);
          Rect::new(c.x - 0.5, c.y, 1.0, c.h)
        }),
        false => lay.rects(span, |b| boxes.push(b)),
      }
    }

    let shown = boxes.into_iter().map(|b| b.intersect(view)).filter(|b| b.h > 0.0 && b.w > 0.0);
    let px = shown.map(|b| on_screen(sh.hwnd, Some(b)));
    Some(px.flat_map(|u| [u.left, u.top, u.width, u.height]).collect::<Vec<f64>>())
  });
  let Some(all) = all else { return GONE };
  unsafe {
    let a = SafeArrayCreateVector(VT_R8, 0, all.len() as u32);
    for (v, k) in all.iter().zip(0i32..) {
      SafeArrayPutElement(a, &k, (v as *const f64).cast());
    }

    *out = a;
  }

  S_OK
}

unsafe extern "system" fn r_enclosing(this: This, out: Out) -> HRESULT {
  let r = unsafe { me(this) };
  put(out, Some(r.element()), 0)
}

/// Its text, at most `max` UTF-16 units of it (all for -1).
unsafe extern "system" fn r_text(this: This, max: i32, out: *mut BSTR) -> HRESULT {
  let r = unsafe { me(this) };
  let s = r.with(|_, f| {
    let s = &f.text[r.bytes()];
    let cut = match usize::try_from(max) {
      Ok(max) => {
        let mut units = 0;
        s.char_indices()
          .find(|(_, c)| (units + c.len_utf16() > max, units += c.len_utf16()).0)
          .map_or(s.len(), |(i, _)| i)
      }
      Err(_) => s.len(),
    };

    Some(bstr(&s[..cut]))
  });
  write(out, s)
}

unsafe extern "system" fn r_move(this: This, u: TextUnit, count: i32, out: *mut i32) -> HRESULT {
  let r = unsafe { me(this) };
  let n = r.with(|_, f| {
    let (to, n) = step(&f.starts(u), f.len(), r.bytes(), count);
    r.set(to);
    Some(n)
  });
  write(out, n)
}

unsafe extern "system" fn r_move_endpoint(
  this: This,
  ep: EP,
  u: TextUnit,
  count: i32,
  out: *mut i32,
) -> HRESULT {
  let r = unsafe { me(this) };
  if r.at(ep).is_none() {
    return E_INVALIDARG;
  }

  // Read once the range fits the text as it is.
  let n = r.with(|_, f| {
    let (to, n) = moved(&f.starts(u), f.len(), r.at(ep)?, count);
    r.move_end(ep, to);
    Some(n)
  });
  write(out, n)
}

unsafe extern "system" fn r_move_to_range(this: This, ep: EP, o: This, oep: EP) -> HRESULT {
  let r = unsafe { me(this) };
  let Some(o) = (unsafe { other(r, o) }) else { return E_INVALIDARG };
  if r.at(ep).is_none() || o.at(oep).is_none() {
    return E_INVALIDARG;
  }

  let Some(to) = o.with(|_, _| o.at(oep)) else { return GONE };
  r.move_end(ep, to);
  S_OK
}

/// Selects it in the field ([Action::SetSelection]).
unsafe extern "system" fn r_select(this: This) -> HRESULT {
  let r = unsafe { me(this) };
  let Some(e) = r.with(|_, _| r.element()) else { return GONE };
  if Element::of(&e).act(Action::SetSelection(r.bytes())) { S_OK } else { INVALID }
}

unsafe extern "system" fn r_remove(_: This) -> HRESULT {
  INVALID
}

/// How far to scroll a view `v` for box `b` to show: its top on the view's top, or its bottom on
/// the view's bottom; across, the least that shows its start.
pub(super) fn into_view(b: Rect, v: Rect, top: bool) -> [f32; 2] {
  let dy = if top { b.y - v.y } else { b.y + b.h - (v.y + v.h) };
  let dx = match (b.x < v.x, b.x + b.w > v.x + v.w) {
    (true, _) => b.x - v.x,
    (false, true) => (b.x + b.w - (v.x + v.w)).min(b.x - v.x),
    (false, false) => 0.0,
  };

  [dx, dy]
}

/// Shows the range: the field's text scrolled to it ([into_view]), as far as it scrolls, then the
/// field in its scroll areas.
unsafe extern "system" fn r_scroll(this: This, top: BOOL) -> HRESULT {
  let r = unsafe { me(this) };
  let d = r.with(|_, f| {
    let (lay, span) = (f.lay?, r.bytes());
    let c = lay.caret(span.start);
    let (mut lo, mut hi) = ([c.x, c.y], [c.x, c.y + c.h]);
    lay.rects(span, |b| {
      (lo, hi) = ([lo[0].min(b.x), lo[1].min(b.y)], [hi[0].max(b.x + b.w), hi[1].max(b.y + b.h)]);
    });
    let b = Rect::new(lo[0], lo[1], hi[0] - lo[0], hi[1] - lo[1]);
    Some(into_view(b, f.s.node(f.i).rect, top != 0).map(|d| d.round() as i32))
  });
  let Some(e) = r.element() else { return GONE };
  let e = Element::of(&e);
  if let Some([x, y]) = d.filter(|d| *d != [0, 0]) {
    // Refused by a field that doesn't scroll: it shows all of its text.
    e.act(Action::ScrollBy(x, y));
  }

  e.act(Action::ScrollToVisible);
  S_OK
}

unsafe extern "system" fn r_children(_: This, out: Arr) -> HRESULT {
  unsafe { *out = SafeArrayCreateVector(VT_UNKNOWN, 0, 0) };
  S_OK
}

#[cfg(test)]
mod tests {
  use super::*;

  const S: &str = "Hello, wide world.\nNext line";

  #[test]
  fn units_start_where_they_should() {
    assert_eq!(starts("añb", &[], TextUnit_Character), [0, 1, 3]);
    for u in [TextUnit_Character, TextUnit_Word, TextUnit_Line, TextUnit_Document] {
      assert_eq!(starts("", &[], u), [0], "an empty field has a start of each");
    }

    assert_eq!(starts(S, &[], TextUnit_Word), [0, 5, 7, 12, 17, 19, 24]);
    assert_eq!(starts(S, &[], TextUnit_Line), [0, 19]);
    assert_eq!(starts(S, &[0, 12, 19], TextUnit_Line), [0, 12, 19], "wrapped");
    assert_eq!(starts(S, &[0, 12, 19], TextUnit_Paragraph), [0, 19]);
    assert_eq!(starts(S, &[], TextUnit_Document), [0]);
  }

  /// Ends are the next unit's start; a move stops at the text's ends, counting what it moved.
  #[test]
  fn ranges_move_and_expand_by_units() {
    let (b, len) = (starts(S, &[], TextUnit_Word), S.len());
    assert_eq!(enclose(&b, len, 8..8, TextUnit_Word), 7..12, "\"wide \"");
    assert_eq!(enclose(&b, len, len..len, TextUnit_Character), len..len);
    assert_eq!(enclose(&b, len, 3..9, TextUnit_Document), 0..len);

    assert_eq!(step(&b, len, 7..12, 1), (12..17, 1));
    assert_eq!(step(&b, len, 7..12, -2), (0..5, -2));
    assert_eq!(step(&b, len, 7..12, -9), (0..5, -2));
    assert_eq!(step(&b, len, 3..3, 2), (7..7, 2), "an empty range stays empty");
    assert_eq!(step(&b, len, 24..len, 1), (24..len, 0), "the last word stays");
    assert_eq!(step(&b, len, 19..24, 3), (24..len, 1), "onto the last, not past it");
    assert_eq!(moved(&b, len, 26, 5), (len, 1));
    assert_eq!(moved(&b, len, 0, -1), (0, 0));
    assert_eq!(moved(&starts("", &[], TextUnit_Character), 0, 0, -1), (0, 0), "a field emptied");

    let lines = starts(S, &[], TextUnit_Line);
    assert_eq!(enclose(&lines, len, 22..22, TextUnit_Line), 19..len);
    assert_eq!(enclose(&lines, len, 2..2, TextUnit_Line), 0..19, "with its break");
  }

  #[test]
  fn a_range_scrolls_into_view() {
    let v = Rect::new(10.0, 10.0, 100.0, 40.0);
    assert_eq!(into_view(Rect::new(20.0, 70.0, 30.0, 10.0), v, true), [0.0, 60.0]);
    assert_eq!(into_view(Rect::new(20.0, 70.0, 30.0, 10.0), v, false), [0.0, 30.0]);
    assert_eq!(into_view(Rect::new(20.0, 0.0, 30.0, 10.0), v, false), [0.0, -40.0]);
    assert_eq!(into_view(Rect::new(0.0, 10.0, 5.0, 10.0), v, true), [-10.0, 0.0]);
    assert_eq!(into_view(Rect::new(100.0, 10.0, 30.0, 10.0), v, true), [20.0, 0.0]);
    assert_eq!(into_view(Rect::new(50.0, 10.0, 300.0, 10.0), v, true), [40.0, 0.0], "its start");
  }

  #[test]
  fn text_is_found_by_characters() {
    assert_eq!(find(S, "WORLD", false, true), Some(12..17));
    assert_eq!(find(S, "WORLD", false, false), None);
    assert_eq!(find("ab ab", "ab", true, false), Some(3..5));
    assert_eq!(find("ñab", "Ab", false, true), Some(2..4));
    assert_eq!(find(S, "", false, false), None);
  }
}
