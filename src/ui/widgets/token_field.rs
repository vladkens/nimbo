// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The token field drawn from the theme ([TokenField]), as AppKit's `NSTokenField` and Mail's To
//! field: the app's tokens as rounded chips inside the theme's text field box (none under
//! [PlainTextFieldStyle](crate::ui::PlainTextFieldStyle)), wrapping onto more
//! lines as the field grows, the text typed after the last one, a list of suggestions under it;
//! over [Ui::token_field_behavior] and [Ui::suggestions_behavior].
//!
//! ```ignore
//! let rows: Vec<_> = self.matches().map(|p| Suggestion::new(p.clone(), &p.name).subtitle(&p.email)).collect();
//! TokenField::new(&mut self.to, &mut self.draft, "To", |p: &Person| p.name.clone())
//!   .tokenize(Person::parse)
//!   .suggestions(&rows)
//!   .show(ui.id("to"));
//! ```

use std::ops::Range;

use super::field::field_frame;
use crate::keys::EDIT_KEYS;
use crate::scene::{alpha, mix};
use crate::ui::{
  Align, Axes, Cursor, PlainTextFieldStyle, Response, Role, State, Style, Suggestion,
  TextFieldStyle, Theme, TokenFieldBehavior, Ui, grow, px,
};

/// Between two chips, and between a chip and the text.
const GAP: f32 = 4.0;
/// Between two lines of chips; the box's padding around them.
const LINE_GAP: f32 = 4.0;
const PAD: [f32; 4] = [2.0, 4.0, 2.0, 4.0];
/// A chip's text from its ends.
const CHIP_PAD: f32 = 8.0;
/// The least room for the text after the last chip on its line: less, and it starts a line.
const INPUT: f32 = 40.0;

/// The app's function from a piece of text typed to a token ([TokenField::tokenize]).
type Tokenize<'s, T> = Box<dyn Fn(&str) -> Option<T> + 's>;

/// A text field of tokens, as AppKit's `NSTokenField` and SwiftUI's
/// `.searchable(text:tokens:token:)`: the app's `tokens` drawn as rounded chips, each one's text
/// from `token` (NSTokenField's `displayStringForRepresentedObject`), before the `text` typed
/// after them, `prompt` shown while both are empty; in the theme's field box (none under
/// [PlainTextFieldStyle](crate::ui::PlainTextFieldStyle), as NSTokenField's `isBordered`), its
/// chips wrapping onto more lines and the field growing with them. A click selects a chip; the keys
/// and commits are [Ui::token_field_behavior]'s. Named by its prompt for assistive technology
/// unless something else names it ([Ui::a11y_label]), each chip a button named by its text.
pub struct TokenField<'a, 's, T> {
  tokens: &'a mut Vec<T>,
  text: &'a mut String,
  prompt: &'s str,
  token: Box<dyn Fn(&T) -> String + 's>,
  tokenize: Tokenize<'s, T>,
  suggestions: &'s [Suggestion<'s, T>],
}

impl<'a, 's, T: Clone> TokenField<'a, 's, T> {
  pub fn new(
    tokens: &'a mut Vec<T>,
    text: &'a mut String,
    prompt: &'s str,
    token: impl Fn(&T) -> String + 's,
  ) -> Self {
    let token = Box::new(token);
    let tokenize = Box::new(|_: &str| None);
    Self { tokens, text, prompt, token, tokenize, suggestions: &[] }
  }

  /// Turns a piece of the text typed into a token, or turns it down (`None`, the text stays
  /// typed), as NSTokenField's `representedObjectForEditingString`: the text up to a comma or a
  /// semicolon, each piece pasted, the text at Enter or when the field loses the focus. Without
  /// it, as SwiftUI's search tokens, only a suggestion picked makes a token.
  pub fn tokenize(self, tokenize: impl Fn(&str) -> Option<T> + 's) -> Self {
    Self { tokenize: Box::new(tokenize), ..self }
  }

