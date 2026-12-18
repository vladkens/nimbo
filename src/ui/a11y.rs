// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The accessibility model: what each element is to assistive technology (its role, name,
//! value and states), recorded by id while the view builds and assembled from the last laid-out
//! tree into the nodes a platform's adapter exposes.
//!
//! Every behaviour ([super::behavior]) records its control as it begins, with its role and
//! disabled state; widgets refine the record by the same id ([Ui::a11y]). A node's name is the
//! one [Ui::a11y_label] gave the next record, else the label of the labeled pair it is the
//! content of ([Ui::a11y_labeled_pair]: a form row's, its caption the description, the message
//! under it the error of input marked invalid, [State::Invalid]), else, for
//! roles titled by their text (a button, a tab), the text inside it. A control with text of its
//! own (a button's label) keeps it, or a name and a description set before or since, over the
//! pair's, whose label and description are then read as they are; one whose text is its value
//! (a hotkey recorder) is not named by it.
//! Only the focused window's focus reads as focused. Leaf roles (a button, a field) hide the
//! text inside them; plain text anywhere else is static text, with no record.
//!
//! ```ignore
//! let b = ui.a11y_label("Delete").button_behavior(Id::of("delete"));
//! ui.a11y(b.id, Role::Button);
//! ```
//!
//! Records live beside the tree (`Tree::a11y`) and are cleared with it, so a frame built in
//! several passes has the last pass's, once. `UiState::a11y_tree` joins them to the last frame's
//! laid-out nodes when asked: each node nested under its nearest recorded ancestor (an overlay
//! under its own parent), its rect in window points clipped to the scroll areas around it, and
//! a node clipped away entirely left out; an open modal dialog leaves out what is behind it. A
//! leaf has no children (a record inside it, a recorder's ⊗, is beside it), what is inside a
//! disabled node is disabled, and a hit (the adapter's) finds the topmost overlay as a click
//! does.
//!
//! Assistive technology acts on a node by [crate::Event::A11y], which the runtime takes through
//! the input paths ([Action]), so a click, Space and VoiceOver's press run the same code. A node
//! takes the actions its role and states allow (`A11yNode::can`); others are refused.

use std::collections::HashMap;
use std::fmt::{self, Display};
use std::hash::BuildHasherDefault;
use std::iter::successors;
use std::ops::Range;

use super::input::max_scroll;
use super::layout::{Line, Node};
use super::textlayout::Stop;
use super::{Focus, Id, Kind, Tree, Ui, UiState};
use crate::app::Event;
use crate::scene::Rect;
use crate::text::FxHasher;

/// A byte range of a string arena; empty when unset.
pub(crate) type Span = (u32, u32);

/// A field's text in its arena ([Value::Text]): an app can neither make nor read one, it sets the
/// text through [Access::text].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSpan(pub(crate) Span);

// MARK: Roles, values, actions

/// What an element is, as AppKit's roles (and subroles) name it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Role {
  #[default]
  Group,
  Button,
  CheckBox,
  /// A check box with the switch subrole.
  Switch,
  RadioButton,
  /// Radio buttons, one on: a segmented control.
  RadioGroup,
  Slider,
  TextField,
  /// A text field of many lines.
  TextArea,
  SecureTextField,
  StaticText,
  Link,
  PopUpButton,
  Menu,
  MenuItem,
  TabList,
  Tab,
  List,
  Row,
  ProgressIndicator,
  Dialog,
  /// A split's divider, its value the first pane's share.
  Splitter,
  /// Shows or hides the content under it ([crate::DisclosureGroup]): on and [State::Expanded]
  /// while it shows.
  DisclosureTriangle,
  /// A scroll container's viewport over its content, made for one with no record of its own:
  /// its offset and extent read, its content scrolled by a client ([Action::ScrollBy]).
  ScrollArea,
}

impl Role {
  /// Hides the text elements inside it: they are its name or its value, not nodes of their own.
  pub const fn leaf(self) -> bool {
    use Role::*;
    !matches!(self, Group | RadioGroup | Menu | TabList | List | Row | Dialog | ScrollArea)
  }

  /// Named by the text inside it when nothing else names it.
  pub const fn titled(self) -> bool {
    use Role::*;
    matches!(
      self,
      Button
        | CheckBox
        | Switch
        | RadioButton
        | StaticText
        | Link
        | MenuItem
        | Tab
        | Row
        | DisclosureTriangle
    )
  }

  /// A control a person acts on, disabled too: not a group, a text, a list or its row.
  pub(crate) const fn control(self) -> bool {
    use Role::*;
    !matches!(self, Group | StaticText | List | Row | Dialog | ProgressIndicator | ScrollArea)
  }
}

/// A node's value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub enum Value {
  #[default]
  None,
  /// A field's text, in the arena of the records or the tree that holds it: [Access::text]
  /// sets it. Hidden: a variant can't be private, and its span is opaque.
  #[doc(hidden)]
  Text(TextSpan),
  /// A slider's or a progress indicator's number, in its range.
  Number {
    now: f64,
    min: f64,
    max: f64,
  },
  /// A check box's, a switch's or a radio button's state: off, on, or mixed (a check box over
  /// some of its items).
  Off,
  On,
  Mixed,
}

/// A state a node has or not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum State {
  Disabled,
  Focused,
  Selected,
  Expanded,
  Modal,
  /// Opens a menu of its own, open or not: expanded while it shows.
  HasPopup,
  /// A list that selects several rows at a time: its rows take [Action::ToggleSelection].
  MultiSelectable,
  /// Its input is invalid ([Ui::invalid]): its message, if any, is its error ([Access::invalid]).
  Invalid,
}

const STATES: [State; 8] = [
  State::Disabled,
  State::Focused,
  State::Selected,
  State::Expanded,
  State::Modal,
  State::HasPopup,
  State::MultiSelectable,
  State::Invalid,
];

/// What assistive technology asks of a node, sent as [crate::Event::A11y]; the runtime takes it
/// through the input paths, so it runs the code a click or a key runs.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Action {
  /// A left click at the node's centre, the pointer and the hover left where they are.
  Press,
  /// The Right arrow delivered to it: a slider's step up. A splitter has no keys, nor these.
  Increment,
  /// The Left arrow delivered to it.
  Decrement,
  /// Focus moved to it, its scroll areas showing it.
  Focus,
  /// A text field's new text, as one edit; a secure field takes it and still never shows it.
  SetValue(String),
  /// Its scroll areas showing it.
  ScrollToVisible,
  /// A scroll area's content moved by `x` and `y` points (up for a positive `y`), clamped to its
  /// extent, as a client scrolls it.
  ScrollBy(i32, i32),
  /// A text field's selection, as byte offsets of its text (each moved back to a character's
  /// start): from the anchor at `start` to the caret at `end`.
  SetSelection(Range<usize>),
  /// Escape delivered to the focus: a dialog's cancel.
  Cancel,
  /// A click with the command key (Ctrl on Windows and Linux) at the node's centre: a row of a
  /// multi-select list joins the selection or leaves it.
  ToggleSelection,
}

impl Action {
  /// Its bit in [A11yNode::actions].
  pub(crate) fn bit(&self) -> u16 {
    use Action::*;
    1 << match self {
      Press => 0,
      Increment => 1,
      Decrement => 2,
      Focus => 3,
      SetValue(_) => 4,
      ScrollToVisible => 5,
      ScrollBy(..) => 6,
      SetSelection(_) => 7,
      Cancel => 8,
      ToggleSelection => 9,
    }
  }
}

/// What an element is to assistive technology; its strings are in the arena of the records or
/// the tree that holds it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Props {
  pub role: Role,
  pub name: Span,
  pub description: Span,
  /// Why its input is invalid ([State::Invalid]), read after its description.
  pub error: Span,
  pub value: Value,
  /// [State] bits.
  pub states: u8,
  /// The descendant with the cursor: a list's cursor row, a menu's highlighted item.
  pub active: Option<Id>,
  /// A number's step: what [Action::Increment] and [Action::Decrement] move it by.
  pub step: Option<f64>,
  /// Its name and value are read when they change ([AccessibilityTraits::UPDATES_FREQUENTLY]).
  pub live: bool,
}

impl Props {
  pub fn has(&self, s: State) -> bool {
    self.states & 1 << s as u8 != 0
  }
}

// MARK: Records

/// A frame's records, by id, as the view made them ([Ui::a11y]).
#[derive(Default)]
pub(crate) struct Records {
  list: Vec<(Id, Props)>,
  /// Each id's place in the list.
  index: HashMap<Id, usize, BuildHasherDefault<FxHasher>>,
  /// Their strings, back to back.
  text: String,
  /// The name for the next record ([Ui::a11y_label]).
  next: Option<Span>,
  /// The labeled pairs of this frame ([Ui::a11y_labeled_pair]).
  pairs: Vec<Pair>,
  /// The pair whose content is being built, by its place in `pairs`.
  content: Option<usize>,
  /// While the first has the focus, the second shows focused ([Ui::a11y_focus]).
  focus: Option<(Id, Id)>,
  /// The traits for the next element ([Ui::a11y_add_traits]).
  traits: u8,
  /// The announcements of the frame laid out in this tree ([AccessibilityNotification]).
  pub(super) posts: Vec<String>,
}

