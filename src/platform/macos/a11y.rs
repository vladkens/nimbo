// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The view's accessibility: the last frame's nodes ([A11yTree]) as `NSAccessibilityElement`s
//! for VoiceOver and the other assistive clients, their actions sent to the runtime as
//! [Event::A11y], and the notifications a new frame calls for.
//!
//! Nothing runs until a client asks the view for its children, its focus or a hit: the first
//! query takes a snapshot of the last frame at once (a client that finds a window empty keeps it
//! so), and from then on the view takes one after each frame ([sync]), outside the runtime's
//! borrow, posting what changed since the last ([diff]). The elements, one per node, kept by id
//! and role so a client's references hold across frames, read only the snapshot: clients ask
//! from nested run loops, while the runtime is busy up the stack. An element whose node is gone
//! answers nothing. Actions go through the view's event queue (deferred while it is busy), and
//! those the node doesn't take answer NO.
//!
//! Input marked invalid ([State::Invalid]) answers `AXInvalid` "true", as WebKit's and
//! Chromium's fields do (VoiceOver says "invalid data"), its error first in its help, and tells
//! `AXInvalidStatusChanged` when either changes.
//!
//! Ported in part from AccessKit (MIT / Apache-2.0), `accesskit_macos` 0.27: `node.rs` (roles,
//! attributes, allowed selectors), `adapter.rs` (the view's queries), `event.rs` and
//! `context.rs` (the notifications).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::{Rc, Weak};

use objc2::rc::{Retained, Weak as ObjcWeak};
use objc2::runtime::{AnyObject, Sel};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send};
use objc2_app_kit::{
  NSAccessibility, NSAccessibilityAnnouncementKey,
  NSAccessibilityAnnouncementRequestedNotification, NSAccessibilityElement,
  NSAccessibilityFocusedUIElementChangedNotification, NSAccessibilityLayoutChangedNotification,
  NSAccessibilityPostNotification, NSAccessibilityPostNotificationWithUserInfo,
  NSAccessibilityPriorityKey, NSAccessibilityPriorityLevel,
  NSAccessibilitySelectedChildrenChangedNotification,
  NSAccessibilitySelectedRowsChangedNotification, NSAccessibilitySelectedTextChangedNotification,
  NSAccessibilityTitleChangedNotification, NSAccessibilityUIElementDestroyedNotification,
  NSAccessibilityValueChangedNotification, NSApplication,
};
use objc2_foundation::{
  NSArray, NSDictionary, NSInteger, NSNumber, NSObject, NSPoint, NSRange, NSRect, NSString,
  ns_string,
};

use super::input::{ns_range, to_range};
use super::view::View;
use crate::app::Event;
use crate::scene::Point;
use crate::text::edit::{range_from_utf16, range_to_utf16, utf16_len};
use crate::ui::a11y::{A11yNode, A11yTree, State, TextSpan, Value};
use crate::ui::{Action, Id, Role, UiState};

// MARK: Roles

/// A node as elements know it across frames.
type Key = (Id, Role);

fn key(n: &A11yNode) -> Key {
  (n.id, n.props.role)
}

/// AppKit's role and subrole for `r` (accesskit_macos `node.rs`, `ns_role` and `ns_sub_role`; a
/// dialog in the window as WebKit's ARIA dialog).
fn ax_role(r: Role) -> (&'static str, Option<&'static str>) {
  use Role::*;
  match r {
    Group => ("AXGroup", None),
    Button => ("AXButton", None),
    CheckBox => ("AXCheckBox", None),
    Switch => ("AXCheckBox", Some("AXSwitch")),
    RadioButton => ("AXRadioButton", None),
    Tab => ("AXRadioButton", Some("AXTabButton")),
    RadioGroup => ("AXRadioGroup", None),
    Slider => ("AXSlider", None),
    TextField => ("AXTextField", None),
    TextArea => ("AXTextArea", None),
    SecureTextField => ("AXTextField", Some("AXSecureTextField")),
    StaticText => ("AXStaticText", None),
    Link => ("AXLink", None),
    PopUpButton => ("AXPopUpButton", None),
    Menu => ("AXMenu", None),
    MenuItem => ("AXMenuItem", None),
    TabList => ("AXTabGroup", None),
    List => ("AXList", None),
    Row => ("AXRow", None),
    ProgressIndicator => ("AXProgressIndicator", None),
    Dialog => ("AXGroup", Some("AXApplicationDialog")),
    Splitter => ("AXSplitter", None),
    DisclosureTriangle => ("AXDisclosureTriangle", None),
    ScrollArea => ("AXScrollArea", None),
  }
}

/// Node `n`'s role and subrole: [ax_role]'s, but a button that opens a menu is a menu button, as
/// a pull-down `NSPopUpButton` is.
fn ax_role_of(n: &A11yNode) -> (&'static str, Option<&'static str>) {
  match n.props.role == Role::Button && n.props.has(State::HasPopup) {
    true => ("AXMenuButton", None),
    false => ax_role(n.props.role),
  }
}

/// A node that answers `AXInvalid`: a field, or input marked invalid.
fn checks(n: &A11yNode) -> bool {
  matches!(n.props.role, Role::TextField | Role::SecureTextField | Role::TextArea)
    || n.props.has(State::Invalid)
}

/// A container whose selected children a client reads: rows, tabs, a segmented control's.
fn selects(r: Role) -> bool {
  matches!(r, Role::List | Role::TabList | Role::RadioGroup)
}

