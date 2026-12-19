// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A node as a UI Automation element: the COM object written by hand, a vtable per interface in
//! the order of `UIAutomationCore.h`, its properties, the tree's walk, the hit test and the focus.
//!
//! An element is `IRawElementProviderSimple`, `IRawElementProviderFragment`, the root's
//! `IRawElementProviderFragmentRoot` and the pattern providers ([super::patterns],
//! [super::text]), each interface a pointer to its vtable in one struct: interface `K` is the
//! `K`th pointer, so its methods find the element `K` pointers back. Ported in part from
//! AccessKit (MIT / Apache-2.0), `accesskit_windows` 0.35, `node.rs`.

use std::borrow::Cow;
use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use windows_sys::Win32::Foundation::{S_OK, SysAllocStringLen, VARIANT_FALSE, VARIANT_TRUE};
use windows_sys::Win32::System::Com::SAFEARRAY;
use windows_sys::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows_sys::Win32::System::Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_I4, VT_R8};
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::core::{BSTR, GUID, HRESULT};

use super::patterns::{self, Pattern};
use super::{GONE, INVALID, Key, Shared, Snapshot, on_screen, origin};
use crate::app::Event;
use crate::platform::windows::send_or_wait;
use crate::platform::windows::text::{Com, E_NOINTERFACE, IID_IUNKNOWN, iid};
use crate::scene::Point;
use crate::t;
use crate::ui::a11y::{A11yNode, Span, State};
use crate::ui::{Action, Role};

const IID_SIMPLE: u128 = 0xd6dd68d1_86fd_4332_8666_9abedea2d24c;
const IID_FRAGMENT: u128 = 0xf7063da8_8359_439c_9297_bbc5299a7d87;
const IID_ROOT: u128 = 0x620ce2a5_ab8f_40a9_86cb_de3c75599b58;

/// The interfaces before the patterns': simple, fragment, fragment root.
pub(super) const OWN: usize = 3;
const ALL: usize = OWN + patterns::COUNT;

// MARK: Roles

/// UIA's control type for `r` (accesskit_windows `node.rs`, `control_type`; a row as a list item,
/// nimbo's lists having one column; a switch as a button, as WinUI's toggle switch; a disclosure
/// triangle as a button, as accesskit's; a scroll area as a pane).
pub(super) fn control_type(r: Role) -> UIA_CONTROLTYPE_ID {
  use Role::*;
  match r {
    Group | RadioGroup => UIA_GroupControlTypeId,
    Button | Switch | DisclosureTriangle => UIA_ButtonControlTypeId,
    CheckBox => UIA_CheckBoxControlTypeId,
    RadioButton => UIA_RadioButtonControlTypeId,
    Slider => UIA_SliderControlTypeId,
    TextField | TextArea | SecureTextField => UIA_EditControlTypeId,
    StaticText => UIA_TextControlTypeId,
    Link => UIA_HyperlinkControlTypeId,
    PopUpButton => UIA_ComboBoxControlTypeId,
    Menu => UIA_MenuControlTypeId,
    MenuItem => UIA_MenuItemControlTypeId,
    TabList => UIA_TabControlTypeId,
    Tab => UIA_TabItemControlTypeId,
    List => UIA_ListControlTypeId,
    Row => UIA_ListItemControlTypeId,
    ProgressIndicator => UIA_ProgressBarControlTypeId,
    Dialog => UIA_WindowControlTypeId,
    Splitter => UIA_SeparatorControlTypeId,
    ScrollArea => UIA_PaneControlTypeId,
  }
}

/// The localized name of a control type of nimbo's own, where UIA's would read wrong: a switch
/// as WinUI's toggle switch.
fn localized_type(r: Role) -> Option<String> {
  (r == Role::Switch).then(|| t!("toggle switch").to_string())
}

/// A property's value, before it is a VARIANT.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Prop<'a> {
  Int(i32),
  Bool(bool),
  Num(f64),
  Str(Cow<'a, str>),
}