impl Records {
  pub(super) fn clear(&mut self) {
    self.list.clear();
    self.index.clear();
    self.text.clear();
    self.pairs.clear();
    self.posts.clear();
    (self.next, self.focus, self.content, self.traits) = (None, None, None, 0);
  }

  /// The role `id` was recorded as.
  pub(crate) fn role(&self, id: Id) -> Option<Role> {
    self.index.get(&id).map(|&i| self.list[i].1.role)
  }

  /// Whether `id` was recorded with state `s`: a button disabled.
  pub(crate) fn has(&self, id: Id, s: State) -> bool {
    self.index.get(&id).is_some_and(|&i| self.list[i].1.has(s))
  }
}

fn put(text: &mut String, s: &str) -> Span {
  let start = text.len() as u32;
  text.push_str(s);
  (start, text.len() as u32)
}

/// A record being written ([Ui::a11y]).
pub struct Access<'r> {
  recs: &'r mut Records,
  i: usize,
}

impl Access<'_> {
  fn props(&mut self) -> &mut Props {
    &mut self.recs.list[self.i].1
  }

  pub fn name(mut self, s: &str) -> Self {
    self.props().name = put(&mut self.recs.text, s);
    self
  }

  /// A name when nothing named it: an icon's ("Info"), a field's hint.
  pub fn name_or(mut self, s: &str) -> Self {
    let n = self.props().name;
    if n.0 == n.1 { self.name(s) } else { self }
  }

  /// What it does, read after the name and the value: a tooltip, a form row's caption.
  pub fn description(mut self, s: &str) -> Self {
    self.props().description = put(&mut self.recs.text, s);
    self
  }

  /// A description when nothing described it: a tip inside a control.
  pub(crate) fn description_or(mut self, s: &str) -> Self {
    let d = self.props().description;
    if d.0 == d.1 { self.description(s) } else { self }
  }

  /// Marks its input invalid ([State::Invalid]) with `message`, its error, read after its
  /// description: why, what to type; empty for none. A message shown under it marks it as
  /// well ([LabeledPairRole::Error]).
  pub fn invalid(mut self, message: &str) -> Self {
    self.props().error = put(&mut self.recs.text, message);
    self.state(State::Invalid, true)
  }

  /// A field's text as its value.
  pub fn text(mut self, s: &str) -> Self {
    self.props().value = Value::Text(TextSpan(put(&mut self.recs.text, s)));
    self
  }

  /// A number or a check state as its value ([Access::text] for text).
  pub fn value(mut self, v: Value) -> Self {
    self.props().value = v;
    self
  }

  pub fn state(mut self, s: State, on: bool) -> Self {
    let (p, bit) = (self.props(), 1 << s as u8);
    p.states = if on { p.states | bit } else { p.states & !bit };
    self
  }

  /// The descendant with the cursor: a list's cursor row, a menu's highlighted item.
  pub fn active(mut self, id: Option<Id>) -> Self {
    self.props().active = id;
    self
  }

  /// What [Action::Increment] and [Action::Decrement] move its number by: a slider's step, which
  /// a client's new value is made of.
  pub fn step(mut self, step: f64) -> Self {
    self.props().step = Some(step).filter(|s| s.is_finite() && *s > 0.0);
    self
  }
}

/// What a part of a labeled pair is ([Ui::a11y_labeled_pair]), as SwiftUI's
/// `AccessibilityLabeledPairRole`, with the description nimbo adds: a form row's caption.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LabeledPairRole {
  /// The text that names the content.
  Label,
  /// The text that describes it, read after its name and value.
  Description,
  /// The control the label names.
  Content,
  /// The message that says why its input is invalid, shown under it: marks it invalid
  /// ([Access::invalid]), as nimbo adds for a form row's and a dialog's field.
  Error,
}

/// A labeled pair ([Ui::a11y_labeled_pair]): its id, the plain texts of its label, description
/// and error as names, those text elements, the nodes each spans, and the record that took
/// them, whose label's and description's other records are read after it.
struct Pair {
  id: Id,
  names: [Span; 3],
  texts: Vec<Id>,
  parts: [Range<u32>; 3],
  k: Option<usize>,
}

impl Records {
  /// The place of the pair `id` in `pairs`, added if new.
  fn pair(&mut self, id: Id) -> usize {
    match self.pairs.iter().position(|p| p.id == id) {
      Some(i) => i,
      None => {
        let parts = [0..0, 0..0, 0..0];
        self.pairs.push(Pair { id, names: [(0, 0); 3], texts: Vec::new(), parts, k: None });
        self.pairs.len() - 1
      }
    }
  }
}

impl Ui<'_> {
  /// Records `id` for assistive technology as `role`, or sets the role of its record this
  /// frame: a widget refining its behaviour's. A new record takes the name [Ui::a11y_label] set,
  /// else, unnamed, the labeled pair's whose content is being built ([Ui::a11y_labeled_pair]); the
  /// pair's own id takes its name and description where it has none of its own.
  pub fn a11y(&mut self, id: Id, role: Role) -> Access<'_> {
    let recs = &mut self.st.tree.a11y;
    let found = recs.index.get(&id).copied();
    let i = *recs.index.entry(id).or_insert(recs.list.len());
    recs.list.extend(found.is_none().then_some((id, Props::default())));

    let p = &mut recs.list[i].1;
    (p.role, p.name) = (role, recs.next.take().unwrap_or(p.name));
    let unnamed = found.is_none() && p.name.0 == p.name.1 && role != Role::StaticText;
    let pair = recs.content.filter(|&c| recs.pairs[c].k.is_none());
    if let Some(c) = pair.filter(|&c| unnamed || recs.pairs[c].id == id) {
      let pair = &mut recs.pairs[c];
      pair.k = Some(i);
      let p = &mut recs.list[i].1;
      for (own, names) in
        [&mut p.name, &mut p.description, &mut p.error].into_iter().zip(pair.names)
      {
        *own = if own.0 == own.1 { names } else { *own };
      }

      p.states |= u8::from(p.error.0 != p.error.1) << State::Invalid as u8;
    }

    Access { recs, i }
  }

  /// The record of `id` this frame, to refine whatever its role: a tooltip's description, a
  /// menu's trigger expanded.
  pub fn a11y_of(&mut self, id: Id) -> Option<Access<'_>> {
    let recs = &mut self.st.tree.a11y;
    let i = *recs.index.get(&id)?;
    Some(Access { recs, i })
  }

  /// The record of the control node `i` is in: its nearest recorded ancestor, when that is a
  /// leaf (a button whose label `i` is part of).
  pub(super) fn a11y_control_around(&mut self, i: u32) -> Option<Access<'_>> {
    let t = &self.st.tree;
    let mut k = i;
    let at = loop {
      if k == 0 {
        return None;
      }

      k = t.nodes[k as usize].parent;
      if let Some(&r) = t.a11y.index.get(&t.nodes[k as usize].id) {
        break r;
      }
    };

    let recs = &mut self.st.tree.a11y;
    recs.list[at].1.role.leaf().then_some(Access { recs, i: at })
  }

  /// The text assistive technology sets on `id` ([Action::SetValue]), seen once: a text
  /// field's behaviour takes it as an edit.
  pub(super) fn a11y_value(&self, id: Id) -> Option<&str> {
    self.st.take(id, |e| match e {
      Event::A11y { action: Action::SetValue(s), .. } => Some(s.as_str()),
      _ => None,
    })
  }

  /// The selection assistive technology sets on `id` ([Action::SetSelection]), seen once.
  pub(super) fn a11y_selection(&self, id: Id) -> Option<Range<usize>> {
    self.st.take(id, |e| match e {
      Event::A11y { action: Action::SetSelection(r), .. } => Some(r.clone()),
      _ => None,
    })
  }

  /// Names the next element recorded for assistive technology ([Ui::a11y]): what nothing else
  /// names, an icon button. Taken by the next record, as [Ui::disabled] by the next widget.
  pub fn a11y_label(&mut self, name: &str) -> &mut Self {
    let recs = &mut self.st.tree.a11y;
    recs.next = Some(put(&mut recs.text, name));
    self
  }

  /// Shows `shown` focused to assistive technology while `held`, which it doesn't read, has the
  /// focus: a modal dialog's default button while its backdrop holds the keys.
  pub fn a11y_focus(&mut self, held: Id, shown: Id) {
    self.st.tree.a11y.focus = Some((held, shown));
  }

  /// Builds a part of the labeled pair `id` in `part`, as SwiftUI's
  /// `.accessibilityLabeledPair(role:id:in:)`: the plain texts of its label, description and
  /// error (in no record and no element with [Ui::help], so a badge or a term with a tooltip is
  /// read on its own), joined by spaces, name, describe and mark invalid its content
  /// ([Access::invalid]), and are then not read; the label's and the description's other
  /// elements are read after it. The content is the element recorded with the pair's id, else the
  /// first control recorded in it with no name of its own ([Ui::a11y]); static text reads its
  /// own. A control with text of its own (a button's label) keeps it, its label, description and
  /// error then read as they are, and a name, a description or an error given it on its own
  /// ([Ui::a11y_label], [Access::name]) keeps over the pair's. The parts may come in any order; a
  /// pair with no content leaves its texts read as they are.
  ///
  /// ```ignore
  /// ui.a11y_labeled_pair(LabeledPairRole::Label, id, |ui| ui.text("Volume", s));
  /// ui.a11y_labeled_pair(LabeledPairRole::Content, id, |ui| ui.slider(&mut v, 0.0..=1.0));
  /// ```
  pub fn a11y_labeled_pair<R>(
    &mut self,
    part: LabeledPairRole,
    id: Id,
    build: impl FnOnce(&mut Self) -> R,
  ) -> R {
    let c = self.st.tree.a11y.pair(id);
    if part == LabeledPairRole::Content {
      let outer = self.st.tree.a11y.content.replace(c);
      let r = self.group(build);
      self.st.tree.a11y.content = outer;
      return r;
    }

    let at = self.st.tree.nodes.len() as u32;
    let r = self.group(build);
    let nodes = at..self.st.tree.nodes.len() as u32;
    let (text, ids) = self.plain_text(nodes.clone());
    let recs = &mut self.st.tree.a11y;
    let j = match part {
      LabeledPairRole::Label => 0,
      LabeledPairRole::Description => 1,
      _ => 2,
    };

    let span = put(&mut recs.text, &text);
    let pair = &mut recs.pairs[c];
    let was = std::mem::replace(&mut pair.names[j], span);
    pair.parts[j] = nodes;
    pair.texts.extend(ids);
    // Content built before it takes it, unless named, described or marked since on its own.
    if let Some(k) = pair.k {
      let p = &mut recs.list[k].1;
      let own = match j {
        0 => &mut p.name,
        1 => &mut p.description,
        _ => &mut p.error,
      };

      *own = if *own == was || own.0 == own.1 { span } else { *own };
      p.states |= u8::from(p.error.0 != p.error.1) << State::Invalid as u8;
    }

    r
  }

  /// The texts among nodes `r` of the tree being built in no record and no element with
  /// [Ui::help], joined by spaces, and their ids.
  fn plain_text(&self, r: Range<u32>) -> (String, Vec<Id>) {
    let (t, recs) = (&self.st.tree, &self.st.tree.a11y);
    let (mut out, mut ids, mut k) = (String::new(), Vec::new(), r.start);
    while k < r.end {
      let n = &t.nodes[k as usize];
      if recs.index.contains_key(&n.id) || self.helps.iter().any(|h| h.0 == k) {
        k = n.end;
        continue;
      }

      if let Kind::Text { range, .. } = n.kind {
        let s = t.str(range.0, range.1).trim();
        if !out.is_empty() && !s.is_empty() {
          out.push(' ');
        }

        out.push_str(s);
        ids.push(n.id);
      }

      k += 1;
    }

    (out, ids)
  }
}