/// Whether a node answers `sel` (accesskit_macos `node.rs`, `is_selector_allowed`): its actions
/// as [A11yNode::can] allows them, the text ranges of a text field, a range of a number, the
/// states of the roles that have them, no other setter; `None` for what AppKit decides.
fn allowed(n: &A11yNode, sel: &str) -> Option<bool> {
  use Role::*;
  let role = n.props.role;
  Some(match sel {
    "accessibilityPerformPress" => n.can(&Action::Press),
    "accessibilityPerformShowMenu" => {
      (role == PopUpButton || n.props.has(State::HasPopup)) && n.can(&Action::Press)
    }
    "accessibilityPerformCancel" => n.can(&Action::Cancel),
    "setAccessibilitySelected:" => n.can(&Action::Press) && role == Row,
    "setAccessibilitySelectedChildren:" => role == List && !n.props.has(State::Disabled),
    "accessibilityPerformIncrement" => n.can(&Action::Increment),
    "accessibilityPerformDecrement" => n.can(&Action::Decrement),
    "setAccessibilityFocused:" => n.can(&Action::Focus),
    "setAccessibilityValue:" => n.can(&Action::SetValue(String::new())),
    "accessibilityMinValue" | "accessibilityMaxValue" => {
      matches!(n.props.value, Value::Number { .. })
    }
    "accessibilityNumberOfCharacters"
    | "accessibilitySelectedText"
    | "accessibilitySelectedTextRange"
    | "accessibilityInsertionPointLineNumber"
    | "accessibilityStringForRange:" => matches!(role, TextField | TextArea),
    "accessibilitySelectedChildren" => selects(role),
    "isAccessibilitySelected" => matches!(role, Row | Tab | MenuItem),
    "isAccessibilityModal" => role == Dialog,
    "isAccessibilityExpanded" => {
      role == PopUpButton || n.props.has(State::Expanded) || n.props.has(State::HasPopup)
    }
    // A setter not above is not ours to take.
    s if s.starts_with("set") => false,
    _ => return None,
  })
}

// MARK: Snapshot

/// The last frame as clients see it.
#[derive(Default)]
pub(super) struct Snapshot {
  tree: A11yTree,
  /// The first node of each key.
  index: HashMap<Key, u32>,
}

impl Snapshot {
  fn new(ui: &UiState) -> Self {
    Self::of(ui.a11y_tree())
  }

  fn of(tree: A11yTree) -> Self {
    let mut index = HashMap::with_capacity(tree.nodes.len());
    for (n, i) in tree.nodes.iter().zip(0..) {
      index.entry(key(n)).or_insert(i);
    }

    Self { tree, index }
  }

  fn node(&self, i: u32) -> &A11yNode {
    &self.tree.nodes[i as usize]
  }

  /// The children of a container that are selected (rows, tabs) or on (radio buttons).
  fn selected(&self, i: u32) -> Vec<Key> {
    let on = |n: &A11yNode| n.props.has(State::Selected) || n.props.value == Value::On;
    let kids = self.tree.children(Some(i)).into_iter().map(|k| self.node(k));
    kids.filter(|n| on(n)).map(key).collect()
  }

  /// A field's text.
  fn text(&self, n: &A11yNode) -> &str {
    if let Value::Text(TextSpan(s)) = n.props.value { self.tree.str(s) } else { "" }
  }

  /// Field node `i`'s selection in UTF-16 and the line of its caret.
  fn field(&self, i: u32) -> Option<(Range<usize>, usize)> {
    let f = self.tree.field(i)?;
    let (a, h) = (f.sel.0 as usize, f.sel.1 as usize);
    let sel = range_to_utf16(self.text(self.node(i)), a.min(h)..a.max(h));
    Some((sel, self.tree.layout(f).line_of(h)))
  }

  /// What a live node reads when it changes: its name, then its value's text.
  fn spoken(&self, n: &A11yNode) -> String {
    let (name, value) = (self.tree.str(n.props.name), self.text(n));
    [name, value].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(", ")
  }

  /// A node's help: its error ([State::Invalid]), then its description.
  fn help(&self, n: &A11yNode) -> String {
    let (error, desc) = (self.tree.str(n.props.error), self.tree.str(n.props.description));
    match (error.is_empty(), desc.is_empty()) {
      (true, _) => desc.to_owned(),
      (false, true) => error.to_owned(),
      (false, false) if error.ends_with(['.', '!', '?']) => format!("{error} {desc}"),
      (false, false) => format!("{error}. {desc}"),
    }
  }

  /// A node's value to compare: its text, else the value itself.
  fn val(&self, n: &A11yNode) -> (Value, &str) {
    match n.props.value {
      Value::Text(TextSpan(s)) => (Value::Text(TextSpan((0, 0))), self.tree.str(s)),
      v => (v, ""),
    }
  }
}

// MARK: Notifications

/// What a client is told of a new frame.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
  /// The nodes or their nesting changed (not their rects): on the window.
  Layout,
  Destroyed(Key),
  Title(Key),
  /// A container's selected children: a list's rows, a tab group's or a radio group's.
  Selected(Key),
  Value(Key),
  Focus(Key),
  /// The focused field's selection.
  Text(Key),
  /// Its input turned invalid or valid, or its error changed.
  Invalid(Key),
  /// A node read as it changes ([crate::a11y::AccessibilityTraits::UPDATES_FREQUENTLY]) shows
  /// or changed: its text announced.
  Live(Key),
  /// The app's announcement, by its place in the frame's.
  Announce(usize),
}

