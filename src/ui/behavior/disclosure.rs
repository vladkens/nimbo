// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The disclosure group over its behaviour ([Ui::disclosure_behavior]: a button that shows or
//! hides content), drawn by the environment's [DisclosureGroupStyle], as SwiftUI's
//! `DisclosureGroup` and `.disclosureGroupStyle`: the style builds the header from a
//! [DisclosureGroupConfiguration] and puts the content under it while expanded;
//! [PlainDisclosureGroupStyle], a turning chevron before the label, unless the shell put its own.
//! Assistive technology reads a disclosure triangle, whatever the look.
//!
//! ```ignore
//! struct Caps;
//!
//! impl DisclosureGroupStyle for Caps {
//!   fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: DisclosureGroupConfiguration<'_, 'a>) {
//!     let s = if c.is_expanded() { OPEN } else { SHUT };
//!     ui.row(Style::new().w(grow()).gap(6.0), |ui| c.label(ui, s));
//!     c.content(ui);
//!   }
//! }
//!
//! DisclosureGroup::new("Branches").expanded(&mut self.open).show(ui, |ui| self.branches(ui));
//! ```

use std::f32::consts::FRAC_PI_2;

use super::button::{build_label, plain_label};
use super::{Behavior, Content};
use crate::scene::Point;
use crate::ui::{
  Align, Dim, EnvironmentValue, Id, Response, Role, State, Style, TextStyle, Ui, Value, grow, px,
};

impl Ui<'_> {
  /// A disclosure's header over `expanded`, flipped by a click or Space while focused: `changed`
  /// when it was, `on` its value after. A disclosure triangle to assistive technology, on and
  /// [State::Expanded] while expanded.
  pub fn disclosure_behavior(&mut self, id: Id, expanded: &mut bool) -> Behavior {
    let mut b = self.press_behavior(id, false);
    *expanded ^= b.clicked;
    (b.changed, b.on) = (b.clicked, *expanded);
    let value = if *expanded { Value::On } else { Value::Off };
    self.a11y(id, Role::DisclosureTriangle).value(value).state(State::Expanded, *expanded);
    b
  }
}

/// How a disclosure group looks, as SwiftUI's `DisclosureGroupStyle`: `make_body` builds the
/// header first, under the group's id (focus, hand and click are the behaviour's), then the
/// content ([DisclosureGroupConfiguration::content]). Chosen with [Ui::disclosure_group_style].
pub trait DisclosureGroupStyle: 'static {
  /// Builds the group `config` describes.
  fn make_body<'a>(&self, ui: &mut Ui<'a>, config: DisclosureGroupConfiguration<'_, 'a>);
}

/// What a [DisclosureGroupStyle] draws: the group's state this frame, its label and its
/// content, each built once.
#[non_exhaustive]
pub struct DisclosureGroupConfiguration<'c, 'a> {
  b: Behavior,
  label: Content<'c>,
  content: &'c mut dyn FnMut(&mut Ui<'a>),
}

impl<'a> DisclosureGroupConfiguration<'_, 'a> {
  /// The group's id, its header's: for the style's hover fade and the chevron's turn.
  pub fn id(&self) -> Id {
    self.b.id
  }

  /// Its content shows, the value after this frame's click.
  pub fn is_expanded(&self) -> bool {
    self.b.on
  }

  /// Held with the pointer over the header, or Space flashing it.
  pub fn is_pressed(&self) -> bool {
    self.b.pressed
  }

  pub fn is_hovered(&self) -> bool {
    self.b.hovered
  }

  /// Focused by the keyboard in the key window: the core rings the header.
  pub fn is_focused(&self) -> bool {
    self.b.focused
  }

  /// Not disabled ([Ui::disabled]): it reads input, and is drawn so; the content too.
  pub fn is_enabled(&self) -> bool {
    !self.b.disabled
  }

  /// Builds the label in `style`, once, as a button's ([crate::ButtonConfiguration::label]).
  pub fn label(&mut self, ui: &mut Ui, style: TextStyle) {
    build_label(ui, None, std::mem::take(&mut self.label), style);
  }

  /// Builds the content, once, while expanded; nothing while not.
  pub fn content(&mut self, ui: &mut Ui<'a>) {
    if self.b.on {
      (self.content)(ui);
    }
  }
}

impl std::fmt::Debug for DisclosureGroupConfiguration<'_, '_> {
  fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
    f.debug_struct("DisclosureGroupConfiguration").field("label", &self.label).finish()
  }
}

/// A label over content it shows or hides, as SwiftUI's `DisclosureGroup`, drawn by the
/// environment's [DisclosureGroupStyle]; collapsed at first, kept by the app
/// ([DisclosureGroup::expanded]) or under its id. A settings form's is [Ui::form_disclosure].
#[derive(Debug)]
pub struct DisclosureGroup<'s> {
  label: Content<'s>,
  expanded: Option<&'s mut bool>,
}

