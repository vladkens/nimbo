// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A window's system alert ([Alert::show]): asked for once as it opens, up by its id until the
//! platform's answer comes in a later pass ([Event::Alert]), which it returns then.

use super::Ui;
use crate::alert::{Alert, AlertAnswer};
use crate::app::Event;

/// The alert shown for an id, waiting for its answer.
struct Asked<A>(Option<Alert<A>>);

impl<A> Default for Asked<A> {
  fn default() -> Self {
    Self(None)
  }
}

impl<A: 'static> Alert<A> {
  /// Shows the alert over the window while `open`, as SwiftUI's `.alert(isPresented:)`: the OS's
  /// panel (a sheet on macOS) once this frame is built, the window drawing on, its answer once a
  /// button closed it (`open` is then false). Its id is the next element's ([Ui::take_id]): name
  /// it (`ui.id("delete")`) beside another. Set false meanwhile, the alert stays until answered;
  /// several asked at once show one after another where the OS queues them (macOS's sheets) and
  /// together elsewhere.
  pub fn show(self, ui: &mut Ui, open: &mut bool) -> Option<AlertAnswer<A>> {
    let id = ui.take_id();
    let answer = ui.st.take(id, |e| match e {
      Event::Alert { button, suppressed, .. } => Some((*button, *suppressed)),
      _ => None,
    });
    if let Some((button, suppressed)) = answer {
      *open = false;
      // The one shown, unless its state went with a view that stopped building it.
      let shown = ui.state::<Asked<A>>(id).0.take();
      return Some(shown.unwrap_or(self).answer(button, suppressed));
    }

    let up = ui.st.alerts_up.contains(&id);
    if *open && !up {
      ui.st.alerts_up.push(id);
      ui.st.alerts.push((id, self.tagged()));
      ui.state::<Asked<A>>(id).0 = Some(self);
    } else if up {
      ui.state::<Asked<A>>(id);
    }

    None
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::menu::ButtonRole;
  use crate::scene::Size;
  use crate::{App, Harness};

  /// Two alerts of one window, each open while its flag is, and their last answers.
  #[derive(Default)]
  struct Two {
    open: [bool; 2],
    shown: bool,
    answers: Vec<(usize, AlertAnswer<&'static str>)>,
  }

  impl App for Two {
    fn view(&mut self, ui: &mut Ui) {
      for (i, name) in ["first", "second"].into_iter().enumerate().filter(|_| self.shown) {
        let a = Alert::new(name).message("Sure?").button("Go", ButtonRole::Confirm, "go");
        let a = a.button("Cancel", ButtonRole::Cancel, "keep").suppression_toggle("Don't ask");
        if let Some(answer) = a.show(ui.id(name), &mut self.open[i]) {
          self.answers.push((i, answer));
        }
      }
    }
  }

  #[test]
  fn an_alert_is_asked_once_and_answers_the_one_that_asked() {
    let mut h = Harness::new(Two { shown: true, ..Two::default() }, Size::new(100.0, 100.0), 1.0);
    h.frame();
    assert!(h.alert(None, false).is_none(), "none open");
    h.app_mut().open = [true, true];
    h.frame();
    h.frame();

    let asked = h.alert(Some("Go"), true).expect("the first");
    assert_eq!((asked.title(), asked.get_message()), ("first", "Sure?"));
    let roles: Vec<_> =
      asked.buttons().iter().map(|b| (b.label(), b.role(), *b.action())).collect();
    assert_eq!(roles, [("Go", ButtonRole::Confirm, 0), ("Cancel", ButtonRole::Cancel, 1)]);
    assert_eq!(h.app().open, [false, true]);
    let go = AlertAnswer { action: Some("go"), suppressed: true };
    assert_eq!(h.app().answers, [(0, go)]);

    // Escape: the Cancel button's action.
    assert_eq!(h.alert(None, false).map(|a| a.title().to_owned()).as_deref(), Some("second"));
    let keep = AlertAnswer { action: Some("keep"), suppressed: false };
    assert_eq!(h.app().answers.last(), Some(&(1, keep)));
    assert!(h.alert(None, false).is_none(), "each asked once");
  }

  /// An answer that comes while the view no longer builds the alert, its state gone, still closes
  /// it once it is built again.
  #[test]
  fn an_answer_reaches_an_alert_built_again() {
    let mut h = Harness::new(Two { shown: true, ..Two::default() }, Size::new(100.0, 100.0), 1.0);
    h.app_mut().open[0] = true;
    h.frame();
    h.app_mut().shown = false;
    h.frame();
    h.frame();
    h.app_mut().shown = true;
    h.frame();
    h.alert(Some("Cancel"), false).expect("asked");
    assert!(h.alert(None, false).is_none(), "not asked again while up");
    assert_eq!(h.app().answers.len(), 1);
    assert!(!h.app().open[0]);
  }
}