/// The notifications from `old` to `new` (accesskit_macos `event.rs`): the layout when the
/// nodes or their nesting changed, never for rects alone (an animation); the nodes gone; names,
/// a container's selection and values changed, the focused node's value last; the focus moved;
/// the focused field's selection moved; then what is announced: the live nodes that showed or
/// changed, the app's announcements. A static text's name is its value.
fn diff(old: &Snapshot, new: &Snapshot) -> Vec<Note> {
  let shape = |s: &Snapshot| s.tree.nodes.iter().map(|n| (key(n), n.parent)).collect::<Vec<_>>();
  let mut out = Vec::new();
  if shape(old) != shape(new) {
    out.push(Note::Layout);
  }

  let gone = old.tree.nodes.iter().map(key).filter(|k| !new.index.contains_key(k));
  out.extend(gone.map(Note::Destroyed));

  let (focus, mut values, mut last, mut live) = (new.tree.focused(), Vec::new(), None, Vec::new());
  for (n, i) in new.tree.nodes.iter().zip(0..) {
    let k = key(n);
    let Some(&j) = old.index.get(&k).filter(|_| new.index[&k] == i) else {
      live.extend((n.props.live && !new.spoken(n).is_empty()).then_some(Note::Live(k)));
      continue;
    };
    let o = old.node(j);
    let mut named = old.tree.str(o.props.name) != new.tree.str(n.props.name);
    let mut valued = old.val(o) != new.val(n);
    if n.props.role == Role::StaticText {
      (named, valued) = (false, valued || named);
    }

    if named {
      out.push(Note::Title(k));
    }

    let (was, now) = (old.tree.str(o.props.error), new.tree.str(n.props.error));
    if o.props.has(State::Invalid) != n.props.has(State::Invalid) || was != now {
      out.push(Note::Invalid(k));
    }

    if selects(n.props.role) && old.selected(j) != new.selected(i) {
      out.push(Note::Selected(k));
    }

    match focus == Some(i) {
      true => last = last.or(valued.then_some(Note::Value(k))),
      false => values.extend(valued.then_some(Note::Value(k))),
    }

    if n.props.live && old.spoken(o) != new.spoken(n) && !new.spoken(n).is_empty() {
      live.push(Note::Live(k));
    }
  }

  out.extend(values);
  let was = old.tree.focused().map(|i| key(old.node(i)));
  let now = focus.map(|i| key(new.node(i)));
  if now.is_some() && now != was {
    out.extend(now.map(Note::Focus));
  }

  // The focused field, its selection moved.
  let field = |s: &Snapshot, i: u32| Some((key(s.node(i)), s.field(i)?.0));
  let (was, now) =
    (old.tree.focused().and_then(|i| field(old, i)), focus.and_then(|i| field(new, i)));
  if let (Some(was), Some(now)) = (was, now)
    && was.0 == now.0
    && was.1 != now.1
  {
    out.push(Note::Text(now.0));
  }

  out.extend(last);
  out.extend(live);
  out.extend((0..new.tree.posts.len()).map(Note::Announce));
  out
}

/// Tells the clients `note` on `el`; an announcement reads `text`.
fn post(el: &AnyObject, note: Note, text: &str) {
  // SAFETY: AppKit's notification names and keys, posted on the main thread.
  unsafe {
    if let Note::Live(_) | Note::Announce(_) = note {
      let priority = NSNumber::new_isize(NSAccessibilityPriorityLevel::High.0);
      let keys = [NSAccessibilityAnnouncementKey, NSAccessibilityPriorityKey];
      let values: [&AnyObject; 2] = [&NSString::from_str(text), &priority];
      let info = NSDictionary::from_slices(&keys, &values);
      let name = NSAccessibilityAnnouncementRequestedNotification;
      return NSAccessibilityPostNotificationWithUserInfo(el, name, Some(&info));
    }

    let name = match note {
      Note::Layout => NSAccessibilityLayoutChangedNotification,
      Note::Destroyed(_) => NSAccessibilityUIElementDestroyedNotification,
      Note::Title(_) => NSAccessibilityTitleChangedNotification,
      Note::Selected((_, Role::List)) => NSAccessibilitySelectedRowsChangedNotification,
      Note::Selected(_) => NSAccessibilitySelectedChildrenChangedNotification,
      Note::Value(_) => NSAccessibilityValueChangedNotification,
      Note::Focus(_) => NSAccessibilityFocusedUIElementChangedNotification,
      Note::Text(_) => NSAccessibilitySelectedTextChangedNotification,
      Note::Invalid(_) => ns_string!("AXInvalidStatusChanged"),
      Note::Live(_) | Note::Announce(_) => return,
    };

    NSAccessibilityPostNotification(el, name);
  }
}

// MARK: Elements

/// What the view and its elements share: the snapshot, the elements by key, the view itself,
/// weakly.
pub(super) struct Shared {
  view: ObjcWeak<View>,
  snap: RefCell<Snapshot>,
  elements: RefCell<HashMap<Key, Retained<Element>>>,
}

impl Shared {
  /// The element of `k`, the same one each time.
  fn element(self: &Rc<Self>, k: Key) -> Option<Retained<AnyObject>> {
    let mtm = MainThreadMarker::new()?;
    let mut map = self.elements.try_borrow_mut().ok()?;
    let e = map.entry(k).or_insert_with(|| Element::new(mtm, Rc::downgrade(self), k));
    Some(any(e.clone()))
  }

  fn array(self: &Rc<Self>, nodes: impl IntoIterator<Item = Key>) -> Retained<NSArray> {
    let all: Vec<_> = nodes.into_iter().filter_map(|k| self.element(k)).collect();
    NSArray::from_retained_slice(&all)
  }
}

/// An object as `id`.
fn any<T: Message>(r: Retained<T>) -> Retained<AnyObject> {
  // SAFETY: every Objective-C object is an AnyObject.
  unsafe { Retained::cast_unchecked(r) }
}

fn ns(s: &str) -> Option<Retained<NSString>> {
  (!s.is_empty()).then(|| NSString::from_str(s))
}

/// A number as the widgets keep it, in f32: 0.42, not 0.41999998688697815.
fn num(v: f64) -> Retained<AnyObject> {
  any(NSNumber::new_f64((v as f32).to_string().parse().unwrap_or(v)))
}

/// The text of UTF-16 range `r` of `s`, clamped to it.
fn substring(s: &str, r: Range<usize>) -> Retained<NSString> {
  NSString::from_str(&s[range_from_utf16(s, r.start.min(r.end)..r.end)])
}

/// What an element knows: the snapshot and its node's key; dead once told destroyed, so a
/// client's old reference never comes back when the key does (a new element stands for it).
pub(super) struct Node {
  shared: Weak<Shared>,
  key: Key,
  dead: Cell<bool>,
}

