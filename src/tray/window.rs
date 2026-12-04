// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The window at a tray icon ([crate::Config::tray_window]): where it goes beside the icon
//! ([place]), and what a click on the icon does while it shows ([Shown]): it closes the window
//! instead of opening another, also where the click took the focus first and the window closed
//! as it lost it (Windows' taskbar, a Linux panel).

use std::cell::RefCell;
use std::time::{Duration, Instant};

use crate::geom::{Point, Rect, Size};
use crate::platform::shell as imp;
use crate::shell;

/// Points between the icon and the window, and between the window and the work area's edges.
const GAP: f32 = 4.0;

/// A window closed as it lost the focus this long before a click on its icon closed as that
/// click took the focus (mouse down to up).
const SAME_CLICK: Duration = Duration::from_millis(500);

/// The top-left corner of a window of `size` at a tray icon's frame `icon` in the work area
/// `area` (points, y down): under an icon above the area (a menu bar), at its left as a menu;
/// above one below it (a taskbar), centred; beside one at a side; for an icon inside it (the
/// overflow, a panel's point), under it in the top half, above in the bottom one.
pub(crate) fn place(icon: Rect, size: Size, area: Rect) -> Point {
  let (right, bottom) = (area.x + area.w, area.y + area.h);
  let under = Point::new(icon.x, icon.y + icon.h + GAP);
  let above = Point::new(icon.x + (icon.w - size.w) / 2.0, icon.y - size.h - GAP);
  let at = match () {
    _ if icon.y + icon.h <= area.y + 1.0 => under,
    _ if icon.y >= bottom - 1.0 => above,
    _ if icon.x + icon.w <= area.x + 1.0 => Point::new(icon.x + icon.w + GAP, icon.y),
    _ if icon.x >= right - 1.0 => Point::new(icon.x - size.w - GAP, icon.y),
    _ if icon.y + icon.h / 2.0 < area.y + area.h / 2.0 => under,
    _ => above,
  };

  // Inside the area, its top-left corner first where the window is larger.
  let fit = |v: f32, lo: f32, hi: f32| v.min(hi).max(lo);
  let x = fit(at.x, area.x + GAP, right - size.w - GAP);
  let y = fit(at.y, area.y + GAP, bottom - size.h - GAP);
  Point::new(x.round(), y.round())
}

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

  /// The menu bar's icon at 1000, 0 (24 high), the work area under it.
  const MAC: Rect = Rect::new(0.0, 24.0, 1440.0, 876.0);

  #[test]
  fn under_a_menu_bar_as_a_menu() {
    let icon = Rect::new(1000.0, 0.0, 30.0, 24.0);
    assert_eq!(place(icon, Size::new(300.0, 200.0), MAC), Point::new(1000.0, 28.0));
    // Near the screen's right edge it moves left, inside.
    let icon = Rect::new(1400.0, 0.0, 30.0, 24.0);
    assert_eq!(place(icon, Size::new(300.0, 200.0), MAC), Point::new(1136.0, 28.0));
  }

  /// Windows: the taskbar at the bottom (the area ends at 1032 of 1080), on the left, on the right.
  #[test]
  fn above_a_taskbar_centred() {
    let area = Rect::new(0.0, 0.0, 1920.0, 1032.0);
    let icon = Rect::new(1700.0, 1040.0, 24.0, 32.0);
    assert_eq!(place(icon, Size::new(320.0, 240.0), area), Point::new(1552.0, 788.0));
    let at_the_corner = Rect::new(1900.0, 1040.0, 24.0, 32.0);
    assert_eq!(place(at_the_corner, Size::new(320.0, 240.0), area).x, 1596.0);

    let left = Rect::new(48.0, 0.0, 1872.0, 1080.0);
    let icon = Rect::new(8.0, 900.0, 32.0, 24.0);
    assert_eq!(place(icon, Size::new(320.0, 240.0), left), Point::new(52.0, 836.0));
    let right = Rect::new(0.0, 0.0, 1872.0, 1080.0);
    let icon = Rect::new(1880.0, 100.0, 32.0, 24.0);
    assert_eq!(place(icon, Size::new(320.0, 240.0), right), Point::new(1548.0, 100.0));
  }

  /// A point inside the area (a Linux panel's click, the overflow's icon): towards the middle.
  #[test]
  fn from_a_point_inside_towards_the_middle() {
    let area = Rect::new(0.0, 32.0, 1920.0, 1048.0);
    let top = Rect::new(900.0, 40.0, 0.0, 0.0);
    assert_eq!(place(top, Size::new(200.0, 100.0), area), Point::new(900.0, 44.0));
    let bottom = Rect::new(900.0, 1000.0, 0.0, 0.0);
    assert_eq!(place(bottom, Size::new(200.0, 100.0), area), Point::new(800.0, 896.0));
  }

  /// A window larger than the area keeps its top-left corner in it.
  #[test]
  fn too_large_keeps_its_corner_in() {
    let icon = Rect::new(1000.0, 0.0, 30.0, 24.0);
    assert_eq!(place(icon, Size::new(2000.0, 2000.0), MAC), Point::new(4.0, 28.0));
  }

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