impl Prop<'_> {
  pub fn str(s: &str) -> Prop<'_> {
    Prop::Str(Cow::Borrowed(s))
  }

  pub fn owned(self) -> Prop<'static> {
    match self {
      Prop::Int(n) => Prop::Int(n),
      Prop::Bool(b) => Prop::Bool(b),
      Prop::Num(v) => Prop::Num(v),
      Prop::Str(s) => Prop::Str(Cow::Owned(s.into_owned())),
    }
  }

  pub fn variant(&self) -> VARIANT {
    let mut v = VARIANT::default();
    // SAFETY: the tag and the union's member it names, in a VARIANT of ours; a string is a new
    // BSTR the caller frees with the VARIANT.
    unsafe {
      let x = &mut v.Anonymous.Anonymous;
      match self {
        &Prop::Int(n) => (x.vt, x.Anonymous.lVal) = (VT_I4, n),
        &Prop::Bool(b) => {
          (x.vt, x.Anonymous.boolVal) = (VT_BOOL, [VARIANT_FALSE, VARIANT_TRUE][b as usize])
        }
        &Prop::Num(f) => (x.vt, x.Anonymous.dblVal) = (VT_R8, f),
        Prop::Str(s) => (x.vt, x.Anonymous.bstrVal) = (VT_BSTR, bstr(s)),
      }
    }

    v
  }
}

/// A new BSTR of `s`, which its taker frees.
pub(super) fn bstr(s: &str) -> BSTR {
  let w: Vec<u16> = s.encode_utf16().collect();
  unsafe { SysAllocStringLen(w.as_ptr(), w.len() as u32) }
}

/// Property `id` of node `i` (accesskit_windows `node.rs`, `properties!`): its control type, name,
/// description, enabled and focus states, whether its input is valid ([State::Invalid]) and its
/// error as its help text, its id for test tools, whether it is scrolled out of view or read as
/// it changes, and its patterns' ([patterns::prop]); `None` for what UIA or the host decides,
/// and for the root but the framework (the window's provider has its title).
pub(super) fn prop(s: &Snapshot, i: Option<u32>, id: UIA_PROPERTY_ID) -> Option<Prop<'_>> {
  if id == UIA_FrameworkIdPropertyId {
    return Some(Prop::str("nimbo"));
  }

  let (i, n) = i.map(|i| (i, s.node(i)))?;
  let p = &n.props;
  let text = |span: Span| Some(s.tree.str(span)).filter(|t| !t.is_empty()).map(Prop::str);
  match id {
    UIA_ControlTypePropertyId => Some(Prop::Int(control_type(p.role))),
    UIA_LocalizedControlTypePropertyId => localized_type(p.role).map(|t| Prop::Str(t.into())),
    UIA_NamePropertyId => text(p.name),
    UIA_FullDescriptionPropertyId => text(p.description),
    UIA_HelpTextPropertyId => text(p.error),
    UIA_IsDataValidForFormPropertyId => Some(Prop::Bool(!p.has(State::Invalid))),
    UIA_AutomationIdPropertyId => Some(Prop::Str(format!("{:016x}", n.id.0).into())),
    UIA_IsEnabledPropertyId => Some(Prop::Bool(!p.has(State::Disabled))),
    UIA_HasKeyboardFocusPropertyId => Some(Prop::Bool(s.focus == Some(i))),
    UIA_IsKeyboardFocusablePropertyId => Some(Prop::Bool(n.can(&Action::Focus))),
    UIA_IsPasswordPropertyId => Some(Prop::Bool(p.role == Role::SecureTextField)),
    UIA_IsDialogPropertyId => Some(Prop::Bool(p.role == Role::Dialog)),
    UIA_IsOffscreenPropertyId => Some(Prop::Bool(n.offscreen)),
    UIA_LiveSettingPropertyId => p.live.then_some(Prop::Int(Polite)),
    _ => patterns::prop(s, i, id),
  }
}

// MARK: The object

pub(super) type This = *mut c_void;
pub(super) type Out = *mut *mut c_void;