define_class!(
  // SAFETY: NSAccessibilityElement has no subclassing requirements; we override its accessors.
  #[unsafe(super(NSAccessibilityElement, NSObject))]
  #[thread_kind = MainThreadOnly]
  #[name = "NimboAccessibilityElement"]
  #[ivars = Node]
  pub(super) struct Element;

  impl Element {
    #[unsafe(method(isAccessibilityElement))]
    fn is_element(&self) -> bool {
      self.get(|_, _| Some(true)).unwrap_or(false)
    }

    #[unsafe(method_id(accessibilityRole))]
    fn role(&self) -> Option<Retained<NSString>> {
      self.get(|_, n| ns(ax_role_of(n).0))
    }

    #[unsafe(method_id(accessibilitySubrole))]
    fn subrole(&self) -> Option<Retained<NSString>> {
      self.get(|_, n| ns(ax_role_of(n).1?))
    }

    /// The name, but a static text's, which is its value.
    #[unsafe(method_id(accessibilityTitle))]
    fn title(&self) -> Option<Retained<NSString>> {
      self.get(|s, n| ns(s.tree.str(n.props.name)).filter(|_| n.props.role != Role::StaticText))
    }

    /// The error, if invalid, then the description.
    #[unsafe(method_id(accessibilityHelp))]
    fn help(&self) -> Option<Retained<NSString>> {
      self.get(|s, n| ns(&s.help(n)))
    }

    /// Text as a string; a number, a check state (0, 1, 2 mixed) or a tab's selection as a
    /// number; a static text's name.
    #[unsafe(method_id(accessibilityValue))]
    fn value(&self) -> Option<Retained<AnyObject>> {
      self.get(|s, n| {
        let int = |v: isize| Some(any(NSNumber::new_isize(v)));
        match (n.props.value, n.props.role) {
          (Value::Text(TextSpan(t)), _) => Some(any(NSString::from_str(s.tree.str(t)))),
          (Value::Number { now, .. }, _) => Some(num(now)),
          (Value::Off, _) => int(0),
          (Value::On, _) => int(1),
          (Value::Mixed, _) => int(2),
          (Value::None, Role::Tab) => int(n.props.has(State::Selected).into()),
          (Value::None, Role::StaticText) => Some(any(NSString::from_str(s.tree.str(n.props.name)))),
          (Value::None, _) => None,
        }
      })
    }

    #[unsafe(method_id(accessibilityMinValue))]
    fn min_value(&self) -> Option<Retained<AnyObject>> {
      self.bound(false)
    }

    #[unsafe(method_id(accessibilityMaxValue))]
    fn max_value(&self) -> Option<Retained<AnyObject>> {
      self.bound(true)
    }

    #[unsafe(method(isAccessibilityEnabled))]
    fn is_enabled(&self) -> bool {
      self.get(|_, n| Some(!n.props.has(State::Disabled))).unwrap_or(false)
    }

    #[unsafe(method(isAccessibilityFocused))]
    fn is_focused(&self) -> bool {
      self.with(|_, s, i| Some(s.tree.focused() == Some(i))).unwrap_or(false)
    }

    #[unsafe(method(isAccessibilitySelected))]
    fn is_selected(&self) -> bool {
      self.has(State::Selected)
    }

    /// A pop-up button while its menu is open.
    #[unsafe(method(isAccessibilityExpanded))]
    fn is_expanded(&self) -> bool {
      self.has(State::Expanded)
    }

    #[unsafe(method(isAccessibilityModal))]
    fn is_modal(&self) -> bool {
      self.has(State::Modal)
    }

    #[unsafe(method(accessibilityNotifiesWhenDestroyed))]
    fn notifies_when_destroyed(&self) -> bool {
      true
    }

    /// In screen coordinates, from the view's points as the window is now.
    #[unsafe(method(accessibilityFrame))]
    fn frame(&self) -> NSRect {
      let rect = self.with(|sh, s, i| Some((sh.view.load()?, s.node(i).rect)));
      rect.map_or(NSRect::ZERO, |(view, r)| view.to_screen(r))
    }

    /// The node around it, or the window for a top-level one: the view is not an element.
    #[unsafe(method_id(accessibilityParent))]
    fn parent(&self) -> Option<Retained<AnyObject>> {
      self.up()
    }

    #[unsafe(method_id(accessibilityChildren))]
    fn children(&self) -> Option<Retained<NSArray>> {
      self.with(|sh, s, i| {
        let kids = s.tree.children(Some(i)).into_iter().map(|k| key(s.node(k)));
        Some(sh.array(kids.collect::<Vec<_>>()))
      })
    }

    #[unsafe(method_id(accessibilitySelectedChildren))]
    fn selected_children(&self) -> Option<Retained<NSArray>> {
      self.with(|sh, s, i| selects(s.node(i).props.role).then(|| sh.array(s.selected(i))))
    }

    #[unsafe(method_id(accessibilityWindow))]
    fn window(&self) -> Option<Retained<AnyObject>> {
      self.top()
    }

    #[unsafe(method_id(accessibilityTopLevelUIElement))]
    fn top_level(&self) -> Option<Retained<AnyObject>> {
      self.top()
    }

    #[unsafe(method(accessibilityNumberOfCharacters))]
    fn characters(&self) -> NSInteger {
      self.get(|s, n| Some(utf16_len(s.text(n)) as NSInteger)).unwrap_or(0)
    }

    #[unsafe(method(accessibilitySelectedTextRange))]
    fn selected_range(&self) -> NSRange {
      self.with(|_, s, i| Some(ns_range(s.field(i)?.0))).unwrap_or(NSRange::new(0, 0))
    }

    #[unsafe(method_id(accessibilitySelectedText))]
    fn selected_text(&self) -> Option<Retained<NSString>> {
      self.with(|_, s, i| Some(substring(s.text(s.node(i)), s.field(i)?.0)))
    }

    #[unsafe(method_id(accessibilityStringForRange:))]
    fn string_for_range(&self, r: NSRange) -> Option<Retained<NSString>> {
      self.get(|s, n| Some(substring(s.text(n), to_range(r)?)))
    }

    #[unsafe(method(accessibilityInsertionPointLineNumber))]
    fn insertion_line(&self) -> NSInteger {
      self.with(|_, s, i| Some(s.field(i)?.1 as NSInteger)).unwrap_or(0)
    }

    /// A menu item's check mark: the pop-up's current item; whether input is invalid.
    #[unsafe(method_id(accessibilityAttributeValue:))]
    fn attribute(&self, name: &NSString) -> Option<Retained<AnyObject>> {
      let mark = |n: &A11yNode| n.props.role == Role::MenuItem && n.props.has(State::Selected);
      let invalid = |n: &A11yNode| checks(n).then(|| n.props.has(State::Invalid));
      let yes = |b: bool| any(NSString::from_str(if b { "true" } else { "false" }));
      if name.isEqualToString(ns_string!("AXMenuItemMarkChar")) {
        self.get(|_, n| mark(n).then(|| any(NSString::from_str("✓"))))
      } else if name.isEqualToString(ns_string!("AXInvalid")) && self.get(|_, n| invalid(n)).is_some() {
        self.get(|_, n| invalid(n).map(yes))
      } else {
        unsafe { msg_send![super(self), accessibilityAttributeValue: name] }
      }
    }

    /// AppKit's, and `AXInvalid` where it answers it.
    #[unsafe(method_id(accessibilityAttributeNames))]
    fn attribute_names(&self) -> Option<Retained<NSArray>> {
      let names: Option<Retained<NSArray>> =
        unsafe { msg_send![super(self), accessibilityAttributeNames] };
      let add = |a: Retained<NSArray>| a.arrayByAddingObject(&any(NSString::from_str("AXInvalid")));
      match self.get(|_, n| Some(checks(n))) {
        Some(true) => names.map(add),
        _ => names,
      }
    }

    #[unsafe(method(isAccessibilitySelectorAllowed:))]
    fn selector_allowed(&self, sel: Sel) -> bool {
      let name = sel.name().to_str().unwrap_or("");
      match self.get(|_, n| Some(allowed(n, name))) {
        Some(Some(yes)) => yes,
        Some(None) => unsafe { msg_send![super(self), isAccessibilitySelectorAllowed: sel] },
        None => false,
      }
    }

    #[unsafe(method(accessibilityPerformPress))]
    fn press(&self) -> bool {
      self.act(Action::Press)
    }

    /// AXShowMenu: a pop-up's or a menu button's menu, opened as a click opens it.
    #[unsafe(method(accessibilityPerformShowMenu))]
    fn show_menu(&self) -> bool {
      self.act(Action::Press)
    }

    /// AXCancel: a dialog closed as Escape closes it.
    #[unsafe(method(accessibilityPerformCancel))]
    fn cancel(&self) -> bool {
      self.act(Action::Cancel)
    }

    #[unsafe(method(accessibilityPerformIncrement))]
    fn increment(&self) -> bool {
      self.act(Action::Increment)
    }

    #[unsafe(method(accessibilityPerformDecrement))]
    fn decrement(&self) -> bool {
      self.act(Action::Decrement)
    }

    /// AXScrollToVisible, which AppKit lists for every element and has no method of the new
    /// protocol: shown in its scroll areas. Other actions of the old protocol are AppKit's.
    #[unsafe(method(accessibilityPerformAction:))]
    fn perform(&self, name: &NSString) {
      match name.isEqualToString(ns_string!("AXScrollToVisible")) {
        true => _ = self.act(Action::ScrollToVisible),
        false => unsafe { msg_send![super(self), accessibilityPerformAction: name] },
      }
    }

    #[unsafe(method(setAccessibilityFocused:))]
    fn set_focused(&self, on: bool) {
      if on {
        self.act(Action::Focus);
      }
    }

    /// A row selected or not: in a list of several a Cmd-click, else a click selects it alone.
    #[unsafe(method(setAccessibilitySelected:))]
    fn set_selected(&self, yes: bool) {
      let a = self.get(|_, n| {
        match (n.props.has(State::Selected), n.can(&Action::ToggleSelection)) {
          (on, _) if on == yes => None,
          (_, true) => Some(Action::ToggleSelection),
          (false, false) => Some(Action::Press),
          (true, false) => None,
        }
      });
      if let Some(a) = a {
        self.act(a);
      }
    }

    /// The rows a client selects: in a list of several each row that differs Cmd-clicked, else
    /// the one asked for clicked.
    #[unsafe(method(setAccessibilitySelectedChildren:))]
    fn set_selected_children(&self, kids: Option<&NSArray>) {
      let of = |o: Retained<AnyObject>| o.downcast_ref::<Element>().map(|e| e.ivars().key);
      let want: Vec<Key> = kids.map_or(Vec::new(), |a| a.iter().filter_map(of).collect());
      let todo = self.with(|_, s, i| {
        let rows = s.tree.children(Some(i)).into_iter().map(|k| s.node(k));
        let rows = rows.filter(|n| n.props.role == Role::Row);
        let act = |n: &A11yNode| match (n.props.has(State::Selected), want.contains(&key(n))) {
          (on, yes) if n.can(&Action::ToggleSelection) => {
            (on != yes).then_some(Action::ToggleSelection)
          }
          (false, true) if want.len() == 1 => Some(Action::Press),
          _ => None,
        };
        Some(rows.filter_map(|n| Some((key(n), act(n)?))).collect::<Vec<_>>())
      });
      self.send(todo.unwrap_or_default());
    }

    #[unsafe(method(setAccessibilityValue:))]
    fn set_value(&self, v: Option<&AnyObject>) {
      if let Some(s) = v.and_then(|v| v.downcast_ref::<NSString>()) {
        self.act(Action::SetValue(s.to_string()));
      }
    }
  }
);