  /// A list of `rows` under the field while the person types ([Ui::suggestions_behavior]), as
  /// SwiftUI's `.searchSuggestions` with `.searchCompletion(token)`: picking one adds its token
  /// and clears the text.
  pub fn suggestions(self, rows: &'s [Suggestion<'s, T>]) -> Self {
    Self { suggestions: rows, ..self }
  }

  /// Builds it under the id set for it, else its place; `changed` when its tokens or its text
  /// changed, `submitted` on Enter with no text to commit.
  pub fn show(self, ui: &mut Ui) -> Response {
    let Self { tokens, text, prompt, token, tokenize, suggestions } = self;
    ui.group(|ui| {
      let id = ui.take_id();
      let list = ui.suggestions_behavior(id, suggestions.len());
      let picked = list.picked.and_then(|i| suggestions.get(i)).is_some();
      if let Some(r) = list.picked.and_then(|i| suggestions.get(i)) {
        tokens.push(r.completion().clone());
        text.clear();
      }

      let tb = ui.token_field_behavior(id, tokens, text, &*tokenize);
      if let Some(a) = ui.a11y_of(id) {
        a.name_or(prompt);
      }

      let labels: Vec<String> = tokens.iter().map(token).collect();
      let prompt = if tokens.is_empty() { prompt } else { "" };
      build(ui, &tb, &labels, text, prompt);
      let b = tb.field;
      ui.edit_menu(&b);
      ui.suggestion_list(&b, &list, suggestions);

      let (submitted, cancelled, blurred) = (b.submitted, b.cancelled, b.blurred);
      let (hovered, focused, changed) = (b.hovered, b.focused, tb.changed || picked);
      Response {
        id,
        hovered,
        focused,
        changed,
        submitted,
        cancelled,
        blurred,
        ..Response::default()
      }
    })
  }
}

/// The token field over `tb`: the theme's field box, `labels` as chips in lines as wide as the
/// box was last frame, the text after them, `prompt` while it is empty.
fn build(ui: &mut Ui, tb: &TokenFieldBehavior, labels: &[String], text: &str, prompt: &str) {
  let (t, b) = (ui.theme(), tb.field);
  let plain = ui.environment_value::<&dyn TextFieldStyle>().is::<PlainTextFieldStyle>();
  let fs = t.field();
  let pad = if plain { [PAD[0], 0.0, PAD[2], 0.0] } else { PAD };
  let label = t.label();
  let chip_h = chip_h(ui, &t);
  let inner = ui.rect(b.id).map(|r| (r.w - pad[1] - pad[3]).max(0.0));
  // Fitted to its width: built again before it is painted when that changed.
  ui.settle(b.id);
  let widths: Vec<f32> = labels.iter().map(|l| ui.measure(l, label) + 2.0 * CHIP_PAD).collect();
  let typed = if text.is_empty() { prompt } else { text };
  let input = (ui.measure(typed, label) + GAP).max(INPUT);
  let lines = lines(&widths, input, inner);

  let frame = match plain {
    true if b.disabled => Style::new().w(grow()).opacity(t.disabled),
    true => Style::new().w(grow()),
    false => field_frame(ui, &fs, b.focused, !b.disabled),
  };

  let root = Style { pad, ..frame }.gap(LINE_GAP).align(Align::Start, Align::Start);
  // The text where a text field's starts, when it starts a line; at the edge without a box.
  let lead = if plain { 0.0 } else { (fs.get_frame().pad[3] - pad[3]).max(0.0) };
  let line = Style::new().w(grow()).h(px(chip_h)).gap(GAP).align(Align::Start, Align::Center);
  ui.with_id(b.id).keymap(EDIT_KEYS).col(b.style(root), |ui| {
    for (k, range) in lines.iter().enumerate() {
      let last = k + 1 == lines.len();
      ui.row(line, |ui| {
        for i in range.clone() {
          chip(ui, &t, tb, i, &labels[i], inner);
        }

        if last {
          let lead = if range.is_empty() { lead } else { 0.0 };
          let s = Style::new().w(grow()).min_w(input.min(inner.unwrap_or(input))).h(px(chip_h));
          let s = s.pads([0.0, 0.0, 0.0, lead]).align(Align::Start, Align::Center);
          ui.row(s.scroll(Axes::HORIZONTAL), |ui| ui.field_text(&b, prompt, &fs, Style::new()));
        }
      });
    }
  });
}

