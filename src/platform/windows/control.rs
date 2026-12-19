// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A Win32 window as the app controls it: the content size it asks for, its size limits for
//! WM_GETMINMAXINFO, its title, place, minimizing, maximizing, full screen and level, topmost or
//! not ([crate::WindowControl]), done after the message or frame that asked, outside the window's
//! borrow, and its state told back to the app on WM_MOVE and WM_SIZE ([Window::tell]).
//!
//! Full screen is the borderless window over its whole monitor (Raymond Chen's "How do I switch
//! a window between normal and fullscreen?"): its style without the frame, its placement kept to
//! go back to.

use std::cell::RefCell;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LRESULT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
  GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Window, app, panel, place, wide, with, with_window};
use crate::app::Event;
use crate::platform::points;
use crate::scene::{Point, Size};
use crate::shell;
use crate::window::{Control, WindowLevel, WindowState};

/// The window's style and placement before it went full screen, to go back to.
pub(super) type Full = (WINDOW_STYLE, WINDOWPLACEMENT);

impl Window {
  /// The window as it is now ([WindowState]); minimized, its place and size before.
  fn state(&self) -> WindowState {
    let last = self.rt.window_state();
    if unsafe { IsIconic(self.hwnd) } != 0 {
      return WindowState { minimized: true, ..last };
    }

    let k = dpi(self.hwnd) as f32 / 96.0;
    let r = rect(self.hwnd);
    let (w, h) = self.client();
    let full_screen = self.full.is_some();
    WindowState {
      position: Some(Point::new(r.left as f32 / k, r.top as f32 / k)),
      size: Size::new(points(w.max(0) as u32, k), points(h.max(0) as u32, k)),
      minimized: false,
      zoomed: unsafe { IsZoomed(self.hwnd) } != 0 && !full_screen,
      full_screen,
    }
  }

  /// Tells the app the window's state ([Event::Window]), which the runtime drops when the same.
  pub(super) fn tell(&mut self) {
    // Coming back from minimized, the window is out of it a moment before it leaves the place
    // Windows keeps minimized windows at.
    let restoring = unsafe { IsIconic(self.hwnd) } == 0 && rect(self.hwnd).left <= -32000;
    if self.overlay.is_none() && !restoring {
      let s = self.state();
      self.send(Event::Window(s));
    }
  }
}

/// The window's DPI.
fn dpi(hwnd: HWND) -> u32 {
  unsafe { GetDpiForWindow(hwnd) }
}

/// The window's rect on the screen, its invisible resize borders in.
fn rect(hwnd: HWND) -> RECT {
  let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
  unsafe { GetWindowRect(hwnd, &mut r) };
  r
}

/// The window size of a content `size` in points at `dpi` with `style` and its menu bar if it
/// has one (`bar`), in pixels.
fn outer(size: Size, style: WINDOW_STYLE, bar: bool, dpi: u32) -> (i32, i32) {
  let k = dpi as f32 / 96.0;
  let (w, h) = ((size.w * k).ceil() as i32, (size.h * k).ceil() as i32);
  let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
  unsafe { AdjustWindowRectExForDpi(&mut rc, style, bar.into(), 0, dpi) };
  (rc.right - rc.left, rc.bottom - rc.top)
}

/// WM_GETMINMAXINFO: the least window size and the largest ([crate::Config::max]), the content's
/// at the window's DPI plus the frame, which a maximized window keeps to too, one in full screen
/// not. False before the window is stored, when it has none yet.
pub(super) fn limits(hwnd: HWND, info: &mut MINMAXINFO) -> bool {
  let Some((min, max, style)) = with(|w| (w.min, w.max.filter(|_| w.full.is_none()), w.style))
  else {
    return false;
  };
  let (dpi, bar) = (dpi(hwnd), app::bar::shown(hwnd));
  (info.ptMinTrackSize.x, info.ptMinTrackSize.y) = outer(min, style, bar, dpi);
  if let Some(max) = max {
    let (w, h) = outer(max, style, bar, dpi);
    (info.ptMaxTrackSize.x, info.ptMaxTrackSize.y) = (w, h);
    (info.ptMaxSize.x, info.ptMaxSize.y) = (w, h);
  }

  true
}