impl Element {
  fn new(mtm: MainThreadMarker, shared: Weak<Shared>, key: Key) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(Node { shared, key, dead: Cell::new(false) });
    unsafe { msg_send![super(this), init] }
  }

  /// Runs `f` on the snapshot and the node's index; `None` once the node is gone (or the
  /// snapshot is being replaced up the stack).
  fn with<R>(&self, f: impl FnOnce(&Rc<Shared>, &Snapshot, u32) -> Option<R>) -> Option<R> {
    let sh = self.ivars().shared.upgrade().filter(|_| !self.ivars().dead.get())?;
    let s = sh.snap.try_borrow().ok()?;
    let i = *s.index.get(&self.ivars().key)?;
    f(&sh, &s, i)
  }

  fn get<R>(&self, f: impl FnOnce(&Snapshot, &A11yNode) -> Option<R>) -> Option<R> {
    self.with(|_, s, i| f(s, s.node(i)))
  }

  fn up(&self) -> Option<Retained<AnyObject>> {
    let up = self.with(|sh, s, i| Some((sh.clone(), s.node(i).parent.map(|p| key(s.node(p))))));
    match up? {
      (sh, Some(k)) => sh.element(k),
      (sh, None) => sh.view.load()?.accessibilityParent(),
    }
  }

  fn top(&self) -> Option<Retained<AnyObject>> {
    self.with(|sh, _, _| Some(any(sh.view.load()?.window()?)))
  }

  fn has(&self, st: State) -> bool {
    self.get(|_, n| Some(n.props.has(st))).unwrap_or(false)
  }

  fn bound(&self, max: bool) -> Option<Retained<AnyObject>> {
    self.get(|_, n| match n.props.value {
      Value::Number { min, max: top, .. } => Some(num(if max { top } else { min })),
      _ => None,
    })
  }

  /// Sends each action to its node through the view's queue, in order, the snapshot let go.
  fn send(&self, todo: Vec<(Key, Action)>) {
    let Some(view) = self.with(|sh, _, _| sh.view.load()) else { return };
    for ((id, role), action) in todo {
      view.send(Event::A11y { id, role, action });
    }
  }

  /// Sends `a` to the runtime through the view's queue if the node takes it; whether the
  /// runtime took it, or, queued while it is busy, that it was sent.
  fn act(&self, a: Action) -> bool {
    let Some(view) = self.with(|sh, s, i| s.node(i).can(&a).then(|| sh.view.load())?) else {
      return false;
    };

    let ((id, role), queued) = (self.ivars().key, view.busy());
    view.send(Event::A11y { id, role, action: a }) || queued
  }
}

