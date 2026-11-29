// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The window's accessibility: the last frame's nodes ([A11yTree]) as UI Automation providers for
//! Narrator, NVDA and the other clients, their actions sent to the runtime as [Event::A11y], and
//! the events a new frame calls for.
//!
//! Nothing runs until a client sends the window WM_GETOBJECT: the first takes a snapshot of the
//! last frame (empty while the window is busy up the stack, a frame then asked for), and from then
//! on each frame takes one ([sync]) and queues what changed since the last ([diff]), raised once
//! the window's borrow is let go ([raise]): a client may call back at once. The root element is
//! the client area, hosted by the window's own provider (its title, its place among the desktop's
//! windows); one element per node below it, kept by id and role so a client's references hold
//! across frames, reads only the snapshot. An element whose node is gone answers
//! `UIA_E_ELEMENTNOTAVAILABLE`.
//!
//! The elements are COM objects written by hand, a vtable per interface (the order of
//! `UIAutomationCore.h`): `IRawElementProviderSimple`, `IRawElementProviderFragment`, the root's
//! `IRawElementProviderFragmentRoot`, and `IInvokeProvider` for what a click presses. They ask for
//! COM threading, so UIA calls them on the window's thread (an STA, [super::app::ole]), from the
//! message loop or a modal one: they never borrow the window but to act, and an action that finds
//! it busy waits for it ([super::send_or_wait]).
//!
//! Ported in part from AccessKit (MIT / Apache-2.0), `accesskit_windows` 0.35: `node.rs` (control
//! types, properties, navigation), `adapter.rs` (WM_GETOBJECT, UIA's start, the events).

#![expect(non_upper_case_globals, reason = "UIA's ids in patterns, named as in its headers")]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use windows_sys::Win32::Foundation::{
  HWND, LPARAM, LRESULT, POINT, S_OK, SysAllocStringLen, VARIANT_FALSE, VARIANT_TRUE, WPARAM,
};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Com::SAFEARRAY;
use windows_sys::Win32::System::Ole::{SafeArrayCreateVector, SafeArrayPutElement};
use windows_sys::Win32::System::Variant::{VARIANT, VT_BOOL, VT_BSTR, VT_I4, VariantClear};
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{OBJID_CLIENT, PostMessageW};
use windows_sys::core::{GUID, HRESULT};

use super::text::{Com, E_NOINTERFACE, IID_IUNKNOWN, iid};
use super::{WM_WAKE, send_or_wait, with_window};
use crate::app::Event;
use crate::scene::{Point, Rect};
use crate::ui::a11y::{A11yNode, A11yTree, Span, State};
use crate::ui::{Action, Id, Role, UiState};

const IID_SIMPLE: u128 = 0xd6dd68d1_86fd_4332_8666_9abedea2d24c;
const IID_FRAGMENT: u128 = 0xf7063da8_8359_439c_9297_bbc5299a7d87;
const IID_ROOT: u128 = 0x620ce2a5_ab8f_40a9_86cb_de3c75599b58;
const IID_INVOKE: u128 = 0x54fcb24b_e18e_47a2_b4d3_eccbe77599a2;
const GONE: HRESULT = UIA_E_ELEMENTNOTAVAILABLE as HRESULT;
const REFUSED: HRESULT = UIA_E_ELEMENTNOTENABLED as HRESULT;
const INVALID: HRESULT = UIA_E_INVALIDOPERATION as HRESULT;

// MARK: Roles

/// A node as elements know it across frames.
type Key = (Id, Role);

fn key(n: &A11yNode) -> Key {
  (n.id, n.props.role)
}

/// UIA's control type for `r` (accesskit_windows `node.rs`, `control_type`; a row as a list item,
/// nimbo's lists having one column; a switch as a button, as WinUI's toggle switch; a disclosure
/// triangle as a button, as accesskit's).
fn control_type(r: Role) -> UIA_CONTROLTYPE_ID {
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
  }
}

/// Whether a node has the Invoke pattern: a button, a disclosure triangle (until ExpandCollapse
/// comes), a link or a menu item, disabled too (its Invoke refused); the other controls a click
/// acts on have their own patterns (Toggle, SelectionItem, ExpandCollapse).
fn invokes(n: &A11yNode) -> bool {
  matches!(n.props.role, Role::Button | Role::DisclosureTriangle | Role::Link | Role::MenuItem)
}