/// Resizes the client area to the size the app asked for ([crate::Runtime::take_resize]) at the
/// window's DPI, keeping its top-left corner; the least and largest sizes take it in first, as
/// WM_GETMINMAXINFO holds SetWindowPos to them too. Outside the window's borrow: WM_SIZE draws.
pub(super) fn apply_resize(hwnd: HWND) -> bool {
  let want = with(|w| {
    let size = w.rt.take_resize()?;
    w.min = Size::new(w.min.w.min(size.w), w.min.h.min(size.h));
    w.max = w.max.map(|m| Size::new(m.w.max(size.w), m.h.max(size.h)));
    Some((size, w.style))
  });
  let Some((size, style)) = want.flatten() else { return false };

  let dpi = dpi(hwnd);
  let k = dpi as f32 / 96.0;
  let (w, h) = ((size.w * k).round() as i32, (size.h * k).round() as i32);
  let mut rc = RECT { left: 0, top: 0, right: w, bottom: h };
  unsafe { AdjustWindowRectExForDpi(&mut rc, style, app::bar::shown(hwnd).into(), 0, dpi) };
  let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
  let (cx, cy) = (rc.right - rc.left, rc.bottom - rc.top);
  unsafe { SetWindowPos(hwnd, null_mut(), 0, 0, cx, cy, flags) };
  if let Some(anchor) = with(|w| w.overlay).flatten() {
    place(hwnd, anchor, false);
  }

  panel::place(hwnd);
  true
}

/// Does what the app asked of window `hwnd` ([crate::Runtime::take_controls]), in order; an
/// overlay only takes a title, a tray window no level. Outside the window's borrow: a move or a
/// resize sends its messages. Returns whether it asked anything.
pub(super) fn apply(hwnd: HWND) -> bool {
  let ours = |w: &mut Window| (w.rt.take_controls(), w.overlay.is_some(), w.tray.is_some());
  let Some((asked, overlay, tray)) = with_window(hwnd, ours) else {
    return false;
  };

  let any = !asked.is_empty();
  // Closed once the rest is done, from the loop.
  if asked.contains(&Control::Close)
    && let Some(id) = app::shell::id(hwnd)
  {
    shell::close_later(id);
  }

  for c in asked {
    let Some((full, style)) = with_window(hwnd, |w| (w.full.is_some(), w.style)) else {
      return any;
    };
    let (minimized, zoomed) = unsafe { (IsIconic(hwnd) != 0, IsZoomed(hwnd) != 0) };
    let placed = !(overlay || minimized || zoomed || full);
    let fixed = overlay || style & WS_THICKFRAME == 0;
    let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;

    match c {
      Control::Title(t) => _ = unsafe { SetWindowTextW(hwnd, wide(&t).as_ptr()) },
      Control::Center if placed => {
        let (m, r) = (monitor(hwnd).rcWork, rect(hwnd));
        let x = m.left + (m.right - m.left - (r.right - r.left)) / 2;
        let y = m.top + (m.bottom - m.top - (r.bottom - r.top)) / 2;
        unsafe { SetWindowPos(hwnd, null_mut(), x, y, 0, 0, flags) };
      }
      Control::Position(at) if placed => move_to(hwnd, at, None),
      Control::Place(at, k) if placed => move_to(hwnd, at, Some(k)),
      Control::Minimize if !overlay => _ = unsafe { ShowWindow(hwnd, SW_MINIMIZE) },
      Control::Zoom if !fixed && !full => zoom(hwnd, zoomed),
      Control::FullScreen if !fixed => full_screen(hwnd),
      Control::Level(l) if !(overlay || tray) => {
        let after = if l == WindowLevel::Floating { HWND_TOPMOST } else { HWND_NOTOPMOST };
        let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        unsafe { SetWindowPos(hwnd, after, 0, 0, 0, 0, keep) };
      }
      _ => {}
    }
  }

  any
}

