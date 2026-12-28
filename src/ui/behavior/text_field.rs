// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The text field over its behaviour, drawn by the environment's [TextFieldStyle], as SwiftUI's
//! `TextField`, `SecureField` and `.textFieldStyle`: the style builds the field's root and the
//! editable text in it from a [TextFieldConfiguration]; [PlainTextFieldStyle], the text alone,
//! unless the shell put its own.
//!
//! ```ignore
//! struct Underlined;
//!
//! impl TextFieldStyle for Underlined {
//!   fn make_body(&self, ui: &mut Ui, mut c: TextFieldConfiguration) {
//!     let fill = if c.is_focused() { FOCUSED } else { GROUND };
//!     let root = Style::new().w(grow()).pad_xy(8.0, 4.0).bg(fill).scroll(c.axis().into());
//!     ui.row(root, |ui| c.text(ui, &FieldStyle::new(TEXT)));
//!   }
//! }
//!
//! ui.text_field_style(&Underlined).text_field(&mut self.name, "Name");
//! TextField::new(&mut self.notes, "Notes").axis(Axis::Vertical).show(ui);
//! ```

use std::any::Any;
use std::cell::Cell;

use super::button::plain_text;
use super::field::FieldState;
use super::{Content, FieldBehavior, Suggestion, SuggestionsBehavior};
use crate::keys::EDIT_KEYS;
use crate::scene::{alpha, mix};
use crate::t;
use crate::ui::icon::Icon;
use crate::ui::{
  Align, Axes, Axis, Cursor, EnvironmentValue, FieldKind, FieldStyle, Float, Focus, Id, Invalid,
  Response, Role, Style, TextLines, TextStyle, Transition, Ui, grow, px,
};

/// The room between what is beside a field's text and the text, and between two of them.
const GAP: f32 = 5.0;
/// A search's magnifier and ⊗, their sides beside text of 13 points (System Settings'), and the
/// ⊗'s fade under the pointer.
const GLASS: f32 = 17.0;
const MARK: f32 = 14.0;
const HOT: Transition = Transition::smooth(6.0);

/// How a text field looks, as SwiftUI's `TextFieldStyle`: [TextFieldStyle::make_body] builds the
/// field's root first, scrolling along [TextFieldConfiguration::axis] (the field gives it its id,
/// focus, I-beam and keys), and the editable text in it. Chosen with [Ui::text_field_style] as
/// `&'static`, a unit struct's `&MyStyle`.
pub trait TextFieldStyle: Any {
  /// Builds the field `config` describes.
  fn make_body(&self, ui: &mut Ui<'_>, config: TextFieldConfiguration<'_>);
}

/// What a [TextFieldStyle] draws: the field's state this frame, its prompt and its text, built
/// once.
#[non_exhaustive]
#[derive(Debug)]
pub struct TextFieldConfiguration<'s> {
  b: FieldBehavior,
  prompt: &'s str,
  kind: FieldKind,
  empty: bool,
  invalid: bool,
  built: bool,
  /// What is beside the text is drawn in: the text's.
  aside: &'s Cell<Option<FieldStyle>>,
}