/// Token `i`'s chip, showing `label` cut to `inner` at most: a pill tinted with the accent, more
/// under the pointer, filled with it while selected; the pointing hand on it while enabled.
fn chip(
  ui: &mut Ui,
  t: &Theme,
  tb: &TokenFieldBehavior,
  i: usize,
  label: &str,
  inner: Option<f32>,
) {
  let (id, b) = (tb.token_id(i), tb.field);
  let selected = tb.selected == Some(i);
  ui.a11y(id, Role::Button).name(label).state(State::Selected, selected);
  let hovered = !b.disabled && ui.hovered(id);
  let (hot, on) = (ui.hot(id, hovered), ui.hot(id.key("selected"), selected));
  let tint = if t.scheme().is_dark() { [0.28, 0.4] } else { [0.16, 0.26] };
  let rest = alpha(t.accent(), tint[0] + (tint[1] - tint[0]) * hot);
  let (fill, ink) = (mix(rest, t.accent(), on), mix(t.text(), t.on_accent(), on));

  let chip_h = chip_h(ui, t);
  let s = Style::new().h(px(chip_h)).pad_xy(CHIP_PAD, 0.0).radius(chip_h / 2.0).bg(fill);
  let s = s.max_w(inner.unwrap_or(f32::INFINITY)).align(Align::Start, Align::Center);
  let s = if b.disabled { s } else { s.cursor(Cursor::Pointer) };
  ui.with_id(id).row(s, |ui| ui.text(label, t.label().color(ink)));
}

/// A chip's height: one line of them makes the box as high as a text field's, the theme's
/// control height or its text's line in its padding (Segoe UI's is higher).
fn chip_h(ui: &mut Ui, t: &Theme) -> f32 {
  let f = t.field();
  let pad = f.get_frame().pad;
  let line = ui.measure_wrapped("Ag", f.get_text(), f32::INFINITY).h + pad[0] + pad[2];
  t.sizes().control_h().max(line) - PAD[0] - PAD[2]
}