// MARK: Traits and notifications

/// What an element is to assistive technology beyond its role, as SwiftUI's
/// `AccessibilityTraits` ([Ui::a11y_add_traits]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AccessibilityTraits(u8);

impl AccessibilityTraits {
  /// Its text changes often, each change read as it comes: a counter's number, a status line.
  /// On Windows a polite live region, on macOS an announcement of its new text.
  pub const UPDATES_FREQUENTLY: Self = Self(1);
}

/// What an app tells assistive technology, as SwiftUI's `AccessibilityNotification`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AccessibilityNotification {
  /// Text read out at once, wherever the focus is: "Sent", "3 results".
  Announcement(String),
}

impl AccessibilityNotification {
  /// Posts it with the frame being built, read once that frame shows; the same text posted again
  /// before then (a view run twice for a frame) is read once.
  ///
  /// ```ignore
  /// if ui.button("Send").clicked {
  ///   AccessibilityNotification::Announcement("Sent".into()).post(ui);
  /// }
  /// ```
  pub fn post(self, ui: &mut Ui) {
    let Self::Announcement(s) = self;
    if !s.trim().is_empty() && !ui.st.posts.contains(&s) {
      ui.st.posts.push(s);
    }

    ui.request_frame();
  }
}

impl Ui<'_> {
  /// Adds `traits` to the next element, as SwiftUI's `.accessibilityAddTraits`: a text (read as
  /// static text), a control or a container (read as a group, unless a widget records it as
  /// more).
  ///
  /// ```ignore
  /// ui.a11y_add_traits(AccessibilityTraits::UPDATES_FREQUENTLY).text(self.count, s);
  /// ```
  pub fn a11y_add_traits(&mut self, traits: AccessibilityTraits) -> &mut Self {
    self.st.tree.a11y.traits |= traits.0;
    self
  }

  /// Node `i` was built: the next element, which takes the traits [Ui::a11y_add_traits] gave it.
  pub(super) fn a11y_built(&mut self, i: u32) {
    let traits = std::mem::take(&mut self.st.tree.a11y.traits);
    if traits & AccessibilityTraits::UPDATES_FREQUENTLY.0 == 0 {
      return;
    }

    let n = &self.st.tree.nodes[i as usize];
    let (id, text) = (n.id, matches!(n.kind, Kind::Text { .. }));
    let mut a = match self.st.tree.a11y.role(id) {
      Some(_) => self.a11y_of(id),
      None => Some(self.a11y(id, if text { Role::StaticText } else { Role::Group })),
    };

    if let Some(a) = &mut a {
      a.props().live = true;
    }
  }
}

// MARK: Assembly

/// A node of the assembled tree ([A11yTree]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct A11yNode {
  pub id: Id,
  pub props: Props,
  /// In window points, clipped to the scroll areas around it.
  pub rect: Rect,
  pub parent: Option<u32>,
  /// One past the last node inside it: the nodes are in pre-order.
  pub end: u32,
  /// The [Action]s it takes, as [Action::bit]s (`A11yNode::can`).
  pub actions: u16,
  /// The overlay it shows in, by z: 0 the window's tree, else one past its place in
  /// `Tree::floats`: a hit finds the topmost.
  pub layer: u16,
  /// Its content scrolls: a scroll area, a list.
  pub scroll: Option<Scrolled>,
  /// Scrolled out of view: its rect, outside the scroll areas around it, is where it would show.
  pub offscreen: bool,
}

impl A11yNode {
  /// Whether it takes `a`: one it doesn't is refused.
  pub fn can(&self, a: &Action) -> bool {
    self.actions & a.bit() != 0
  }
}

/// Where a node's content is scrolled to, per axis in points: its offset, the most it can be
/// (0 on an axis it doesn't scroll), and the viewport's extent; `id` is the container that
/// scrolls, a menu's list for a menu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Scrolled {
  pub id: Id,
  pub offset: [f32; 2],
  pub max: [f32; 2],
  pub view: [f32; 2],
}

impl Scrolled {
  fn of(n: &Node) -> Self {
    let (o, m) = (n.scroll, max_scroll(n));
    let (offset, max) = ([o[0] as f32, o[1] as f32], [m[0] as f32, m[1] as f32]);
    let offset = [offset[0].min(max[0]), offset[1].min(max[1])];
    Self { id: n.id, offset, max, view: [n.rect.w, n.rect.h] }
  }
}

/// A text field's text as laid out ([A11yTree::layout]): its selection, by the bytes of its
/// value, and its lines' copies in [A11yTree::lines] and [A11yTree::stops].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldText {
  /// The field's node.
  pub node: u32,
  /// The anchor and the caret.
  pub sel: (u32, u32),
  /// The text element's box in the window, scrolled as the field scrolls it.
  pub rect: Rect,
  pub line_h: f32,
  /// Its lines in [A11yTree::lines], and its caret stops' end in [A11yTree::stops].
  pub lines: (u32, u32),
  pub stop_end: u32,
  /// Where its text starts in the tree's that the lines count from.
  pub base: u32,
  pub placeholder: bool,
}

/// The actions ([Action::bit]s) a node of `p` takes: enabled, a press on what a click acts on,
/// the steps on a slider, focus on an element that takes it (`focusable`), a new text on a
/// field, a dialog's cancel; scrolling to it on any.
fn actions(p: &Props, focusable: bool) -> u16 {
  use Role::*;
  let select = matches!(p.role, TextField | TextArea) && !p.has(State::Disabled);
  let press = matches!(
    p.role,
    Button
      | CheckBox
      | Switch
      | RadioButton
      | Link
      | PopUpButton
      | MenuItem
      | Tab
      | Row
      | DisclosureTriangle
  );
  let (step, set) = (p.role == Slider, matches!(p.role, TextField | TextArea | SecureTextField));
  let on = !p.has(State::Disabled);
  let can = [press, step, step, focusable, set];
  let base = Action::ScrollToVisible.bit() | u16::from(select) << 7;
  let cancel = u16::from(p.role == Dialog && on) << 8;
  can.iter().zip(0..).fold(base | cancel, |b, (&c, k)| b | u16::from(c && on) << k)
}

