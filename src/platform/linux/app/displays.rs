// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The displays on Linux ([crate::system::displays]): GDK's monitors on the default display, their
//! geometry and work area in points, GDK's over the desktop's zoom as a window's place is
//! (handed in, [zoomed]; Wayland's work area is the whole monitor: it tells no panels), named by
//! their model; their changes from the default screen's `monitors-changed` and
//! `size-changed`, connected once, as the screen lives as long as the display, and on X11 from
//! the root window's work area properties (a panel moved or resized), which GDK reads as asked
//! and signals nothing for.

use std::cell::Cell;
use std::ffi::{CStr, c_int, c_ulong};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use super::super::dl::fns;
use super::super::{Fp, P, S, display as backend, lib};
use crate::geom::Rect;
use crate::system::{Change, Display, notice};

fns!(Gdk {
  fn gdk_display_get_default() -> P;
  fn gdk_display_get_default_screen(display: P) -> P;
  fn gdk_display_get_n_monitors(display: P) -> c_int;
  fn gdk_display_get_monitor(display: P, n: c_int) -> P;
  fn gdk_display_get_primary_monitor(display: P) -> P;
  fn gdk_monitor_get_geometry(monitor: P, rect: *mut [c_int; 4]);
  fn gdk_monitor_get_workarea(monitor: P, rect: *mut [c_int; 4]);
  fn gdk_monitor_get_scale_factor(monitor: P) -> c_int;
  fn gdk_monitor_get_model(monitor: P) -> S;
  fn gdk_monitor_get_manufacturer(monitor: P) -> S;
  fn g_signal_connect_data(obj: P, signal: S, cb: Fp, data: P, free: Fp, flags: c_int)
    -> c_ulong;
  fn gdk_screen_get_root_window(screen: P) -> P;
  fn gdk_window_get_events(w: P) -> c_int;
  fn gdk_window_set_events(w: P, mask: c_int);
  fn gdk_window_add_filter(w: P, f: Fp, data: P);
});

/// `PropertyNotify`, and GDK's `GDK_STRUCTURE_MASK` and `GDK_PROPERTY_CHANGE_MASK`.
const PROPERTY_NOTIFY: c_int = 28;
const STRUCTURE: c_int = 1 << 15;
const PROPERTY_CHANGE: c_int = 1 << 16;

/// `XPropertyEvent`, up to the atom.
#[repr(C)]
struct Property {
  kind: c_int,
  serial: c_ulong,
  send_event: c_int,
  display: P,
  window: c_ulong,
  atom: c_ulong,
}

/// `gdk_x11_get_xatom_name_for_display`, X11's alone.
type AtomName = unsafe extern "C" fn(P, c_ulong) -> S;

fn gdk() -> Option<&'static Gdk> {
  static GDK: OnceLock<Option<Gdk>> = OnceLock::new();
  GDK.get_or_init(|| Gdk::load(&lib()?)).as_ref()
}

thread_local! {
  /// The screen's signals are connected (once: the screen outlives the loop).
  static CONNECTED: Cell<bool> = const { Cell::new(false) };
  /// The desktop's zoom, GDK's units a point.
  static ZOOM: Cell<f32> = const { Cell::new(1.0) };
}

/// The monitors, the primary first (X11's; Wayland has none: GDK's first); none without a display.
pub fn displays() -> Vec<Display> {
  let Some(g) = gdk() else { return Vec::new() };
  let display = unsafe { (g.gdk_display_get_default)() };
  if display.is_null() {
    return Vec::new();
  }

  let primary = unsafe { (g.gdk_display_get_primary_monitor)(display) };
  let n = unsafe { (g.gdk_display_get_n_monitors)(display) };
  let mut monitors: Vec<P> =
    (0..n).map(|i| unsafe { (g.gdk_display_get_monitor)(display, i) }).collect();
  monitors.retain(|m| !m.is_null());
  monitors.sort_by_key(|&m| m != primary);
  monitors.into_iter().enumerate().map(|(i, m)| monitor(g, i, m)).collect()
}

