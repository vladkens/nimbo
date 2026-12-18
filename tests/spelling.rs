// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Tests through the harness of the app below, with a spell checker played from a word list
//! (`Harness::set_misspellings`): a multi-line field checks by default, a single-line field when
//! asked, a password never; the word being typed gets its dots once the caret leaves it; the red
//! dots under a misspelled word; the edit menu's guesses replace it, Ignore Spelling takes its
//! marks away in its field, Learn Spelling in every field; a long text checked a slice at a time
//! with the answers coming back, its marks moving over an edit before them.

mod app {

  //! Fields that check their spelling and fields that don't: notes over several lines (on by
  //! default), a title on one line (off by default), a subject with it turned on, a password, and
  //! a comment over several lines with it turned off.

  use nimbo::{App, Axis, Size, Style, TextField, Ui, grow, px};

  pub const SIZE: Size = Size::new(480.0, 420.0);

  pub const NOTES: &str = "notes";
  pub const TITLE: &str = "title";
  pub const SUBJECT: &str = "subject";
  pub const PASSWORD: &str = "password";
  pub const COMMENT: &str = "comment";

  #[derive(Default)]
  pub struct Spelling {
    pub notes: String,
    pub title: String,
    pub subject: String,
    pub password: String,
    pub comment: String,
  }

  impl App for Spelling {
    fn view(&mut self, ui: &mut Ui) {
      let t = ui.theme();
      ui.col(Style::new().w(grow()).h(grow()).pad(20.0).gap(10.0).bg(t.bg()), |ui| {
        ui.col(Style::new().w(px(440.0)).h(px(120.0)), |ui| {
          TextField::new(&mut self.notes, "Notes").axis(Axis::Vertical).show(ui.id(NOTES));
        });
        ui.id(TITLE).text_field(&mut self.title, "Title");
        ui.spell_checking(true).id(SUBJECT).text_field(&mut self.subject, "Subject");
        ui.spell_checking(true).id(PASSWORD).secure_field(&mut self.password, "Password");
        ui.col(Style::new().w(px(440.0)).h(px(60.0)), |ui| {
          let comment = TextField::new(&mut self.comment, "Comment").axis(Axis::Vertical);
          comment.show(ui.spell_checking(false).id(COMMENT));
        });
      });
    }
  }
}

use app::*;
use nimbo::{CMD, Harness, Id, Modifiers, NamedKey, Rect};

/// The words the played checker takes as misspelled, each with its guesses.
const LIST: &[(&str, &[&str])] = &[
  ("teh", &["the", "tea", "ten"]),
  ("recieve", &["receive"]),
  ("wrold", &["world", "wold"]),
  ("xyzzy", &[]),
];

fn harness(set: impl FnOnce(&mut Spelling)) -> Harness<Spelling> {
  let mut app = Spelling::default();
  set(&mut app);
  let mut h = Harness::new(app, SIZE, 2.0);
  h.set_misspellings(LIST);
  h.frame();
  h.frame();
  h
}

fn marks(h: &Harness<Spelling>, id: &str) -> Vec<String> {
  h.misspellings(Id::of(id))
}

/// A multi-line field checks by default, one line only when asked, a password never, nor a
/// field told not to.
#[test]
fn which_fields_check() {
  let h = harness(|a| {
    a.notes = "Teh cat will recieve it".into();
    a.title = "teh title".into();
    a.subject = "teh subject".into();
    a.password = "teh".into();
    a.comment = "teh comment".into();
  });
  assert_eq!(marks(&h, NOTES), ["Teh", "recieve"]);
  assert!(marks(&h, TITLE).is_empty());
  assert_eq!(marks(&h, SUBJECT), ["teh"]);
  assert!(marks(&h, PASSWORD).is_empty() && marks(&h, COMMENT).is_empty());
}

/// The word being typed gets its dots once the caret leaves it: after a space, or a click
/// elsewhere.
#[test]
fn the_word_typed_shows_once_left() {
  let mut h = harness(|_| {});
  h.click_id(Id::of(NOTES));
  h.type_text("hello wrold");
  h.frame();
  assert!(marks(&h, NOTES).is_empty(), "still typing it");
  h.type_text(" and");
  h.frame();
  assert_eq!(marks(&h, NOTES), ["wrold"]);

  h.type_text(" xyzzy");
  h.frame();
  assert_eq!(marks(&h, NOTES), ["wrold"]);
  h.key(NamedKey::ArrowUp, CMD);
  h.frame();
  assert_eq!(marks(&h, NOTES), ["wrold", "xyzzy"]);

  // Fixed, its dots go.
  h.app_mut().notes = "hello world and xyzzy".into();
  h.frame();
  h.frame();
  assert_eq!(marks(&h, NOTES), ["xyzzy"]);
}

/// Red dots under a misspelled word, a line under its letters, none under the word beside it.
#[test]
fn the_dots_are_red_under_the_word() {
  let mut h = harness(|a| a.notes = "fine teh fine".into());
  h.click_id(Id::of(NOTES));
  let (bad, good) = {
    let input = h.text_input().unwrap();
    (input.rect(5..8).unwrap().0, input.rect(0..4).unwrap().0)
  };
  let img = h.render();
  let red = |r: Rect| {
    let mut n = 0;
    for y in (r.y as usize * 2)..((r.y + r.h + 4.0) as usize * 2) {
      for x in (r.x as usize * 2)..((r.x + r.w) as usize * 2) {
        let p = img.pixel(x as f32 / 2.0, y as f32 / 2.0);
        n += (p[0] > 180 && p[1] < 120 && p[2] < 120) as usize;
      }
    }

    n
  };
  assert!(red(bad) > 6, "dots under the word, {bad:?}");
  assert_eq!(red(good), 0);
}