/// The last frame as assistive technology sees it (`UiState::a11y_tree`). Its [Display] is one
/// line per node, indented by depth: `switch "Open at login" off`.
#[derive(Clone, Debug, Default)]
pub(crate) struct A11yTree {
  pub nodes: Vec<A11yNode>,
  /// The nodes' strings, back to back.
  pub text: String,
  /// The text fields' layouts, in node order, and their lines and caret stops.
  pub fields: Vec<FieldText>,
  pub lines: Vec<Line>,
  pub stops: Vec<Stop>,
  /// What the frame announces ([AccessibilityNotification::Announcement]).
  pub posts: Vec<String>,
}

impl A11yTree {
  pub fn str(&self, s: Span) -> &str {
    &self.text[s.0 as usize..s.1 as usize]
  }

  /// The first node of `id`.
  pub fn get(&self, id: Id) -> Option<&A11yNode> {
    self.nodes.iter().find(|n| n.id == id)
  }

  /// The field node `i` is, if it is one ([FieldText]).
  pub fn field(&self, i: u32) -> Option<&FieldText> {
    self.fields.iter().find(|f| f.node == i)
  }

  /// Adds a node inside the `open` ones but the leaves, which have no children (a recorder's
  /// ⊗ is beside it), the last its parent, disabled with it; `at` is whether its element takes
  /// focus and its overlay ([A11yNode::layer]).
  fn push(&mut self, id: Id, mut props: Props, rect: Rect, at: (bool, u16), open: &[Open]) {
    let (up, end) = (open.iter().filter(|o| !o.2), self.nodes.len() as u32 + 1);
    let parent = up.clone().next_back().map(|o| o.1);
    let off = parent.is_some_and(|p| self.nodes[p as usize].props.has(State::Disabled));
    props.states |= u8::from(off) << State::Disabled as u8;
    let (mut actions, layer) = (actions(&props, at.0), at.1);
    // A row of a multi-select list joins its selection or leaves it.
    if props.role == Role::Row && actions & Action::Press.bit() != 0 {
      let mut up_from = successors(parent, |&p| self.nodes[p as usize].parent);
      let list = up_from.find(|&p| self.nodes[p as usize].props.role == Role::List);
      if list.is_some_and(|l| self.nodes[l as usize].props.has(State::MultiSelectable)) {
        actions |= Action::ToggleSelection.bit();
      }
    }

    let (scroll, offscreen) = (None, false);
    self.nodes.push(A11yNode { id, props, rect, parent, end, actions, layer, scroll, offscreen });
    for o in up {
      self.nodes[o.1 as usize].end = end;
    }
  }

  /// Node `k` scrolls as tree node `n` does, unless it has a scroll already: it takes
  /// [Action::ScrollBy].
  fn scrolls(&mut self, k: usize, n: &Node) {
    let m = &mut self.nodes[k];
    if m.scroll.is_none() {
      (m.scroll, m.actions) = (Some(Scrolled::of(n)), m.actions | Action::ScrollBy(0, 0).bit());
    }
  }

  /// The layout of the field just added from the editable text inside tree node `i` (`t`'s),
  /// when it shows the field's value, or its placeholder for none.
  fn field_text(&mut self, t: &Tree, i: usize) {
    let k = self.nodes.len() as u32 - 1;
    let Value::Text(TextSpan(value)) = self.nodes[k as usize].props.value else { return };
    let edit = (i as u32 + 1..t.nodes[i].end).find_map(|j| Some((j, &t.edits[t.edit(j)?])));
    let Some((j, e)) = edit else { return };
    let Kind::Text { range, lines, line_h, .. } = t.nodes[j as usize].kind else { return };
    let shown = if e.placeholder { "" } else { t.str(range.0, range.1) };
    let laid = lines.1 > lines.0 || e.placeholder;
    if !laid || self.text.get(value.0 as usize..value.1 as usize) != Some(shown) {
      return;
    }

    let (s0, l0) = (self.stops.len() as u32, self.lines.len() as u32);
    self.stops.extend_from_slice(&t.stops[e.stops.0 as usize..e.stops.1 as usize]);
    let rebase = |at: u32| at - e.stops.0 + s0;
    let all = &t.lines[lines.0 as usize..lines.1 as usize];
    self.lines.extend(all.iter().map(|l| Line { stop: rebase(l.stop), ..*l }));
    let n = shown.len() as u32;
    self.fields.push(FieldText {
      node: k,
      sel: (e.sel.0.min(n), e.sel.1.min(n)),
      rect: t.nodes[j as usize].rect,
      line_h,
      lines: (l0, self.lines.len() as u32),
      stop_end: rebase(e.stops.1),
      base: range.0,
      placeholder: e.placeholder,
    });
  }
}

/// A recorded node open around the one walked: its end in the tree, its index, whether it
/// hides text (a leaf), and its start in the tree.
type Open = (u32, u32, bool, u32);

/// No record at a node, or a text element not read.
const NONE: u32 = u32::MAX;
const HIDDEN: u32 = u32::MAX - 1;