impl<'s> DisclosureGroup<'s> {
  pub fn new(label: impl Into<Content<'s>>) -> Self {
    Self { label: label.into(), expanded: None }
  }

  /// Whether the content shows, kept by the app, as SwiftUI's
  /// `DisclosureGroup(isExpanded:)`; a click on the header flips it.
  pub fn expanded(self, expanded: &'s mut bool) -> Self {
    Self { expanded: Some(expanded), ..self }
  }

  /// Builds it under the id set for it in a column across its width, `content` under the header
  /// while expanded, named by its label's text or icon when nothing else names it; `changed`
  /// when it was toggled. The values put for it reach the content too.
  pub fn show<'a>(self, ui: &mut Ui<'a>, content: impl FnOnce(&mut Ui<'a>)) -> Response {
    /// The expanded state, when the app doesn't hold it.
    #[derive(Default)]
    struct Own(bool);

    let style = ui.environment_value::<&dyn DisclosureGroupStyle>();
    let id = ui.take_id();
    let mut open = self.expanded.as_deref().copied().unwrap_or_else(|| ui.state::<Own>(id).0);
    let b = ui.disclosure_behavior(id, &mut open);
    match self.expanded {
      Some(e) => *e = open,
      None => ui.state::<Own>(id).0 = open,
    }

    // Named by its label's text or icon when nothing else names it, whatever the style draws.
    let name = match self.label {
      Content::Text(s) => Some(s),
      Content::Icon(i) => i.name(),
      _ => None,
    };

    if let Some((a, n)) = ui.a11y_of(id).zip(name) {
      a.name_or(n);
    }

    let mut content = Some(content);
    let mut run = |ui: &mut Ui<'a>| content.take().map_or((), |f| f(ui));
    let config = DisclosureGroupConfiguration { b, label: self.label, content: &mut run };
    // The header right after the group's column.
    let at = ui.st.tree.nodes.len() + 1;
    ui.with_id(id.key("group")).col(Style::new().w(grow()), |ui| {
      style.make_body(ui.control(&b), config);
    });

    debug_assert!(
      ui.st.tree.nodes.get(at).is_some_and(|n| n.id == id),
      "a disclosure group style builds the header first"
    );

    let mut r = ui.st.response(id);
    (r.clicked, r.changed) = (b.clicked, b.changed);
    // Disabled, it reads no input: the tree's hit is under it all the same.
    if b.disabled {
      (r.hovered, r.pressed, r.focused) = (false, false, false);
    }

    r
  }
}

/// A chevron in the plain button's colour ([crate::PlainButtonStyle]) pointing right, down while
/// expanded, before the label; the content under the label, indented to it. The default under
/// the shell's.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlainDisclosureGroupStyle;

impl DisclosureGroupStyle for PlainDisclosureGroupStyle {
  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: DisclosureGroupConfiguration<'_, 'a>) {
    let s = plain_label(ui, c.is_enabled(), c.is_pressed());
    let (d, ink) = ((s.font.size * 0.9).round(), s.color);
    let turn = if c.is_expanded() { FRAC_PI_2 } else { 0.0 };
    // Rigid, as every control: the text beside it wraps, the label never does.
    ui.row(Style::new().w(Dim::Rigid).gap(5.0).align(Align::Start, Align::Center), |ui| {
      ui.canvas(Style::new().w(px(d)).h(px(d)), move |f, r| {
        let (cx, cy, (sin, cos)) = (r.x + r.w / 2.0, r.y + r.h / 2.0, turn.sin_cos());
        let at = |x: f32, y: f32| Point::new(cx + x * cos - y * sin, cy + x * sin + y * cos);
        let k = r.w / 10.0;
        f.polyline(&[at(-1.5 * k, -3.5 * k), at(2.0 * k, 0.0), at(-1.5 * k, 3.5 * k)], 1.2, ink);
      });
      c.label(ui, s);
    });
    if c.is_expanded() {
      ui.col(Style::new().w(grow()).pads([0.0, 0.0, 0.0, d + 5.0]), |ui| c.content(ui));
    }
  }
}

/// [PlainDisclosureGroupStyle] where neither a container nor the window nor the shell put one.
impl EnvironmentValue for &'static dyn DisclosureGroupStyle {
  fn default_value(_: &Ui) -> Self {
    &PlainDisclosureGroupStyle
  }
}

impl<'a> Ui<'a> {
  /// A [DisclosureGroup] showing `label`, its expanded state its own.
  pub fn disclosure_group<'s>(
    &mut self,
    label: impl Into<Content<'s>>,
    content: impl FnOnce(&mut Ui<'a>),
  ) -> Response {
    DisclosureGroup::new(label).show(self, content)
  }