// MARK: The view

/// The view's assistive state, made on the first query from the last frame (empty while the
/// runtime is busy up the stack: a frame once it is free fills it and tells the client).
fn shared(view: &View) -> Option<Rc<Shared>> {
  let cell = &view.ivars().a11y;
  if let Some(sh) = cell.try_borrow().ok()?.clone() {
    return Some(sh);
  }

  let snap = view.with_ui(Snapshot::new);
  if snap.is_none() {
    view.wake();
  }

  let snap = snap.unwrap_or_default();
  let (snap, elements) = (RefCell::new(snap), RefCell::default());
  let sh = Rc::new(Shared { view: ObjcWeak::new(view), snap, elements });
  *cell.try_borrow_mut().ok()? = Some(sh.clone());
  Some(sh)
}

/// The view's `accessibilityChildren`: the top-level nodes.
pub(super) fn children(view: &View) -> Option<Retained<NSArray>> {
  let sh = shared(view)?;
  let s = sh.snap.try_borrow().ok()?;
  let top = s.tree.children(None).into_iter().map(|i| key(s.node(i)));
  Some(sh.array(top.collect::<Vec<_>>()))
}

/// The view's `accessibilityFocusedUIElement`.
pub(super) fn focused(view: &View) -> Option<Retained<AnyObject>> {
  let sh = shared(view)?;
  let k = sh.snap.try_borrow().ok().and_then(|s| Some(key(s.node(s.tree.focused()?))))?;
  sh.element(k)
}

/// The view's `accessibilityHitTest:` at `p` on screen; `None` where no node is.
pub(super) fn hit_test(view: &View, p: NSPoint) -> Option<Retained<AnyObject>> {
  let sh = shared(view)?;
  let p = view.window().map_or(p, |w| w.convertPointFromScreen(p));
  let p = view.convertPoint_fromView(p, None);
  let at = Point::new(p.x as f32, p.y as f32);
  let k = sh.snap.try_borrow().ok().and_then(|s| Some(key(s.node(s.tree.hit(at)?))))?;
  sh.element(k)
}

/// After a frame, once a client has asked: the new snapshot, and the notifications from the
/// last, posted once nothing is borrowed (a client may ask back at once). The removed nodes are
/// told first, while the old snapshot still answers for them: AppKit drops a notification whose
/// element no longer resolves (seen in the VM).
pub(super) fn sync(view: &View) {
  let Some(sh) = view.ivars().a11y.try_borrow().ok().and_then(|a| a.clone()) else { return };
  let Some(new) = view.with_ui(Snapshot::new) else { return };
  let Some(notes) = sh.snap.try_borrow().ok().map(|snap| diff(&snap, &new)) else { return };
  let gone = |&n: &Note| match n {
    Note::Destroyed(k) => Some((sh.elements.try_borrow_mut().ok()?.remove(&k)?, n)),
    _ => None,
  };
  let gone: Vec<_> = notes.iter().filter_map(gone).collect();
  for (el, note) in &gone {
    post(el, *note, "");
    el.ivars().dead.set(true);
  }

  // Announcements read their text now, from the new snapshot, and come from the app.
  let said = |note: Note| match note {
    Note::Live(k) => new.index.get(&k).map(|&i| new.spoken(new.node(i))),
    Note::Announce(i) => new.tree.posts.get(i).cloned(),
    _ => None,
  };
  let said: Vec<_> = notes.iter().map(|&n| said(n).unwrap_or_default()).collect();
  let Ok(mut snap) = sh.snap.try_borrow_mut() else { return };
  *snap = new;
  drop(snap);

  let app = MainThreadMarker::new().map(|mtm| any(NSApplication::sharedApplication(mtm)));
  let posts: Vec<_> = (notes.into_iter().zip(said))
    .filter_map(|(note, text)| match note {
      Note::Layout => Some((any(view.window()?), note, text)),
      Note::Destroyed(_) => None,
      Note::Title(k)
      | Note::Selected(k)
      | Note::Value(k)
      | Note::Focus(k)
      | Note::Text(k)
      | Note::Invalid(k) => Some((sh.element(k)?, note, text)),
      Note::Live(_) | Note::Announce(_) => Some((app.clone()?, note, text)),
    })
    .collect();
  for (el, note, text) in posts {
    post(&el, note, &text);
  }
}