impl UiState {
  /// The last frame's nodes for assistive technology, assembled from its records and layout;
  /// see the module's docs.
  pub fn a11y_tree(&self) -> A11yTree {
    let (t, recs) = (&self.last, &self.last.a11y);
    // The record at each node, or not read.
    let mut at = vec![NONE; t.nodes.len()];
    for (i, k) in recs.list.iter().zip(0..).filter_map(|(r, k)| Some((t.find(r.0)?, k))) {
      at[i as usize] = k;
    }

    // A labeled pair's label, description and error name its content and are not read, unless
    // it has text of its own (a button's label, not counting them: a row a click selects holds
    // them): then they are read, and it is named by its text, or by what named it since (`own`,
    // the names it drops). Named by them, content after them has the label's and description's
    // other records (badges, a term's tip) read after it: name, then tags (`later`, the nodes to
    // move and where to); an error's, under it, are read where they are.
    let mut own = vec![[(0, 0); 3]; recs.list.len()];
    let mut later: Vec<(u32, u32)> = Vec::new();
    for (f, k) in recs.pairs.iter().filter_map(|f| Some((f, f.k?))) {
      let (id, p) = recs.list[k];
      let named = |i: u32| titled(&p) && !inner_text(t, recs, &at, i as usize, &f.parts).is_empty();
      let node = t.find(id);
      let mine = node.is_some_and(named);
      own[k] = if mine { f.names } else { own[k] };
      if mine {
        continue;
      }

      for i in f.texts.iter().filter_map(|&id| t.find(id)) {
        if at[i as usize] == NONE {
          at[i as usize] = HIDDEN;
        }
      }

      let Some(c) = node.filter(|&c| f.parts[..2].iter().all(|r| c >= r.end)) else { continue };
      for r in &f.parts[..2] {
        let mut k = r.start;
        while k < r.end {
          let n = &t.nodes[k as usize];
          if at[k as usize] < HIDDEN {
            later.push((k, t.nodes[c as usize].end));
          }

          k = if at[k as usize] < HIDDEN { n.end } else { k + 1 };
        }
      }
    }

    // The nodes in the order they are read: those moved, each with what is inside it, where
    // they go.
    later.sort_unstable();
    let mut order: Vec<(u32, bool)> = Vec::with_capacity(t.nodes.len());
    let (mut i, mut moved) = (0u32, later.iter().peekable());
    let n = t.nodes.len() as u32;
    while i <= n {
      for &(from, _) in later.iter().filter(|m| m.1 == i) {
        order.extend((from..t.nodes[from as usize].end).map(|k| (k, true)));
      }

      if i == n {
        break;
      }

      match moved.peek() {
        Some(&&(from, _)) if from == i => {
          moved.next();
          i = t.nodes[i as usize].end;
        }
        _ => {
          order.push((i, false));
          i += 1;
        }
      }
    }

    // The focus, or what shows focused while it is held ([Ui::a11y_focus]), read only while the
    // window has it: coming back tells it again.
    let focus = self.focus().filter(|_| self.window_focused());
    let focus = focus.map(|f| recs.focus.filter(|h| h.0 == f).map_or(f, |h| h.1));

    // An open modal dialog (the last) leaves out what is behind it.
    let modal = recs.list.iter().rev().filter(|r| r.1.has(State::Modal)).find_map(|r| t.find(r.0));
    let inside =
      |i: usize| modal.is_none_or(|m| (m..t.nodes[m as usize].end).contains(&(i as u32)));

    // Where each node's children show (`clip`), and the recorded nodes open around the one
    // walked. Inside a scroll area (`scrolled`), a node it alone clips away is offscreen, kept
    // for a client to scroll to: `soft` is the clip of the rest, none while nothing clips.
    let len = t.nodes.len();
    let (mut out, mut clip) = (A11yTree::default(), vec![Rect::default(); len]);
    let (mut soft, mut scrolled) = (vec![None::<Rect>; len], vec![false; len]);
    let (mut open, mut layer): (Vec<Open>, _) = (Vec::new(), vec![0u16; len]);
    // Moved nodes are read under those of their ancestors open there, the control's not among
    // them, and the walk goes on under what was open before them.
    let mut kept: Option<Vec<Open>> = None;
    for (i, moved) in order.into_iter().map(|(i, m)| (i as usize, m)) {
      let n = &t.nodes[i];
      match (moved, kept.is_some()) {
        (true, false) => kept = Some(open.clone()),
        (false, true) => open = kept.take().unwrap_or_default(),
        _ => {}
      }

      let around = |o: &Open| (o.3 as usize..o.0 as usize).contains(&i);
      while open.last().is_some_and(|o| !around(o)) {
        open.pop();
      }

      // Hidden: a text element, with nothing inside.
      if at[i] == HIDDEN {
        continue;
      }

      // An overlay that doesn't keep its ancestors' clips has the window's.
      let (keep, up) = (i > 0 && n.float.is_none_or(|f| f.clip), n.parent as usize);
      let outer = if keep { clip[up] } else { t.nodes[0].rect };
      let (outer_soft, in_scroll) = if keep { (soft[up], scrolled[up]) } else { (None, false) };
      let (cut, scrolls) = (n.style.clip_rect(n.rect), !n.style.scroll.is_empty());
      clip[i] = cut.map_or(outer, |c| c.intersect(outer));
      soft[i] = match (cut.filter(|_| !scrolls), outer_soft) {
        (Some(c), Some(o)) => Some(c.intersect(o)),
        (c, o) => c.or(o),
      };
      scrolled[i] = in_scroll || scrolls;
      let some = |r: Rect| r.w > 0.0 && r.h > 0.0;
      let (rect, away) =
        (n.rect.intersect(outer), outer_soft.map_or(n.rect, |c| n.rect.intersect(c)));
      let offscreen = !some(rect) && in_scroll && some(away);
      let (shown, rect) =
        ((some(rect) || offscreen) && inside(i), if offscreen { away } else { rect });

      // The overlay it shows in, by z ([A11yNode::layer]).
      let z = n.float.and_then(|_| t.floats.iter().zip(1..).find(|f| *f.0 as usize == i));
      layer[i] = z.map_or(if i > 0 { layer[up] } else { 0 }, |f| f.1);
      let in_leaf = open.last().is_some_and(|o| o.2);
      let place = (n.style.focus != Focus::None, layer[i]);
      if let Some(&(id, p)) = recs.list.get(at[i] as usize).filter(|_| shown) {
        let copy =
          |out: &mut A11yTree, s: Span| put(&mut out.text, &recs.text[s.0 as usize..s.1 as usize]);
        let drop = |s: Span, k: usize| if s == own[at[i] as usize][k] { (0, 0) } else { s };
        let (name, description, error) = (
          copy(&mut out, drop(p.name, 0)),
          copy(&mut out, drop(p.description, 1)),
          copy(&mut out, drop(p.error, 2)),
        );
        let mut props = Props { name, description, error, ..p };
        if let Value::Text(TextSpan(s)) = p.value {
          props.value = Value::Text(TextSpan(copy(&mut out, s)));
        }

        if name.0 == name.1 && titled(&p) {
          props.name = put(&mut out.text, &inner_text(t, recs, &at, i, &[]));
        }

        props.states |= u8::from(focus == Some(id)) << State::Focused as u8;
        out.push(id, props, rect, place, &open);
        if matches!(p.role, Role::TextField | Role::TextArea) {
          out.field_text(t, i);
        }

        open.push((n.end, out.nodes.len() as u32 - 1, p.role.leaf(), i as u32));
      } else if shown && scrolls && !in_leaf {
        // A scroll area of no record of its own: a node, but a menu's, which scrolls itself.
        let menu = open.last().map(|o| o.1 as usize);
        match menu.filter(|&k| out.nodes[k].props.role == Role::Menu) {
          Some(k) => out.scrolls(k, n),
          None => {
            let props = Props { role: Role::ScrollArea, ..Props::default() };
            out.push(n.id, props, rect, place, &open);
            open.push((n.end, out.nodes.len() as u32 - 1, false, i as u32));
          }
        }
      }

      // The node just added for it: offscreen, scrolling.
      let last = out.nodes.len().checked_sub(1).filter(|&k| shown && out.nodes[k].id == n.id);
      if let Some(k) = last {
        out.nodes[k].offscreen = offscreen;
        // A leaf's own scroll is not its content's, but a multi-line field's lines scroll in it.
        let role = out.nodes[k].props.role;
        if scrolls && (role == Role::TextArea || !role.leaf()) {
          out.scrolls(k, n);
        }
      }

      let s = if let Kind::Text { range, .. } = n.kind { t.str(range.0, range.1) } else { "" };
      if shown && !s.trim().is_empty() && !open.last().is_some_and(|o| o.2) {
        let name = put(&mut out.text, s.trim());
        let props = Props { role: Role::StaticText, name, ..Props::default() };
        out.push(n.id, props, rect, (false, layer[i]), &open);
        if let Some(m) = out.nodes.last_mut() {
          m.offscreen = offscreen;
        }
      }
    }

    out.posts.clone_from(&recs.posts);
    out
  }
}

#[cfg(test)]
impl A11yTree {
  /// Lays the text value of node `i` out for an adapter's test, its selection `sel`: the lines
  /// `lines` (byte ranges of it), 10 points high from the node's top-left, 6 points a character.
  #[cfg_attr(target_os = "linux", expect(dead_code, reason = "no adapter on Linux reads it yet"))]
  pub fn test_field(&mut self, i: u32, sel: (u32, u32), lines: &[(u32, u32)]) {
    use super::layout::Elide;
    use crate::text::Ink;

    let Value::Text(TextSpan(v)) = self.nodes[i as usize].props.value else { return };
    let (text, l0) = (self.text[v.0 as usize..v.1 as usize].to_owned(), self.lines.len() as u32);
    for &(start, end) in lines {
      let stop = self.stops.len() as u32;
      let at = text[start as usize..end as usize].char_indices().map(|(b, _)| b);
      let ats = at.chain([(end - start) as usize]);
      let stops = ats.zip(0..).map(|(b, k)| Stop { at: start + b as u32, x: 6.0 * k as f32 });
      self.stops.extend(stops);
      let (elide, width, ink) = (Elide::default(), 0.0, Ink::default());
      self.lines.push(Line { start, end, width, ink, stop, elide, x: 0.0 });
    }

    let rect = self.nodes[i as usize].rect;
    let (lines, stop_end) = ((l0, self.lines.len() as u32), self.stops.len() as u32);
    let placeholder = false;
    self.fields.push(FieldText {
      node: i,
      sel,
      rect,
      line_h: 10.0,
      lines,
      stop_end,
      base: 0,
      placeholder,
    });
  }
}

/// Whether a record is named by the text inside it: a titled role whose text is not its value.
fn titled(p: &Props) -> bool {
  p.role.titled() && !matches!(p.value, Value::Text(_))
}

/// The text inside node `i` of `t`, the texts joined by spaces, leaving out the records inside
/// it but a text's own and an unnamed group (what a tip makes, [Ui::help]), the hidden texts and
/// the nodes `not` (a labeled pair's label and description).
fn inner_text(t: &Tree, recs: &Records, at: &[u32], i: usize, not: &[Range<u32>]) -> String {
  let (mut out, mut k) = (String::new(), i);
  while k < t.nodes[i].end as usize {
    let n = &t.nodes[k];
    let through = |(_, p): &(Id, Props)| match p.role {
      Role::StaticText => matches!(n.kind, Kind::Text { .. }),
      Role::Group => p.name.0 == p.name.1,
      _ => false,
    };
    let other = at[k] != NONE && !recs.list.get(at[k] as usize).is_some_and(through);
    let skip = k != i && (other || not.iter().any(|r| r.contains(&(k as u32))));
    if !skip && let Kind::Text { range, .. } = n.kind {
      let s = t.str(range.0, range.1).trim();
      if !out.is_empty() && !s.is_empty() {
        out.push(' ');
      }

      out.push_str(s);
    }

    k = if skip { n.end as usize } else { k + 1 };
  }

  out
}

// MARK: Display

/// A role's, a state's or a value's name in lowercase words: `CheckBox` as `check box`.
fn words(name: impl fmt::Debug) -> String {
  let mut s = String::new();
  for c in format!("{name:?}").chars() {
    s += if c.is_uppercase() && !s.is_empty() { " " } else { "" };
    s.push(c.to_ascii_lowercase());
  }

  s
}

impl Display for A11yTree {
  fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
    for (n, i) in self.nodes.iter().zip(0..) {
      let (p, depth) = (&n.props, successors(n.parent, |&k| self.nodes[k as usize].parent).count());
      let quoted =
        |pre, s: Span| if s.0 == s.1 { String::new() } else { format!(" {pre}{:?}", self.str(s)) };
      write!(f, "{:w$}{}{}", "", words(p.role), quoted("", p.name), w = 2 * depth)?;

      match p.value {
        Value::None => {}
        Value::Text(TextSpan(s)) => write!(f, " value {:?}", self.str(s))?,
        // In f32, as sliders keep them: 0.3, not 0.30000001192092896.
        Value::Number { now, min, max } => {
          write!(f, " {} in {}..{}", now as f32, min as f32, max as f32)?
        }
        v => write!(f, " {}", words(v))?,
      }

      let states: String =
        STATES.iter().filter(|&&s| p.has(s)).map(|s| format!(" {}", words(s))).collect();
      let live = if p.live { " updates frequently" } else { "" };
      write!(f, "{states}{live}{}", quoted("error ", p.error))?;
      write!(f, "{}", quoted("desc ", p.description))?;
      if let Some(a) = p.active.and_then(|a| self.get(a)) {
        write!(f, "{}", quoted("active ", a.props.name))?;
      }

      if n.offscreen {
        write!(f, " offscreen")?;
      }

      if let Some(t) = self.field(i).filter(|t| t.sel.0 != t.sel.1) {
        write!(f, " selected {}..{}", t.sel.0, t.sel.1)?;
      }

      writeln!(f)?;
    }

