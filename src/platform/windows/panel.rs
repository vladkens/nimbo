// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Tray windows on Windows ([crate::Config::tray_window]): a frameless popup, topmost, out of
//! the taskbar and Alt+Tab (a tool window), its corners rounded by DWM on Windows 11, placed at
//! its icon in the work area of the monitor the icon is on and brought to the foreground (the
//! click on the icon lets the app take it); it closes as it is deactivated. Screen points are a
//! monitor's pixels over its DPI's scale, as a window's place ([crate::Window]) has them.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
  DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::{
  EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO,
  MonitorFromPoint,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{shown, with_window};
use crate::geom::{Point, Rect};
use crate::shell::close_later;
use crate::tray::window::{dismissed, place as at_icon};

/// A tray window's style and extended style.
pub(super) const STYLE: (WINDOW_STYLE, WINDOW_EX_STYLE) =
  (WS_POPUP, WS_EX_TOOLWINDOW | WS_EX_TOPMOST);

/// Rounds the corners of tray window `hwnd` where DWM does (Windows 11; nothing before).
pub(super) fn round(hwnd: HWND) {
  let pref = DWMWCP_ROUND;
  let size = size_of_val(&pref) as u32;
  unsafe {
    DwmSetWindowAttribute(
      hwnd,
      DWMWA_WINDOW_CORNER_PREFERENCE as u32,
      (&raw const pref).cast(),
      size,
    )
  };
}

/// Places tray window `hwnd` at its icon and shows it in the foreground.
pub(crate) fn show(hwnd: HWND) {
  place(hwnd);
  shown(hwnd);
  unsafe {
    ShowWindow(hwnd, SW_SHOW);
    SetForegroundWindow(hwnd);
  }
}

/// Moves `hwnd`, if a tray window, to its icon in the work area of the icon's monitor, at its
/// size in points for that monitor's DPI.
pub(super) fn place(hwnd: HWND) {
  let Some((Some(icon), size)) = with_window(hwnd, |w| (w.tray, w.rt.size)) else { return };
  let monitor = monitor_of(icon);
  let (info, k) = info(monitor);
  with_window(hwnd, |w| w.scale = k);
  let area = points(info.rcWork, k);
  let at = at_icon(icon, size, area);
  let px = |v: f32| (v * k).round() as i32;
  let flags = SWP_NOACTIVATE;
  unsafe { SetWindowPos(hwnd, HWND_TOPMOST, px(at.x), px(at.y), px(size.w), px(size.h), flags) };
}

/// Tray window `hwnd` was deactivated: it closes, after the message that said so, without asking
/// its app ([crate::Event::CloseRequest] is the user's or the system's), as on macOS and Linux.
pub(super) fn deactivated(hwnd: HWND) {
  if with_window(hwnd, |w| w.tray.is_some()) != Some(true) {
    return;
  }

  match super::app::shell::id(hwnd) {
    Some(id) => {
      dismissed(id);
      close_later(id);
    }
    None => unsafe { _ = PostMessageW(hwnd, WM_CLOSE, 0, 0) },
  }
}

/// `monitor`'s rects and its DPI's scale.
fn info(monitor: HMONITOR) -> (MONITORINFO, f32) {
  let mut info =
    MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..unsafe { std::mem::zeroed() } };
  let (mut dpi, mut _y) = (96, 96);
  unsafe {
    GetMonitorInfoW(monitor, &mut info);
    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _y);
  }

  (info, dpi as f32 / 96.0)
}

/// `r` in pixels as points at scale `k`.
pub(super) fn points(r: RECT, k: f32) -> Rect {
  let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
  Rect::new(r.left as f32 / k, r.top as f32 / k, w / k, h / k)
}

/// The monitor of `r`'s pixels, and its scale.
pub(super) fn scale_at(r: RECT) -> f32 {
  let mid = POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 };
  info(unsafe { MonitorFromPoint(mid, MONITOR_DEFAULTTONEAREST) }).1
}

/// The monitor whose rect in its own points holds the middle of `r` (points), else the nearest
/// to it in pixels at 96 DPI.
fn monitor_of(r: Rect) -> HMONITOR {
  unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> i32 {
    // SAFETY: `all` is the vector below, for the call's length.
    unsafe { (*(all as *mut Vec<HMONITOR>)).push(m) };
    1
  }

  let mut all: Vec<HMONITOR> = Vec::new();
  unsafe { EnumDisplayMonitors(null_mut(), null_mut(), Some(each), &raw mut all as LPARAM) };
  let mid = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
  let found = all.into_iter().find(|&m| {
    let (info, k) = info(m);
    let p = points(info.rcMonitor, k);
    mid.x >= p.x && mid.x <= p.x + p.w && mid.y >= p.y && mid.y <= p.y + p.h
  });
  let near = || {
    let p = POINT { x: mid.x as i32, y: mid.y as i32 };
    unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) }
  };
  found.unwrap_or_else(near)
}