/// A property's value, before it is a VARIANT.
#[derive(Debug, PartialEq)]
enum Prop<'a> {
  Int(i32),
  Bool(bool),
  Str(&'a str),
}

impl Prop<'_> {
  fn variant(self) -> VARIANT {
    let mut v = VARIANT::default();
    // SAFETY: the tag and the union's member it names, in a VARIANT of ours; a string is a new
    // BSTR the caller frees with the VARIANT.
    unsafe {
      let x = &mut v.Anonymous.Anonymous;
      match self {
        Prop::Int(n) => (x.vt, x.Anonymous.lVal) = (VT_I4, n),
        Prop::Bool(b) => {
          (x.vt, x.Anonymous.boolVal) = (VT_BOOL, [VARIANT_FALSE, VARIANT_TRUE][b as usize])
        }
        Prop::Str(s) => {
          let w: Vec<u16> = s.encode_utf16().collect();
          (x.vt, x.Anonymous.bstrVal) = (VT_BSTR, SysAllocStringLen(w.as_ptr(), w.len() as u32));
        }
      }
    }

    v
  }
}

/// Property `id` of node `i` (accesskit_windows `node.rs`, `properties!`): its control type, name,
/// description, enabled and focus states; `None` for what UIA or the host decides, and for the
/// root but the framework (the window's provider has its title).
fn prop(s: &Snapshot, i: Option<u32>, id: UIA_PROPERTY_ID) -> Option<Prop<'_>> {
  if id == UIA_FrameworkIdPropertyId {
    return Some(Prop::Str("nimbo"));
  }

  let (i, n) = i.map(|i| (i, s.node(i)))?;
  let p = &n.props;
  let text = |span: Span| Some(s.tree.str(span)).filter(|t| !t.is_empty()).map(Prop::Str);
  match id {
    UIA_ControlTypePropertyId => Some(Prop::Int(control_type(p.role))),
    UIA_NamePropertyId => text(p.name),
    UIA_FullDescriptionPropertyId => text(p.description),
    UIA_IsEnabledPropertyId => Some(Prop::Bool(!p.has(State::Disabled))),
    UIA_HasKeyboardFocusPropertyId => Some(Prop::Bool(s.focus == Some(i))),
    UIA_IsKeyboardFocusablePropertyId => Some(Prop::Bool(n.can(&Action::Focus))),
    UIA_IsPasswordPropertyId => Some(Prop::Bool(p.role == Role::SecureTextField)),
    UIA_IsDialogPropertyId => Some(Prop::Bool(p.role == Role::Dialog)),
    _ => None,
  }
}

// MARK: Snapshot

/// The last frame as clients see it, with what clients ask of every node found once: a client
/// reads each one's focus, and walks a list's rows a sibling at a time.
#[derive(Default)]
struct Snapshot {
  tree: A11yTree,
  /// The first node of each key.
  index: HashMap<Key, u32>,
  /// The focused node ([A11yTree::focused]).
  focus: Option<u32>,
  /// Each node's previous sibling.
  prev: Vec<Option<u32>>,
}

impl Snapshot {
  fn of(tree: A11yTree) -> Self {
    let n = tree.nodes.len();
    let (mut index, mut prev) = (HashMap::with_capacity(n), vec![None; n]);
    for (node, i) in tree.nodes.iter().zip(0..) {
      index.entry(key(node)).or_insert(i);
      let up = node.parent.map_or(n as u32, |p| tree.nodes[p as usize].end);
      if node.end < up {
        prev[node.end as usize] = Some(i);
      }
    }

    Self { focus: tree.focused(), tree, index, prev }
  }

  fn node(&self, i: u32) -> &A11yNode {
    &self.tree.nodes[i as usize]
  }

  /// The keys of the nodes right inside `i`, or of the top-level ones.
  fn kids(&self, i: Option<u32>) -> Vec<Key> {
    self.tree.children(i).into_iter().map(|k| key(self.node(k))).collect()
  }

  /// One past the last node inside `i`, or past all for the root.
  fn end(&self, i: Option<u32>) -> u32 {
    i.map_or(self.tree.nodes.len() as u32, |i| self.node(i).end)
  }