    for s in &self.posts {
      writeln!(f, "announcement {s:?}")?;
    }

    Ok(())
  }
}

#[cfg(test)]
mod tests {
  use std::time::Duration;

  use super::*;
  use crate::scene::{Point, Size};
  use crate::text::Font;
  use crate::ui::layout::tests::Fake;
  use crate::ui::{Axes, Axis, Float, FormRow, FormStyle, Style, Tag, TextStyle, px};

  /// 6 points per character, 10 per line.
  const T: TextStyle = TextStyle::new(Font::ui(10.0), [1.0; 4]);

  /// A frame of a 200 x 100 window built by `f`.
  fn frame(st: UiState, f: impl FnOnce(&mut Ui)) -> UiState {
    let mut ui = Ui::new(st, Size::new(200.0, 100.0), None, Duration::ZERO);
    f(&mut ui);
    ui.layout(&mut Fake, 1.0);
    ui.finish()
  }

  fn dump(f: impl FnOnce(&mut Ui)) -> String {
    frame(UiState::default(), f).a11y_tree().to_string()
  }

  /// An element `name` recorded as `role`, holding `text`.
  fn control(ui: &mut Ui, name: &str, role: Role, text: &str) {
    ui.a11y(Id::of(name), role);
    ui.id(name).row(Style::new(), |ui| ui.text(text, T));
  }

  #[test]
  fn records_nest_under_their_nearest_recorded_ancestor() {
    let s = dump(|ui| {
      ui.a11y(Id::of("pane"), Role::Group).name("Pane");
      ui.id("pane").col(Style::new(), |ui| {
        ui.text("Title", T);
        // A container with no record adds no level.
        ui.row(Style::new(), |ui| control(ui, "ok", Role::Button, "OK"));
        ui.a11y(Id::of("menu"), Role::Menu);
        ui.id("menu").float(Float::parent()).col(Style::new(), |ui| {
          control(ui, "copy", Role::MenuItem, "Copy");
        });
      });
      ui.text("Footer", T);
    });
    let want = "group \"Pane\"\n  static text \"Title\"\n  button \"OK\"\n  menu\n    menu item \
                \"Copy\"\nstatic text \"Footer\"\n";
    assert_eq!(s, want);
  }

  /// A titled leaf is named by its texts, which it hides; a field hides its text unnamed; a
  /// group shows its text as static text.
  #[test]
  fn leaves_take_their_name_from_the_text_inside_and_hide_it() {
    let s = dump(|ui| {
      ui.a11y(Id::of("save"), Role::Button);
      ui.id("save").row(Style::new().gap(4.0), |ui| {
        ui.text("Save", T);
        ui.text("all", T);
      });
      control(ui, "field", Role::TextField, "draft");
      control(ui, "group", Role::Group, "Inside");
      ui.text(" ", T);
    });
    assert_eq!(s, "button \"Save all\"\ntext field\ngroup\n  static text \"Inside\"\n");
  }

  #[test]
  fn a_set_name_wins_over_the_text_inside() {
    let s = dump(|ui| {
      ui.a11y_label("Delete");
      control(ui, "del", Role::Button, "⌫");
      control(ui, "next", Role::Button, "Next");
    });
    // Taken by the first record only.
    assert_eq!(s, "button \"Delete\"\nbutton \"Next\"\n");
  }

  #[test]
  fn a_behaviour_records_its_disabled_state_and_focus_shows() {
    let mut st = UiState::default();
    st.set_focus(Some(Id::of("b")));
    let st = frame(st, |ui| {
      for (name, off) in [("a", true), ("b", false)] {
        let b = ui.disabled(off).button_behavior(Id::of(name));
        ui.a11y(b.id, Role::Button);
        ui.control(&b).row(Style::new(), |ui| ui.text(name, T));
      }
    });
    assert_eq!(st.a11y_tree().to_string(), "button \"a\" disabled\nbutton \"b\" focused\n");
  }

  /// A labeled pair names its content whichever part comes first; static text is never its
  /// content, and the label's text is not read again.
  #[test]
  fn a_labeled_pair_names_its_content_in_any_order() {
    let s = dump(|ui| {
      let pair = Id::of("pair");
      ui.a11y_labeled_pair(LabeledPairRole::Content, pair, |ui| {
        control(ui, "note", Role::StaticText, "New");
        ui.a11y(Id::of("level"), Role::Slider);
        ui.id("level").el(Style::new().w(px(30.0)).h(px(16.0)));
      });
      ui.a11y_labeled_pair(LabeledPairRole::Label, pair, |ui| ui.text("Volume", T));
    });
    assert_eq!(s, "static text \"New\"\nslider \"Volume\"\n");
  }

  /// A name and a description given on their own win over the pair's, whichever part comes
  /// first: a control named since it took the pair, and the element with the pair's id named
  /// before.
  #[test]
  fn an_explicit_name_wins_over_a_labeled_pair() {
    let pair = |ui: &mut Ui, id: Id, part: LabeledPairRole, s: &str| {
      ui.a11y_labeled_pair(part, id, |ui| ui.text(s, T));
    };
    let s = dump(|ui| {
      // The content first, named after it took the pair.
      let (a, level) = (Id::of("a"), Id::of("level"));
      ui.a11y_labeled_pair(LabeledPairRole::Content, a, |ui| {
        ui.a11y(level, Role::Slider);
        ui.a11y_of(level).unwrap().name("Explicit name").description("Explicit description");
        ui.with_id(level).el(Style::new().w(px(30.0)).h(px(16.0)));
      });
      pair(ui, a, LabeledPairRole::Label, "Pair label");
      pair(ui, a, LabeledPairRole::Description, "Pair description");

      // The pair's own id, named by `a11y_label`, before and after its label.
      for (k, first) in [("b", true), ("c", false)] {
        let b = Id::of(k);
        if !first {
          pair(ui, b, LabeledPairRole::Label, "Pair label");
        }

        ui.a11y_labeled_pair(LabeledPairRole::Content, b, |ui| {
          ui.a11y_label("Explicit name").a11y(b, Role::Slider);
          ui.with_id(b).el(Style::new().w(px(30.0)).h(px(16.0)));
        });
        if first {
          pair(ui, b, LabeledPairRole::Label, "Pair label");
        }
      }
    });
    let want = "slider \"Explicit name\" desc \"Explicit description\"\nslider \"Explicit \
                name\"\nslider \"Explicit name\"\n";
    assert_eq!(s, want);
  }

  /// A pair's error marks its content invalid, after it or before, and is not read again; one
  /// the control has of its own wins; a button, with text of its own, leaves it read as text.
  #[test]
  fn a_labeled_pairs_error_marks_its_content_invalid() {
    let error = |ui: &mut Ui, id: Id, s: &str| {
      ui.a11y_labeled_pair(LabeledPairRole::Error, id, |ui| ui.text(s, T));
    };
    let field = |ui: &mut Ui, id: Id| {
      ui.a11y(id, Role::TextField);
      ui.with_id(id).el(Style::new().w(px(30.0)).h(px(16.0)));
    };
    let s = dump(|ui| {
      let (a, b, c, d) = (Id::of("a"), Id::of("b"), Id::of("c"), Id::of("d"));
      ui.a11y_labeled_pair(LabeledPairRole::Label, a, |ui| ui.text("Name", T));
      ui.a11y_labeled_pair(LabeledPairRole::Content, a, |ui| field(ui, a));
      error(ui, a, "Taken");

      error(ui, b, "Too long");
      ui.a11y_labeled_pair(LabeledPairRole::Content, b, |ui| field(ui, b));

      ui.a11y_labeled_pair(LabeledPairRole::Content, c, |ui| {
        ui.a11y(c, Role::TextField).invalid("Its own");
        ui.with_id(c).el(Style::new().w(px(30.0)).h(px(16.0)));
      });
      error(ui, c, "The pair's");

      ui.a11y_labeled_pair(LabeledPairRole::Content, d, |ui| control(ui, "d", Role::Button, "Go"));
      error(ui, d, "Not now");
    });
    let want = "text field \"Name\" invalid error \"Taken\"\ntext field invalid error \"Too \
                long\"\ntext field invalid error \"Its own\"\nbutton \"Go\" invalid\nstatic text \
                \"Not now\"\n";
    assert_eq!(s, want);
  }