/// An element: a node, or the root (no key); its interfaces' vtables first, each one's pointer
/// the place of its vtable's. Counted: [Shared] holds a reference, a client its own; dead once its
/// node is gone, so a client's old reference never comes back when the key does.
#[repr(C)]
pub(super) struct Element {
  vtbls: [&'static Unknown; ALL],
  refs: Cell<u32>,
  pub shared: Weak<Shared>,
  pub key: Option<Key>,
  pub dead: Cell<bool>,
}

#[repr(C)]
pub(super) struct Unknown {
  pub query: unsafe extern "system" fn(This, *const GUID, Out) -> HRESULT,
  pub add_ref: unsafe extern "system" fn(This) -> u32,
  pub release: unsafe extern "system" fn(This) -> u32,
}

#[repr(C)]
struct SimpleVtbl {
  base: Unknown,
  options: unsafe extern "system" fn(This, *mut ProviderOptions) -> HRESULT,
  pattern: unsafe extern "system" fn(This, UIA_PATTERN_ID, Out) -> HRESULT,
  property: unsafe extern "system" fn(This, UIA_PROPERTY_ID, *mut VARIANT) -> HRESULT,
  host: unsafe extern "system" fn(This, Out) -> HRESULT,
}

#[repr(C)]
struct FragmentVtbl {
  base: Unknown,
  navigate: unsafe extern "system" fn(This, NavigateDirection, Out) -> HRESULT,
  runtime_id: unsafe extern "system" fn(This, *mut *mut SAFEARRAY) -> HRESULT,
  bounds: unsafe extern "system" fn(This, *mut UiaRect) -> HRESULT,
  embedded: unsafe extern "system" fn(This, *mut *mut SAFEARRAY) -> HRESULT,
  set_focus: unsafe extern "system" fn(This) -> HRESULT,
  fragment_root: unsafe extern "system" fn(This, Out) -> HRESULT,
}

#[repr(C)]
struct RootVtbl {
  base: Unknown,
  from_point: unsafe extern "system" fn(This, f64, f64, Out) -> HRESULT,
  focus: unsafe extern "system" fn(This, Out) -> HRESULT,
}

/// IUnknown of the interface whose vtable is the element's `K`th.
pub(super) const fn unknown<const K: usize>() -> Unknown {
  Unknown { query: query::<K>, add_ref: add_ref::<K>, release: release::<K> }
}

static SIMPLE: SimpleVtbl = SimpleVtbl { base: unknown::<0>(), options, pattern, property, host };
static FRAGMENT: FragmentVtbl = FragmentVtbl {
  base: unknown::<1>(),
  navigate,
  runtime_id,
  bounds,
  embedded,
  set_focus,
  fragment_root,
};
static ROOT: RootVtbl = RootVtbl { base: unknown::<2>(), from_point, focus };

/// Every interface's vtable, by its place in [Element].
static VTBLS: [&Unknown; ALL] = {
  let mut all = [&SIMPLE.base; ALL];
  (all[1], all[2]) = (&FRAGMENT.base, &ROOT.base);
  let mut k = 0;
  while k < patterns::COUNT {
    all[OWN + k] = patterns::VTBLS[k];
    k += 1;
  }

  all
};

impl Element {
  /// A new element, as the reference its maker holds.
  pub fn com(shared: Weak<Shared>, key: Option<Key>) -> Com {
    let (refs, dead) = (Cell::new(1), Cell::new(false));
    let e = Self { vtbls: VTBLS, refs, shared, key, dead };
    Com::new(Box::into_raw(Box::new(e)).cast()).expect("a box is never null")
  }

  /// The element a [Com] of ours points to: its first interface.
  pub fn of(c: &Com) -> &Self {
    // SAFETY: made by [Element::com], whose first interface is the struct's start.
    unsafe { &*c.ptr().cast::<Self>() }
  }

  /// Interface `k` (its vtable's place) with a reference of its own, for an out parameter.
  pub fn give(&self, k: usize) -> *mut c_void {
    self.refs.set(self.refs.get() + 1);
    (self as *const Self).cast::<usize>().wrapping_add(k).cast_mut().cast()
  }

  /// Runs `f` on the shared state, the snapshot and the node's index (none for the root); `None`
  /// once the node is gone, or while the snapshot is being replaced up the stack.
  pub fn with<R>(
    &self,
    f: impl FnOnce(&Rc<Shared>, &Snapshot, Option<u32>) -> Option<R>,
  ) -> Option<R> {
    let sh = self.shared.upgrade().filter(|_| !self.dead.get())?;
    let s = sh.snap.try_borrow().ok()?;
    let i = match self.key {
      Some(k) => Some(*s.index.get(&k)?),
      None => None,
    };

    f(&sh, &s, i)
  }

  /// Runs `f` on the snapshot and the node; `None` for the root or once the node is gone.
  pub fn get<R>(&self, f: impl FnOnce(&Snapshot, u32, &A11yNode) -> Option<R>) -> Option<R> {
    self.with(|_, s, i| i.and_then(|i| f(s, i, s.node(i))))
  }