  /// Where `dir` goes from node `i`, or from the root for none: a node, the root (`Some(None)`),
  /// or nowhere; the root's parent and siblings are its window's.
  fn step(&self, i: Option<u32>, dir: NavigateDirection) -> Option<Option<u32>> {
    let some = |k: u32| Some(Some(k));
    match (dir, i) {
      (NavigateDirection_Parent, Some(i)) => Some(self.node(i).parent),
      (NavigateDirection_FirstChild, _) => {
        let first = i.map_or(0, |i| i + 1);
        (first < self.end(i)).then_some(Some(first))
      }
      (NavigateDirection_LastChild, _) => self.tree.children(i).last().map(|&k| Some(k)),
      (NavigateDirection_NextSibling, Some(i)) => {
        let k = self.node(i).end;
        if k < self.end(self.node(i).parent) { some(k) } else { None }
      }
      (NavigateDirection_PreviousSibling, Some(i)) => self.prev[i as usize].map(Some),
      _ => None,
    }
  }
}

// MARK: Events

/// What clients are told of a new frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
  /// The nodes right inside a node, or the root's, changed: a structure change.
  Children(Option<Key>),
  /// A node's name changed: a page's texts, whose ids are their places, a counter's number.
  Name(Key),
  Focus(Key),
  /// A press through the Invoke pattern, told after it.
  Invoked(Key),
}

/// The events from `old` to `new` (accesskit_windows `adapter.rs`, `AdapterChangeHandler`): the
/// children changed of the root and of each node in both and the names changed, never for rects
/// alone (an animation), then the focus moved.
fn diff(old: &Snapshot, new: &Snapshot) -> Vec<Note> {
  let mut out = Vec::new();
  if old.kids(None) != new.kids(None) {
    out.push(Note::Children(None));
  }

  for (n, i) in new.tree.nodes.iter().zip(0..) {
    let k = key(n);
    let Some(&j) = old.index.get(&k).filter(|_| new.index[&k] == i) else { continue };
    // A leaf in both, the most of them: nothing inside to compare.
    let leaf = |s: &Snapshot, i: u32| s.node(i).end == i + 1;
    if !(leaf(old, j) && leaf(new, i)) && old.kids(Some(j)) != new.kids(Some(i)) {
      out.push(Note::Children(Some(k)));
    }

    if old.tree.str(old.node(j).props.name) != new.tree.str(n.props.name) {
      out.push(Note::Name(k));
    }
  }

  let focus = |s: &Snapshot| s.focus.map(|i| key(s.node(i)));
  out.extend(focus(new).filter(|&k| focus(old) != Some(k)).map(Note::Focus));
  out
}

// MARK: Elements

/// What a window's elements share: the snapshot, the elements by key, the root, the events
/// waiting for [raise].
struct Shared {
  hwnd: HWND,
  snap: RefCell<Snapshot>,
  elements: RefCell<HashMap<Key, Com>>,
  root: Com,
  pending: RefCell<Vec<Note>>,
}

impl Shared {
  /// The element of `k`, the same one each time, or the root for none.
  fn element(self: &Rc<Self>, k: Option<Key>) -> Option<Com> {
    let Some(k) = k else { return Some(self.root.clone()) };
    let mut map = self.elements.try_borrow_mut().ok()?;
    Some(map.entry(k).or_insert_with(|| Element::com(Rc::downgrade(self), Some(k))).clone())
  }

  /// The element of node `i` of `s`, or the root for none.
  fn of(self: &Rc<Self>, s: &Snapshot, i: Option<u32>) -> Option<Com> {
    self.element(i.map(|i| key(s.node(i))))
  }
}

type This = *mut c_void;
type Out = *mut *mut c_void;

/// An element: a node, or the root (no key); its interfaces' vtables first, each one's pointer
/// the place of its vtable's. Counted: [Shared] holds a reference, a client its own; dead once its
/// node is gone, so a client's old reference never comes back when the key does.
#[repr(C)]
struct Element {
  simple: &'static SimpleVtbl,
  fragment: &'static FragmentVtbl,
  root: &'static RootVtbl,
  invoke: &'static InvokeVtbl,
  refs: Cell<u32>,
  shared: Weak<Shared>,
  key: Option<Key>,
  dead: Cell<bool>,
}