  /// A form row's label and caption name its first unnamed control and aren't read again; a
  /// control named on its own leaves them to the next.
  #[test]
  fn a_form_row_names_its_first_unnamed_control() {
    let s = dump(|ui| {
      let fs = FormStyle::plates(&ui.theme());
      let row = FormRow::new("Open at login").caption("Starts with the system");
      ui.form_row(&fs, row, |ui| {
        ui.a11y_label("Help");
        control(ui, "help", Role::Button, "?");
        ui.a11y(Id::of("login"), Role::Switch).value(Value::Off);
        ui.id("login").el(Style::new().w(px(30.0)).h(px(16.0)));
        control(ui, "more", Role::Button, "More");
      });
      ui.form_row(&fs, FormRow::new("Plain"), |ui| ui.text("Note", T));
    });
    let want = "button \"Help\"\nswitch \"Open at login\" off desc \"Starts with the \
                system\"\nbutton \"More\"\nstatic text \"Plain\"\nstatic text \"Note\"\n";
    assert_eq!(s, want);
  }

  /// A row a click selects is named by its form row's label and caption, a term with a tip among
  /// them too: they aren't text of its own; a button's label with a tip is.
  #[test]
  fn a_tip_in_a_caption_leaves_a_selectable_row_named_by_it() {
    let s = dump(|ui| {
      let mut fs = FormStyle::plates(&ui.theme());
      fs.row = fs.row.hit();
      let caption = |ui: &mut Ui, s: TextStyle| {
        ui.help("Errors per 100 words").text("WER 4.5%", s);
        ui.text(" · 274 MB", s);
      };
      ui.form_row(&fs, FormRow::new("Model").caption(caption), |_| {});

      // A button's tipped label is its own text, in a row of the default style.
      let fs = FormStyle::plates(&ui.theme());
      ui.form_row(&fs, FormRow::new("Account"), |ui| {
        _ = ui.button(|ui: &mut Ui, s: TextStyle| ui.help("Signs out").text("Out", s));
        // A tip on a container of the label: a group.
        _ = ui.button(|ui: &mut Ui, s: TextStyle| {
          ui.help("Saves it").row(Style::new(), |ui| ui.text("Save", s))
        });
      });

      _ = ui.take_tooltips();
    });
    assert!(s.starts_with("row \"Model\" desc"), "{s}");
    // The tips describe the buttons: no node inside takes their hits.
    assert!(s.contains("button \"Out\" desc \"Signs out\"\n"), "{s}");
    assert!(s.contains("button \"Save\" desc \"Saves it\"\n"), "{s}");
    assert!(!s.contains("static text \"Out\"") && !s.contains("group"), "{s}");
  }

  /// A button keeps its own text, and the row's label is read; a text that is the value (a
  /// hotkey recorder's) names nothing.
  #[test]
  fn a_control_with_text_of_its_own_keeps_it_in_a_form_row() {
    let s = dump(|ui| {
      let fs = FormStyle::plates(&ui.theme());
      ui.form_row(&fs, FormRow::new("Account"), |ui| control(ui, "out", Role::Button, "Out"));
      ui.form_row(&fs, FormRow::new("Hotkey"), |ui| {
        ui.a11y(Id::of("key"), Role::Button).text("F5");
        ui.id("key").row(Style::new(), |ui| ui.text("F5", T));
      });
    });
    assert_eq!(s, "static text \"Account\"\nbutton \"Out\"\nbutton \"Hotkey\" value \"F5\"\n");
  }

  /// A name and a description set after a control took its form row's keep over its text: only
  /// what the row gave is dropped, and the row's label and caption are read.
  #[test]
  fn a_control_named_since_keeps_its_names_in_a_form_row() {
    let s = dump(|ui| {
      let fs = FormStyle::plates(&ui.theme());
      ui.form_row(&fs, FormRow::new("Account").caption("Signed in"), |ui| {
        control(ui, "del", Role::Button, "Delete");
        ui.a11y_of(Id::of("del")).unwrap().name("Delete account permanently").description("Gone");
      });
      ui.form_row(&fs, FormRow::new("Data").caption("Local"), |ui| {
        control(ui, "wipe", Role::Button, "Wipe");
        ui.a11y_of(Id::of("wipe")).unwrap().description("A tooltip");
      });
    });
    let want = "static text \"Account\"\nstatic text \"Signed in\"\nbutton \"Delete account \
                permanently\" desc \"Gone\"\nstatic text \"Data\"\nstatic text \"Local\"\nbutton \
                \"Wipe\" desc \"A tooltip\"\n";
    assert_eq!(s, want);
  }

  /// Rows of 20 in a scroll area of 30 scrolled by 15, a node of its own: the first cut at the
  /// top, the third at the bottom, the last two offscreen where they would show; a hit never
  /// finds those.
  #[test]
  fn nodes_are_clipped_to_their_scroll_areas() {
    let area = Id::of("area");
    let st = frame(UiState::default(), |ui| {
      ui.scroll_to(area, Point::new(0.0, 15.0));
      ui.with_id(area).col(Style::new().w(px(100.0)).h(px(30.0)).scroll(Axes::VERTICAL), |ui| {
        for i in 0..5 {
          ui.a11y(area.key(i), Role::Row);
          ui.with_id(area.key(i)).el(Style::new().w(px(100.0)).h(px(20.0)));
        }
      });
    });

    let t = st.a11y_tree();
    let rects: Vec<_> = t.nodes.iter().map(|n| (n.id, n.rect, n.offscreen)).collect();
    let row = |i: i32, y: f32, h: f32| (area.key(i), Rect::new(0.0, y, 100.0, h), y >= 30.0);
    let all = [row(0, 0.0, 5.0), row(1, 5.0, 20.0), row(2, 25.0, 5.0), row(3, 45.0, 20.0)];
    let whole = (area, Rect::new(0.0, 0.0, 100.0, 30.0), false);
    assert_eq!(rects, [whole, all[0], all[1], all[2], all[3], row(4, 65.0, 20.0)]);

    let s = Scrolled { id: area, offset: [0.0, 15.0], max: [0.0, 70.0], view: [100.0, 30.0] };
    assert_eq!((t.nodes[0].props.role, t.nodes[0].scroll), (Role::ScrollArea, Some(s)));
    assert!(t.nodes[0].can(&Action::ScrollBy(0, 1)) && !t.nodes[1].can(&Action::ScrollBy(0, 1)));
    assert_eq!(t.hit(Point::new(5.0, 50.0)), None, "{t}");
    assert_eq!(t.hit(Point::new(5.0, 10.0)), Some(2), "{t}");
  }

  /// A pass laid out and run again on its layout, then one only delivering input: each record
  /// once, and a name set in a pass dropped and not taken by the next.
  #[test]
  fn records_survive_multi_pass_frames_once() {
    let view = |ui: &mut Ui| {
      control(ui, "a", Role::Button, "A");
      ui.a11y(Id::of("a"), Role::CheckBox).value(Value::On);
      control(ui, "b", Role::Tab, "B");
    };

    let mut ui = Ui::new(UiState::default(), Size::new(200.0, 100.0), None, Duration::ZERO);
    view(&mut ui);
    ui.a11y_label("Stale");
    ui.layout(&mut Fake, 1.0);
    let st = frame(ui.relayout(), view);
    let mut ui = Ui::new(st, Size::new(200.0, 100.0), None, Duration::ZERO);
    view(&mut ui);
    let st = ui.discard();
    assert_eq!(st.a11y_tree().to_string(), "check box \"A\" on\ntab \"B\"\n");
  }

  #[test]
  fn parents_and_ends_follow_the_nesting() {
    let st = frame(UiState::default(), |ui| {
      ui.a11y(Id::of("list"), Role::List);
      ui.id("list").col(Style::new(), |ui| {
        control(ui, "r0", Role::Row, "One");
        control(ui, "r1", Role::Row, "Two");
      });
    });
    let t = st.a11y_tree();
    let shape: Vec<_> = t.nodes.iter().map(|n| (n.props.role, n.parent, n.end)).collect();
    let (list, row, text) = (Role::List, Role::Row, Role::StaticText);
    let want = [
      (list, None, 5),
      (row, Some(0), 3),
      (text, Some(1), 3),
      (row, Some(0), 5),
      (text, Some(3), 5),
    ];
    assert_eq!(shape, want);
  }

  /// An open menu over the rows under it, built inside the first: its item is in an overlay above
  /// the row it covers, so a hit there finds it.
  #[test]
  fn an_overlay_is_above_the_rows_it_covers() {
    let row = Style::new().w(px(100.0)).h(px(20.0));
    let st = frame(UiState::default(), |ui| {
      ui.a11y(Id::of("r0"), Role::Row);
      ui.id("r0").col(row, |ui| {
        ui.a11y(Id::of("menu"), Role::Menu);
        ui.id("menu").float(Float::parent().offset(0.0, 20.0)).col(Style::new(), |ui| {
          control(ui, "go", Role::MenuItem, "Go");
        });
      });
      ui.a11y(Id::of("r1"), Role::Row);
      ui.id("r1").el(row);
    });

    let t = st.a11y_tree();
    let (go, r1) = (t.get(Id::of("go")).unwrap(), t.get(Id::of("r1")).unwrap());
    assert!(r1.rect.contains(Point::new(go.rect.x + 1.0, go.rect.y + 1.0)), "{go:?} over {r1:?}");
    assert!(go.layer > r1.layer && r1.layer == t.get(Id::of("r0")).unwrap().layer);
  }