/// The right-click on a mark, at `at` of `id`'s text: the word selected, its menu open.
fn right_click_word(h: &mut Harness<Spelling>, id: &str, at: usize) {
  h.click_id(Id::of(id));
  let r = h.text_input().unwrap().rect(at..at + 1).unwrap().0;
  h.right_click(r.x + r.w / 2.0, r.y + r.h / 2.0);
  h.frame();
  h.frame();
}

/// The edit menu's items as assistive technology reads them: `Cut` or `Cut disabled`.
fn menu(h: &Harness<Spelling>) -> Vec<String> {
  let tree = h.a11y();
  let items = tree.lines().filter_map(|l| l.trim().strip_prefix("menu item ")).map(|l| {
    let (name, rest) = l.trim_start_matches('"').split_once('"').unwrap();
    format!("{name}{rest}")
  });
  items.collect()
}

/// A right-click on a misspelled word selects it, and its guesses, Ignore Spelling and Learn
/// Spelling come over the edit menu's items; a guess replaces the word, as an edit that undoes.
#[test]
fn a_guess_replaces_the_word() {
  let mut h = harness(|a| a.notes = "I saw teh cat".into());
  right_click_word(&mut h, NOTES, 7);
  assert_eq!(h.selection(Id::of(NOTES)), Some((6, 9)));
  let items = menu(&h);
  assert_eq!(items[..5], ["the", "tea", "ten", "Ignore Spelling", "Learn Spelling"]);
  assert!(items[5..].iter().any(|i| i == "Cut"), "{items:?}");

  h.click_menu_item("tea");
  h.frame();
  h.frame();
  assert_eq!((h.app().notes.as_str(), marks(&h, NOTES).len()), ("I saw tea cat", 0));
  h.key('z', CMD);
  assert_eq!(h.app().notes, "I saw teh cat");

  // A word with none: No Guesses Found, disabled.
  h.app_mut().notes = "xyzzy".into();
  h.frame();
  right_click_word(&mut h, NOTES, 1);
  assert_eq!(menu(&h)[..3], ["No Guesses Found disabled", "Ignore Spelling", "Learn Spelling"]);
  h.key(NamedKey::Escape, Modifiers::empty());

  // Off a mark, the edit menu alone.
  h.app_mut().notes = "fine teh".into();
  h.frame();
  right_click_word(&mut h, NOTES, 1);
  assert_eq!(menu(&h)[0], "Cut disabled");
}

/// Ignore Spelling takes the word's marks away in its field only; Learn Spelling in every one.
#[test]
fn ignore_in_the_field_learn_everywhere() {
  let mut h = harness(|a| {
    a.notes = "teh recieve teh".into();
    a.subject = "teh recieve".into();
  });
  right_click_word(&mut h, NOTES, 1);
  h.click_menu_item("Ignore Spelling");
  h.frame();
  h.frame();
  assert_eq!(marks(&h, NOTES), ["recieve"]);
  assert_eq!(marks(&h, SUBJECT), ["teh", "recieve"]);

  right_click_word(&mut h, NOTES, 6);
  h.click_menu_item("Learn Spelling");
  h.frame();
  h.frame();
  assert!(marks(&h, NOTES).is_empty());
  assert_eq!(marks(&h, SUBJECT), ["teh"]);
}

/// The platform's own menu: the guesses asked for with it, the answer replacing the word.
#[test]
fn a_native_menus_guess_replaces_the_word() {
  let mut h = harness(|a| a.notes = "to recieve".into());
  h.set_native_menus(true);
  right_click_word(&mut h, NOTES, 4);
  let (_, asked) = h.context_menu(Some("receive")).expect("a menu asked for");
  let labels: Vec<_> = asked.items().iter().take(4).map(|i| i.label().to_owned()).collect();
  assert_eq!(labels, ["receive", "", "Ignore Spelling", "Learn Spelling"]);
  h.frame();
  h.frame();
  assert_eq!(h.app().notes, "to receive");
}

/// A long text is checked a slice at a time, its answers coming over frames; an edit at its
/// start moves the marks after it, unchecked.
#[test]
fn a_long_text_is_checked_in_slices() {
  let para = "Some words and teh rest of a line that goes on for a while here.\n";
  let text = para.repeat(2000);
  let mut h = harness(|a| a.notes = text.clone());
  for _ in 0..80 {
    h.redraw();
    h.frame();
  }

  assert_eq!(marks(&h, NOTES).len(), 2000);
  h.click_id(Id::of(NOTES));
  h.key(NamedKey::ArrowUp, CMD);
  h.type_text("New ");
  h.frame();
  assert_eq!(marks(&h, NOTES).len(), 2000);
  let at = h.app().notes.find("teh").unwrap();
  assert_eq!(&h.app().notes[at - 4..at], "and ");
}

/// An input method's composition has no dots; committed, its word is checked.
#[test]
fn no_dots_in_a_composition() {
  let mut h = harness(|_| {});
  h.click_id(Id::of(NOTES));
  h.type_text("ok ");
  h.ime_mark("teh");
  h.frame();
  assert!(marks(&h, NOTES).is_empty());
  h.ime_commit("teh");
  h.type_text(" ");
  h.frame();
  assert_eq!(marks(&h, NOTES), ["teh"]);
}