  /// Draws the next disclosure group, or every one built in the next container, in `style`, as
  /// SwiftUI's `.disclosureGroupStyle`.
  pub fn disclosure_group_style(&mut self, style: &'static dyn DisclosureGroupStyle) -> &mut Self {
    self.environment(style)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::app::App;
  use crate::keys::Key;
  use crate::scene::{Quad, Size};
  use crate::ui::{Cursor, px};
  use crate::{Harness, Modifiers, NamedKey};

  const SHUT: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
  const OPEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

  /// A header of the app's: a square, blue shut, green open, red disabled; the content after
  /// it, unindented. It never sets focus or a pointer.
  struct Square;

  impl DisclosureGroupStyle for Square {
    fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: DisclosureGroupConfiguration<'_, 'a>) {
      let fill = match (c.is_enabled(), c.is_expanded()) {
        (false, _) => [1.0, 0.0, 0.0, 1.0],
        (_, true) => OPEN,
        _ => SHUT,
      };

      ui.canvas(Style::new().w(px(40.0)).h(px(40.0)), move |f, r| f.quad(Quad::new(r, fill)));
      c.content(ui);
      c.content(ui);
    }
  }

  /// A group in the square style, its state the app's or its own (`own`), the content counting
  /// its builds.
  #[derive(Default)]
  struct Groups {
    open: bool,
    off: bool,
    own: bool,
    built: usize,
    toggles: usize,
  }

  impl App for Groups {
    fn view(&mut self, ui: &mut Ui) {
      let ui = ui.disclosure_group_style(&Square).disabled(self.off);
      let group = DisclosureGroup::new("Branches");
      let group = if self.own { group } else { group.expanded(&mut self.open) };
      let built = &mut self.built;
      let r = group.show(ui.id("g"), |ui| {
        *built += 1;
        ui.id("main").el(Style::new().w(px(60.0)).h(px(20.0)));
      });
      self.toggles += r.changed as usize;
    }
  }

  #[test]
  fn a_style_draws_over_the_behaviour() {
    let mut h = Harness::new(Groups::default(), Size::new(200.0, 200.0), 1.0);
    let px = |h: &mut Harness<Groups>| h.render().pixel(20.0, 20.0);
    let rgb = |c: [f32; 4]| c.map(|v| (v * 255.0) as u8);
    assert_eq!(px(&mut h), rgb(SHUT));
    assert_eq!((h.rect(Id::of("main")), h.app().built), (None, 0), "collapsed at first");
    let a = h.a11y();
    assert!(a.contains("disclosure triangle \"Branches\" off"), "{a}");

    // A click opens it, under the hand: the content once, under its header.
    h.move_to(20.0, 20.0);
    assert_eq!(h.cursor(), Cursor::Pointer);
    h.click(20.0, 20.0);
    h.frame();
    assert_eq!((h.app().open, h.app().toggles), (true, 1));
    assert_eq!(px(&mut h), rgb(OPEN));
    let main = h.rect(Id::of("main")).expect("the content while open");
    let mains = h.rt.ui.last.nodes.iter().filter(|n| n.id == Id::of("main")).count();
    assert_eq!((main.y, mains), (40.0, 1), "built once, the style asking twice");
    let a = h.a11y();
    assert!(a.contains("disclosure triangle \"Branches\" on expanded"), "{a}");

    // Space closes it; disabled, it takes nothing.
    h.key(NamedKey::Tab, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(Id::of("g")));
    h.key(Key::Char(' '), Modifiers::empty());
    h.frame();
    assert_eq!((h.app().open, h.rect(Id::of("main"))), (false, None));
    h.app_mut().off = true;
    h.frame();
    assert_eq!(px(&mut h), [255, 0, 0, 255]);
    h.click(20.0, 20.0);
    assert_eq!((h.app().open, h.app().toggles), (false, 2));
  }

  /// Not bound, it keeps its own state under its id.
  #[test]
  fn an_unbound_group_keeps_its_own_state() {
    let mut h =
      Harness::new(Groups { own: true, ..Groups::default() }, Size::new(200.0, 200.0), 1.0);
    h.frame();
    h.click(20.0, 20.0);
    h.frame();
    assert!(h.rect(Id::of("main")).is_some());
    assert!(!h.app().open);
  }

  /// The theme's: a chevron before the label, the content indented to the label.
  struct Themed(bool);

  impl App for Themed {
    fn view(&mut self, ui: &mut Ui) {
      DisclosureGroup::new("Remotes").expanded(&mut self.0).show(ui.id("g"), |ui| {
        ui.id("main").el(Style::new().w(px(60.0)).h(px(20.0)));
      });
    }
  }

  #[test]
  fn the_theme_indents_the_content_to_the_label() {
    let mut h = Harness::new(Themed(true), Size::new(200.0, 200.0), 1.0);
    h.frame();
    let (head, main) = (h.rect(Id::of("g")).unwrap(), h.rect(Id::of("main")).unwrap());
    assert_eq!((main.x, main.y), (18.0, head.y + head.h), "{head:?} {main:?}");
    assert!(head.h >= 22.0 && head.w < 100.0, "a control high, as wide as its label: {head:?}");
  }
}