impl TextFieldConfiguration<'_> {
  /// The field's id, its root's.
  pub fn id(&self) -> Id {
    self.b.id
  }

  pub fn is_hovered(&self) -> bool {
    self.b.hovered
  }

  /// Focused in the key window: the core rings its root, the caret blinks.
  pub fn is_focused(&self) -> bool {
    self.b.focused
  }

  /// Not disabled ([Ui::disabled]): it reads input, and is drawn so.
  pub fn is_enabled(&self) -> bool {
    !self.b.disabled
  }

  /// It has no text, nor an input method's composition: the prompt shows.
  pub fn is_empty(&self) -> bool {
    self.empty
  }

  /// Its input is marked invalid ([Ui::invalid]): drawn so, as the theme's edge in
  /// [FieldStyle::invalid]; the message is for what holds it to show (a form row), and
  /// assistive technology reads it.
  pub fn is_invalid(&self) -> bool {
    self.invalid
  }

  /// Shown while it is empty ([TextField::new]).
  pub fn prompt(&self) -> &str {
    self.prompt
  }

  /// One line, many ([TextField::axis]), a password ([Ui::secure_field]) or a search
  /// ([Ui::search_field]), whose look a style may tell apart.
  pub fn kind(&self) -> FieldKind {
    self.kind
  }

  /// Where text past the root goes, as SwiftUI's `TextField(axis:)`: down for many lines,
  /// sideways for one. The root lays out along it and scrolls along it
  /// (`Style::scroll(c.axis().into())`), keeping the caret in view.
  pub fn axis(&self) -> Axis {
    axis(self.kind)
  }

  /// Builds the editable text in `style`, once ([Ui::field_text]): wrapping at the root's width
  /// for many lines, one line otherwise; the prompt in the placeholder colour while empty. What
  /// is beside the text ([TextField::leading]) is drawn in its font in [FieldStyle::accessory].
  pub fn text(&mut self, ui: &mut Ui, style: &FieldStyle) {
    if std::mem::replace(&mut self.built, true) {
      return;
    }

    self.aside.set(Some(*style));
    let lines = if self.axis() == Axis::Vertical { TextLines::Wrap } else { TextLines::NoWrap };
    let style = FieldStyle { text: TextStyle { lines, ..style.text }, ..*style };
    ui.field_text(&self.b, self.prompt, &style, Style::new());
  }
}

/// A text field over the app's text, as SwiftUI's `TextField`: one line or many
/// ([TextField::axis]), its prompt shown while empty, drawn by the environment's [TextFieldStyle]
/// over [Ui::text_field_behavior]; [Ui::secure_field] and [Ui::search_field] are kinds of it.
#[derive(Debug)]
pub struct TextField<'a, 's> {
  text: &'a mut String,
  prompt: &'s str,
  kind: FieldKind,
  leading: Content<'s>,
  trailing: Content<'s>,
  suggestions: Option<&'s [Suggestion<'s, &'s str>]>,
}

impl<'a, 's> TextField<'a, 's> {
  pub fn new(text: &'a mut String, prompt: &'s str) -> Self {
    let (leading, trailing, kind) = (Content::None, Content::None, FieldKind::SingleLine);
    Self { text, prompt, kind, leading, trailing, suggestions: None }
  }

  /// A search field ([Ui::search_field]) to give what goes after its text, before its ⊗: how
  /// many it found, as Mail's.
  pub fn search(text: &'a mut String, prompt: &'s str) -> Self {
    Self { kind: FieldKind::Search, ..Self::new(text, prompt) }
  }

  /// What goes before the text inside the box, kept clear of it as AppKit's search field keeps
  /// its magnifier: a text (`$`), an [Icon] or a closure's controls; a click beside a control is
  /// the field's.
  pub fn leading(self, content: impl Into<Content<'s>>) -> Self {
    Self { leading: content.into(), ..self }
  }

  /// What goes after the text, as [TextField::leading] before it: a unit (`°C`), a button.
  pub fn trailing(self, content: impl Into<Content<'s>>) -> Self {
    Self { trailing: content.into(), ..self }
  }

  /// A list of `rows` under the field while the person types, as SwiftUI's
  /// `.textInputSuggestions`: the app gives the rows for the text it has; the first is
  /// highlighted, ↑ and ↓ move the highlight, Enter or Tab picks it, a click picks any, Escape
  /// closes the list ([Ui::suggestions_behavior]). Picking replaces the text with the row's
  /// completion, as one edit that undoes, and reports it `changed`. A single-line field's only:
  /// in one of many lines ↑ and ↓ move the caret, and it shows none.
  pub fn suggestions(self, rows: &'s [Suggestion<'s, &'s str>]) -> Self {
    Self { suggestions: Some(rows), ..self }
  }

  /// Where text past its width goes, as SwiftUI's `TextField(axis:)`: sideways on one line (the
  /// default), or down onto lines wrapped at its width ([Axis::Vertical]), Enter a line break;
  /// give its frame a height, it scrolls past it.
  pub fn axis(self, axis: Axis) -> Self {
    let kind = match axis {
      Axis::Horizontal => FieldKind::SingleLine,
      Axis::Vertical => FieldKind::MultiLine,
    };

    Self { kind, ..self }
  }