  /// Sends `a` to the runtime `n` times if the node takes it, at once or once the window is
  /// free; whether it does.
  pub fn act_n(&self, a: Action, n: usize) -> bool {
    let to = self.with(|sh, s, i| {
      let n = s.node(i?);
      n.can(&a).then_some((sh.hwnd, n.id, n.props.role))
    });
    let Some((hwnd, id, role)) = to else { return false };
    for _ in 0..n {
      send_or_wait(hwnd, [Event::A11y { id, role, action: a.clone() }]);
    }

    true
  }

  pub fn act(&self, a: Action) -> bool {
    self.act_n(a, 1)
  }

  /// Queues an event on the element for the window's next [super::raise]: an invoke.
  pub fn told(&self, ev: UIA_EVENT_ID) {
    if let (Some(k), Some(sh)) = (self.key, self.shared.upgrade())
      && let Ok(mut q) = sh.pending.try_borrow_mut()
    {
      q.push(super::Note::Event(k, ev));
    }
  }
}

/// A [Com] of ours as interface `k` for an out parameter, its reference moved there.
pub(super) fn hand(c: Option<Com>, k: usize) -> *mut c_void {
  c.map_or(null_mut(), |c| Element::of(&c).give(k))
}

pub(super) fn done<T>(r: &Option<T>) -> HRESULT {
  if r.is_some() { S_OK } else { GONE }
}

/// Puts the element found, as interface `k`, in `out`: none when there is none, the element
/// gone when the search found none (`to` is `None`).
pub(super) fn put(out: Out, to: Option<Option<Com>>, k: usize) -> HRESULT {
  let hr = done(&to);
  unsafe { *out = hand(to.flatten(), k) };
  hr
}

/// Writes `v` to `out`, or answers that the element is gone.
pub(super) fn write<T>(out: *mut T, v: Option<T>) -> HRESULT {
  let hr = done(&v);
  if let Some(v) = v {
    unsafe { *out = v };
  }

  hr
}

/// The element whose `K`th interface `this` is.
pub(super) unsafe fn el<'a, const K: usize>(this: This) -> &'a Element {
  // SAFETY: the caller's interface pointer, `K` vtable pointers into an [Element].
  unsafe { &*this.cast::<usize>().sub(K).cast::<Element>() }
}

unsafe extern "system" fn query<const K: usize>(
  this: This,
  riid: *const GUID,
  out: Out,
) -> HRESULT {
  let e = unsafe { el::<K>(this) };
  let k = match iid(unsafe { &*riid }) {
    IID_IUNKNOWN | IID_SIMPLE => Some(0),
    IID_FRAGMENT => Some(1),
    IID_ROOT => e.key.is_none().then_some(2),
    other => patterns::slot(other).filter(|_| e.key.is_some()),
  };

  unsafe { *out = k.map_or(null_mut(), |k| e.give(k)) };
  if k.is_some() { S_OK } else { E_NOINTERFACE }
}

unsafe extern "system" fn add_ref<const K: usize>(this: This) -> u32 {
  let refs = unsafe { &el::<K>(this).refs };
  refs.set(refs.get() + 1);
  refs.get()
}

unsafe extern "system" fn release<const K: usize>(this: This) -> u32 {
  let e = unsafe { el::<K>(this) };
  let n = e.refs.get() - 1;
  e.refs.set(n);
  if n == 0 {
    // SAFETY: made by [Element::com] with `Box::into_raw`; no reference is left.
    drop(unsafe { Box::from_raw((e as *const Element).cast_mut()) });
  }

  n
}

// MARK: IRawElementProviderSimple

unsafe extern "system" fn options(_: This, out: *mut ProviderOptions) -> HRESULT {
  unsafe { *out = ProviderOptions_ServerSideProvider | ProviderOptions_UseComThreading };
  S_OK
}

/// The pattern provider `id`: this element as the pattern's interface, when its node has it.
unsafe extern "system" fn pattern(this: This, id: UIA_PATTERN_ID, out: Out) -> HRESULT {
  let e = unsafe { el::<0>(this) };
  let p = Pattern::of(id);
  let has = e.with(|_, s, i| Some(i.zip(p).is_some_and(|(i, p)| patterns::supports(s, i, p))));
  let give = p.filter(|_| has == Some(true)).map(|p| e.give(p.slot()));
  unsafe { *out = give.unwrap_or(null_mut()) };
  done(&has)
}

unsafe extern "system" fn property(this: This, id: UIA_PROPERTY_ID, out: *mut VARIANT) -> HRESULT {
  let e = unsafe { el::<0>(this) };
  let v = e.with(|_, s, i| Some(prop(s, i, id).map_or_else(VARIANT::default, |p| p.variant())));
  unsafe { *out = v.unwrap_or_default() };
  done(&v)
}

/// The root's host: the window's own provider.
unsafe extern "system" fn host(this: This, out: Out) -> HRESULT {
  let e = unsafe { el::<0>(this) };
  unsafe { *out = null_mut() };
  match (e.key, e.shared.upgrade()) {
    (None, Some(sh)) => unsafe { UiaHostProviderFromHwnd(sh.hwnd, out) },
    _ => S_OK,
  }
}

// MARK: IRawElementProviderFragment

unsafe extern "system" fn navigate(this: This, dir: NavigateDirection, out: Out) -> HRESULT {
  let e = unsafe { el::<1>(this) };
  let to = e.with(|sh, s, i| Some(s.step(i, dir).and_then(|t| sh.of(s, t))));
  put(out, to, 1)
}

/// UiaAppendRuntimeId and the key: unique in the window. None for the root, which its window has.
/// Read without the snapshot, so a dead element still names itself in its last events.
unsafe extern "system" fn runtime_id(this: This, out: *mut *mut SAFEARRAY) -> HRESULT {
  let e = unsafe { el::<1>(this) };
  unsafe { *out = null_mut() };
  let Some((id, role)) = e.key else { return S_OK };
  let ids = [UiaAppendRuntimeId as i32, id.0 as i32, (id.0 >> 32) as i32, role as i32];
  unsafe {
    let a = SafeArrayCreateVector(VT_I4, 0, ids.len() as u32);
    for (v, i) in ids.iter().zip(0..) {
      SafeArrayPutElement(a, &i, (v as *const i32).cast());
    }

    *out = a;
  }

  S_OK
}

unsafe extern "system" fn bounds(this: This, out: *mut UiaRect) -> HRESULT {
  let e = unsafe { el::<1>(this) };
  let r = e.with(|sh, s, i| Some((sh.hwnd, i.map(|i| s.node(i).rect))));
  if let Some((hwnd, rect)) = r {
    unsafe { *out = on_screen(hwnd, rect) };
  }

  done(&r)
}

unsafe extern "system" fn embedded(_: This, out: *mut *mut SAFEARRAY) -> HRESULT {
  unsafe { *out = null_mut() };
  S_OK
}

unsafe extern "system" fn set_focus(this: This) -> HRESULT {
  let e = unsafe { el::<1>(this) };
  if e.key.is_none() || e.act(Action::Focus) { S_OK } else { INVALID }
}

unsafe extern "system" fn fragment_root(this: This, out: Out) -> HRESULT {
  let sh = unsafe { el::<1>(this) }.shared.upgrade();
  unsafe { *out = hand(sh.as_ref().map(|sh| sh.root.clone()), 2) };
  done(&sh)
}

// MARK: IRawElementProviderFragmentRoot

/// The node at screen pixel `(x, y)`, as a click finds it; none (the root itself) where no node is.
unsafe extern "system" fn from_point(this: This, x: f64, y: f64, out: Out) -> HRESULT {
  let e = unsafe { el::<2>(this) };
  let to = e.with(|sh, s, _| {
    let p = to_points(sh, x, y);
    Some(s.tree.hit(p).and_then(|i| sh.of(s, Some(i))))
  });
  put(out, to, 1)
}

/// Screen pixel `(x, y)` in the window's points.
pub(super) fn to_points(sh: &Shared, x: f64, y: f64) -> Point {
  let (o, k) = origin(sh.hwnd);
  Point::new(((x - o.0) / k) as f32, ((y - o.1) / k) as f32)
}

unsafe extern "system" fn focus(this: This, out: Out) -> HRESULT {
  let e = unsafe { el::<2>(this) };
  let to = e.with(|sh, s, _| Some(s.focus.and_then(|i| sh.of(s, Some(i)))));
  put(out, to, 1)
}

#[cfg(test)]
mod tests {
  use super::super::tests::{FIELD, LIST, ROW1, SAVE, window};
  use super::*;
  use crate::ui::Id;