/// Monitor `m`, the `i`th: its rects, and its maker and model as its name.
fn monitor(g: &Gdk, i: usize, m: P) -> Display {
  let (mut frame, mut area) = ([0; 4], [0; 4]);
  // SAFETY: the display's monitor, and the rects GDK fills.
  unsafe { (g.gdk_monitor_get_geometry)(m, &mut frame) };
  unsafe { (g.gdk_monitor_get_workarea)(m, &mut area) };
  let k = ZOOM.get();
  let rect = |r: [c_int; 4]| {
    let [x, y, w, h] = r.map(|v| v as f32 / k);
    Rect::new(x, y, w, h)
  };
  let scale = unsafe { (g.gdk_monitor_get_scale_factor)(m) }.max(1) as f32 * k;

  let text = |s: S| (!s.is_null()).then(|| unsafe { CStr::from_ptr(s) }.to_string_lossy());
  let model = text(unsafe { (g.gdk_monitor_get_model)(m) });
  let maker = text(unsafe { (g.gdk_monitor_get_manufacturer)(m) });
  let name = match (maker, model) {
    (Some(a), Some(b)) if !b.starts_with(&*a) => format!("{a} {b}"),
    (_, Some(b)) => b.into_owned(),
    (Some(a), None) => a.into_owned(),
    (None, None) => format!("Display {}", i + 1),
  };

  Display { name, frame: rect(frame), visible_frame: rect(area), scale }
}

/// `monitors-changed` and `size-changed` of the default screen, on GTK's main loop.
pub fn watch() -> Result<(), String> {
  if CONNECTED.get() {
    return Ok(());
  }

  let g = gdk().ok_or("GTK did not load")?;
  let display = unsafe { (g.gdk_display_get_default)() };
  if display.is_null() {
    return Err("no display".into());
  }

  let screen = unsafe { (g.gdk_display_get_default_screen)(display) };
  for signal in [c"monitors-changed", c"size-changed"] {
    // SAFETY: the screen's signals, whose handler takes the screen and its data.
    unsafe {
      (g.g_signal_connect_data)(screen, signal.as_ptr(), changed as Fp, null_mut(), null(), 0)
    };
  }

  if !backend::wayland() {
    // GDK selects only the structure's events on the root (RandR's and XSettings'): kept.
    let root = unsafe { (g.gdk_screen_get_root_window)(screen) };
    let mask = unsafe { (g.gdk_window_get_events)(root) } | STRUCTURE | PROPERTY_CHANGE;
    unsafe { (g.gdk_window_set_events)(root, mask) };
    // SAFETY: a `GdkFilterFunc` on the root window, with the display for its data.
    unsafe { (g.gdk_window_add_filter)(root, on_root as Fp, display) };
  }

  CONNECTED.set(true);
  Ok(())
}

/// `GdkFilterFunc` of the root window's X events: a change of the work area (EWMH's, or GTK's
/// per monitor of a desktop, as Mutter sets them) is one of the displays'; GTK handles each.
unsafe extern "C" fn on_root(event: P, _: P, display: P) -> c_int {
  static NAME: OnceLock<Option<AtomName>> = OnceLock::new();
  // SAFETY: an `XEvent`, its type the first int, and of this type an `XPropertyEvent`.
  let e = unsafe { &*event.cast::<Property>() };
  let name = NAME.get_or_init(|| unsafe { lib()?.sym("gdk_x11_get_xatom_name_for_display\0") });
  if e.kind != PROPERTY_NOTIFY {
    return 0;
  }

  // SAFETY: GDK's name of an atom it interned, kept by it.
  let s = name.map_or(null(), |f| unsafe { f(display, e.atom) });
  let s = (!s.is_null()).then(|| unsafe { CStr::from_ptr(s) }.to_bytes());
  if s.is_some_and(|s| s == b"_NET_WORKAREA" || s.starts_with(b"_GTK_WORKAREAS")) {
    notice(Change::Displays);
  }

  0
}

/// The desktop's zoom is `z` from now ([super::super::settings::zoom]): the displays in points
/// change with it.
pub fn zoomed(z: f32) {
  if ZOOM.replace(z) != z {
    notice(Change::Displays);
  }
}

unsafe extern "C" fn changed(_: P, _: P) {
  notice(Change::Displays);
}