  /// Builds it under the id set for it, else its place: its behaviour, its name to assistive
  /// technology (the prompt when nothing else names it, as a browser names a field) and error
  /// ([Ui::invalid]), the style's body and the edit menu, which the values put for it reach.
  pub fn show(self, ui: &mut Ui) -> Response {
    let Self { text, prompt, kind, leading, trailing, suggestions } = self;
    let style = ui.environment_value::<&dyn TextFieldStyle>();
    ui.group(|ui| {
      let id = ui.take_id();
      let suggestions = suggestions.filter(|_| kind != FieldKind::MultiLine);
      let rows = suggestions.unwrap_or_default();
      let list = match suggestions {
        Some(rows) => ui.suggestions_behavior(id, rows.len()),
        None => SuggestionsBehavior::default(),
      };

      let picked = list.picked.and_then(|i| rows.get(i));
      if let Some(r) = picked {
        let now = ui.now;
        ui.state::<FieldState>(id).set(text, r.completion, now);
      }

      let mut b = match kind {
        FieldKind::Search => ui.search_behavior(id, text),
        _ => ui.text_field_behavior(id, text, kind),
      };

      let error = ui.environment_value::<Invalid>().0;
      if let Some(a) = ui.a11y_of(id) {
        let a = a.name_or(prompt);
        if let Some(e) = &error {
          a.invalid(e);
        }
      }

      let empty = ui.st.editor(id).is_none_or(|e| e.text().is_empty());
      let (aside, invalid) = (Cell::new(None), error.is_some());
      let config =
        TextFieldConfiguration { b, prompt, kind, empty, invalid, built: false, aside: &aside };
      let search = kind == FieldKind::Search;
      let sides = Sides { leading, trailing, search, clear: search && !empty && !b.disabled };
      let wrap = ui.st.tree.nodes.len();
      let root = wrap + sides.any() as usize;
      let body = |ui: &mut Ui| {
        let ui = ui.control_root(id, b.disabled, Cursor::Text).keymap(EDIT_KEYS);
        style.make_body(ui, config);
      };

      match sides.any() {
        // The box the style built fills one of its size, beside the text in it.
        true => {
          _ = ui.with_id(id.key("wrap")).allows_hit_testing(false).row(Style::new(), |ui| {
            body(ui);
            let style = aside.get().unwrap_or_else(|| FieldStyle::new(plain_text(ui, 0.85)));
            ui.aside(id, [wrap, root], sides, style, axis(kind));
          })
        }
        false => body(ui),
      }

      let n = ui.st.tree.nodes.get_mut(root).filter(|n| n.id == id);
      debug_assert!(
        n.as_ref().is_some_and(|n| n.style.scroll.contains(axis(kind))),
        "a text field style builds the field's root first, scrolling along its axis"
      );

      // A click focuses it, as Tab does.
      if let Some(n) = n {
        n.style.focus = match n.style.focus {
          Focus::Tab => Focus::Click,
          Focus::TabQuiet => Focus::Quiet,
          f => f,
        };
      }

      ui.edit_menu(&b);
      if suggestions.is_some() {
        ui.suggestion_list(&b, &list, rows);
      }

      b.changed |= picked.is_some();

      let (changed, submitted, cancelled, blurred) =
        (b.changed, b.submitted, b.cancelled, b.blurred);
      let r = ui.st.response(id);
      Response { hovered: b.hovered, changed, submitted, cancelled, blurred, ..r }
    })
  }
}

/// What goes beside a field's text: the app's, and a search's magnifier and ⊗.
struct Sides<'s> {
  leading: Content<'s>,
  trailing: Content<'s>,
  search: bool,
  /// The ⊗ shows: a search with text, enabled.
  clear: bool,
}

impl Sides<'_> {
  fn any(&self) -> bool {
    self.search || !self.leading.is_empty() || !self.trailing.is_empty()
  }
}

