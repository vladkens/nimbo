// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A list of suggestions under a text field as the person types, as SwiftUI's
//! `.textInputSuggestions` and NSTokenField's completions: its keys and pointer
//! ([Ui::suggestions_behavior], before the field's behaviour) and the list drawn in the
//! environment's [MenuStyle] ([Ui::suggestion_list], after it); [crate::TextField::suggestions]
//! and the token field's are over them.
//!
//! ```ignore
//! let rows: Vec<_> = self.people(&self.to).map(|p| Suggestion::new(p.email, p.name)).collect();
//! TextField::new(&mut self.to, "To").suggestions(&rows).show(ui);
//! ```
//!
//! The list opens when the person edits the field's text and the app gives rows for it, the
//! first one highlighted; ↑ and ↓ move the highlight (↓ opens a closed list), Enter or Tab picks
//! the highlighted row, a click picks any, Escape closes it before any binding (a dialog's), and
//! the field keeps the focus throughout. Picking closes it until the next edit, as does the field
//! losing the focus or the window its own. While an input method composes, Enter and Escape are
//! the input method's.

use super::field::FieldState;
use super::menu::{EDGE, MENU_Z};
use crate::NamedKey;
use crate::app::MouseButton;
use crate::keys::{Command, Extent, Key, Move};
use crate::scene::Point;
use crate::ui::{
  Behavior, Enabled, FieldBehavior, Float, Id, MenuItemConfiguration, MenuStyle, Role, State,
  Style, Ui, UnitPoint, grow, px,
};

/// The room between the field and the list.
const GAP: f32 = 4.0;
/// Below this room under the field the list opens above it, when there is more room there.
const LEAST: f32 = 80.0;

/// A row of suggestions: its `title` and, under it, its [Suggestion::subtitle], with what picking
/// it gives the field, as SwiftUI's `Text(title).textInputCompletion(completion)`: a text field's
/// new text, or a token field's token. `const`, as a [crate::Tag].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Suggestion<'s, C> {
  pub(crate) completion: C,
  pub(crate) title: &'s str,
  pub(crate) subtitle: &'s str,
}

impl<'s, C> Suggestion<'s, C> {
  /// A row showing `title`, picked as `completion`, in [crate::Tag::new]'s order: the value,
  /// then the label.
  pub const fn new(completion: C, title: &'s str) -> Self {
    Self { completion, title, subtitle: "" }
  }

  /// A second line under the title, in secondary text: a person's address under their name.
  pub fn subtitle(mut self, subtitle: &'s str) -> Self {
    self.subtitle = subtitle;
    self
  }

  /// What picking it gives the field.
  pub fn completion(&self) -> &C {
    &self.completion
  }
}

/// What a list of suggestions got this frame ([Ui::suggestions_behavior]), read before its
/// field's behaviour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct SuggestionsBehavior {
  /// The list's: `field.key("suggestions")`.
  pub id: Id,
  /// It shows, its rows taking the keys.
  pub open: bool,
  /// The row Enter or Tab picks.
  pub highlighted: Option<usize>,
  /// Picked this frame: by Enter, Tab or a click. The list closes until the next edit.
  pub picked: Option<usize>,
}

impl SuggestionsBehavior {
  /// The id of row `i`.
  pub fn row_id(&self, i: usize) -> Id {
    self.id.key(("row", i))
  }
}

/// A list between frames, under its id.
#[derive(Default)]
struct Open {
  /// Opened by an edit, not closed since.
  open: bool,
  cur: usize,
  /// The row under the pointer last frame: moving onto another one highlights it.
  over: Option<usize>,
  /// Where the pointer rested when the list opened or keys moved the highlight: the row under
  /// it takes the highlight only once it moves.
  rest: Option<Option<Point>>,
}