#[repr(C)]
struct Unknown {
  query: unsafe extern "system" fn(This, *const GUID, Out) -> HRESULT,
  add_ref: unsafe extern "system" fn(This) -> u32,
  release: unsafe extern "system" fn(This) -> u32,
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

#[repr(C)]
struct InvokeVtbl {
  base: Unknown,
  invoke: unsafe extern "system" fn(This) -> HRESULT,
}

/// IUnknown of the interface whose vtable is the element's `K`th.
const fn unknown<const K: usize>() -> Unknown {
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
static INVOKE: InvokeVtbl = InvokeVtbl { base: unknown::<3>(), invoke };

impl Element {
  /// A new element, as the reference its maker holds.
  fn com(shared: Weak<Shared>, key: Option<Key>) -> Com {
    let (simple, fragment, root, invoke) = (&SIMPLE, &FRAGMENT, &ROOT, &INVOKE);
    let refs = Cell::new(1);
    let e = Self { simple, fragment, root, invoke, refs, shared, key, dead: Cell::new(false) };
    Com::new(Box::into_raw(Box::new(e)).cast()).expect("a box is never null")
  }

  /// The element a [Com] of ours points to: its first interface.
  fn of(c: &Com) -> &Self {
    // SAFETY: made by [Element::com], whose first interface is the struct's start.
    unsafe { &*c.ptr().cast::<Self>() }
  }

  /// Interface `k` (its vtable's place) with a reference of its own, for an out parameter.
  fn give(&self, k: usize) -> *mut c_void {
    self.refs.set(self.refs.get() + 1);
    (self as *const Self).cast::<usize>().wrapping_add(k).cast_mut().cast()
  }

  /// Runs `f` on the shared state, the snapshot and the node's index (none for the root); `None`
  /// once the node is gone, or while the snapshot is being replaced up the stack.
  fn with<R>(&self, f: impl FnOnce(&Rc<Shared>, &Snapshot, Option<u32>) -> Option<R>) -> Option<R> {
    let sh = self.shared.upgrade().filter(|_| !self.dead.get())?;
    let s = sh.snap.try_borrow().ok()?;
    let i = match self.key {
      Some(k) => Some(*s.index.get(&k)?),
      None => None,
    };

    f(&sh, &s, i)
  }

  /// Sends `a` to the runtime if the node takes it, at once or once the window is free.
  fn act(&self, a: Action) -> bool {
    let to = self.with(|sh, s, i| {
      let n = s.node(i?);
      n.can(&a).then_some((sh.hwnd, n.id, n.props.role))
    });
    let Some((hwnd, id, role)) = to else { return false };
    send_or_wait(hwnd, [Event::A11y { id, role, action: a }]);
    true
  }
}

/// A [Com] of ours as interface `k` for an out parameter, its reference moved there.
fn hand(c: Option<Com>, k: usize) -> *mut c_void {
  c.map_or(null_mut(), |c| Element::of(&c).give(k))
}

fn done<T>(r: &Option<T>) -> HRESULT {
  if r.is_some() { S_OK } else { GONE }
}

/// Puts the element found, as interface `k`, in `out`: none when there is none, the element
/// gone when the search found none (`to` is `None`).
fn put(out: Out, to: Option<Option<Com>>, k: usize) -> HRESULT {
  let hr = done(&to);
  unsafe { *out = hand(to.flatten(), k) };
  hr
}

/// The element whose `K`th interface `this` is.
unsafe fn el<'a, const K: usize>(this: This) -> &'a Element {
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
    IID_INVOKE => e.key.is_some().then_some(3),
    _ => None,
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

unsafe extern "system" fn pattern(this: This, id: UIA_PATTERN_ID, out: Out) -> HRESULT {
  let e = unsafe { el::<0>(this) };
  let has =
    e.with(|_, s, i| Some(i.is_some_and(|i| id == UIA_InvokePatternId && invokes(s.node(i)))));
  unsafe { *out = if has == Some(true) { e.give(3) } else { null_mut() } };
  done(&has)
}

unsafe extern "system" fn property(this: This, id: UIA_PROPERTY_ID, out: *mut VARIANT) -> HRESULT {
  let e = unsafe { el::<0>(this) };
  let v = e.with(|_, s, i| Some(prop(s, i, id).map_or_else(VARIANT::default, Prop::variant)));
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
    let (o, k) = origin(sh.hwnd);
    let p = Point::new(((x - o.0) / k) as f32, ((y - o.1) / k) as f32);
    Some(s.tree.hit(p).and_then(|i| sh.of(s, Some(i))))
  });
  put(out, to, 1)
}

unsafe extern "system" fn focus(this: This, out: Out) -> HRESULT {
  let e = unsafe { el::<2>(this) };
  let to = e.with(|sh, s, _| Some(s.focus.and_then(|i| sh.of(s, Some(i)))));
  put(out, to, 1)
}

// MARK: IInvokeProvider

unsafe extern "system" fn invoke(this: This) -> HRESULT {
  let e = unsafe { el::<3>(this) };
  if !e.act(Action::Press) {
    return REFUSED;
  }

  if let (Some(k), Some(sh)) = (e.key, e.shared.upgrade())
    && let Ok(mut q) = sh.pending.try_borrow_mut()
  {
    q.push(Note::Invoked(k));
  }

  S_OK
}

// MARK: The window

/// The client area's top-left corner on screen and the pixels per point.
fn origin(hwnd: HWND) -> ((f64, f64), f64) {
  let mut o = POINT { x: 0, y: 0 };
  unsafe { ClientToScreen(hwnd, &mut o) };
  ((o.x as f64, o.y as f64), unsafe { GetDpiForWindow(hwnd) }.max(1) as f64 / 96.0)
}

/// Rect `r` in window points on screen in pixels; empty for none, the root, whose window's
/// provider has the window's.
fn on_screen(hwnd: HWND, r: Option<Rect>) -> UiaRect {
  let Some(r) = r else { return UiaRect { left: 0.0, top: 0.0, width: 0.0, height: 0.0 } };
  let ((x, y), k) = origin(hwnd);
  let px = |v: f32| v as f64 * k;
  UiaRect { left: x + px(r.x), top: y + px(r.y), width: px(r.w), height: px(r.h) }
}

thread_local! {
  /// Each window's elements, from a client's first WM_GETOBJECT.
  static STATES: RefCell<Vec<(HWND, Rc<Shared>)>> = const { RefCell::new(Vec::new()) };
}

fn state(hwnd: HWND) -> Option<Rc<Shared>> {
  STATES.with(|s| Some(s.try_borrow().ok()?.iter().find(|w| w.0 == hwnd)?.1.clone()))
}

/// Starts UI Automation as a window is made, not in its first WM_GETOBJECT, which would then come
/// again nested and leave some clients reading the window as one without a provider (AccessKit's
/// issue #37; `adapter.rs`, `init_uia`).
pub(super) fn start() {
  unsafe { UiaLookupId(AutomationIdentifierType_Property, &ControlType_Property_GUID) };
}

/// WM_GETOBJECT: the root element for UIA and its MSAA proxy, the state made at the first from
/// the last frame (empty while the window is busy up the stack, filled by the frame asked for);
/// `None` for DefWindowProc's other objects.
pub(super) fn get_object(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
  let id = lp as i32;
  if id < 0 && id != UiaRootObjectId && id != OBJID_CLIENT {
    return None;
  }

  let root = match state(hwnd) {
    Some(sh) => sh.root.clone(),
    None => {
      let snap = with_window(hwnd, |w| Snapshot::of(w.rt.ui.a11y_tree()));
      if snap.is_none() {
        unsafe { PostMessageW(hwnd, WM_WAKE, 0, 0) };
      }

      let sh = Rc::new_cyclic(|me| Shared {
        hwnd,
        snap: RefCell::new(snap.unwrap_or_default()),
        elements: RefCell::default(),
        root: Element::com(me.clone(), None),
        pending: RefCell::default(),
      });
      STATES.with(|s| s.try_borrow_mut().ok().map(|mut s| s.push((hwnd, sh.clone()))))?;
      sh.root.clone()
    }
  };

  Some(unsafe { UiaReturnRawElementProvider(hwnd, wp, lp, root.ptr()) })
}

/// After a frame, once a client has asked: the new snapshot, the elements of the nodes gone dead,
/// and the events from the last queued for [raise].
pub(super) fn sync(hwnd: HWND, ui: &UiState) {
  let Some(sh) = state(hwnd) else { return };
  let Ok(mut snap) = sh.snap.try_borrow_mut() else { return };
  let new = Snapshot::of(ui.a11y_tree());
  let notes = diff(&snap, &new);
  if let Ok(mut all) = sh.elements.try_borrow_mut() {
    all.retain(|k, e| {
      let kept = new.index.contains_key(k);
      Element::of(e).dead.set(!kept);
      kept
    });
  }

  *snap = new;
  if let Ok(mut q) = sh.pending.try_borrow_mut() {
    q.extend(notes);
  }
}

/// Raises the events queued, outside the window's borrow: a client may call back at once. An
/// event on a node gone since is dropped.
pub(super) fn raise(hwnd: HWND) {
  let Some(sh) = state(hwnd) else { return };
  let Some(notes) = sh.pending.try_borrow_mut().ok().map(|mut q| std::mem::take(&mut *q)) else {
    return;
  };

  for note in notes {
    let k = match note {
      Note::Children(k) => k,
      Note::Name(k) | Note::Focus(k) | Note::Invoked(k) => Some(k),
    };

    let Ok(s) = sh.snap.try_borrow() else { continue };
    let Some(i) = k.map_or(Some(None), |k| s.index.get(&k).map(|&i| Some(i))) else { continue };
    let mut name = match note {
      Note::Name(_) => prop(&s, i, UIA_NamePropertyId).map_or_else(VARIANT::default, Prop::variant),
      _ => VARIANT::default(),
    };

    drop(s);
    let Some(e) = sh.element(k) else { continue };
    let p = e.ptr();
    unsafe {
      match note {
        Note::Children(_) => {
          UiaRaiseStructureChangedEvent(p, StructureChangeType_ChildrenInvalidated, null_mut(), 0)
        }
        // The old name unknown: VT_EMPTY.
        Note::Name(_) => {
          UiaRaiseAutomationPropertyChangedEvent(p, UIA_NamePropertyId, VARIANT::default(), name)
        }
        Note::Focus(_) => UiaRaiseAutomationEvent(p, UIA_AutomationFocusChangedEventId),
        Note::Invoked(_) => UiaRaiseAutomationEvent(p, UIA_Invoke_InvokedEventId),
      };
      // The caller's copy, the event having its own.
      VariantClear(&mut name);
    }
  }
}

/// The window is destroyed: UIA lets go of its elements (as its docs ask, on WM_DESTROY), which
/// answer nothing from now on.
pub(super) fn close(hwnd: HWND) {
  let gone = STATES.with(|s| {
    let mut s = s.try_borrow_mut().ok()?;
    let i = s.iter().position(|w| w.0 == hwnd)?;
    Some(s.remove(i))
  });
  let Some((_, sh)) = gone else { return };
  unsafe { UiaReturnRawElementProvider(hwnd, 0, 0, null_mut()) };
  Element::of(&sh.root).dead.set(true);
  for e in sh.elements.take().values() {
    Element::of(e).dead.set(true);
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::ui::a11y::{Props, TextSpan, Value};

  const LIST: Key = (Id(1), Role::List);
  const ROW1: Key = (Id(2), Role::Row);
  const ROW2: Key = (Id(3), Role::Row);
  const SAVE: Key = (Id(4), Role::Button);
  const FIELD: Key = (Id(5), Role::SecureTextField);

  /// Adds node `k` named `name` inside `parent`, 10 points below the last.
  fn push(t: &mut A11yTree, parent: Option<u32>, k: Key, name: &str) -> u32 {
    let (i, start) = (t.nodes.len() as u32, t.text.len() as u32);
    t.text.push_str(name);
    let props = Props { role: k.1, name: (start, t.text.len() as u32), ..Props::default() };
    let rect = Rect::new(0.0, 10.0 * i as f32, 100.0, 10.0);
    let actions = Action::Press.bit() | Action::Focus.bit();
    t.nodes.push(A11yNode { id: k.0, props, rect, parent, end: i + 1, actions, layer: 0 });
    let mut up = parent;
    while let Some(p) = up {
      t.nodes[p as usize].end = i + 1;
      up = t.nodes[p as usize].parent;
    }

    i
  }

  /// A list of two rows; a button; a focused password field.
  fn window(f: impl FnOnce(&mut A11yTree)) -> Snapshot {
    let mut t = A11yTree::default();
    let list = push(&mut t, None, LIST, "");
    push(&mut t, Some(list), ROW1, "One");
    push(&mut t, Some(list), ROW2, "Two");
    push(&mut t, None, SAVE, "Save");
    let field = push(&mut t, None, FIELD, "Password");
    t.nodes[field as usize].props.value = Value::Text(TextSpan((0, 0)));
    t.nodes[field as usize].props.states |= 1 << State::Focused as u8;
    f(&mut t);
    Snapshot::of(t)
  }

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
    ];
    for (role, ty) in want {
      assert_eq!(control_type(role), ty, "{role:?}");
    }
  }