impl Ui<'_> {
  /// Puts `sides` beside the text of the field `id`, whose box the style built at node `root` in
  /// `wrap`: the wrapper takes its size, its text clipped short of their widths last
  /// frame, they float inside its padding in `fs`'s [FieldStyle::accessory].
  fn aside(&mut self, id: Id, [wrap, root]: [usize; 2], s: Sides, fs: FieldStyle, axis: Axis) {
    let ids = [id.key("leading"), id.key("trailing")];
    let shown = [s.search || !s.leading.is_empty(), s.clear || !s.trailing.is_empty()];
    let w = ids.map(|id| self.rect(id).map_or(0.0, |r| r.w));

    let nodes = &mut self.st.tree.nodes;
    let f = nodes[root].style;
    let fresh = Style::new();
    let (size, min, max) = (f.size, f.min, f.max);
    nodes[wrap].style = Style { size, min, max, ..nodes[wrap].style };

    let (min, max) = (fresh.min, fresh.max);
    let mut f = Style { size: [grow(); 2], min, max, ..f }.clip_content();
    let [top, right, bottom, left] = f.pad;
    for (i, side) in [(0, 3), (1, 1)] {
      if shown[i] {
        f.pad[side] += w[i] + GAP;
      }
    }

    nodes[root].style = f;

    // The box's opacity (a disabled style's) in their colour: it reaches no canvas.
    let a = fs.accessory;
    let style = fs.text.color(alpha(a, a[3] * f.opacity));
    let side = |v: f32| (v * style.font.size / 13.0).round();
    let cover = Style::new().w(grow()).h(grow()).clip();
    let cover = match axis {
      Axis::Vertical => cover.pads([top, right, bottom, left]).align(Align::Start, Align::Start),
      Axis::Horizontal => cover.pads([0.0, right, 0.0, left]).align(Align::Start, Align::Center),
    };

    let row = Style::new().gap(GAP).align(Align::Start, Align::Center);
    self.float(Float::parent().clip()).row(cover, |ui| {
      if shown[0] {
        ui.settle(ids[0]);
        ui.with_id(ids[0]).allows_hit_testing(false).row(row, |ui| {
          // System Settings' magnifier, its ink 13 wide.
          if s.search {
            let s = Style::new().w(px(side(GLASS))).h(px(side(GLASS)));
            ui.canvas(s, move |f, r| Icon::SEARCH.draw(f, r, style.color));
          }

          s.leading.build(ui, style);
        });
      }

      ui.el(Style::new().w(grow()));
      if shown[1] {
        ui.settle(ids[1]);
        ui.with_id(ids[1]).allows_hit_testing(false).row(row, |ui| {
          s.trailing.build(ui, style);
          if s.clear {
            let x = id.key("clear");
            ui.a11y(x, Role::Button).name(&t!("Clear"));
            let hot = ui.animate(x.key("hot"), ui.hovered(x) as u8 as f32, HOT);
            // The prompt's colour, the accessories' under the pointer.
            let mark = mix(fs.placeholder, fs.accessory, hot);
            let s = Style::new().w(px(side(MARK))).h(px(side(MARK))).cursor(Cursor::Pointer);
            ui.with_id(x).canvas(s, move |f, r| Icon::CLEAR.draw(f, r, mark));
          }
        });
      }
    });
  }
}

/// [TextFieldConfiguration::axis] of a field of `kind`.
fn axis(kind: FieldKind) -> Axis {
  match kind {
    FieldKind::MultiLine => Axis::Vertical,
    _ => Axis::Horizontal,
  }
}

/// The text alone in the text colour of the colour scheme, as SwiftUI's `.plain`: no box, the
/// prompt fainter, dimmed when disabled. The default under the shell's.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlainTextFieldStyle;

impl TextFieldStyle for PlainTextFieldStyle {
  fn make_body(&self, ui: &mut Ui<'_>, mut c: TextFieldConfiguration<'_>) {
    // macOS's label colours: 85% of black or white, its tertiary's 25%.
    let text = plain_text(ui, if c.is_enabled() { 0.85 } else { 0.25 });
    let style = FieldStyle::new(text).placeholder(plain_text(ui, 0.25).color);
    let axis = c.axis();
    let root = Style::new().w(grow()).scroll(Axes::from(axis));
    match axis {
      Axis::Vertical => ui.col(root.h(grow()), |ui| c.text(ui, &style)),
      Axis::Horizontal => ui.row(root.align(Align::Start, Align::Center), |ui| c.text(ui, &style)),
    };
  }
}

