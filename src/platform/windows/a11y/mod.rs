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
//! windows); one element per node below it ([element]), kept by id and role so a client's
//! references hold across frames, reads only the snapshot. An element whose node is gone answers
//! `UIA_E_ELEMENTNOTAVAILABLE`.
//!
//! The elements are COM objects written by hand, with the control patterns of their nodes
//! ([patterns], a field's text in [text]). They ask for COM threading, so UIA calls them on the
//! window's thread (an STA, [super::app::ole]), from the message loop or a modal one: they never
//! borrow the window but to act, and an action that finds it busy waits for it
//! ([super::send_or_wait]).
//!
//! Ported in part from AccessKit (MIT / Apache-2.0), `accesskit_windows` 0.35: `node.rs` (control
//! types, properties, patterns, navigation), `adapter.rs` (WM_GETOBJECT, UIA's start, the
//! events), `text.rs` (text ranges).

#![expect(non_upper_case_globals, reason = "UIA's ids in patterns, named as in its headers")]

mod element;
mod patterns;
mod text;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ptr::null_mut;
use std::rc::Rc;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, SysFreeString, WPARAM};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::System::Variant::{VARIANT, VariantClear};
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{OBJID_CLIENT, PostMessageW};
use windows_sys::core::HRESULT;

use self::element::{Element, Prop, This, bstr, prop};
use self::patterns::Pattern;
use super::text::Com;
use super::{WM_WAKE, with_window};
use crate::scene::Rect;
use crate::ui::a11y::{A11yNode, A11yTree, State, Value};
use crate::ui::{Id, Role, UiState};

const GONE: HRESULT = UIA_E_ELEMENTNOTAVAILABLE as HRESULT;
const REFUSED: HRESULT = UIA_E_ELEMENTNOTENABLED as HRESULT;
const INVALID: HRESULT = UIA_E_INVALIDOPERATION as HRESULT;

/// A node as elements know it across frames.
type Key = (Id, Role);

fn key(n: &A11yNode) -> Key {
  (n.id, n.props.role)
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
  /// Whether a node is inside one whose content scrolls.
  scrolled: Vec<bool>,
}