/// Moves window `hwnd`'s top-left to `at`, at scale `k` (a display's, [Control::Place]), else the
/// window's own, as [WindowState::position] tells it: displays' points overlap at mixed scales.
fn move_to(hwnd: HWND, at: Point, k: Option<f32>) {
  let k = k.unwrap_or(dpi(hwnd) as f32 / 96.0);
  let (x, y) = ((at.x * k).round() as i32, (at.y * k).round() as i32);
  let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
  unsafe { SetWindowPos(hwnd, null_mut(), x, y, 0, 0, flags) };
}

/// Maximizes window `hwnd`, or restores it when `zoomed`; hidden, it shows so later, as
/// maximizing shows a window on Windows ([shows_zoomed]).
fn zoom(hwnd: HWND, zoomed: bool) {
  if unsafe { IsWindowVisible(hwnd) } == 0 {
    return zoom_hidden(hwnd);
  }

  unsafe { ShowWindow(hwnd, if zoomed { SW_RESTORE } else { SW_MAXIMIZE }) };
}

thread_local! {
  /// The hidden windows asked to zoom: maximizing shows a window on Windows, so they show
  /// maximized ([shows_zoomed]).
  static ZOOMED: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) };
}

/// Hidden window `hwnd` asked to zoom: it will show maximized, or no longer.
fn zoom_hidden(hwnd: HWND) {
  ZOOMED.with_borrow_mut(|z| match z.iter().position(|&h| h == hwnd as isize) {
    Some(i) => _ = z.swap_remove(i),
    None => z.push(hwnd as isize),
  });
}

/// Whether window `hwnd`, showing, shows maximized ([zoom_hidden]): once.
pub(super) fn shows_zoomed(hwnd: HWND) -> bool {
  ZOOMED
    .with_borrow_mut(|z| z.iter().position(|&h| h == hwnd as isize).map(|i| z.swap_remove(i)))
    .is_some()
}

/// `WM_CLOSE` (the close button, Alt-F4, the system or taskbar menu's Close, Close Window): the
/// app may keep the window ([shell::close_requested]); `None` lets DefWindowProc destroy it.
pub(super) fn closing(hwnd: HWND, msg: u32) -> Option<LRESULT> {
  let id = app::shell::id(hwnd).filter(|_| msg == WM_CLOSE)?;
  (!shell::close_requested(id)).then_some(0)
}

/// The monitor window `hwnd` is on, or the nearest.
fn monitor(hwnd: HWND) -> MONITORINFO {
  let mut info =
    MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..unsafe { std::mem::zeroed() } };
  unsafe { GetMonitorInfoW(MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST), &mut info) };
  info
}

/// Takes window `hwnd` over its whole monitor without its frame, or back to its style and
/// placement before (maximized again if it was).
fn full_screen(hwnd: HWND) {
  let changed = SWP_NOOWNERZORDER | SWP_FRAMECHANGED;
  match with_window(hwnd, |w| w.full.take()).flatten() {
    Some((style, placement)) => unsafe {
      SetWindowLongW(hwnd, GWL_STYLE, style as i32);
      SetWindowPlacement(hwnd, &placement);
      let keep = SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER;
      SetWindowPos(hwnd, null_mut(), 0, 0, 0, 0, keep | changed);
    },
    None => {
      let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..unsafe { std::mem::zeroed() }
      };
      let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as WINDOW_STYLE;
      unsafe { GetWindowPlacement(hwnd, &mut placement) };

      // Kept first: the move's WM_SIZE tells the app it is in full screen.
      with_window(hwnd, |w| w.full = Some((style, placement)));
      let m = monitor(hwnd).rcMonitor;
      let (w, h) = (m.right - m.left, m.bottom - m.top);
      unsafe {
        SetWindowLongW(hwnd, GWL_STYLE, (style & !WS_OVERLAPPEDWINDOW) as i32);
        SetWindowPos(hwnd, HWND_TOP, m.left, m.top, w, h, changed);
      }
    }
  }
}
