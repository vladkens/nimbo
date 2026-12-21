// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The window at a tray icon ([crate::Config::tray_window]), placed as an overlay at it
//! ([crate::Anchor::Icon]): what a click on the icon does while it shows ([Shown]): it closes the
//! window instead of opening another, also where the click took the focus first and the window
//! closed as it lost it (Windows' taskbar, a Linux panel).

use std::cell::RefCell;
use std::time::{Duration, Instant};

use crate::platform::shell as imp;
use crate::shell;

/// A window closed as it lost the focus this long before a click on its icon closed as that
/// click took the focus (mouse down to up).
const SAME_CLICK: Duration = Duration::from_millis(500);

/// The tray windows open and the tray whose click opened each, by its state's address (`None`:
/// opened otherwise); the last one closed as it lost the focus; the tray whose click runs the
/// app's callback now.
#[derive(Default)]
struct Shown {
  open: Vec<(u64, Option<usize>)>,
  dismissed: Option<(Option<usize>, Instant)>,
  clicking: Option<usize>,
}

impl Shown {
  fn opened(&mut self, id: u64) {
    self.open.push((id, self.clicking));
  }

  fn dismissed(&mut self, id: u64, now: Instant) {
    if let Some(&(_, tray)) = self.open.iter().find(|w| w.0 == id) {
      self.dismissed = Some((tray, now));
    }
  }

  /// A click on tray `tray`'s icon at `now`, `is_open` saying which windows are still open: the
  /// tray windows to close (all of them), and whether the click goes to the app, which it does
  /// unless one of its own was open or closed as this click took the focus.
  fn click(
    &mut self,
    tray: usize,
    now: Instant,
    is_open: impl Fn(u64) -> bool,
  ) -> (Vec<u64>, bool) {
    self.open.retain(|w| is_open(w.0));
    let shown = self.open.iter().any(|w| w.1 == Some(tray));
    let same = self
      .dismissed
      .take()
      .is_some_and(|(t, at)| t == Some(tray) && now.saturating_duration_since(at) < SAME_CLICK);
    let close = self.open.drain(..).map(|w| w.0).collect();
    (close, !shown && !same)
  }
}

thread_local! {
  static SHOWN: RefCell<Shown> = RefCell::default();
}

/// Tray window `id` opened ([crate::Main::open]), of the tray whose click runs now, if any.
pub(crate) fn opened(id: u64) {
  SHOWN.with_borrow_mut(|s| s.opened(id));
}

/// Tray window `id` lost the focus: the platform closes it next.
pub(crate) fn dismissed(id: u64) {
  SHOWN.with_borrow_mut(|s| s.dismissed(id, Instant::now()));
}

/// A click on the icon of the tray at `tray` (its state's address): the tray windows close, and
/// `call` runs unless one of this tray's was open, the windows it opens then the tray's.
pub(crate) fn clicked(tray: usize, call: impl FnOnce()) {
  let (close, go) = SHOWN.with_borrow_mut(|s| s.click(tray, Instant::now(), shell::is_open));
  for id in close {
    imp::close(id);
  }

  if go {
    let before = SHOWN.with_borrow_mut(|s| s.clicking.replace(tray));
    call();
    SHOWN.with_borrow_mut(|s| s.clicking = before);
  }
}

/// Every tray window closes: a tray's menu opens.
pub(crate) fn close_all() {
  let open = SHOWN.with_borrow_mut(|s| std::mem::take(&mut s.open));
  for (id, _) in open {
    imp::close(id);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A click closes the tray windows; it opens another unless one of its own tray's was open,
  /// or closed as this click took the focus.
  #[test]
  fn a_click_on_the_icon_toggles() {
    let (mut s, t0) = (Shown::default(), Instant::now());
    let all = |_| true;
    assert_eq!(s.click(1, t0, all), (vec![], true), "nothing open");

    s.clicking = Some(1);
    s.opened(10);
    s.clicking = None;
    assert_eq!(s.click(1, t0, all), (vec![10], false), "open: it closes");
    assert_eq!(s.click(1, t0, |_| false), (vec![], true), "closed: another");

    s.clicking = Some(1);
    s.opened(11);
    s.clicking = None;
    assert_eq!(s.click(2, t0, all), (vec![11], true), "another tray's: it closes, this opens");

    s.clicking = Some(1);
    s.opened(12);
    s.clicking = None;
    s.dismissed(12, t0);
    let gone = |_| false;
    assert_eq!(s.click(1, t0 + Duration::from_millis(150), gone), (vec![], false), "same click");
    s.dismissed(12, t0);
    assert_eq!(s.click(1, t0 + Duration::from_secs(1), gone), (vec![], true), "a later one");
    s.dismissed(99, t0);
    assert_eq!(s.click(1, t0, gone), (vec![], true), "not a tray window");

    s.opened(13);
    assert_eq!(s.click(1, t0, all), (vec![13], true), "opened otherwise: it closes, this opens");
  }
}