impl Snapshot {
  fn of(tree: A11yTree) -> Self {
    let n = tree.nodes.len();
    let (mut index, mut prev, mut scrolled) = (HashMap::with_capacity(n), vec![None; n], vec![]);
    for (node, i) in tree.nodes.iter().zip(0..) {
      index.entry(key(node)).or_insert(i);
      let up = node.parent.map_or(n as u32, |p| tree.nodes[p as usize].end);
      if node.end < up {
        prev[node.end as usize] = Some(i);
      }

      let p = node.parent.map(|p| p as usize);
      scrolled.push(p.is_some_and(|p| scrolled[p] || tree.nodes[p].scroll.is_some()));
    }

    Self { focus: tree.focused(), tree, index, prev, scrolled }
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

  /// Whether node `i` is selected: a row or a tab marked so, a radio button on.
  fn selected(&self, i: u32) -> bool {
    let p = &self.node(i).props;
    p.has(State::Selected) || p.role == Role::RadioButton && p.value == Value::On
  }

  /// The text node `i` reads, a field's or a live text's: its name and its value.
  fn spoken(&self, i: u32) -> (&str, &str) {
    let p = &self.node(i).props;
    let value = if let Value::Text(t) = p.value { self.tree.str(t.0) } else { "" };
    (self.tree.str(p.name), value)
  }
}

// MARK: Events

/// What clients are told of a new frame.
#[derive(Clone, Debug, PartialEq)]
enum Note {
  /// The nodes right inside a node, or the root's, changed: a structure change.
  Children(Option<Key>),
  /// A property changed, from the first value to the second (none: VT_EMPTY).
  Prop(Key, UIA_PROPERTY_ID, Option<Prop<'static>>, Option<Prop<'static>>),
  Focus(Key),
  /// An event of a node: a press through Invoke, told after it, a menu opened.
  Event(Key, UIA_EVENT_ID),
  /// An event of a node gone: a menu or a dialog closed.
  Gone(Key, UIA_EVENT_ID),
  /// A notification of the window's: an announcement.
  Announce(String),
}

/// The properties whose changes are told: what a reader says of the control it is on.
const WATCHED: [UIA_PROPERTY_ID; 10] = [
  UIA_NamePropertyId,
  UIA_IsEnabledPropertyId,
  UIA_IsDataValidForFormPropertyId,
  UIA_HelpTextPropertyId,
  UIA_ToggleToggleStatePropertyId,
  UIA_ExpandCollapseExpandCollapseStatePropertyId,
  UIA_ValueValuePropertyId,
  UIA_RangeValueValuePropertyId,
  UIA_ScrollVerticalScrollPercentPropertyId,
  UIA_ScrollHorizontalScrollPercentPropertyId,
];

/// The events from `old` to `new` (accesskit_windows `adapter.rs`, `AdapterChangeHandler`): the
/// children changed of the root and of each node in both; the properties changed ([WATCHED]),
/// the focused node's last, never for rects alone (an animation); the selection, a field's text
/// and its selection; a live node's new text; the menus and dialogs opened and closed; then the
/// focus moved and the announcements.
fn diff(old: &Snapshot, new: &Snapshot) -> Vec<Note> {
  let (mut out, mut last) = (Vec::new(), Vec::new());
  if old.kids(None) != new.kids(None) {
    out.push(Note::Children(None));
  }

  for (n, i) in new.tree.nodes.iter().zip(0..) {
    let (k, role) = (key(n), n.props.role);
    let Some(&j) = old.index.get(&k).filter(|_| new.index[&k] == i) else {
      if !old.index.contains_key(&k) {
        let shown = match role {
          Role::Menu => Some(UIA_MenuOpenedEventId),
          Role::Dialog => Some(UIA_Window_WindowOpenedEventId),
          _ => n.props.live.then_some(UIA_LiveRegionChangedEventId),
        };

        out.extend(shown.map(|ev| Note::Event(k, ev)));
      }

      continue;
    };

    // A leaf in both, the most of them: nothing inside to compare.
    let leaf = |s: &Snapshot, i: u32| s.node(i).end == i + 1;
    if !(leaf(old, j) && leaf(new, i)) && old.kids(Some(j)) != new.kids(Some(i)) {
      out.push(Note::Children(Some(k)));
    }

    let to = if new.focus == Some(i) { &mut last } else { &mut out };
    for id in WATCHED {
      let (a, b) = (prop(old, Some(j), id), prop(new, Some(i), id));
      if a != b {
        to.push(Note::Prop(k, id, a.map(Prop::owned), b.map(Prop::owned)));
      }
    }

    let (was, now) = (old.selected(j), new.selected(i));
    if was != now && patterns::supports(new, i, Pattern::SelectionItem) {
      let id = UIA_SelectionItemIsSelectedPropertyId;
      to.push(Note::Prop(k, id, Some(Prop::Bool(was)), Some(Prop::Bool(now))));
      if now {
        to.push(Note::Event(k, UIA_SelectionItem_ElementSelectedEventId));
      }
    }

    if patterns::supports(new, i, Pattern::Text) {
      let sel = |s: &Snapshot, i| s.tree.field(i).map(|f| f.sel);
      if old.spoken(j).1 != new.spoken(i).1 {
        to.push(Note::Event(k, UIA_Text_TextChangedEventId));
      }

      if sel(old, j) != sel(new, i) {
        to.push(Note::Event(k, UIA_Text_TextSelectionChangedEventId));
      }
    }

    if n.props.live && old.spoken(j) != new.spoken(i) {
      to.push(Note::Event(k, UIA_LiveRegionChangedEventId));
    }
  }

  // The menus and dialogs gone, told on elements of their own (the old ones dead).
  for n in &old.tree.nodes {
    let k = key(n);
    let ev = match k.1 {
      Role::Menu => UIA_MenuClosedEventId,
      Role::Dialog => UIA_Window_WindowClosedEventId,
      _ => continue,
    };

    if !new.index.contains_key(&k) {
      out.push(Note::Gone(k, ev));
    }
  }

  out.extend(last);
  let focus = |s: &Snapshot| s.focus.map(|i| key(s.node(i)));
  out.extend(focus(new).filter(|&k| focus(old) != Some(k)).map(Note::Focus));
  out.extend(new.tree.posts.iter().cloned().map(Note::Announce));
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
    let k = match &note {
      Note::Children(k) => *k,
      Note::Prop(k, ..) | Note::Focus(k) | Note::Event(k, _) => Some(*k),
      Note::Gone(k, ev) => {
        let e = Element::com(Rc::downgrade(&sh), Some(*k));
        Element::of(&e).dead.set(true);
        unsafe { UiaRaiseAutomationEvent(e.ptr(), *ev) };
        continue;
      }
      Note::Announce(s) => {
        announce(&sh, s);
        continue;
      }
    };

    let here = sh.snap.try_borrow().is_ok_and(|s| k.is_none_or(|k| s.index.contains_key(&k)));
    if let Some(e) = sh.element(k).filter(|_| here) {
      tell(e.ptr(), note);
    }
  }
}