/// The chips of `widths` in lines `inner` wide, then the text, which takes at least `input`: the
/// chips of each line; the last line's are before the text, an empty one when the text starts a
/// line. Unknown `inner` (not laid out yet): one line.
fn lines(widths: &[f32], input: f32, inner: Option<f32>) -> Vec<Range<usize>> {
  let inner = inner.unwrap_or(f32::INFINITY);
  let (mut out, mut start, mut x) = (Vec::new(), 0, 0.0);
  for (i, &w) in widths.iter().enumerate() {
    let w = w.min(inner);
    if i > start && x + GAP + w > inner {
      out.push(start..i);
      (start, x) = (i, 0.0);
    }

    x += if i > start { GAP + w } else { w };
  }

  let n = widths.len();
  if n > start && x + GAP + input.min(inner) > inner {
    out.push(start..n);
    start = n;
  }

  out.push(start..n);
  out
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::a11y::Role;
  use crate::app::App;
  use crate::scene::{Rect, Size};
  use crate::ui::{Id, Theme};
  use crate::{Harness, Modifiers, NamedKey};

  const NONE: Modifiers = Modifiers::empty();
  const MAC_CMD: Modifiers = crate::Os::Mac.cmd();

  #[test]
  fn chips_wrap_and_the_text_takes_its_room() {
    // The lines as (first, end) pairs.
    let lines = |w: &[f32], input: f32, inner: Option<f32>| -> Vec<(usize, usize)> {
      lines(w, input, inner).into_iter().map(|r| (r.start, r.end)).collect()
    };
    assert_eq!(lines(&[], 40.0, Some(100.0)), [(0, 0)]);
    assert_eq!(lines(&[30.0, 30.0], 30.0, Some(100.0)), [(0, 2)]);
    // 30 + 4 + 30 + 4 + 40 > 100: the text starts a line.
    assert_eq!(lines(&[30.0, 30.0], 40.0, Some(100.0)), [(0, 2), (2, 2)]);
    assert_eq!(lines(&[60.0, 60.0, 20.0], 10.0, Some(100.0)), [(0, 1), (1, 3)]);
    // Wider than the box: alone on its line, cut.
    assert_eq!(lines(&[300.0, 20.0], 10.0, Some(100.0)), [(0, 1), (1, 2)]);
    assert_eq!(lines(&[60.0, 60.0], 40.0, None), [(0, 2)]);
  }

  /// The address in `s`, alone or in `<…>`; none without an `@`.
  fn address(s: &str) -> Option<String> {
    let s = s.trim();
    let inner = s.rsplit_once('<').and_then(|(_, r)| r.strip_suffix('>')).unwrap_or(s);
    inner.contains('@').then(|| inner.trim().to_owned())
  }

  /// A token field of addresses `w` wide, with suggestions of the people whose address starts
  /// with the text when `people`, and a text field under it.
  #[derive(Default)]
  struct To {
    to: Vec<String>,
    text: String,
    w: f32,
    people: bool,
    off: bool,
    plain: bool,
    changes: u32,
    submits: u32,
  }

  const PEOPLE: [(&str, &str); 3] =
    [("Ada", "ada@x.com"), ("Alan", "alan@x.com"), ("Grace", "grace@x.com")];

  impl App for To {
    fn view(&mut self, ui: &mut Ui) {
      let typed = self.text.trim().to_owned();
      let found =
        PEOPLE.iter().filter(|p| self.people && !typed.is_empty() && p.1.starts_with(&typed));
      let rows: Vec<_> =
        found.map(|&(name, a)| Suggestion::new(a.to_owned(), name).subtitle(a)).collect();
      let w = if self.w > 0.0 { self.w } else { 240.0 };
      let field = TokenField::new(&mut self.to, &mut self.text, "To", |a: &String| a.clone());
      let field = field.tokenize(address).suggestions(&rows);
      let ui = ui.disabled(self.off).frame(px(w), None).id("to");
      let r = match self.plain {
        true => field.show(ui.text_field_style(&PlainTextFieldStyle)),
        false => field.show(ui),
      };

      (self.changes, self.submits) =
        (self.changes + r.changed as u32, self.submits + r.submitted as u32);
      ui.id("plain").text_field(&mut String::new(), "");
    }
  }

  fn to(to: &[&str]) -> Harness<To> {
    let app = To { to: to.iter().map(|s| s.to_string()).collect(), ..To::default() };
    let mut h = Harness::new(app, Size::new(400.0, 300.0), 2.0);
    h.set_os(crate::Os::Mac);
    h.frame();
    h
  }

  fn tokens(h: &Harness<To>) -> Vec<&str> {
    h.app().to.iter().map(String::as_str).collect()
  }

  /// Id of chip `i` in field "to".
  fn chip(i: usize) -> Id {
    Id::of("to").key(("token", i))
  }

  /// A comma, a semicolon or Enter commits the text; Enter with none goes on, submitted.
  #[test]
  fn separators_and_enter_commit_the_text() {
    let mut h = to(&[]);
    h.click_id(Id::of("to"));
    h.type_text("a@x.com,");
    assert_eq!((tokens(&h), h.app().text.as_str()), (vec!["a@x.com"], ""));
    h.type_text(" b@y.com;");
    h.type_text("c@z.com");
    assert_eq!(tokens(&h), ["a@x.com", "b@y.com"]);

    assert!(h.key(NamedKey::Enter, NONE), "used: no submit");
    assert_eq!((tokens(&h).len(), h.app().text.as_str(), h.app().submits), (3, "", 0));
    h.key(NamedKey::Enter, NONE);
    assert_eq!((tokens(&h).len(), h.app().submits), (3, 1));
    assert!(h.app().changes >= 3);
    assert_eq!(h.focus_id(), Some(Id::of("to")));
  }

  /// Text the app's function turns down stays as it was typed.
  #[test]
  fn text_turned_down_stays_typed() {
    let mut h = to(&[]);
    h.click_id(Id::of("to"));
    h.type_text("junk,");
    h.key(NamedKey::Enter, NONE);
    assert_eq!((tokens(&h).len(), h.app().text.as_str(), h.app().submits), (0, "junk,", 1));
  }

  /// A paste of several makes a token of each, the last too.
  #[test]
  fn a_paste_makes_several_tokens() {
    let mut h = to(&[]);
    h.rt.clipboard().write("a@x.com, B <b@y.com>".into());
    h.click_id(Id::of("to"));
    h.key('v', MAC_CMD);
    h.frame();
    assert_eq!((tokens(&h), h.app().text.as_str()), (vec!["a@x.com", "b@y.com"], ""));
  }

  /// A paste from the edit menu makes tokens as the keys' does.
  #[test]
  fn the_edit_menu_paste_makes_tokens() {
    let mut h = to(&[]);
    h.rt.clipboard().write("a@x.com, b@y.com".into());
    let r = h.rect(Id::of("to")).unwrap();
    h.right_click(r.x + r.w - 10.0, r.y + r.h / 2.0);
    h.frame();
    h.frame();
    h.click_menu_item("Paste");
    h.frame();
    h.frame();
    assert_eq!((tokens(&h), h.app().text.as_str()), (vec!["a@x.com", "b@y.com"], ""));
  }

  /// A paste over a longer selection commits; an undo of a cut commits nothing.
  #[test]
  fn a_paste_over_text_commits_and_an_undo_does_not() {
    let mut h = to(&[]);
    h.click_id(Id::of("to"));
    for c in "junk, b@y.com".chars() {
      h.type_text(&c.to_string());
    }

    h.key('a', MAC_CMD);
    h.key('x', MAC_CMD);
    h.key('z', MAC_CMD);
    h.frame();
    assert_eq!((tokens(&h).len(), h.app().text.as_str()), (0, "junk, b@y.com"));

    h.rt.clipboard().write("a@x.com, c@z.com".into());
    h.key('a', MAC_CMD);
    h.key('v', MAC_CMD);
    h.frame();
    assert_eq!((tokens(&h), h.app().text.as_str()), (vec!["a@x.com", "c@z.com"], ""));
  }

  /// A paste without a separator into text with one commits nothing: the address goes on.
  #[test]
  fn a_paste_of_a_piece_commits_nothing() {
    let mut h = to(&[]);
    h.click_id(Id::of("to"));
    for c in "junk, ".chars() {
      h.type_text(&c.to_string());
    }

    h.rt.clipboard().write("b@y.c".into());
    h.key('v', MAC_CMD);
    h.frame();
    assert_eq!((tokens(&h).len(), h.app().text.as_str()), (0, "junk, b@y.c"));
  }

  /// Deleting in text with a comma commits nothing: only typing or a paste does.
  #[test]
  fn a_deletion_commits_nothing() {
    let mut h = to(&[]);
    h.click_id(Id::of("to"));
    for c in "junk, b@y.com".chars() {
      h.type_text(&c.to_string());
    }

    h.frame();
    assert_eq!((tokens(&h).len(), h.app().text.as_str()), (0, "junk, b@y.com"));
    h.key(NamedKey::Backspace, NONE);
    h.frame();
    assert_eq!((tokens(&h).len(), h.app().text.as_str()), (0, "junk, b@y.co"));
  }

  /// Leaving the field commits what was typed.
  #[test]
  fn blurring_commits_the_text() {
    let mut h = to(&["a@x.com"]);
    h.click_id(Id::of("to"));
    h.type_text("d@w.com");
    h.click(390.0, 290.0);
    h.frame();
    assert_eq!((tokens(&h), h.app().text.as_str()), (vec!["a@x.com", "d@w.com"], ""));
  }

  /// Backspace in an empty field selects the last token, then deletes it; ← and → move the
  /// selection, → past the last back to the text; Delete removes a selected one; Escape drops it.
  #[test]
  fn backspace_and_the_arrows_select_tokens() {
    let mut h = to(&["a@x.com", "b@y.com", "c@z.com"]);
    let selected = |h: &Harness<To>, i: usize| {
      let line = format!("button \"{}\" selected", h.app().to[i]);
      h.a11y().lines().any(|l| l.trim() == line)
    };
    h.click_id(Id::of("to"));
    h.key(NamedKey::Backspace, NONE);
    h.frame();
    assert!(selected(&h, 2) && tokens(&h).len() == 3, "{}", h.a11y());
    h.key(NamedKey::ArrowLeft, NONE);
    h.frame();
    assert!(selected(&h, 1));
    h.key(NamedKey::Backspace, NONE);
    assert_eq!(tokens(&h), ["a@x.com", "c@z.com"]);

    // ← at the text's start selects the last; → past it is the text again.
    h.key(NamedKey::ArrowLeft, NONE);
    h.key(NamedKey::ArrowLeft, NONE);
    h.frame();
    assert!(selected(&h, 0));
    h.key(NamedKey::ArrowRight, NONE);
    h.key(NamedKey::ArrowRight, NONE);
    h.frame();
    assert!(!selected(&h, 0) && !selected(&h, 1));

    h.key(NamedKey::Backspace, NONE);
    h.key(NamedKey::Escape, NONE);
    h.frame();
    assert!(!selected(&h, 1));
    h.key(NamedKey::Backspace, NONE);
    h.key(NamedKey::Delete, NONE);
    assert_eq!(tokens(&h), ["a@x.com"]);

    // Typing drops the selection and types.
    h.key(NamedKey::Backspace, NONE);
    h.type_text("x");
    assert_eq!((tokens(&h).len(), h.app().text.as_str()), (1, "x"));
  }

  /// A click on a chip selects it and focuses the field, under the pointing hand; one on the
  /// field's text drops it.
  #[test]
  fn a_click_selects_a_chip() {
    let mut h = to(&["a@x.com", "b@y.com"]);
    let r = h.rect(chip(0)).unwrap();
    h.move_to(r.x + 4.0, r.y + r.h / 2.0);
    assert_eq!(h.cursor(), Cursor::Pointer);
    h.click_id(chip(0));
    h.frame();
    assert_eq!(h.focus_id(), Some(Id::of("to")));
    assert!(h.a11y().contains("button \"a@x.com\" selected"), "{}", h.a11y());
    h.key(NamedKey::Delete, NONE);
    assert_eq!(tokens(&h), ["b@y.com"]);

    h.click_id(chip(0));
    let f = h.rect(Id::of("to")).unwrap();
    h.click(f.x + f.w - 10.0, f.y + f.h / 2.0);
    h.frame();
    assert!(!h.a11y().contains("selected"), "{}", h.a11y());
    h.move_to(f.x + f.w - 10.0, f.y + f.h / 2.0);
    assert_eq!(h.cursor(), Cursor::Text);
  }

  /// Chips wrap onto more lines in a narrow field, which grows; on one line it is as high as a
  /// text field.
  #[test]
  fn chips_wrap_and_the_field_grows() {
    // At 1x and 1.5x too, where a half point is part of a pixel.
    for scale in [2.0, 1.0, 1.5] {
      let mut h = to(&["ada@example.com"]);
      h.rt.resize(Size::new(400.0, 300.0), scale);
      h.frame();
      let one = h.rect(Id::of("to")).unwrap().h;
      assert_eq!(one, h.rect(Id::of("plain")).unwrap().h, "{scale}x: a text field's");

      h.app_mut().to.extend(["grace@example.com".into(), "linus@example.com".into()]);
      h.frame();
      let (a, c) = (h.rect(chip(0)).unwrap(), h.rect(chip(2)).unwrap());
      let field = h.rect(Id::of("to")).unwrap();
      assert!(c.y > a.y && field.h > one, "{scale}x: {a:?} {c:?} {field:?}");
      for i in 0..3 {
        let r = h.rect(chip(i)).unwrap();
        assert!(r.x >= field.x && r.x + r.w <= field.x + field.w, "{i}: {r:?} in {field:?}");
      }
    }
  }

  /// Under the plain text field style, no box: the chips start where the field does, and its
  /// edge is the window's ground.
  #[test]
  fn a_plain_field_has_no_box() {
    let mut h = to(&["a@x.com"]);
    let boxed = (h.rect(chip(0)).unwrap().x, h.rect(Id::of("to")).unwrap());
    let edge = |h: &mut Harness<To>, f: Rect| h.render().pixel(f.x + f.w / 2.0, f.y);
    let ground = h.render().pixel(1.0, 1.0);
    assert!(boxed.0 > boxed.1.x && edge(&mut h, boxed.1) != ground, "{boxed:?}");

    h.app_mut().plain = true;
    h.frame();
    let f = h.rect(Id::of("to")).unwrap();
    assert_eq!(h.rect(chip(0)).unwrap().x, f.x);
    assert_eq!(edge(&mut h, f), ground);
  }

  /// Named by its prompt, each chip a button named by its text.
  #[test]
  fn the_field_and_its_tokens_are_named() {
    let h = to(&["a@x.com", "b@y.com"]);
    let a = h.a11y();
    assert!(a.contains("text field \"To\""), "{a}");
    assert!(a.contains("button \"a@x.com\"") && a.contains("button \"b@y.com\""), "{a}");
  }

  /// A selected chip is filled with the accent; at rest, a tint of it.
  #[test]
  fn a_selected_chip_fills_with_the_accent() {
    let mut h = to(&["a@x.com", "b@y.com"]);
    h.click_id(chip(1));
    h.wait(std::time::Duration::from_millis(300));
    let t = Theme::system(h.rt.ui.appearance());
    let img = h.render();
    let at = |i: usize| {
      let r = h.rect(chip(i)).unwrap();
      img.pixel(r.x + 3.0, r.y + r.h / 2.0)
    };
    let accent = t.accent().map(|v| (v * 255.0).round() as u8);
    let near = |a: [u8; 4], b: [u8; 4]| (0..3).all(|i| a[i].abs_diff(b[i]) <= 3);
    assert!(near(at(1), accent), "{:?} not {accent:?}", at(1));
    assert!(!near(at(0), accent) && at(0)[2] > at(0)[0], "a tint: {:?}", at(0));
  }

  /// Disabled: no hand on a chip, no selection, no typing.
  #[test]
  fn a_disabled_field_takes_nothing() {
    let mut h = to(&["a@x.com"]);
    h.app_mut().off = true;
    h.frame();
    let r = h.rect(chip(0)).unwrap();
    h.move_to(r.x + 4.0, r.y + r.h / 2.0);
    assert_ne!(h.cursor(), Cursor::Pointer);
    h.click_id(chip(0));
    h.key(NamedKey::Backspace, NONE);
    assert_eq!((h.focus_id(), tokens(&h)), (None, vec!["a@x.com"]));
  }

  /// Picking a suggestion adds its token and clears the text: Enter, Tab or a click; ↓ moves
  /// the highlight; the field keeps the focus.
  #[test]
  fn a_suggestion_picked_is_a_token() {
    let mut h = to(&[]);
    h.app_mut().people = true;
    let list = Id::of("to").key("suggestions");
    h.click_id(Id::of("to"));
    h.type_text("a");
    h.frame();
    assert!(h.rect(list).is_some(), "open as typed");
    h.key(NamedKey::ArrowDown, NONE);
    h.key(NamedKey::Enter, NONE);
    h.frame();
    assert_eq!((tokens(&h), h.app().text.as_str(), h.app().submits), (vec!["alan@x.com"], "", 0));
    assert!(h.rect(list).is_none());

    h.type_text("g");
    h.frame();
    assert!(h.key(NamedKey::Tab, NONE));
    h.frame();
    assert_eq!((tokens(&h).len(), h.focus_id()), (2, Some(Id::of("to"))));

    h.type_text("ad");
    h.frame();
    h.frame();
    let row = h.find(Role::Row, "Ada").expect("a row named by its title");
    h.click_id(row.id);
    h.frame();
    assert_eq!(
      (tokens(&h), h.focus_id()),
      (vec!["alan@x.com", "grace@x.com", "ada@x.com"], Some(Id::of("to")))
    );
  }

  /// Two fields unnamed, as apps write them, one with its suggestions open: every element has
  /// an id of its own (the harness panics on a duplicate).
  #[test]
  fn unnamed_fields_have_ids_of_their_own() {
    #[derive(Default)]
    struct Two([Vec<String>; 2], [String; 2]);
    impl App for Two {
      fn view(&mut self, ui: &mut Ui) {
        let rows = [Suggestion::new("a@x.com".to_owned(), "A")];
        for (to, text) in self.0.iter_mut().zip(&mut self.1) {
          TokenField::new(to, text, "To", |a: &String| a.clone()).suggestions(&rows).show(ui);
          ui.text_field(&mut String::new(), "");
        }
      }
    }

    let mut h = Harness::new(Two::default(), Size::new(300.0, 300.0), 2.0);
    h.app_mut().0[0].push("b@y.com".into());
    h.frame();
    let field = h.find(Role::TextField, "To").unwrap();
    h.click_id(field.id);
    h.type_text("a");
    h.frame();
    h.key(NamedKey::Enter, NONE);
    h.frame();
    assert_eq!(h.app().0[0], ["b@y.com", "a@x.com"]);
  }
}