impl dyn TextFieldStyle {
  /// It is `S`, as `dyn Any::is`: what draws its own field (a token field) draws no box under
  /// [PlainTextFieldStyle].
  pub fn is<S: TextFieldStyle>(&self) -> bool {
    (self as &dyn Any).is::<S>()
  }
}

/// [PlainTextFieldStyle] where neither a container nor the window nor the shell put one.
impl EnvironmentValue for &'static dyn TextFieldStyle {
  fn default_value(_: &Ui) -> Self {
    &PlainTextFieldStyle
  }
}

impl Ui<'_> {
  /// A single-line [TextField] over `text`, `prompt` shown while it is empty, as SwiftUI's
  /// `TextField(prompt, text:)`.
  pub fn text_field(&mut self, text: &mut String, prompt: &str) -> Response {
    TextField::new(text, prompt).show(self)
  }

  /// A [TextField] for a password, as SwiftUI's `SecureField`: a dot per character, no input
  /// method, nothing copied.
  pub fn secure_field(&mut self, text: &mut String, prompt: &str) -> Response {
    TextField { kind: FieldKind::Secure, ..TextField::new(text, prompt) }.show(self)
  }

  /// A search field over `text` ([Ui::search_behavior]), as SwiftUI's `.searchable`: a
  /// single-line [TextField] its style draws as a search ([FieldKind::Search]), a magnifier
  /// before its text and, while it has text, a ⊗ after it (`id.key("clear")`) that clears it.
  pub fn search_field(&mut self, text: &mut String, prompt: &str) -> Response {
    TextField::search(text, prompt).show(self)
  }

  /// Draws the next text field, or every text field built in the next container, in `style`, as
  /// SwiftUI's `.textFieldStyle`: `ui.text_field_style(&PlainTextFieldStyle).text_field(..)`.
  pub fn text_field_style(&mut self, style: &'static dyn TextFieldStyle) -> &mut Self {
    self.environment(style)
  }
}

#[cfg(test)]
mod tests {
  use std::time::Duration;

  use super::*;
  use crate::app::App;
  use crate::keys::Key;
  use crate::scene::{Color, Size};
  use crate::text::Font;
  use crate::ui::{Id, UiState, px};
  use crate::{Harness, Modifiers, NamedKey};

  const REST: Color = [0.0, 0.0, 1.0, 1.0];
  const FOCUSED: Color = [0.0, 1.0, 0.0, 1.0];
  const OFF: Color = [1.0, 0.0, 0.0, 1.0];
  const SEARCH: Color = [1.0, 0.0, 1.0, 1.0];

  /// A block of the app's: blue, green focused, red when disabled, magenta for a search; it
  /// never sets focus, a pointer or keys.
  struct Block;

  impl TextFieldStyle for Block {
    fn make_body(&self, ui: &mut Ui<'_>, mut c: TextFieldConfiguration<'_>) {
      let fill = match (c.is_enabled(), c.is_focused(), c.kind()) {
        (false, ..) => OFF,
        (_, true, _) => FOCUSED,
        (.., FieldKind::Search) => SEARCH,
        _ => REST,
      };

      let s = Style::new().w(px(120.0)).h(px(30.0)).pad_xy(6.0, 4.0).bg(fill);
      let s = s.align(Align::Start, Align::Center).scroll(c.axis().into());
      let text = FieldStyle::new(TextStyle::new(Font::ui(13.0), [1.0; 4]));
      ui.row(s, |ui| c.text(ui, &text));
    }
  }

  #[derive(Default)]
  struct Blocks {
    text: String,
    off: bool,
    changes: usize,
  }

  impl App for Blocks {
    fn view(&mut self, ui: &mut Ui) {
      let ui = ui.text_field_style(&Block).disabled(self.off);
      self.changes += ui.id("f").text_field(&mut self.text, "Name").changed as usize;
    }
  }