impl Ui<'_> {
  /// The input of field `field`'s list of `count` suggestions (see the module's docs), before
  /// the field's behaviour: a press on the list leaves the field focused; while it shows, the
  /// pointer moving onto a row highlights it, ↑ and ↓ move the highlight, Enter, Tab or a click
  /// picks, Escape closes it, each used up before the field sees it (the field grabs the keys,
  /// [Ui::grab_keys]). The app applies [SuggestionsBehavior::picked]; [Ui::suggestion_list]
  /// draws the list.
  pub fn suggestions_behavior(&mut self, field: Id, count: usize) -> SuggestionsBehavior {
    let id = field.key("suggestions");
    let mut st = std::mem::take(self.state::<Open>(id));
    let off = !self.environment_value::<Enabled>().0;
    let left = |b: MouseButton| b == MouseButton::Left;
    let on = |at: Id| at == id || self.st.last.within(at, id);
    // A press on it, or a click that came and went between frames, leaves the field focused.
    let pressed = self.press().is_some_and(|p| left(p.button) && on(p.id));
    let clicked = self.st.input.click.is_some_and(|c| left(c.button) && on(c.id));
    if !off && st.open && (pressed || clicked) {
      self.focus(Some(field));
    }

    let rows = |i: usize| id.key(("row", i));
    let shown = st.open && count > 0 && !off && self.focused(field);
    st.cur = st.cur.min(count.saturating_sub(1));
    let mut picked = None;
    if shown {
      self.track_moves();
      let over = (0..count).find(|&i| self.hovered(rows(i)));
      let moved = st.rest.is_some_and(|p| p != self.mouse());
      if moved {
        st.rest = None;
      }

      if let Some(i) = over.filter(|_| st.rest.is_none() && (over != st.over || moved)) {
        st.cur = i;
      }

      st.over = over;
      picked = (0..count).find(|&i| self.clicked(rows(i)));
    }

    // Escape and Enter as keys, before a binding of the app's takes them (a dialog's).
    let composing =
      self.st.store.peek::<FieldState>(field).is_some_and(|s| s.ed.marked().is_some());
    if shown && let Some(k) = self.key_down(field) {
      let plain = k.mods.is_empty() && !composing;
      match k.key {
        Key::Named(NamedKey::Escape) if plain => {
          st.open = false;
          self.swallow(field);
        }
        Key::Named(NamedKey::Enter) if plain => {
          picked = Some(st.cur);
          self.swallow(field);
        }
        _ => self.pass(field),
      }
    }

    let (mut used, cur) = (true, st.cur);
    match self.command(field) {
      Some(Command::Move(Move::Down, Extent::Caret)) if shown => {
        st.cur = (st.cur + 1).min(count - 1)
      }
      Some(Command::Move(Move::Up, Extent::Caret)) if shown => st.cur = st.cur.saturating_sub(1),
      Some(Command::InsertNewline | Command::InsertTab) if shown && !composing => {
        picked = Some(st.cur)
      }
      Some(Command::Cancel) if shown => st.open = false,
      // Closed, ↓ opens it on its first row.
      Some(Command::Move(Move::Down, Extent::Caret)) if count > 0 && !off => {
        (st.open, st.cur, st.over) = (true, 0, None);
      }
      Some(_) => used = false,
      None => used = false,
    }

    match used {
      true => self.swallow(field),
      false => self.pass(field),
    }

    if st.cur != cur || !shown && st.open {
      st.rest = Some(self.mouse());
    }

    if picked.is_some() {
      st.open = false;
    }

    let open = st.open && count > 0 && !off && self.focused(field);
    if open {
      self.grab_keys(field);
    }

    let highlighted = open.then_some(st.cur);
    *self.state::<Open>(id) = st;
    SuggestionsBehavior { id, open, highlighted, picked }
  }

  /// The list of suggestions `s` ([Ui::suggestions_behavior]) of the field whose behaviour is
  /// `field`, after it: opened by an edit of its text, closed when it loses the focus; while
  /// open, `rows` under the field (above it where only that fits) as wide as it, in the
  /// environment's [MenuStyle]: its box, each row an item with the title and the subtitle under
  /// it, scrolling past the room to the window's edge. The list is a [Role::List] of rows named
  /// by their titles, the highlighted one selected.
  pub fn suggestion_list<C>(
    &mut self,
    field: &FieldBehavior,
    s: &SuggestionsBehavior,
    rows: &[Suggestion<'_, C>],
  ) {
    let mouse = self.mouse();
    let st = self.state::<Open>(s.id);
    if field.changed {
      (st.open, st.cur, st.over, st.rest) = (true, 0, None, Some(mouse));
    }

    if !field.focused || field.disabled {
      st.open = false;
    }

    let (cur, open) = (st.cur.min(rows.len().saturating_sub(1)), st.open);
    let Some(at) = self.rect(field.id).filter(|_| open && !rows.is_empty()) else { return };
    if let Some(a) = self.a11y_of(field.id) {
      a.state(State::Expanded, true);
    }

    // Under the field, or above it where only that fits.
    let size = self.size();
    let least = self.titlebar().and_then(|t| t.buttons).map_or(EDGE, |b| b.y + b.h + EDGE);
    let (down, up) = (size.h - EDGE - (at.y + at.h + GAP), at.y - GAP - least);
    let flip = down < LEAST && up > down;
    let (y, ay, room) = match flip {
      true => (at.y - GAP, 1.0, up),
      false => (at.y + at.h + GAP, 0.0, down),
    };

    let style = self.environment_value::<&dyn MenuStyle>();
    let panel = style.panel(self);
    let frame = panel.pad[0] + panel.pad[2] + panel.border[0] + panel.border[2];
    let fl = Float::window().anchor(UnitPoint::new(0.0, ay)).offset(at.x, y).z(MENU_Z);
    let area = Style::new().w(grow()).max_h((room - frame).max(0.0)).gap(panel.gap);
    let box_ = panel.hit().gap(0.0).w(px(at.w));
    let active = Some(s.row_id(cur));

    self.with_id(s.id).float(fl).col(box_, |ui| {
      ui.with_id(s.id.key("list")).scroll_area(area, |ui| {
        for (i, r) in rows.iter().enumerate() {
          let id = s.row_id(i);
          let a = ui.a11y(id, Role::Row).name(r.title).state(State::Selected, i == cur);
          if !r.subtitle.is_empty() {
            a.description(r.subtitle);
          }

          let b = Behavior { id, on: i == cur, hovered: ui.hovered(id), ..Behavior::default() };
          ui.menu_item_body(MenuItemConfiguration::new(b, r.title).with_subtitle(r.subtitle));
        }
      })
    });

    self.a11y(s.id, Role::List).active(active);
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::a11y::Role;
  use crate::app::{App, Cx, Event};
  use crate::keys::{Binding, Shortcut};
  use crate::scene::Size;
  use crate::text::edit::Sel;
  use crate::ui::{Cursor, TextField};
  use crate::{Harness, Modifiers};

  const NONE: Modifiers = Modifiers::empty();
  const CITIES: [&str; 4] = ["Lisbon", "London", "Madrid", "Paris"];

  /// A city field with the cities starting with its text, and the app's own Escape and Enter.
  #[derive(Default)]
  struct City {
    text: String,
    changes: u32,
    submits: u32,
    cancels: u32,
  }

  impl App for City {
    fn keymap(&self) -> &[Binding] {
      const KEYS: &[Binding] =
        &[Binding::new(Shortcut::new(Key::Named(NamedKey::Escape)), Command::Cancel)];
      KEYS
    }

    fn event(&mut self, _: &mut Cx, ev: &Event) -> bool {
      let cancel = matches!(ev, Event::Command(Command::Cancel));
      self.cancels += cancel as u32;
      cancel
    }

    fn view(&mut self, ui: &mut Ui) {
      let typed = self.text.to_lowercase();
      let found =
        CITIES.iter().filter(|c| !typed.is_empty() && c.to_lowercase().starts_with(&typed));
      let rows: Vec<_> = found.map(|&c| Suggestion::new(c, c)).collect();
      let r = TextField::new(&mut self.text, "City").suggestions(&rows).show(ui.id("city"));
      (self.changes, self.submits) =
        (self.changes + r.changed as u32, self.submits + r.submitted as u32);
    }
  }

  fn city() -> Harness<City> {
    let mut h = Harness::new(City::default(), Size::new(300.0, 240.0), 2.0);
    h.set_os(crate::Os::Mac);
    h.frame();
    h.click_id(Id::of("city"));
    h
  }

  fn list(h: &Harness<City>) -> bool {
    h.rect(Id::of("city").key("suggestions")).is_some()
  }

  /// Typing opens it under the field, as wide, the first row highlighted; ↓ and ↑ move the
  /// highlight; Enter picks it, the text replaced, `changed`, not submitted; it stays closed
  /// until the next edit.
  #[test]
  fn typing_opens_it_and_enter_picks() {
    let mut h = city();
    h.type_text("l");
    h.frame();
    let (field, open) =
      (h.rect(Id::of("city")).unwrap(), h.rect(Id::of("city").key("suggestions")));
    let open = open.expect("open as typed");
    assert!(open.y >= field.y + field.h && open.w == field.w, "{open:?} under {field:?}");
    let a = h.a11y();
    assert!(a.contains("row \"Lisbon\" selected") && a.contains("active \"Lisbon\""), "{a}");

    h.key(NamedKey::ArrowDown, NONE);
    h.key(NamedKey::ArrowDown, NONE);
    h.key(NamedKey::ArrowUp, NONE);
    h.key(NamedKey::ArrowDown, NONE);
    h.frame();
    assert!(h.a11y().contains("row \"London\" selected"), "{}", h.a11y());
    let changes = h.app().changes;
    assert!(h.key(NamedKey::Enter, NONE));
    h.frame();
    assert_eq!((h.app().text.as_str(), h.app().submits), ("London", 0));
    assert!(h.app().changes > changes && !list(&h), "changed, closed");
    assert_eq!(h.editor(Id::of("city")).unwrap().sel(), Sel::caret(6), "the caret after it");

    // Enter again is the field's; an edit opens it again.
    h.key(NamedKey::Enter, NONE);
    assert_eq!(h.app().submits, 1);
    h.key(NamedKey::Backspace, NONE);
    h.frame();
    assert!(list(&h));
  }

  /// Escape closes it before the app's binding, and the next Escape is the app's; ↓ opens it
  /// again.
  #[test]
  fn escape_closes_it_first() {
    let mut h = city();
    h.type_text("l");
    h.frame();
    assert!(h.key(NamedKey::Escape, NONE));
    h.frame();
    assert!(!list(&h) && h.app().cancels == 0 && h.app().text == "l");
    h.key(NamedKey::Escape, NONE);
    assert_eq!(h.app().cancels, 1);
    h.key(NamedKey::ArrowDown, NONE);
    h.frame();
    assert!(list(&h));
  }

  /// A click on a row picks it, under the pointing hand, the field keeping the focus; Tab picks
  /// the highlighted one and keeps it too.
  #[test]
  fn a_click_or_tab_picks() {
    let mut h = city();
    h.type_text("l");
    h.frame();
    h.frame();
    let row = h.find(Role::Row, "London").unwrap();
    h.move_to(row.rect.x + 10.0, row.rect.y + 4.0);
    assert_eq!(h.cursor(), Cursor::Pointer);
    h.click_id(row.id);
    h.frame();
    assert_eq!((h.app().text.as_str(), h.focus_id()), ("London", Some(Id::of("city"))));

    for _ in 0..5 {
      h.key(NamedKey::Backspace, NONE);
    }

    h.frame();
    // Open again under the resting pointer: the first row; the pointer moving onto another
    // takes the highlight.
    assert!(h.a11y().contains("row \"Lisbon\" selected"), "{}", h.a11y());
    h.move_to(row.rect.x + 12.0, row.rect.y + 5.0);
    h.frame();
    assert!(h.a11y().contains("row \"London\" selected"), "{}", h.a11y());
    h.key(NamedKey::ArrowUp, NONE);
    assert!(h.key(NamedKey::Tab, NONE));
    h.frame();
    assert_eq!((h.app().text.as_str(), h.focus_id()), ("Lisbon", Some(Id::of("city"))));
  }

  /// Leaving the field or the window losing the focus closes it.
  #[test]
  fn losing_the_focus_closes_it() {
    let mut h = city();
    h.type_text("l");
    h.frame();
    h.click(290.0, 230.0);
    h.frame();
    assert!(!list(&h));

    h.click_id(Id::of("city"));
    h.type_text("o");
    h.frame();
    assert!(list(&h));
    h.event(Event::Focus(false));
    h.frame();
    assert!(!list(&h));
  }

  /// Picking undoes: Cmd-Z brings the text typed back.
  #[test]
  fn picking_undoes() {
    let mut h = city();
    h.type_text("pa");
    h.frame();
    h.key(NamedKey::Enter, NONE);
    assert_eq!(h.app().text, "Paris");
    h.key('z', crate::Os::Mac.cmd());
    assert_eq!(h.app().text, "pa");
  }
}
