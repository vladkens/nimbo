// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Tests through the harness of the app below: typing, moves by word and line, selection by Shift
//! and the mouse (click, drag, double and triple click), the clipboard, undo and redo, Enter and
//! Tab; an input method's composition kept out of the value until committed, a commit and a new
//! composition back to back, a value the app sets meanwhile held, Enter completing it; the
//! password's dots, clipboard and input method; the placeholder, the disabled field, selectable
//! text, and the caret's blink timers only while a field has focus (the first one from the start).
//! Assistive technology reads the fields' text as shown, a composition in it, never the password's,
//! and sets it, over a value the app set while composing. Windows' and Linux's keys (Ctrl, Insert,
//! Home and End) and macOS's, each played on any host; the edit menu of a right-click, its items
//! enabled as they can act, and what it runs; the menu bar's Edit items.

mod app {

  //! Text fields and selectable text: a name, an e-mail with a placeholder, a password, notes over
  //! several lines, a disabled field and a paragraph to select and copy. Enter in a single-line
  //! field shows what it submitted; Tab moves between the fields. Input methods compose in place
  //! (try Pinyin or Japanese).

  use nimbo::{Align, App, Axis, Size, Style, TextField, TextStyle, Ui, grow, px};

  pub const SIZE: Size = Size::new(460.0, 340.0);

  pub const NAME: &str = "name";
  pub const EMAIL: &str = "email";
  pub const PASSWORD: &str = "password";
  pub const NOTES: &str = "notes";
  pub const OFF: &str = "off";
  pub const ABOUT: &str = "about";

  /// The paragraph to select.
  pub const TEXT: &str = "Selectable text takes the pointer and the keys as a field does, but \
    only selects and copies: double-click a word, triple-click a line, Shift and the arrows.";

  #[derive(Default)]
  pub struct Fields {
    pub name: String,
    pub email: String,
    pub password: String,
    pub notes: String,
    pub off: String,
    /// What Enter submitted last, and from which field.
    pub submitted: Option<(&'static str, String)>,
    /// Fields whose text changed, in order.
    pub changes: Vec<&'static str>,
  }

  impl Fields {
    pub fn new() -> Self {
      let off = "Read only".to_owned();
      Self { off, ..Self::default() }
    }
  }