  #[test]
  fn a_style_draws_over_the_behaviour() {
    let mut h = Harness::new(Blocks::default(), Size::new(200.0, 100.0), 1.0);
    let px = |h: &mut Harness<Blocks>| h.render().pixel(100.0, 25.0);
    let rgb = |c: Color| c.map(|v| (v * 255.0) as u8);
    assert_eq!(px(&mut h), rgb(REST));

    // The I-beam over it; a click focuses it, typing writes back.
    h.move_to(100.0, 15.0);
    assert_eq!(h.cursor(), Cursor::Text);
    h.click(100.0, 15.0);
    assert_eq!((h.focus_id(), px(&mut h)), (Some(Id::of("f")), rgb(FOCUSED)));
    h.type_text("hi");
    assert_eq!((h.app().text.as_str(), h.app().changes), ("hi", 1));
    h.frame();
    assert_eq!(h.text(Id::of("f").key("text")), Some("hi"));
    assert!(h.a11y().contains("text field \"Name\""), "{}", h.a11y());

    // Out, and back by Tab; the edit menu, drawn in the harness, whatever the style.
    h.click(150.0, 80.0);
    assert_eq!(h.focus_id(), None);
    h.key(NamedKey::Tab, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(Id::of("f")));
    h.right_click(100.0, 15.0);
    h.frame();
    h.frame();
    assert!(h.rect(Id::of("f").key("edit").key("menu")).is_some());
    h.key(NamedKey::Escape, Modifiers::empty());

    // Disabled: its own red, no I-beam, no focus, no typing.
    h.app_mut().off = true;
    h.redraw();
    assert_eq!(px(&mut h), rgb(OFF));
    assert_eq!(h.focus_id(), None);
    h.move_to(101.0, 15.0);
    assert_eq!(h.cursor(), Cursor::Arrow);
    h.click(100.0, 15.0);
    h.key(NamedKey::Tab, Modifiers::empty());
    h.key(Key::Char('x'), Modifiers::empty());
    assert_eq!((h.focus_id(), h.app().text.as_str()), (None, "hi"));
  }

  /// Fields in a container given the block style, and one after it.
  #[derive(Default)]
  struct Cascade {
    texts: [String; 3],
  }

  impl App for Cascade {
    fn view(&mut self, ui: &mut Ui) {
      let [a, b, c] = &mut self.texts;
      ui.text_field_style(&Block).col(Style::new(), |ui| {
        ui.id("a").text_field(a, "");
        ui.row(Style::new(), |ui| _ = ui.id("b").text_field(b, ""));
      });
      ui.id("c").text_field(c, "");
    }
  }

  #[test]
  fn a_containers_style_reaches_its_fields_only() {
    let h = Harness::new(Cascade::default(), Size::new(200.0, 200.0), 1.0);
    let side = |n: &str| h.rect(Id::of(n)).map(|r| (r.w, r.h)).unwrap();
    assert_eq!((side("a"), side("b")), ((120.0, 30.0), (120.0, 30.0)));
    assert_ne!(side("c"), (120.0, 30.0));
  }

  /// With no shell, plain: the text alone, no box, taking focus by a click under the I-beam.
  #[test]
  fn plain_is_the_default_without_the_shell() {
    let mut ui = Ui::new(UiState::default(), Size::new(100.0, 100.0), None, Duration::ZERO);
    let mut text = String::new();
    ui.id("f").text_field(&mut text, "Name");
    let n = ui.st.tree.nodes.iter().find(|n| n.id == Id::of("f")).unwrap();
    let s = n.style;
    assert_eq!((s.bg, s.border, s.scroll), ([0.0; 4], [0.0; 4], Axes::HORIZONTAL));
    assert_eq!((s.focus, s.cursor), (Focus::Click, Cursor::Text));
  }

  /// The shell's: the theme's box, a password's text kept from assistive technology.
  struct Shell(String);

  impl App for Shell {
    fn view(&mut self, ui: &mut Ui) {
      ui.id("f").secure_field(&mut self.0, "Password");
    }
  }

  #[test]
  fn the_shell_draws_a_rounded_border() {
    let h = Harness::new(Shell("secret".into()), Size::new(200.0, 100.0), 1.0);
    let s = h.rt.ui.last.get(Id::of("f")).unwrap().style;
    assert_eq!((s.border, s.scroll), ([1.0; 4], Axes::HORIZONTAL));
    assert_ne!(s.bg, [0.0; 4]);
    let a = h.a11y();
    assert!(a.contains("secure text field \"Password\"") && !a.contains("secret"), "{a}");
  }

