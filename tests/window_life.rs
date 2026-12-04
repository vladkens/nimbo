// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Tests through the harness of a window that refuses its close: a request with nothing to save
//! goes on; one with unsaved text is kept and asks, then closes on the answer or stays.

mod app {
  //! A note that asks before it closes with unsaved text: a close request then shows its question
  //! in the window, whose answers close the window or keep it.

  use nimbo::{App, Cx, Event, Ui};

  pub const DISCARD: &str = "Don't Save";
  pub const CANCEL: &str = "Cancel";

  #[derive(Default)]
  pub struct Note {
    pub edited: bool,
    pub asking: bool,
  }

  impl App for Note {
    fn event(&mut self, _: &mut Cx, ev: &Event) -> bool {
      match ev {
        Event::CloseRequest if self.edited => {
          self.asking = true;
          true
        }
        _ => false,
      }
    }

    fn view(&mut self, ui: &mut Ui) {
      if !self.asking {
        return;
      }

      if ui.button(DISCARD).clicked {
        ui.window().close();
      }

      if ui.button(CANCEL).clicked {
        self.asking = false;
      }
    }
  }
}

use app::{CANCEL, DISCARD, Note};
use nimbo::a11y::Role;
use nimbo::{Event, Harness, Size};

fn note(edited: bool) -> Harness<Note> {
  let mut h = Harness::new(Note { edited, asking: false }, Size::new(300.0, 200.0), 1.0);
  h.frame();
  h
}

fn click(h: &mut Harness<Note>, name: &str) {
  let b = h.find(Role::Button, name).unwrap_or_else(|| panic!("{name}: {}", h.a11y()));
  h.click(b.rect.x + b.rect.w / 2.0, b.rect.y + b.rect.h / 2.0);
  h.frame();
}

/// Nothing to save: the request is unused, so the window closes as asked.
#[test]
fn a_close_with_nothing_to_save_goes_on() {
  let mut h = note(false);
  assert!(!h.event(Event::CloseRequest));
  assert!(!h.app().asking && !h.is_closed());
}

/// Unsaved: the request is used, the window stays and asks; Cancel keeps it, and Don't Save at the
/// next request closes it, without asking again.
#[test]
fn a_close_with_unsaved_text_asks_first() {
  let mut h = note(true);
  assert!(h.event(Event::CloseRequest));
  assert!(h.needs_frame(), "the question shows");
  h.frame();
  click(&mut h, CANCEL);
  assert!(!h.app().asking && !h.is_closed());

  assert!(h.event(Event::CloseRequest));
  h.frame();
  click(&mut h, DISCARD);
  assert!(h.is_closed());
}