  impl App for Fields {
    fn view(&mut self, ui: &mut Ui) {
      let t = ui.theme();
      let row = Style::new().w(grow()).gap(12.0).align(Align::Start, Align::Center);
      let label = Style::new().w(px(72.0));
      ui.col(Style::new().grow().pad(20.0).gap(12.0).bg(t.bg()), |ui| {
        let single: [(&'static str, &str, &'static str); 3] =
          [(NAME, "Name", ""), (EMAIL, "E-mail", "name@example.com"), (PASSWORD, "Password", "")];
        for (id, title, hint) in single {
          ui.row(row, |ui| {
            ui.row(label, |ui| ui.text(title, t.label()));
            let text = match id {
              NAME => &mut self.name,
              EMAIL => &mut self.email,
              _ => &mut self.password,
            };

            // Named by its label for assistive technology; the first field takes the focus as the
            // window opens.
            ui.a11y_label(title);
            let ui = if id == NAME { ui.id(id).autofocus() } else { ui.id(id) };
            let r = match id {
              PASSWORD => ui.secure_field(text, "Required"),
              _ => ui.text_field(text, hint),
            };

            if r.changed {
              self.changes.push(id);
            }

            // A password is not shown back.
            if r.submitted {
              let shown = if id == PASSWORD { "•••".to_owned() } else { text.clone() };
              self.submitted = Some((id, shown));
            }
          });
        }

        ui.row(row.align(Align::Start, Align::Start), |ui| {
          ui.row(label.pads([4.0, 0.0, 0.0, 0.0]), |ui| ui.text("Notes", t.label()));
          // A multi-line field fills the height its parent gives it.
          ui.col(Style::new().w(grow()).h(px(84.0)), |ui| {
            let notes = TextField::new(&mut self.notes, "A few lines").axis(Axis::Vertical);
            if notes.show(ui.a11y_label("Notes").id(NOTES)).changed {
              self.changes.push(NOTES);
            }
          });
        });

        ui.row(row, |ui| {
          ui.row(label, |ui| ui.text("Disabled", t.label()));
          ui.disabled(true).a11y_label("Disabled").id(OFF).text_field(&mut self.off, "");
        });

        ui.id(ABOUT).selectable_text(TEXT, TextStyle::new(t.font(), t.text()));
        if let Some((id, text)) = &self.submitted {
          ui.text(format_args!("Submitted {id}: {text}"), t.label().color(t.secondary()));
        }
      });
    }
  }
}

use app::*;
#[expect(dead_code, reason = "this file uses a part of the helpers")]
mod common;

use std::time::Duration;

use common::reads;
use nimbo::a11y::Action;
use nimbo::{Command, Event, Harness, Id, Key, Modifiers, NamedKey, Os, character_palette};

const NONE: Modifiers = Modifiers::empty();
const CTRL: Modifiers = Modifiers::CONTROL;
const SHIFT: Modifiers = Modifiers::SHIFT;
const META: Modifiers = Modifiers::META;
/// The fields play macOS's keys unless a test plays another's ([fields_on]).
const CMD: Modifiers = Os::Mac.cmd();

fn text_of(id: &str) -> Id {
  Id::of(id).key("text")
}

/// A field's selection: its anchor and head.
fn sel(h: &Harness<Fields>, id: &str) -> (usize, usize) {
  h.selection(Id::of(id)).unwrap()
}

/// The text selected in a field or selectable text.
fn selected(h: &Harness<Fields>, id: Id) -> &str {
  let (a, b) = h.selection(id).unwrap();
  &h.text(id).unwrap()[a.min(b)..a.max(b)]
}

fn clipboard(h: &mut Harness<Fields>) -> Option<String> {
  h.clipboard().read()
}

/// The fields, laid out once.
fn fields() -> Harness<Fields> {
  let mut h = Harness::new(Fields::new(), SIZE, 2.0);
  h.set_os(Os::Mac);
  h.frame();
  h
}

/// The fields with `os`'s keys, the name field focused with `text` in it and the clipboard
/// holding `clip`.
fn fields_on(os: Os, text: &str, clip: &str) -> Harness<Fields> {
  let mut h = fields();
  h.set_os(os);
  h.clipboard().write(clip.into());
  h.click_id(Id::of(NAME));
  h.type_text(text);
  h
}

/// Ctrl-V pastes on Windows and Linux, as do Shift-Insert; Ctrl-A, Ctrl-C and Ctrl-X select all,
/// copy and cut, as do Ctrl-Insert and Shift-Delete. The Windows or Super key does none of it.
#[test]
fn pc_keys_paste_copy_and_cut() {
  for os in [Os::Windows, Os::Linux] {
    let h = &mut fields_on(os, "", "pasted");
    h.key(Key::Char('v'), CTRL);
    assert_eq!(h.app().name, "pasted", "{os:?}");
    h.key(NamedKey::Insert, SHIFT);
    assert_eq!(h.app().name, "pastedpasted", "{os:?}");
    h.key(Key::Char('v'), META);
    assert_eq!(h.app().name, "pastedpasted", "{os:?}: the Windows key");

    h.key(Key::Char('a'), CTRL);
    h.key(Key::Char('x'), CTRL);
    assert_eq!((clipboard(h).as_deref(), h.app().name.as_str()), (Some("pastedpasted"), ""));
    h.type_text("one");
    h.key(Key::Char('a'), CTRL);
    h.key(NamedKey::Insert, CTRL);
    assert_eq!(clipboard(h).as_deref(), Some("one"), "{os:?}");
    h.key(Key::Char('c'), CTRL);
    h.key(NamedKey::Delete, SHIFT);
    assert_eq!((clipboard(h).as_deref(), h.app().name.as_str()), (Some("one"), ""));
  }
}

/// macOS pastes with ⌘V; Ctrl-V there is Emacs' page down, no paste.
#[test]
fn mac_keys_paste_with_cmd() {
  let h = &mut fields_on(Os::Mac, "", "pasted");
  h.key(Key::Char('v'), CTRL);
  assert_eq!(h.app().name, "");
  h.key(Key::Char('v'), META);
  assert_eq!(h.app().name, "pasted");
  h.key(Key::Char('a'), META);
  h.key(Key::Char('x'), META);
  assert_eq!((clipboard(h).as_deref(), h.app().name.as_str()), (Some("pasted"), ""));
}

/// The menu bar's Edit items run what their keys do in the focused field, and are disabled where
/// nothing binds them: with no focus, or Paste on selectable text.
#[test]
fn the_menu_bars_edit_items_reach_the_field() {
  let h = &mut fields_on(Os::Mac, "draft", "pasted");
  assert!(h.menu_command(Command::SelectAll) && h.menu_command(Command::Cut));
  assert_eq!((clipboard(h).as_deref(), h.app().name.as_str()), (Some("draft"), ""));
  assert!(h.menu_command(Command::Paste) && h.menu_command(Command::Undo));
  assert_eq!(h.app().name, "");
  assert!(h.menu_command(Command::Redo));
  assert_eq!(h.app().name, "draft");

  h.click_id(Id::of(ABOUT));
  assert!(!h.menu_command(Command::Paste), "selectable text binds no paste");
  assert!(h.menu_command(Command::SelectAll) && h.menu_command(Command::Copy));
  assert_eq!(clipboard(h).as_deref(), Some(TEXT));
  h.set_focus(None);
  assert!(!h.menu_command(Command::Copy));
}

/// On Windows and Linux Ctrl moves and deletes by words, with Shift selecting; Home and End go
/// to the line's ends, with Ctrl the text's.
#[test]
fn pc_keys_move_and_delete_by_words() {
  for os in [Os::Windows, Os::Linux] {
    let h = &mut fields_on(os, "alpha beta gamma", "");
    h.key(NamedKey::ArrowLeft, CTRL);
    assert_eq!(sel(h, NAME), (11, 11), "{os:?}");
    h.key(NamedKey::ArrowLeft, CTRL | SHIFT);
    assert_eq!(sel(h, NAME), (11, 6), "{os:?}");

    h.key(NamedKey::Home, NONE);
    assert_eq!(sel(h, NAME), (0, 0), "{os:?}");
    h.key(NamedKey::ArrowRight, CTRL);
    assert_eq!(sel(h, NAME), (5, 5), "{os:?}");
    h.key(NamedKey::End, SHIFT);
    assert_eq!(sel(h, NAME), (5, 16), "{os:?}");

    h.key(NamedKey::Home, CTRL);
    assert_eq!(sel(h, NAME), (0, 0), "{os:?}");
    h.key(NamedKey::End, CTRL);
    assert_eq!(sel(h, NAME), (16, 16), "{os:?}");

    h.key(NamedKey::Backspace, CTRL);
    assert_eq!(h.app().name, "alpha beta ", "{os:?}");
    h.key(NamedKey::Home, NONE);
    h.key(NamedKey::Delete, CTRL);
    assert_eq!(h.app().name, " beta ", "{os:?}");
  }
}

/// Ctrl-Z undoes on Windows and Linux; Ctrl-Y and Ctrl-Shift-Z redo.
#[test]
fn pc_keys_undo_and_redo() {
  for os in [Os::Windows, Os::Linux] {
    let h = &mut fields_on(os, "one", "");
    h.key(Key::Char('a'), CTRL);
    h.type_text("two");
    h.key(Key::Char('z'), CTRL);
    assert_eq!(h.app().name, "one", "{os:?}");
    h.key(Key::Char('y'), CTRL);
    assert_eq!(h.app().name, "two", "{os:?}");
    h.key(Key::Char('z'), CTRL);
    h.key(Key::Char('z'), CTRL | SHIFT);
    assert_eq!(h.app().name, "two", "{os:?}");
  }
}

/// The first field has the focus from the start, its caret blinking on timers.
#[test]
fn the_first_field_has_the_focus_from_the_start() {
  let mut h = fields();
  assert!(!h.frame(), "a frame without changes");
  assert_eq!(h.focus_id(), Some(Id::of(NAME)));
  assert_eq!(h.due_in(), Some(Duration::from_millis(500)));
}

#[test]
fn typing_word_moves_undo_and_the_clipboard() {
  let h = &mut fields();
  let name = Id::of(NAME);
  h.click_id(name);
  assert_eq!(h.focus_id(), Some(name));
  assert!(h.text_input().is_some(), "a field takes input methods");
  assert!(h.type_text("Hello world"));
  assert_eq!(h.app().name, "Hello world");
  assert_eq!(h.app().changes, [NAME]);
  h.frame();
  assert_eq!(h.text(text_of(NAME)), Some("Hello world"));
  // The caret blinks on timers while the field has focus.
  assert!(h.due_in().is_some_and(|d| d <= Duration::from_millis(500)));

  // Alt-Left a word, Cmd-Left the line's start, Shift-Alt-Right selects a word.
  h.key(NamedKey::ArrowLeft, Modifiers::ALT);
  assert_eq!(sel(h, NAME), (6, 6));
  h.key(NamedKey::ArrowLeft, CMD);
  assert_eq!(sel(h, NAME), (0, 0));
  h.key(NamedKey::ArrowRight, Modifiers::ALT | Modifiers::SHIFT);
  assert_eq!(sel(h, NAME), (0, 5));
  h.type_text("Howdy");
  assert_eq!(h.app().name, "Howdy world");
  h.key(NamedKey::Backspace, NONE);
  h.key(NamedKey::ArrowRight, NONE);
  h.key(NamedKey::Delete, Modifiers::ALT);
  assert_eq!(h.app().name, "Howd ");

  // Undo steps back through the delete, the backspace and the typing; redo forward.
  h.key(Key::Char('z'), CMD);
  assert_eq!(h.app().name, "Howd world");
  h.key(Key::Char('z'), CMD);
  assert_eq!(h.app().name, "Howdy world");
  h.key(Key::Char('z'), CMD | Modifiers::SHIFT);
  assert_eq!(h.app().name, "Howd world");

  // Select all, copy, cut, paste twice.
  h.key(Key::Char('a'), CMD);
  h.key(Key::Char('c'), CMD);
  assert_eq!(clipboard(h).as_deref(), Some("Howd world"));
  h.key(Key::Char('x'), CMD);
  assert_eq!(h.app().name, "");
  h.key(Key::Char('v'), CMD);
  h.key(Key::Char('v'), CMD);
  assert_eq!(h.app().name, "Howd worldHowd world");

  // Enter submits and goes on; Tab moves to the next field.
  assert!(!h.key(NamedKey::Enter, NONE));
  assert_eq!(h.app().submitted, Some((NAME, "Howd worldHowd world".to_owned())));
  h.key(NamedKey::Tab, NONE);
  assert_eq!(h.focus_id(), Some(Id::of(EMAIL)));
}

#[test]
fn the_mouse_selects() {
  let h = &mut fields();
  let name = Id::of(NAME);
  h.click_id(name);
  h.key(Key::Char('a'), CMD);
  h.type_text("alpha beta gamma");
  h.frame();
  let t = h.rect(text_of(NAME)).unwrap();
  let y = t.y + t.h / 2.0;

  // A click at the text's start puts the caret there.
  h.click(t.x + 1.0, y);
  assert_eq!(sel(h, NAME), (0, 0));

  // A double click selects the word under it, a triple click the line.
  let w = h.rect(text_of(NAME)).unwrap().w;
  let mid = t.x + w / 2.0;
  h.press_with(mid, y, 2, NONE);
  h.release(mid, y);
  assert_eq!(selected(h, name), "beta");
  h.press_with(mid, y, 3, NONE);
  h.release(mid, y);
  assert_eq!(selected(h, name), "alpha beta gamma");

  // A drag from the start to the end selects what it went over, frames between.
  h.press(t.x + 1.0, y);
  h.frame();
  h.move_to(t.x + w + 4.0, y);
  h.frame();
  h.release(t.x + w + 4.0, y);
  assert_eq!(sel(h, NAME), (0, 16));

  // A drag that comes and goes between frames (press, move, release) selects all the same.
  h.click(t.x + 1.0, y);
  h.press(t.x + 1.0, y);
  h.move_to(mid, y);
  h.release(mid, y);
  let s = sel(h, NAME);
  assert!(s.0 == 0 && (6..=11).contains(&s.1), "{s:?}");

  // Shift-click extends from the anchor.
  h.click(t.x + 1.0, y);
  h.press_with(mid, y, 1, Modifiers::SHIFT);
  h.release(mid, y);
  let s = sel(h, NAME);
  assert!(s.0 == 0 && (6..=11).contains(&s.1), "{s:?}");
}

/// The caret scrolled into view: at the end of a long line, then at its start, the second asked
/// for by a key between the frames.
#[test]
fn the_caret_stays_in_view() {
  let h = &mut fields();
  let name = Id::of(NAME);
  h.click_id(name);
  h.key(Key::Char('a'), CMD);
  h.type_text(&"a long name that does not fit the field ".repeat(3));
  h.frame();
  let off = |h: &Harness<Fields>| h.scroll(name).unwrap().offset.x;
  assert!(off(h) > 0.0, "the end in view");
  h.key(NamedKey::ArrowLeft, CMD);
  h.frame();
  assert_eq!(off(h), 0.0, "the start in view");

  // A long value from the app puts the caret at its end, in view.
  h.app_mut().name = "set by the app, a name far too long for the field to show".into();
  h.frame();
  h.frame();
  assert!(off(h) > 0.0, "the app's value's end in view");

  // As long as the last one, but wider: the caret's offset is the same, and still in view.
  h.app_mut().name = "i".repeat(40);
  h.frame();
  assert_eq!(off(h), 0.0);
  h.app_mut().name = "W".repeat(40);
  h.frame();
  assert!(off(h) > 0.0, "the wider value's end in view");
}

#[test]
fn input_methods_compose_apart_from_the_value() {
  let h = &mut fields();
  let notes = Id::of(NOTES);
  h.click_id(notes);
  h.type_text("ab");

  // Composing: marked text in the editor at the caret, underlined, not in the app's value.
  assert!(h.ime_mark("n"));
  assert!(h.ime_mark("ni"));
  assert_eq!(h.app().notes, "ab");
  assert_eq!(h.text(notes).unwrap(), "abni");
  assert_eq!(h.text_input().unwrap().marked(), Some(2..4));
  assert!(h.text_input().unwrap().caret_rect().is_some(), "where the candidates go");

  let img = h.render();
  let t = h.rect(text_of(NOTES)).unwrap();
  let r = h.text_input().unwrap().rect(2..4).unwrap().0;
  let under = (r.y + r.h - 1.5..r.y + r.h + 0.5).step_by_half().any(|y| {
    let p = img.pixel(r.x + r.w / 2.0, y);
    p[0] > 0xa0
  });
  assert!(under, "the composition is underlined at {r:?} in {t:?}");

  // The commit is the value; a commit and a new composition back to back are an end and a
  // start.
  assert!(h.ime_commit("你"));
  assert_eq!(h.app().notes, "ab你");
  h.ime_mark("h");
  assert!(h.ime_commit("好"));
  h.ime_mark("m");
  assert_eq!((h.app().notes.as_str(), h.text(notes).unwrap()), ("ab你好", "ab你好m"));

  // A value the app sets while composing waits for the end; a commit makes it stale.
  h.app_mut().notes = "from the app".into();
  h.frame();
  assert_eq!(h.text(notes).unwrap(), "ab你好m");
  h.ime_commit("吗");
  h.frame();
  assert_eq!(h.app().notes, "ab你好吗");

  // Cancelled (an empty mark), the composition leaves the app's value to apply.
  h.ime_mark("x");
  h.app_mut().notes = "from the app".into();
  h.frame();
  h.ime_mark("");
  h.frame();
  assert_eq!(h.text(notes).unwrap(), "from the app");
  assert_eq!(h.app().notes, "from the app");

  // Enter during a composition only completes it: no line break.
  h.ime_mark("ok");
  assert!(h.event(Event::Command(Command::InsertNewline)));
  assert_eq!(h.app().notes, "from the appok");
  h.key(NamedKey::Enter, NONE);
  assert_eq!(h.app().notes, "from the appok\n", "then Enter breaks the line");

  // An empty preedit with nothing composed (GTK reports one after each commit) leaves a
  // selection alone.
  h.key(NamedKey::ArrowLeft, Modifiers::SHIFT);
  h.ime_mark("");
  assert_eq!(h.app().notes, "from the appok\n");
  h.key(NamedKey::ArrowRight, NONE);

  // Losing focus keeps a composition as typed.
  h.ime_mark("z");
  h.click_id(Id::of(EMAIL));
  assert_eq!(h.app().notes, "from the appok\nz");
}

#[test]
fn a_password_shows_dots_and_keeps_its_secret() {
  let h = &mut fields();
  let pw = Id::of(PASSWORD);
  h.click_id(pw);
  assert!(h.text_input().is_none(), "no input method in a password");
  h.type_text("sécret");
  h.frame();
  assert_eq!(h.app().password, "sécret");
  assert_eq!(h.text(text_of(PASSWORD)), Some("••••••"));

  // Nothing copied or cut; word moves go to the ends.
  let before = clipboard(h);
  h.key(Key::Char('a'), CMD);
  h.key(Key::Char('c'), CMD);
  h.key(Key::Char('x'), CMD);
  assert_eq!((clipboard(h), h.app().password.as_str()), (before, "sécret"));
  h.key(NamedKey::ArrowLeft, Modifiers::ALT);
  assert_eq!(sel(h, PASSWORD), (0, 0));

  // A click lands between dots, in the text's offsets: after the second character.
  h.frame();
  let t = h.rect(text_of(PASSWORD)).unwrap();
  let dot = t.w / 6.0;
  h.click(t.x + dot * 2.0 + 0.5, t.y + t.h / 2.0);
  assert_eq!(sel(h, PASSWORD), (3, 3));
}

#[test]
fn placeholder_disabled_and_selectable() {
  let h = &mut fields();
  h.frame();
  assert_eq!(h.text(text_of(EMAIL)), Some("name@example.com"));

  // Disabled: no focus by a click or Tab, its text unchanged.
  let off = Id::of(OFF);
  h.click_id(off);
  assert_ne!(h.focus_id(), Some(off));
  h.click_id(Id::of(NOTES));
  h.key(NamedKey::Tab, NONE);
  assert_ne!(h.focus_id(), Some(off));

  // Selectable text: a word by a double click, copied; typing changes nothing.
  let about = Id::of(ABOUT);
  let r = h.rect(about).unwrap();
  h.press_with(r.x + 20.0, r.y + 8.0, 2, NONE);
  h.release(r.x + 20.0, r.y + 8.0);
  assert_eq!(h.focus_id(), Some(about));
  assert_eq!(selected(h, about), "Selectable");
  assert!(h.text_input().is_none(), "selectable text takes no input method");
  h.key(Key::Char('c'), CMD);
  assert_eq!(clipboard(h).as_deref(), Some("Selectable"));
  h.type_text("x");
  assert_eq!(h.text(about).unwrap(), TEXT);

  // Without a focused field the window sleeps: no caret, no timer.
  h.click(SIZE.w - 4.0, SIZE.h - 4.0);
  h.wait(Duration::from_millis(600));
  assert_eq!((h.focus_id(), h.due_in()), (None, None));
  assert!(!h.frame());
}

/// Steps of half a point over a range, for pixel probes.
trait Halves {
  fn step_by_half(self) -> impl Iterator<Item = f32>;
}

impl Halves for std::ops::Range<f32> {
  fn step_by_half(self) -> impl Iterator<Item = f32> {
    let n = ((self.end - self.start) * 2.0).ceil() as usize;
    (0..n).map(move |k| self.start + k as f32 * 0.5)
  }
}

/// Fields read their label and text, a password only that it is one; selectable text reads as
/// text.
#[test]
fn fields_read_their_text_but_never_the_password() {
  let h = &mut fields();
  h.type_text("Ann");
  h.click_id(Id::of(PASSWORD));
  h.type_text("sécret");
  h.frame();
  let dump = h.a11y();
  let lines = [
    "text field \"Name\" value \"Ann\"",
    "text field \"E-mail\" value \"\"",
    "secure text field \"Password\" focused",
    "text area \"Notes\" value \"\"",
    "text field \"Disabled\" value \"Read only\" disabled",
  ];
  reads(&dump, &lines);
  reads(&dump, &[&format!("static text {TEXT:?}")]);
  assert!(!dump.contains("sécret") && !dump.contains('•'), "{dump}");
}

/// Assistive technology sets a field's text, and a password's without ever reading it; a
/// disabled field refuses it.
#[test]
fn assistive_technology_sets_a_fields_text() {
  let h = &mut fields();
  assert!(h.act(Id::of(EMAIL), Action::SetValue("ann@example.com".into())));
  assert_eq!(h.app().email, "ann@example.com");
  reads(&h.a11y(), &["text field \"E-mail\" value \"ann@example.com\""]);
  assert!(h.act(Id::of(PASSWORD), Action::SetValue("sécret".into())));
  assert_eq!(h.app().password, "sécret");
  let dump = h.a11y();
  assert!(!dump.contains("sécret") && !dump.contains('•'), "{dump}");
  assert!(!h.act(Id::of(OFF), Action::SetValue("x".into())));
  assert_eq!(h.app().off, "Read only");
}

/// A text set by assistive technology while the app's value waits on a composition replaces
/// that value, even when it is the text the field had: field "old", composing, the app sets
/// "held", then "old" is set.
#[test]
fn an_assistive_value_supersedes_one_held() {
  let h = &mut fields();
  let name = Id::of(NAME);
  h.type_text("old");
  h.ime_mark("ni");
  h.app_mut().name = "held".into();
  h.frame();
  assert!(h.act(name, Action::SetValue("old".into())));
  h.frame();
  assert_eq!((h.app().name.as_str(), h.text(name).unwrap()), ("old", "old"));
  reads(&h.a11y(), &["text field \"Name\" value \"old\" focused"]);
}

/// A field reads the text it shows, a composition in it, so its value, its length and the
/// selection's offsets agree; a password composing still reads no text.
#[test]
fn a_composition_reads_as_the_field_shows_it() {
  let h = &mut fields();
  h.type_text("old");
  h.ime_mark("ni");
  assert_eq!(h.app().name, "old");
  assert_eq!(h.text_input().unwrap().selected(), 5..5);
  reads(&h.a11y(), &["text field \"Name\" value \"oldni\" focused"]);
  h.click_id(Id::of(PASSWORD));
  h.ime_mark("xy");
  let dump = h.a11y();
  reads(&dump, &["secure text field \"Password\" focused"]);
  assert!(!dump.contains("xy"), "{dump}");
}

/// A right-click at the left of `id`'s box, the menu it opens laid out and placed.
fn right_click(h: &mut Harness<Fields>, id: &str) {
  let r = h.rect(Id::of(id)).unwrap();
  h.right_click(r.x + 12.0, r.y + 8.0);
  h.frame();
  h.frame();
}

/// The edit menu's items as assistive technology reads them: `Cut` or `Cut disabled`.
fn menu(h: &Harness<Fields>) -> Vec<String> {
  let tree = h.a11y();
  let items = tree.lines().filter_map(|l| l.trim().strip_prefix("menu item ")).map(|l| {
    let (name, rest) = l.trim_start_matches('"').split_once('"').unwrap();
    format!("{name}{rest}")
  });
  items.collect()
}

/// A field's edit menu as [menu] reads it: `items`, then Emoji & Symbols where the system has a
/// character palette.
fn field_menu(items: &[&str]) -> Vec<String> {
  let emoji = character_palette::available().is_ok().then_some("Emoji & Symbols");
  items.iter().copied().chain(emoji).map(String::from).collect()
}

/// Chooses the item labelled `item` in the open edit menu: Cut, Copy, Paste and Select All in a
/// field, Copy and Select All in selectable text; the field runs it as it is built next.
fn choose(h: &mut Harness<Fields>, item: &str) {
  h.click_menu_item(item);
  h.frame();
}

/// A right-click on a field opens its edit menu at the pointer, each item enabled as it can act;
/// the field keeps its focus and its ring meanwhile, and gets them back as the menu closes.
#[test]
fn a_right_click_opens_the_edit_menu() {
  let h = &mut fields_on(Os::Windows, "hello", "moon");
  h.click_id(Id::of(EMAIL));
  right_click(h, NAME);
  assert_eq!(menu(h), field_menu(&["Cut disabled", "Copy disabled", "Paste", "Select All"]));
  let (m, r) = (h.rect(Id::of(NAME).key("edit").key("menu")).unwrap(), h.rect(Id::of(NAME)));
  assert_eq!((m.x, m.y), (r.unwrap().x + 12.0, r.unwrap().y + 8.0), "at the pointer");
  // The ring stays on the field.
  let ring = h.render().pixel(r.unwrap().x + 30.0, r.unwrap().y - 2.0);
  assert!(ring[2] > ring[0] + 40, "{ring:?}");

  h.key(NamedKey::Escape, NONE);
  h.frame();
  assert!(menu(h).is_empty());
  assert_eq!(h.focus_id(), Some(Id::of(NAME)));
  right_click(h, NAME);
  choose(h, "Select All");
  assert_eq!(sel(h, NAME), (0, 5));
  right_click(h, NAME);
  assert_eq!(menu(h), field_menu(&["Cut", "Copy", "Paste", "Select All"]));
  choose(h, "Cut");
  assert_eq!((clipboard(h).as_deref(), h.app().name.as_str()), (Some("hello"), ""));
  assert_eq!(h.app().changes.last(), Some(&NAME));
}

/// With the platform's own menus the edit menu is asked for at the pointer, not drawn: its
/// items enabled as they can act; the answer runs in the field, and a dismissal ends it, the
/// field keeping its focus.
#[test]
fn a_native_edit_menu_is_asked_for_and_answered() {
  let h = &mut fields_on(Os::Mac, "hello", "moon");
  h.set_native_menus(true);
  h.key(Key::Char('a'), CMD);
  right_click(h, NAME);
  assert!(menu(h).is_empty(), "nothing drawn");

  let r = h.rect(Id::of(NAME)).unwrap();
  let (at, asked) = h.context_menu(Some("Copy")).expect("a menu asked for");
  assert_eq!((at.x, at.y), (r.x + 12.0, r.y + 8.0), "at the pointer");
  let items: Vec<_> = asked.items().iter().map(|i| (i.label(), i.is_enabled())).collect();
  let mut want = vec![("Cut", true), ("Copy", true), ("Paste", true), ("", false)];
  want.push(("Select All", true));
  if character_palette::available().is_ok() {
    want.extend([("", false), ("Emoji & Symbols", true)]);
  }

  assert_eq!(items, want);
  assert!(matches!(asked.items()[3], nimbo::Item::Divider));

  h.frame();
  assert_eq!(clipboard(h).as_deref(), Some("hello"));

  // Open until it answers: the field keeps its focus look, then its focus.
  h.clipboard().write("".into());
  h.key(NamedKey::ArrowRight, NONE);
  right_click(h, NAME);
  assert!(h.menu_open(Id::of(NAME).key("edit")));
  let (_, asked) = h.context_menu(None).unwrap();
  let on = asked.items().iter().filter(|i| i.action().is_some()).map(|i| i.is_enabled());
  let on: Vec<_> = on.take(4).collect();
  assert_eq!(on, [false, false, false, true], "nothing selected, nothing to paste");
  h.frame();
  assert!(!h.menu_open(Id::of(NAME).key("edit")));
  assert_eq!((h.focus_id(), h.app().name.as_str()), (Some(Id::of(NAME)), "hello"));
  assert!(h.context_menu(None).is_none(), "asked once");
}

/// On the Mac a Control-click is the secondary click from its press on: the selection stays as
/// it was (the press neither moves the caret nor selects as it is let go), and the menu's Paste
/// replaces only the selection.
#[test]
fn a_control_click_keeps_the_selection_for_its_menu() {
  let h = &mut fields_on(Os::Mac, "hello world", "XY");
  h.set_native_menus(true);
  h.key(NamedKey::ArrowLeft, Modifiers::ALT | SHIFT);

  let r = h.rect(Id::of(NAME)).unwrap();
  let (pos, button) = (nimbo::Point::new(r.x + 12.0, r.y + 8.0), nimbo::MouseButton::Left);
  h.move_to(pos.x, pos.y);
  h.event(Event::MouseDown { pos, button, clicks: 1, mods: CTRL });
  h.frame();
  h.event(Event::MouseUp { pos, button, mods: CTRL });
  h.frame();

  assert!(h.context_menu(Some("Paste")).is_some(), "its menu asked for");
  h.frame();
  assert_eq!(h.app().name, "hello XY");
}

/// Paste in the edit menu pastes the clipboard's text; with none it is disabled.
#[test]
fn the_edit_menus_paste_pastes() {
  let h = &mut fields_on(Os::Linux, "", "moon");
  right_click(h, NAME);
  choose(h, "Paste");
  assert_eq!(h.app().name, "moon");
  assert_eq!(h.focus_id(), Some(Id::of(NAME)));

  h.clipboard().write("".into());
  right_click(h, NAME);
  let want = field_menu(&["Cut disabled", "Copy disabled", "Paste disabled", "Select All"]);
  assert_eq!(menu(h), want);
}

/// A password's edit menu copies and cuts nothing, its text selected or not.
#[test]
fn a_passwords_edit_menu_has_no_copy_or_cut() {
  let h = &mut fields_on(Os::Mac, "", "moon");
  h.click_id(Id::of(PASSWORD));
  h.type_text("secret");
  h.key(Key::Char('a'), Os::Mac.cmd());
  right_click(h, PASSWORD);
  assert_eq!(menu(h), ["Cut disabled", "Copy disabled", "Paste", "Select All"]);
  choose(h, "Copy");
  assert_eq!(clipboard(h).as_deref(), Some("moon"));
}

/// Selectable text's edit menu has Copy and Select All only.
#[test]
fn selectable_texts_edit_menu_copies() {
  let h = &mut fields();
  right_click(h, ABOUT);
  assert_eq!(menu(h), ["Copy disabled", "Select All"]);
  assert_eq!(h.focus_id(), Some(Id::of(ABOUT).key("edit").key("menu")));
  choose(h, "Select All");
  right_click(h, ABOUT);
  assert_eq!(menu(h), ["Copy", "Select All"]);
  choose(h, "Copy");
  assert_eq!(clipboard(h).as_deref(), Some(TEXT));
}