  /// The root's children are the top-level nodes; a node's parent is the root at the top, and
  /// its siblings stop at its parent's ends.
  #[test]
  fn navigation_walks_the_tree() {
    use NavigateDirection_FirstChild as First;
    use NavigateDirection_LastChild as Last;
    use NavigateDirection_NextSibling as Next;
    use NavigateDirection_Parent as Parent;
    use NavigateDirection_PreviousSibling as Prev;

    let s = window(|_| {});
    let want = [
      (None, First, Some(Some(0))),
      (None, Last, Some(Some(4))),
      (None, Parent, None),
      (None, Next, None),
      (Some(0), First, Some(Some(1))),
      (Some(0), Last, Some(Some(2))),
      (Some(0), Next, Some(Some(3))),
      (Some(0), Prev, None),
      (Some(0), Parent, Some(None)),
      (Some(1), Next, Some(Some(2))),
      (Some(2), Next, None),
      (Some(2), Prev, Some(Some(1))),
      (Some(2), Parent, Some(Some(0))),
      (Some(3), First, None),
      (Some(4), Next, None),
    ];
    for (from, dir, to) in want {
      assert_eq!(s.step(from, dir), to, "{from:?} {dir}");
    }
  }

  #[test]
  fn properties_come_from_the_node() {
    let s = window(|t| t.nodes[3].props.states |= 1 << State::Disabled as u8);
    let p = |i, id| prop(&s, i, id);
    assert_eq!(p(Some(3), UIA_NamePropertyId), Some(Prop::Str("Save")));
    assert_eq!(p(Some(0), UIA_NamePropertyId), None, "unnamed: none");
    assert_eq!(p(Some(3), UIA_ControlTypePropertyId), Some(Prop::Int(UIA_ButtonControlTypeId)));
    assert_eq!(p(Some(3), UIA_IsEnabledPropertyId), Some(Prop::Bool(false)));
    assert_eq!(p(Some(4), UIA_HasKeyboardFocusPropertyId), Some(Prop::Bool(true)));
    assert_eq!(p(Some(3), UIA_HasKeyboardFocusPropertyId), Some(Prop::Bool(false)));
    assert_eq!(p(Some(4), UIA_IsPasswordPropertyId), Some(Prop::Bool(true)));
    assert_eq!(p(None, UIA_NamePropertyId), None, "the root's is its window's title");
    assert_eq!(p(None, UIA_FrameworkIdPropertyId), Some(Prop::Str("nimbo")));
    assert!(invokes(s.node(3)) && !invokes(s.node(1)) && !invokes(s.node(4)), "disabled too");
  }

  /// Moved rects alone (an animation, a scroll) tell nothing.
  #[test]
  fn a_frame_that_only_moves_tells_nothing() {
    let new = window(|t| t.nodes.iter_mut().for_each(|n| n.rect.y += 3.0));
    assert_eq!(diff(&window(|_| {}), &new), []);
  }

  /// A row gone changes the list's children, a top-level node gone the root's, a row renamed its
  /// name, and the focus moved to the button is told last.
  #[test]
  fn changes_are_told_where_they_happen() {
    let mut t = A11yTree::default();
    let list = push(&mut t, None, LIST, "");
    push(&mut t, Some(list), ROW1, "Uno");
    let save = push(&mut t, None, SAVE, "Save");
    t.nodes[save as usize].props.states |= 1 << State::Focused as u8;
    let new = Snapshot::of(t);
    let want =
      [Note::Children(None), Note::Children(Some(LIST)), Note::Name(ROW1), Note::Focus(SAVE)];
    assert_eq!(diff(&window(|_| {}), &new), want);
  }
}