  #[test]
  fn roles_map_to_control_types() {
    let want = [
      (Role::Button, UIA_ButtonControlTypeId),
      (Role::Switch, UIA_ButtonControlTypeId),
      (Role::DisclosureTriangle, UIA_ButtonControlTypeId),
      (Role::CheckBox, UIA_CheckBoxControlTypeId),
      (Role::SecureTextField, UIA_EditControlTypeId),
      (Role::TextArea, UIA_EditControlTypeId),
      (Role::StaticText, UIA_TextControlTypeId),
      (Role::PopUpButton, UIA_ComboBoxControlTypeId),
      (Role::TabList, UIA_TabControlTypeId),
      (Role::Tab, UIA_TabItemControlTypeId),
      (Role::Row, UIA_ListItemControlTypeId),
      (Role::Dialog, UIA_WindowControlTypeId),
      (Role::Splitter, UIA_SeparatorControlTypeId),
      (Role::ScrollArea, UIA_PaneControlTypeId),
    ];
    for (role, ty) in want {
      assert_eq!(control_type(role), ty, "{role:?}");
    }

    assert_eq!(localized_type(Role::Switch).as_deref(), Some("toggle switch"));
    assert_eq!(localized_type(Role::CheckBox), None);
  }

  #[test]
  fn properties_come_from_the_node() {
    let s = window(|t| {
      t.nodes[3].props.states |= 1 << State::Disabled as u8;
      t.nodes[1].props.live = true;
      t.nodes[2].offscreen = true;

      t.nodes[4].props.states |= 1 << State::Invalid as u8;
      let start = t.text.len() as u32;
      t.text.push_str("Too short");
      t.nodes[4].props.error = (start, t.text.len() as u32);
    });
    let p = |i, id| prop(&s, i, id);
    assert_eq!(p(Some(3), UIA_NamePropertyId), Some(Prop::str("Save")));
    assert_eq!(p(Some(0), UIA_NamePropertyId), None, "unnamed: none");
    assert_eq!(p(Some(3), UIA_ControlTypePropertyId), Some(Prop::Int(UIA_ButtonControlTypeId)));
    assert_eq!(p(Some(3), UIA_IsEnabledPropertyId), Some(Prop::Bool(false)));
    assert_eq!(p(Some(4), UIA_HasKeyboardFocusPropertyId), Some(Prop::Bool(true)));
    assert_eq!(p(Some(3), UIA_HasKeyboardFocusPropertyId), Some(Prop::Bool(false)));
    assert_eq!(p(Some(4), UIA_IsPasswordPropertyId), Some(Prop::Bool(true)));

    // Invalid, its error is its help.
    assert_eq!(p(Some(4), UIA_IsDataValidForFormPropertyId), Some(Prop::Bool(false)));
    assert_eq!(p(Some(3), UIA_IsDataValidForFormPropertyId), Some(Prop::Bool(true)));
    assert_eq!(p(Some(4), UIA_HelpTextPropertyId), Some(Prop::str("Too short")));
    assert_eq!(p(Some(3), UIA_HelpTextPropertyId), None);

    assert_eq!(p(None, UIA_NamePropertyId), None, "the root's is its window's title");
    assert_eq!(p(None, UIA_FrameworkIdPropertyId), Some(Prop::str("nimbo")));

    assert_eq!(p(Some(1), UIA_LiveSettingPropertyId), Some(Prop::Int(Polite)));
    assert_eq!(p(Some(3), UIA_LiveSettingPropertyId), None);
    assert_eq!(p(Some(2), UIA_IsOffscreenPropertyId), Some(Prop::Bool(true)));
    assert_eq!(p(Some(1), UIA_IsOffscreenPropertyId), Some(Prop::Bool(false)));

    let id = format!("{:016x}", Id(4).0);
    assert_eq!(p(Some(3), UIA_AutomationIdPropertyId), Some(Prop::Str(id.into())));
    let keys = [LIST, ROW1, SAVE, FIELD].map(|k| s.index[&k]);
    assert_eq!(keys, [0, 1, 3, 4]);
  }
}