/// The window closes: every element is gone, and the state with them.
pub(super) fn close(view: &View) {
  let Some(sh) = view.ivars().a11y.try_borrow_mut().ok().and_then(|mut a| a.take()) else { return };
  let all = sh.elements.try_borrow_mut().map(|mut m| std::mem::take(&mut *m));
  for (k, el) in all.unwrap_or_default() {
    post(&el, Note::Destroyed(k), "");
    el.ivars().dead.set(true);
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::scene::Rect;
  use crate::ui::a11y::Props;

  const LIST: Key = (Id(1), Role::List);
  const ROW1: Key = (Id(2), Role::Row);
  const ROW2: Key = (Id(3), Role::Row);
  const SWITCH: Key = (Id(4), Role::Switch);
  const FIELD: Key = (Id(5), Role::TextField);
  const COUNT: Key = (Id(6), Role::StaticText);

  /// Adds node `k` named `name` inside `parent`, 10 points below the last.
  fn push(t: &mut A11yTree, parent: Option<u32>, k: Key, name: &str) -> u32 {
    let (i, start) = (t.nodes.len() as u32, t.text.len() as u32);
    t.text.push_str(name);
    let props = Props { role: k.1, name: (start, t.text.len() as u32), ..Props::default() };
    let rect = Rect::new(0.0, 10.0 * i as f32, 100.0, 10.0);
    let (scroll, offscreen) = (None, false);
    let (end, actions, layer) = (i + 1, 0, 0);
    t.nodes.push(A11yNode { id: k.0, props, rect, parent, end, actions, layer, scroll, offscreen });
    let mut up = parent;
    while let Some(p) = up {
      t.nodes[p as usize].end = i + 1;
      up = t.nodes[p as usize].parent;
    }

    i
  }

  fn text(t: &mut A11yTree, i: u32, s: &str) {
    let start = t.text.len() as u32;
    t.text.push_str(s);
    t.nodes[i as usize].props.value = Value::Text(TextSpan((start, t.text.len() as u32)));
  }

  fn set(t: &mut A11yTree, i: u32, s: State) {
    t.nodes[i as usize].props.states |= 1 << s as u8;
  }

  /// A list of two rows, the first selected; a switch, off; a focused field; a counter's text.
  fn window(f: impl FnOnce(&mut A11yTree)) -> A11yTree {
    let mut t = A11yTree::default();
    let list = push(&mut t, None, LIST, "");
    let row = push(&mut t, Some(list), ROW1, "One");
    set(&mut t, row, State::Selected);
    push(&mut t, Some(list), ROW2, "Two");
    let switch = push(&mut t, None, SWITCH, "Open at login");
    t.nodes[switch as usize].props.value = Value::Off;
    let field = push(&mut t, None, FIELD, "Name");
    text(&mut t, field, "hello");
    set(&mut t, field, State::Focused);
    push(&mut t, None, COUNT, "Count 1");
    f(&mut t);
    t
  }

  /// The tree with the field's selection a caret at `sel`.
  fn snap(mut t: A11yTree, sel: Range<usize>) -> Snapshot {
    let (i, len) = (at(&t, FIELD) as u32, t.text.len() as u32);
    let n = t.nodes[i as usize].props.value;
    let Value::Text(TextSpan(v)) = n else { unreachable!() };
    t.test_field(i, (sel.start as u32, sel.end as u32), &[(0, (v.1 - v.0).min(len))]);
    Snapshot::of(t)
  }

  fn at(t: &A11yTree, k: Key) -> usize {
    t.nodes.iter().position(|n| key(n) == k).unwrap()
  }

  #[test]
  fn roles_map_to_appkits() {
    let want = [
      (Role::Switch, ("AXCheckBox", Some("AXSwitch"))),
      (Role::SecureTextField, ("AXTextField", Some("AXSecureTextField"))),
      (Role::RadioGroup, ("AXRadioGroup", None)),
      (Role::Splitter, ("AXSplitter", None)),
      (Role::DisclosureTriangle, ("AXDisclosureTriangle", None)),
      (Role::Tab, ("AXRadioButton", Some("AXTabButton"))),
      (Role::TabList, ("AXTabGroup", None)),
      (Role::PopUpButton, ("AXPopUpButton", None)),
      (Role::Dialog, ("AXGroup", Some("AXApplicationDialog"))),
      (Role::TextArea, ("AXTextArea", None)),
    ];
    for (role, ax) in want {
      assert_eq!(ax_role(role), ax, "{role:?}");
    }
  }

  /// The elements and the view register: in a debug build objc2 checks each method's types
  /// against the superclass's.
  #[test]
  fn the_classes_register() {
    use objc2::ClassType;

    assert_eq!(Element::class().name().to_str(), Ok("NimboAccessibilityElement"));
    assert_eq!(View::class().name().to_str(), Ok("NimboView"));
  }

  #[test]
  fn the_snapshot_nests_selects_and_finds() {
    let s = snap(window(|_| {}), 0..0);
    assert_eq!(s.tree.children(None), [0, 3, 4, 5]);
    assert_eq!(s.tree.children(Some(0)), [1, 2]);
    assert_eq!(s.selected(0), [ROW1]);
    assert_eq!(s.tree.focused(), Some(4));
    assert_eq!(s.tree.hit(Point::new(5.0, 25.0)), Some(2));
    assert_eq!(s.tree.hit(Point::new(5.0, 95.0)), None);

    // The list focused with its cursor on a row: the row has the focus.
    let s = snap(
      window(|t| {
        t.nodes[4].props.states = 0;
        set(t, 0, State::Focused);
        t.nodes[0].props.active = Some(ROW2.0);
      }),
      0..0,
    );
    assert_eq!(s.tree.focused(), Some(2));
  }

  /// Moved rects alone (an animation, a scroll within a node) tell nothing.
  #[test]
  fn a_frame_that_only_moves_tells_nothing() {
    let old = snap(window(|_| {}), 5..5);
    let new = snap(window(|t| t.nodes.iter_mut().for_each(|n| n.rect.y += 3.0)), 5..5);
    assert_eq!(diff(&old, &new), []);
  }

  #[test]
  fn changes_are_told_with_the_focused_value_last() {
    let old = snap(window(|_| {}), 5..5);
    let new = snap(
      window(|t| {
        let (r1, r2, sw, f, c) =
          (at(t, ROW1), at(t, ROW2), at(t, SWITCH), at(t, FIELD), at(t, COUNT));
        t.nodes[r1].props.states = 0;
        set(t, r2 as u32, State::Selected);
        t.nodes[r1].props.name = t.nodes[r2].props.name;
        t.nodes[sw].props.value = Value::On;
        text(t, f as u32, "hello!");
        let start = t.text.len() as u32;
        t.text.push_str("Count 2");
        t.nodes[c].props.name = (start, start + 7);
      }),
      6..6,
    );

    let want = [
      Note::Selected(LIST),
      Note::Title(ROW1),
      Note::Value(SWITCH),
      Note::Value(COUNT),
      Note::Text(FIELD),
      Note::Value(FIELD),
    ];
    assert_eq!(diff(&old, &new), want);
  }

  /// Input turning invalid, or its error changing, is told on its node; the help reads the
  /// error before the description.
  #[test]
  fn an_invalid_field_is_told_and_helped() {
    let error = |t: &mut A11yTree, s: &str, desc: &str| {
      let f = at(t, FIELD);
      let start = t.text.len() as u32;
      t.text.push_str(s);
      t.nodes[f].props.error = (start, t.text.len() as u32);
      t.text.push_str(desc);
      t.nodes[f].props.description = (start + s.len() as u32, t.text.len() as u32);
      set(t, f as u32, State::Invalid);
    };

    let old = snap(window(|_| {}), 5..5);
    let new = snap(window(|t| error(t, "Taken", "Your name")), 5..5);
    assert_eq!(diff(&old, &new), [Note::Invalid(FIELD)]);
    let other = snap(window(|t| error(t, "Too long.", "Your name")), 5..5);
    assert_eq!(diff(&new, &other), [Note::Invalid(FIELD)]);
    assert_eq!(diff(&other, &other), []);

    let help = |s: &Snapshot| s.help(s.node(at(&s.tree, FIELD) as u32));
    assert_eq!(
      (help(&old), help(&new), help(&other)),
      (String::new(), "Taken. Your name".to_owned(), "Too long. Your name".to_owned())
    );
    let (field, switch) =
      (new.node(at(&new.tree, FIELD) as u32), new.node(at(&new.tree, SWITCH) as u32));
    assert!(checks(field) && !checks(switch));
  }

  #[test]
  fn removed_nodes_are_destroyed_and_the_focus_moves() {
    let old = snap(window(|_| {}), 0..0);
    let mut t = A11yTree::default();
    let list = push(&mut t, None, LIST, "");
    push(&mut t, Some(list), ROW1, "One");
    let sw = push(&mut t, None, SWITCH, "Open at login");
    t.nodes[sw as usize].props.value = Value::Off;
    set(&mut t, sw, State::Focused);
    let new = Snapshot::of(t);
    let want = [
      Note::Layout,
      Note::Destroyed(ROW2),
      Note::Destroyed(FIELD),
      Note::Destroyed(COUNT),
      Note::Selected(LIST),
      Note::Focus(SWITCH),
    ];
    assert_eq!(diff(&old, &new), want);
  }

  #[test]
  fn selectors_follow_the_nodes_actions_and_role() {
    let t = window(|t| {
      t.nodes[3].actions = Action::Press.bit();
      t.nodes[4].actions = Action::SetValue(String::new()).bit() | Action::Focus.bit();
    });
    let (switch, field, row) = (&t.nodes[3], &t.nodes[4], &t.nodes[1]);

    assert_eq!(allowed(switch, "accessibilityPerformPress"), Some(true));
    assert_eq!(allowed(field, "accessibilityPerformPress"), Some(false));
    assert_eq!(allowed(switch, "accessibilityPerformIncrement"), Some(false));
    assert_eq!(allowed(field, "setAccessibilityValue:"), Some(true));
    assert_eq!(allowed(field, "setAccessibilityFocused:"), Some(true));
    assert_eq!(allowed(field, "accessibilitySelectedTextRange"), Some(true));
    assert_eq!(allowed(switch, "accessibilityStringForRange:"), Some(false));
    assert_eq!(allowed(switch, "accessibilityMinValue"), Some(false));

    assert_eq!(allowed(row, "isAccessibilitySelected"), Some(true));
    assert_eq!(allowed(&t.nodes[0], "accessibilitySelectedChildren"), Some(true));
    assert_eq!(allowed(row, "accessibilityRole"), None);
    assert_eq!(allowed(row, "setAccessibilitySelected:"), Some(false));
    assert_eq!(allowed(switch, "isAccessibilityExpanded"), Some(false));
    let mut t = t;
    set(&mut t, 3, State::Expanded);
    assert_eq!(allowed(&t.nodes[3], "isAccessibilityExpanded"), Some(true));
    assert_eq!(allowed(&t.nodes[0], "setAccessibilitySelectedChildren:"), Some(true));
    t.nodes[1].actions = Action::Press.bit();
    assert_eq!(allowed(&t.nodes[1], "setAccessibilitySelected:"), Some(true));
  }

  /// A button that opens a menu is a menu button, closed too, with AXShowMenu.
  #[test]
  fn a_menu_button_shows_its_menu() {
    let mut t = window(|_| {});
    let b = push(&mut t, None, (Id(9), Role::Button), "Actions");
    t.nodes[b as usize].actions = Action::Press.bit();
    assert_eq!(ax_role_of(&t.nodes[b as usize]), ("AXButton", None));
    assert_eq!(allowed(&t.nodes[b as usize], "accessibilityPerformShowMenu"), Some(false));

    set(&mut t, b, State::HasPopup);
    let n = &t.nodes[b as usize];
    assert_eq!(ax_role_of(n), ("AXMenuButton", None));
    assert_eq!(allowed(n, "accessibilityPerformShowMenu"), Some(true));
    assert_eq!(allowed(n, "isAccessibilityExpanded"), Some(true), "read as collapsed");
  }

  /// A dialog takes AXCancel; a button doesn't.
  #[test]
  fn a_dialog_cancels() {
    let mut t = window(|_| {});
    let dialog = push(&mut t, None, (Id(10), Role::Dialog), "Delete?");
    t.nodes[dialog as usize].actions = Action::Cancel.bit();
    assert_eq!(allowed(&t.nodes[dialog as usize], "accessibilityPerformCancel"), Some(true));
    assert_eq!(allowed(&t.nodes[3], "accessibilityPerformCancel"), Some(false));
  }

  #[test]
  fn numbers_read_as_the_widgets_keep_them() {
    let n = |v: f32| num(v.into()).downcast::<NSNumber>().unwrap().doubleValue();
    assert_eq!(n(0.42), 0.42);
    assert_eq!(n(13.5), 13.5);
  }
}