  /// The root's children and a node's, the focus on a list's cursor row, and a hit on the deepest
  /// node there.
  #[test]
  fn children_focus_and_hits_follow_the_tree() {
    let row = Style::new().w(px(100.0)).h(px(20.0));
    let mut st = UiState::default();
    st.set_focus(Some(Id::of("list")));
    let st = frame(st, |ui| {
      ui.a11y(Id::of("list"), Role::List).active(Some(Id::of("r1")));
      ui.id("list").col(Style::new(), |ui| {
        for r in ["r0", "r1"] {
          ui.a11y(Id::of(r), Role::Row);
          ui.id(r).el(row);
        }
      });
      ui.a11y(Id::of("ok"), Role::Button).name("OK");
      ui.id("ok").el(row);
    });

    let t = st.a11y_tree();
    assert_eq!(
      (t.children(None), t.children(Some(0)), t.children(Some(1))),
      (vec![0, 3], vec![1, 2], vec![])
    );
    assert_eq!(t.focused(), Some(2), "{t}");
    assert_eq!(t.hit(Point::new(5.0, 25.0)), Some(2));
    assert_eq!(t.hit(Point::new(5.0, 45.0)), Some(3));
    assert_eq!(t.hit(Point::new(150.0, 25.0)), None);
  }

  /// A record inside a leaf (a recorder's ⊗) is beside it; what is inside a disabled node is
  /// disabled, and takes no press.
  #[test]
  fn leaves_have_no_children_and_disabled_holds_inside() {
    let s = dump(|ui| {
      ui.a11y(Id::of("rec"), Role::Button).text("F5");
      ui.id("rec").row(Style::new(), |ui| {
        ui.text("F5", T);
        ui.a11y(Id::of("clear"), Role::Button).name("Clear");
        ui.id("clear").el(Style::new().w(px(10.0)).h(px(10.0)));
      });
      ui.a11y(Id::of("list"), Role::List).state(State::Disabled, true);
      ui.id("list").col(Style::new(), |ui| control(ui, "row", Role::Row, "One"));
    });
    let want = "button value \"F5\"\nbutton \"Clear\"\nlist disabled\n  row \"One\" \
                disabled\n    static text \"One\" disabled\n";
    assert_eq!(s, want);
  }

  /// Records found by id, not by a scan: 20,000 of them, each refined twice, well within the
  /// time a scan of the list per record takes (seconds).
  #[test]
  fn records_scale_with_their_count() {
    let mut ui = Ui::new(UiState::default(), Size::new(200.0, 100.0), None, Duration::ZERO);
    let start = std::time::Instant::now();
    for i in 0..20_000 {
      ui.a11y(Id::of("b").key(i), Role::Button);
      ui.a11y(Id::of("b").key(i), Role::CheckBox).value(Value::On);
      ui.a11y_of(Id::of("b").key(i)).unwrap().name("B");
    }

    let took = start.elapsed();
    assert_eq!(ui.st.tree.a11y.list.len(), 20_000);
    assert!(took < Duration::from_millis(400), "{took:?}");
  }

  /// A disabled list's rows and a disabled picker's segments read disabled and take
  /// no press.
  #[test]
  fn a_disabled_containers_items_are_disabled() {
    let st = frame(UiState::default(), |ui| {
      ui.disabled(true).col(Style::new(), |ui| {
        ui.id("seg").picker(&mut 0, &[Tag::new(0, "A"), Tag::new(1, "B")]);
        ui.list(Id::of("list"), 1, 20.0, |ui, _| ui.text("One", T));
      });
    });
    let t = st.a11y_tree();
    let items = t.nodes.iter().filter(|n| matches!(n.props.role, Role::RadioButton | Role::Row));
    let off: Vec<_> =
      items.map(|n| (n.props.has(State::Disabled), n.can(&Action::Press))).collect();
    assert_eq!(off, [(true, false); 3]);
  }

  /// A count read as it changes, a button that announces "Sent", a field, and a list of 100 rows
  /// in a box 60 high.
  #[derive(Default)]
  struct Reads {
    count: i64,
    text: String,
    notes: String,
  }

  impl crate::App for Reads {
    fn view(&mut self, ui: &mut Ui) {
      ui.col(Style::new().w(px(200.0)), |ui| {
        ui.a11y_add_traits(AccessibilityTraits::UPDATES_FREQUENTLY).id("count").text(self.count, T);
        if ui.id("send").button("Send").clicked {
          self.count += 1;
          AccessibilityNotification::Announcement("Sent".into()).post(ui);
        }

        ui.id("field").text_field(&mut self.text, "Name");
        ui.col(Style::new().h(px(60.0)), |ui| {
          ui.list(Id::of("list"), 100, 20.0, |ui, i| ui.text(format_args!("Row {i}"), T))
        });
        ui.col(Style::new().h(px(40.0)), |ui| {
          crate::ui::TextField::new(&mut self.notes, "Notes").axis(Axis::Vertical).show(ui)
        });
      });
    }
  }

  fn reads() -> crate::Harness<Reads> {
    let mut h = crate::Harness::new(Reads::default(), Size::new(240.0, 200.0), 1.0);
    h.frame();
    h
  }

  /// The count reads as it changes; "Sent" is announced with the frame after the click, once,
  /// and not again with the next.
  #[test]
  fn a_live_text_and_an_announcement_read_once() {
    let mut h = reads();
    assert!(h.a11y().contains("static text \"0\" updates frequently\n"), "{}", h.a11y());
    h.click_id(Id::of("send"));
    h.frame();
    let a = h.a11y();
    assert!(a.contains("static text \"1\" updates frequently\n"), "{a}");
    assert_eq!(a.matches("announcement \"Sent\"").count(), 1, "{a}");
    h.frame();
    assert!(!h.a11y().contains("announcement"), "{}", h.a11y());
  }

  /// The field's selection, set by assistive technology, and its line are in the model.
  #[test]
  fn a_fields_selection_and_lines_are_in_the_model() {
    let mut h = reads();
    let f = Id::of("field");
    h.click_id(f);
    h.type_text("hello world");
    assert!(h.act(f, Action::SetSelection(6..11)));
    assert!(h.a11y().contains("text field \"Name\" value \"hello world\" focused selected 6..11"));
    let t = h.a11y_tree();
    let i = t.nodes.iter().position(|n| n.id == f).unwrap() as u32;
    let lay = t.layout(t.field(i).unwrap());
    assert_eq!((lay.len(), lay.range(0), lay.line_of(11)), (1, 0..11, 0));
    assert!(lay.caret(6).x > lay.caret(0).x);
  }

  /// A multi-line field's lines past its height scroll in it: a client scrolls it back up.
  #[test]
  fn a_client_scrolls_a_fields_text() {
    let mut h = reads();
    let f = h.a11y_tree().nodes.iter().find(|n| n.props.role == Role::TextArea).unwrap().id;
    h.click_id(f);
    for _ in 0..12 {
      h.type_text("line");
      h.key(crate::NamedKey::Enter, crate::Modifiers::empty());
    }

    let at = |h: &crate::Harness<Reads>| h.a11y_tree().get(f).and_then(|n| n.scroll).unwrap();
    assert!(at(&h).offset[1] > 0.0 && at(&h).max[1] > 0.0, "{:?}", at(&h));
    assert!(h.act(f, Action::ScrollBy(0, -9999)));
    assert_eq!(at(&h).offset[1], 0.0);
  }

  /// A list's rows past its view are offscreen; a client's scroll moves its content, and the
  /// rows built follow.
  #[test]
  fn a_client_scrolls_a_list_to_rows_out_of_view() {
    let mut h = reads();
    let list = Id::of("list");
    let row = |h: &crate::Harness<Reads>, k: usize| {
      let a = h.a11y();
      a.lines().find(|l| l.trim_start().starts_with(&format!("row \"Row {k}\""))).map(str::to_owned)
    };
    assert!(row(&h, 2).is_some_and(|l| !l.ends_with("offscreen")), "{}", h.a11y());
    assert!(row(&h, 4).is_some_and(|l| l.ends_with("offscreen")), "{}", h.a11y());
    assert_eq!(row(&h, 20), None);

    assert!(h.act(list, Action::ScrollBy(0, 400)));
    let t = h.a11y_tree();
    let s = t.get(list).and_then(|n| n.scroll).unwrap();
    assert_eq!((s.offset, s.max, s.view[1]), ([0.0, 400.0], [0.0, 1940.0], 60.0));
    assert!(row(&h, 20).is_some_and(|l| !l.ends_with("offscreen")), "{}", h.a11y());
    assert!(h.act(list, Action::ScrollBy(0, -9999)));
    assert!(row(&h, 0).is_some_and(|l| !l.ends_with("offscreen")), "{}", h.a11y());
  }
}