  /// A field with a sign before its text and a unit after it, or a search, in the block style;
  /// `unit`: the unit is a button that counts its clicks, the search counts what it found.
  #[derive(Default)]
  struct Sided {
    text: String,
    search: bool,
    unit: bool,
    clicks: u32,
  }

  impl App for Sided {
    fn view(&mut self, ui: &mut Ui) {
      let Self { text, clicks, .. } = self;
      let ui = ui.text_field_style(&Block).id("f");
      match (self.search, self.unit) {
        (true, true) => _ = TextField::search(text, "Find").trailing("12 found").show(ui),
        (true, _) => _ = ui.search_field(text, "Find"),
        (_, false) => _ = TextField::new(text, "").leading("$").trailing("USD").show(ui),
        (_, true) => {
          let unit = |ui: &mut Ui, _: TextStyle| *clicks += ui.id("u").button("°C").clicked as u32;
          TextField::new(text, "").trailing(unit).show(ui);
        }
      }
    }
  }

  fn sided(app: Sided) -> Harness<Sided> {
    let mut h = Harness::new(app, Size::new(200.0, 100.0), 2.0);
    h.set_os(crate::Os::Mac);
    h.frame();
    h
  }

  /// The sign and the unit sit inside the box, past its padding; a long text scrolled to either
  /// end stays clear of them, its white nowhere over their columns.
  #[test]
  fn accessories_sit_inside_the_box_clear_of_the_text() {
    let mut h = sided(Sided { text: "moon ".repeat(20), ..Sided::default() });
    let f = Id::of("f");
    let (field, lead, trail) =
      (h.rect(f).unwrap(), h.rect(f.key("leading")).unwrap(), h.rect(f.key("trailing")).unwrap());
    assert!(lead.w > 0.0 && trail.w > lead.w, "{lead:?} {trail:?}");
    assert!(lead.x >= field.x + 6.0 && trail.x + trail.w <= field.x + field.w - 6.0, "{field:?}");
    assert!(lead.y > field.y && lead.y + lead.h < field.y + field.h, "{lead:?} in {field:?}");

    h.click_id(f);
    let white = |h: &mut Harness<Sided>, x0: f32, x1: f32| {
      let img = h.render();
      let (mut x, mut any) = (x0, false);
      while x < x1 {
        any |=
          (field.y as i32..(field.y + field.h) as i32).any(|y| img.pixel(x, y as f32) == [255; 4]);
        x += 0.5;
      }

      any
    };

    let len = h.app().text.len();
    for (key, at) in [(NamedKey::ArrowRight, len), (NamedKey::ArrowLeft, 0)] {
      h.key(key, Modifiers::META);
      h.frame();
      assert_eq!(h.editor(f).unwrap().sel().head, at);
      assert!(!white(&mut h, field.x, lead.x + lead.w + 2.0), "{key:?}: over the sign");
      assert!(!white(&mut h, trail.x - 2.0, field.x + field.w), "{key:?}: over the unit");
      assert!(white(&mut h, lead.x + lead.w + 8.0, trail.x - 8.0), "{key:?}: the text between");
    }
  }

  /// A button after the text is the button's; beside it, the field's: focus and the I-beam.
  #[test]
  fn a_button_beside_the_text_takes_its_own_clicks() {
    let mut h = sided(Sided { unit: true, ..Sided::default() });
    let (field, unit) = (h.rect(Id::of("f")).unwrap(), h.rect(Id::of("u")).unwrap());
    assert!(unit.x + unit.w <= field.x + field.w && unit.x > field.x + field.w / 2.0, "{unit:?}");
    h.click_id(Id::of("u"));
    assert_eq!(h.app().clicks, 1);
    assert_ne!(h.focus_id(), Some(Id::of("f")));

    let y = unit.y + unit.h / 2.0;
    h.move_to(unit.x - 2.0, y);
    assert_eq!(h.cursor(), Cursor::Text);
    h.click(unit.x - 2.0, y);
    assert_eq!((h.app().clicks, h.focus_id()), (1, Some(Id::of("f"))));
  }

