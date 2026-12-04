// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Tray windows on Linux ([crate::Config::tray_window]): an undecorated toplevel kept above, out
//! of the taskbar and pager, that the window manager focuses as it shows and that closes as it
//! stops being the active window (`notify::is-active`), its own context menu's grab aside. On X11
//! it moves to its icon in the work area of the icon's monitor before it shows (`gtk_window_move`
//! before the map is the user's position, which window managers keep). Wayland lets no app place
//! itself, nor a popup without a parent: there it opens on XWayland's display (`DISPLAY`) to be
//! placed as on X11, the panel's point being the compositor's, drawn at XWayland's scale; with no
//! XWayland, a Wayland toplevel the compositor places.

use std::cell::RefCell;
use std::ffi::c_int;
use std::sync::OnceLock;

use super::app::gtk_menu;
use super::display::{is_wayland, wayland, xdisplay};
use super::dl::fns;
use super::{FALSE, Fp, P, TRUE, connect_id, lib};
use crate::geom::{Rect, Size};
use crate::tray::window::{dismissed, place as at_icon};

fns!(Gdk {
  fn gdk_display_get_default_screen(display: P) -> P;
  fn gtk_window_set_screen(w: P, screen: P);
  fn gtk_window_set_decorated(w: P, on: c_int);
  fn gtk_window_set_keep_above(w: P, on: c_int);
  fn gtk_window_set_skip_taskbar_hint(w: P, on: c_int);
  fn gtk_window_set_skip_pager_hint(w: P, on: c_int);
  fn gtk_window_set_type_hint(w: P, hint: c_int);
  fn gtk_window_is_active(w: P) -> c_int;
  fn gtk_window_move(w: P, x: c_int, y: c_int);
  fn gtk_widget_get_display(w: P) -> P;
  fn gtk_widget_get_window(w: P) -> P;
  fn gdk_window_move(w: P, x: c_int, y: c_int);
  fn gdk_display_get_monitor_at_point(display: P, x: c_int, y: c_int) -> P;
  fn gdk_monitor_get_workarea(monitor: P, rect: *mut [c_int; 4]);
  fn gtk_window_present_with_time(w: P, time: u32);
});

/// `GDK_WINDOW_TYPE_HINT_UTILITY`: no taskbar entry, kept by the window manager as a palette.
const UTILITY: c_int = 5;

fn gdk() -> &'static Gdk {
  static GDK: OnceLock<Option<Gdk>> = OnceLock::new();
  GDK.get_or_init(|| Gdk::load(&lib()?)).as_ref().expect("GTK is loaded before a window opens")
}

thread_local! {
  /// The tray windows: their id, GTK window and icon.
  static PANELS: RefCell<Vec<(u64, P, Rect)>> = const { RefCell::new(Vec::new()) };
}

/// Sets tray window `window` (of id `id`, at `icon`) up before it shows: see the module docs.
pub fn setup(window: P, id: u64, icon: Rect) {
  let g = gdk();
  // SAFETY: GTK's calls on a window of ours not shown yet; the handler has the signal's form.
  unsafe {
    if let Some(x) = xdisplay().filter(|_| wayland()) {
      (g.gtk_window_set_screen)(window, (g.gdk_display_get_default_screen)(x));
    }

    (g.gtk_window_set_decorated)(window, FALSE);
    (g.gtk_window_set_keep_above)(window, TRUE);
    (g.gtk_window_set_skip_taskbar_hint)(window, TRUE);
    (g.gtk_window_set_skip_pager_hint)(window, TRUE);
    (g.gtk_window_set_type_hint)(window, UTILITY);
    connect_id(window, c"notify::is-active", on_active as Fp, 0, id);
    connect_id(window, c"destroy", on_destroy as Fp, 0, id);
  }

  PANELS.with_borrow_mut(|p| p.push((id, window, icon)));
}

/// Moves tray window `id`, if one, of `size` to its icon in the work area of the icon's monitor,
/// at `zoom`; nothing on Wayland, where the compositor places it.
pub fn place(id: u64, size: Size, zoom: f32) {
  let Some((window, icon)) =
    PANELS.with_borrow(|p| p.iter().find(|p| p.0 == id).map(|p| (p.1, p.2)))
  else {
    return;
  };

  let g = gdk();
  let display = unsafe { (g.gtk_widget_get_display)(window) };
  if is_wayland(display) {
    return;
  }

  let z = zoom;
  let (x, y) = (((icon.x + icon.w / 2.0) * z) as c_int, ((icon.y + icon.h / 2.0) * z) as c_int);
  let mut area = [0; 4];
  // SAFETY: GDK's calls on the window's display; an out-pointer to a local.
  unsafe {
    let monitor = (g.gdk_display_get_monitor_at_point)(display, x, y);
    if monitor.is_null() {
      return;
    }

    (g.gdk_monitor_get_workarea)(monitor, &mut area);
  }

  let [ax, ay, aw, ah] = area.map(|v| v as f32 / z);
  let at = at_icon(icon, size, Rect::new(ax, ay, aw, ah));
  let (x, y) = ((at.x * z).round() as c_int, (at.y * z).round() as c_int);
  // SAFETY: GTK's and GDK's calls on a window of ours.
  unsafe {
    (g.gtk_window_move)(window, x, y);
    // A shown window's GDK window goes now ([super::overlay::place]).
    let w = (g.gtk_widget_get_window)(window);
    if !w.is_null() {
      (g.gdk_window_move)(w, x, y);
    }
  }
}

/// Asks the window manager to focus tray window `id`, if one, shown: on X11 with the server's
/// time now, as a window mapped with no time of a user's input (the click was the panel's) is
/// left unfocused by GNOME's focus stealing prevention.
pub fn activate(id: u64) {
  let Some(window) = PANELS.with_borrow(|p| p.iter().find(|p| p.0 == id).map(|p| p.1)) else {
    return;
  };

  let g = gdk();
  // SAFETY: GTK's and GDK's calls on a window of ours, shown; GDK's X11 call on its X11 window.
  unsafe {
    let w = (g.gtk_widget_get_window)(window);
    let display = (g.gtk_widget_get_display)(window);
    let time = match lib()
      .and_then(|l| l.sym::<unsafe extern "C" fn(P) -> u32>("gdk_x11_get_server_time\0"))
    {
      Some(now) if !w.is_null() && !is_wayland(display) => now(w),
      _ => 0,
    };
    (g.gtk_window_present_with_time)(window, time);
  }
}

/// A tray window's `notify::is-active`: no longer the active window, it closes, unless its own
/// context menu took the keys, which checks it again as it goes ([gtk_menu::is_up]).
unsafe extern "C" fn on_active(_: P, _: P, data: P) {
  let id = data as usize as u64;
  if !gtk_menu::is_up(id) {
    inactive(id);
  }
}

/// Closes tray window `id`, if one, when it isn't the active window.
pub fn inactive(id: u64) {
  let Some(window) = PANELS.with_borrow(|p| p.iter().find(|p| p.0 == id).map(|p| p.1)) else {
    return;
  };
  if unsafe { (gdk().gtk_window_is_active)(window) } == 0 {
    dismissed(id);
    super::app::shell::close(id);
  }
}

unsafe extern "C" fn on_destroy(_: P, data: P) {
  let id = data as usize as u64;
  PANELS.with_borrow_mut(|p| p.retain(|p| p.0 != id));
}