/// Raises `note` on element `p`.
fn tell(p: This, note: Note) {
  unsafe {
    match note {
      Note::Children(_) => {
        UiaRaiseStructureChangedEvent(p, StructureChangeType_ChildrenInvalidated, null_mut(), 0);
      }
      Note::Prop(_, id, a, b) => {
        let v = |p: Option<Prop>| p.map_or_else(VARIANT::default, |p| p.variant());
        let (mut a, mut b) = (v(a), v(b));
        UiaRaiseAutomationPropertyChangedEvent(p, id, a, b);
        // The caller's copies, the event having its own.
        VariantClear(&mut a);
        VariantClear(&mut b);
      }
      Note::Focus(_) => _ = UiaRaiseAutomationEvent(p, UIA_AutomationFocusChangedEventId),
      Note::Event(_, ev) => _ = UiaRaiseAutomationEvent(p, ev),
      Note::Gone(..) | Note::Announce(_) => {}
    }
  }
}

/// Text read out at once: a notification of the window's root, read before what is queued.
fn announce(sh: &Shared, s: &str) {
  let (text, id) = (bstr(s), bstr("nimbo.announcement"));
  let (kind, how) = (NotificationKind_Other, NotificationProcessing_ImportantAll);
  unsafe {
    UiaRaiseNotificationEvent(sh.root.ptr(), kind, how, text, id);
    SysFreeString(text);
    SysFreeString(id);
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
  use crate::ui::Action;
  use crate::ui::a11y::{Props, Scrolled, TextSpan};

  pub(super) const LIST: Key = (Id(1), Role::List);
  pub(super) const ROW1: Key = (Id(2), Role::Row);
  pub(super) const ROW2: Key = (Id(3), Role::Row);
  pub(super) const SAVE: Key = (Id(4), Role::Button);
  pub(super) const FIELD: Key = (Id(5), Role::SecureTextField);

  /// Adds node `k` named `name` inside `parent`, 10 points below the last.
  pub(super) fn push(t: &mut A11yTree, parent: Option<u32>, k: Key, name: &str) -> u32 {
    let (i, start) = (t.nodes.len() as u32, t.text.len() as u32);
    t.text.push_str(name);
    let props = Props { role: k.1, name: (start, t.text.len() as u32), ..Props::default() };
    let rect = Rect::new(0.0, 10.0 * i as f32, 100.0, 10.0);
    let actions = Action::Press.bit() | Action::Focus.bit() | Action::ScrollToVisible.bit();
    let (end, layer, scroll, offscreen) = (i + 1, 0, None, false);
    t.nodes.push(A11yNode { id: k.0, props, rect, parent, end, actions, layer, scroll, offscreen });
    let mut up = parent;
    while let Some(p) = up {
      t.nodes[p as usize].end = i + 1;
      up = t.nodes[p as usize].parent;
    }

    i
  }

  /// Sets node `i`'s value to the text `v`.
  pub(super) fn text(t: &mut A11yTree, i: u32, v: &str) {
    let start = t.text.len() as u32;
    t.text.push_str(v);
    t.nodes[i as usize].props.value = Value::Text(TextSpan((start, t.text.len() as u32)));
  }

  /// A list of two rows; a button; a focused password field.
  pub(super) fn window(f: impl FnOnce(&mut A11yTree)) -> Snapshot {
    let mut t = A11yTree::default();
    let list = push(&mut t, None, LIST, "");
    push(&mut t, Some(list), ROW1, "One");
    push(&mut t, Some(list), ROW2, "Two");
    push(&mut t, None, SAVE, "Save");
    // A secure field's value is none, as the model makes it.
    let field = push(&mut t, None, FIELD, "Password");
    t.nodes[field as usize].props.states |= 1 << State::Focused as u8;
    f(&mut t);
    Snapshot::of(t)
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

  /// Moved rects alone (an animation, a scroll) tell nothing.
  #[test]
  fn a_frame_that_only_moves_tells_nothing() {
    let new = window(|t| t.nodes.iter_mut().for_each(|n| n.rect.y += 3.0));
    assert_eq!(diff(&window(|_| {}), &new), []);
  }

  fn name(k: Key, a: &str, b: &str) -> Note {
    let s = |s: &str| Some(Prop::Str(s.to_owned().into()));
    Note::Prop(k, UIA_NamePropertyId, s(a), s(b))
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
    let want = [
      Note::Children(None),
      Note::Children(Some(LIST)),
      name(ROW1, "One", "Uno"),
      Note::Focus(SAVE),
    ];
    assert_eq!(diff(&window(|_| {}), &new), want);
  }

  /// A row selected: its IsSelected and ElementSelected, the other's IsSelected; the focused
  /// field's text and selection after the rest; a live text's change read; an announcement last.
  #[test]
  fn selection_values_and_live_text_are_told() {
    let old = window(|t| t.nodes[1].props.states |= 1 << State::Selected as u8);
    let new = window(|t| {
      t.nodes[2].props.states |= 1 << State::Selected as u8;
      t.nodes[4].props.role = Role::TextField;
      t.nodes[3].props.live = true;
      t.posts.push("Sent".into());
    });
    let is = |k, a, b| {
      let id = UIA_SelectionItemIsSelectedPropertyId;
      Note::Prop(k, id, Some(Prop::Bool(a)), Some(Prop::Bool(b)))
    };
    let notes = diff(&old, &new);
    // The field's role changed: a new key, its focus told.
    let field = (FIELD.0, Role::TextField);
    let want = [
      Note::Children(None),
      is(ROW1, true, false),
      is(ROW2, false, true),
      Note::Event(ROW2, UIA_SelectionItem_ElementSelectedEventId),
      Note::Focus(field),
      Note::Announce("Sent".into()),
    ];
    assert_eq!(notes, want);

    let old = window(|t| {
      t.nodes[4].props.role = Role::TextField;
      text(t, 4, "");
      t.nodes[3].props.live = true;
    });
    let new = window(|t| {
      t.nodes[4].props.role = Role::TextField;
      text(t, 4, "hi");
      t.test_field(4, (2, 2), &[(0, 2)]);
      t.nodes[3].props.live = true;
      t.text.push_str("Saved");
      t.nodes[3].props.name = (t.text.len() as u32 - 5, t.text.len() as u32);
    });

    let value = |a: &str, b: &str| {
      let s = |s: &str| Some(Prop::Str(s.to_owned().into()));
      Note::Prop(field, UIA_ValueValuePropertyId, s(a), s(b))
    };
    let want = [
      name(SAVE, "Save", "Saved"),
      Note::Event(SAVE, UIA_LiveRegionChangedEventId),
      value("", "hi"),
      Note::Event(field, UIA_Text_TextChangedEventId),
      Note::Event(field, UIA_Text_TextSelectionChangedEventId),
    ];
    assert_eq!(diff(&old, &new), want);
  }

  /// A menu shown opens, gone closes; a dialog alike; a scroll told by its percent.
  #[test]
  fn menus_dialogs_and_scrolls_are_told() {
    let menu = (Id(9), Role::Menu);
    let dialog = (Id(10), Role::Dialog);
    let scroll = |y: f32| {
      Some(Scrolled {
        offset: [0.0, y],
        max: [0.0, 100.0],
        view: [100.0, 20.0],
        ..Default::default()
      })
    };
    let old = window(|t| t.nodes[0].scroll = scroll(0.0));
    let new = window(|t| {
      t.nodes[0].scroll = scroll(50.0);
      push(t, None, menu, "");
      push(t, None, dialog, "");
    });

    let id = UIA_ScrollVerticalScrollPercentPropertyId;
    let want = [
      Note::Children(None),
      Note::Prop(LIST, id, Some(Prop::Num(0.0)), Some(Prop::Num(50.0))),
      Note::Event(menu, UIA_MenuOpenedEventId),
      Note::Event(dialog, UIA_Window_WindowOpenedEventId),
    ];
    assert_eq!(diff(&old, &new), want);
    let gone = [
      Note::Children(None),
      Note::Prop(LIST, id, Some(Prop::Num(50.0)), Some(Prop::Num(0.0))),
      Note::Gone(menu, UIA_MenuClosedEventId),
      Note::Gone(dialog, UIA_Window_WindowClosedEventId),
    ];
    assert_eq!(diff(&new, &old), gone);
  }
}