  /// A style of the app's draws a search too, told it is one; the field puts its magnifier and,
  /// with text, the ⊗ that clears it, named to assistive technology.
  #[test]
  fn a_style_draws_a_search() {
    let mut h = sided(Sided { search: true, ..Sided::default() });
    let rgb = |c: Color| c.map(|v| (v * 255.0) as u8);
    assert_eq!(h.render().pixel(100.0, 25.0), rgb(SEARCH));
    let s = Id::of("f");
    let mag = h.rect(s.key("leading")).unwrap();
    assert_eq!((mag.x, mag.w), (6.0, 17.0));
    assert!(h.rect(s.key("clear")).is_none());

    h.click_id(s);
    h.type_text("moon");
    h.frame();
    let a = h.a11y();
    assert!(a.contains("text field \"Find\"") && a.contains("button \"Clear\""), "{a}");
    h.click_id(s.key("clear"));
    assert_eq!((h.app().text.as_str(), h.focus_id()), ("", Some(s)));
  }

  /// A search's count goes after its text, before the ⊗, inside the box.
  #[test]
  fn a_search_counts_before_its_clear_mark() {
    let mut h = sided(Sided { search: true, unit: true, ..Sided::default() });
    let s = Id::of("f");
    h.click_id(s);
    h.type_text("moon");
    h.frame();
    h.frame();

    let (field, count, clear) =
      (h.rect(s).unwrap(), h.rect(s.key("trailing")).unwrap(), h.rect(s.key("clear")).unwrap());
    // Past the magnifier, the ⊗ last in it, whatever the font's widths.
    let mag = h.rect(s.key("leading")).unwrap();
    assert!(count.x > mag.x + mag.w && clear.x > count.x, "{mag:?} {count:?} {clear:?}");
    assert!((count.x + count.w - (clear.x + clear.w)).abs() < 0.5, "{count:?} {clear:?}");
    assert!(clear.x + clear.w <= field.x + field.w, "{clear:?} in {field:?}");
    assert!(h.a11y().contains("\"12 found\""), "{}", h.a11y());
  }

  /// Named by its prompt, its sign and unit read as text beside it.
  #[test]
  fn accessories_read_as_text() {
    let h = sided(Sided::default());
    let a = h.a11y();
    assert!(a.contains("\"$\"") && a.contains("\"USD\""), "{a}");
  }

  /// The theme's frame read back, edged in its invalid colour while invalid ([Ui::invalid]): a
  /// look of the app's own that writes nothing of the theme's again.
  struct Edged;

  impl TextFieldStyle for Edged {
    fn make_body(&self, ui: &mut Ui<'_>, mut c: TextFieldConfiguration<'_>) {
      let f = ui.theme().field();
      let frame = match c.is_invalid() {
        true => f.get_frame().border(2.0, f.get_invalid()),
        false => f.get_frame(),
      };

      ui.row(frame.w(px(120.0)).scroll(c.axis().into()), |ui| c.text(ui, &f));
    }
  }

  /// Marked invalid by `.0`.
  struct EdgedField(Option<&'static str>);

  impl App for EdgedField {
    fn view(&mut self, ui: &mut Ui) {
      let ui = ui.text_field_style(&Edged).invalid(self.0);
      ui.id("f").text_field(&mut String::new(), "Name");
    }
  }

  /// A style sees the field invalid, and reads the theme's look to draw it; the field is read
  /// invalid with its message, or with none.
  #[test]
  fn a_style_sees_the_field_invalid() {
    for error in [None, Some(""), Some("Taken")] {
      let mut h = Harness::new(EdgedField(error), Size::new(200.0, 100.0), 1.0);
      h.frame();
      let r = h.rect(Id::of("f")).unwrap();
      let edge = h.render().pixel(r.x + 0.5, r.y + r.h / 2.0);
      assert_eq!(edge[0] > edge[2].saturating_add(100), error.is_some(), "{error:?}: {edge:?}");
      let read = match error {
        None => r#"text field "Name" value """#.to_owned(),
        Some("") => r#"text field "Name" value "" invalid"#.to_owned(),
        Some(e) => format!(r#"text field "Name" value "" invalid error {e:?}"#),
      };

      assert!(h.a11y().lines().any(|l| l.trim() == read), "{read}\n{}", h.a11y());
    }
  }
}
