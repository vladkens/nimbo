// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Overlays on Linux ([crate::Config::overlay]): a window with an RGBA visual that GTK paints
//! with the frame's alpha, an empty input shape (the mouse goes through it), or one of what each
//! frame draws if it allows hit testing ([take_pointer]), no focus, kept above and on every
//! workspace, out of the taskbar and pager.
//!
//! On X11 it is a popup (override-redirect: no window manager frame, focus or stacking), moved
//! to its anchor in the work area of the monitor with the pointer (at an icon, of the icon's) at
//! each show. Wayland lets no app place itself: with `libgtk-layer-shell` (the wlroots
//! compositors, KDE) it is a layer surface on the overlay layer, anchored to the edge with its
//! margin, without the keyboard, on the output the compositor picks (usually the focused one);
//! one at an icon is XWayland's popup, placed at the panel's point as a tray window, else at the
//! top edge. Without it (GNOME) a Wayland
//! toplevel would take the focus while it shows: GTK 3 sends Wayland nothing of `accept_focus` or
//! `focus_on_map` (no-ops in `gdkwindow-wayland.c`, gtk-3-24, as of 2026-10), and GNOME 46
//! focuses it. So there it is X11's popup again, on XWayland's display (`DISPLAY`, opened once):
//! the compositor gives an override-redirect window no focus, and it is placed as on X11 (the
//! pointer as XWayland last saw it; drawn at XWayland's scale, which GNOME may enlarge on a HiDPI
//! output). With no XWayland, a borderless toplevel that the compositor places, focuses and
//! stacks. It is shown, never presented (`gtk_window_present` asks for activation).

use std::ffi::c_int;
use std::sync::OnceLock;

use super::display::{is_wayland, wayland, xdisplay};
use super::dl::{Lib, fns};
use super::{FALSE, P, S, TRUE, lib};
use crate::cpu::raster::IRect;
use crate::geom::{Rect, Size};
use crate::shell::Anchor;

fns!(Gdk {
  fn gtk_widget_get_screen(w: P) -> P;
  fn gdk_screen_get_rgba_visual(screen: P) -> P;
  fn gtk_widget_set_visual(w: P, visual: P);
  fn gtk_widget_set_app_paintable(w: P, on: c_int);
  fn gtk_widget_input_shape_combine_region(w: P, region: P);
  fn cairo_region_create_rectangles(rects: *const [c_int; 4], count: c_int) -> P;
  fn cairo_region_destroy(region: P);
  fn gtk_window_set_decorated(w: P, on: c_int);
  fn gtk_window_set_accept_focus(w: P, on: c_int);
  fn gtk_window_set_focus_on_map(w: P, on: c_int);
  fn gtk_window_set_keep_above(w: P, on: c_int);
  fn gtk_window_stick(w: P);
  fn gtk_window_set_skip_taskbar_hint(w: P, on: c_int);
  fn gtk_window_set_skip_pager_hint(w: P, on: c_int);
  fn gtk_window_set_type_hint(w: P, hint: c_int);
  fn gtk_window_move(w: P, x: c_int, y: c_int);
  fn gtk_widget_get_window(w: P) -> P;
  fn gdk_window_move(w: P, x: c_int, y: c_int);
  fn gdk_window_raise(w: P);
  fn gdk_display_get_default_screen(display: P) -> P;
  fn gtk_window_set_screen(w: P, screen: P);
  fn gtk_widget_get_display(w: P) -> P;
  fn gdk_display_get_default_seat(display: P) -> P;
  fn gdk_seat_get_pointer(seat: P) -> P;
  fn gdk_device_get_position(device: P, screen: *mut P, x: *mut c_int, y: *mut c_int);
  fn gdk_display_get_monitor_at_point(display: P, x: c_int, y: c_int) -> P;
  fn gdk_display_get_monitor_at_window(display: P, window: P) -> P;
  fn gdk_monitor_get_workarea(monitor: P, rect: *mut [c_int; 4]);
});

// gtk-layer-shell 0.6's headers (<gtk-layer-shell/gtk-layer-shell.h>).
fns!(LayerShell {
  fn gtk_layer_is_supported() -> c_int;
  fn gtk_layer_init_for_window(w: P);
  fn gtk_layer_set_namespace(w: P, name: S);
  fn gtk_layer_set_layer(w: P, layer: c_int);
  fn gtk_layer_set_anchor(w: P, edge: c_int, on: c_int);
  fn gtk_layer_set_margin(w: P, edge: c_int, margin: c_int);
  fn gtk_layer_set_keyboard_interactivity(w: P, on: c_int);
});

/// `GTK_WINDOW_POPUP`, `GDK_WINDOW_TYPE_HINT_NOTIFICATION`.
const POPUP: c_int = 1;
const NOTIFICATION: c_int = 11;
/// `GTK_LAYER_SHELL_LAYER_OVERLAY`, `GTK_LAYER_SHELL_EDGE_TOP` and `_BOTTOM`.
const OVERLAY: c_int = 3;
const TOP: c_int = 2;
const BOTTOM: c_int = 3;

fn gdk() -> &'static Gdk {
  static GDK: OnceLock<Option<Gdk>> = OnceLock::new();
  GDK.get_or_init(|| Gdk::load(&lib()?)).as_ref().expect("GTK is loaded before a window opens")
}

/// XWayland's display, for an overlay on Wayland without the layer shell, or at an icon: the
/// layer shell places at an output's edges, not at the panel's point.
fn xwayland(anchor: Anchor) -> Option<P> {
  let icon = matches!(anchor, Anchor::Icon(_));
  xdisplay().filter(|_| wayland() && (icon || layer_shell().is_none()))
}

/// The layer shell for an overlay at `anchor`, a Wayland surface (not on XWayland).
fn layer(anchor: Anchor) -> Option<&'static LayerShell> {
  wayland().then(layer_shell).flatten().filter(|_| xwayland(anchor).is_none())
}

/// The layer shell, where the compositor has it (Wayland only).
fn layer_shell() -> Option<&'static LayerShell> {
  static LS: OnceLock<Option<LayerShell>> = OnceLock::new();
  let ls = LS.get_or_init(|| LayerShell::load(&Lib::open(&[c"libgtk-layer-shell.so.0"])?));
  ls.as_ref().filter(|ls| unsafe { (ls.gtk_layer_is_supported)() } != 0)
}

/// The overlay is a Wayland toplevel the compositor focuses: neither the layer shell nor XWayland.
pub fn takes_focus() -> bool {
  wayland() && layer_shell().is_none() && xdisplay().is_none()
}

/// The kind of GtkWindow an overlay at `anchor` is: a popup on X11 and XWayland, else a toplevel.
pub fn kind(anchor: Anchor) -> c_int {
  if wayland() && xwayland(anchor).is_none() { super::WINDOW_TOPLEVEL } else { POPUP }
}

/// Sets overlay `window` up before it shows, at `zoom` ([super::settings::zoom]), taking the
/// pointer if `hits`: see the module docs.
pub fn setup(window: P, anchor: Anchor, zoom: f32, hits: bool) {
  let g = gdk();
  // SAFETY: GTK's calls on a window of ours not shown yet.
  unsafe {
    if let Some(x) = xwayland(anchor) {
      (g.gtk_window_set_screen)(window, (g.gdk_display_get_default_screen)(x));
    }

    let visual = (g.gdk_screen_get_rgba_visual)((g.gtk_widget_get_screen)(window));
    if !visual.is_null() {
      (g.gtk_widget_set_visual)(window, visual);
    }

    (g.gtk_widget_set_app_paintable)(window, TRUE);
    (g.gtk_window_set_decorated)(window, FALSE);
    (g.gtk_window_set_accept_focus)(window, FALSE);
    (g.gtk_window_set_focus_on_map)(window, FALSE);
    (g.gtk_window_set_keep_above)(window, TRUE);
    (g.gtk_window_stick)(window);
    (g.gtk_window_set_skip_taskbar_hint)(window, TRUE);
    (g.gtk_window_set_skip_pager_hint)(window, TRUE);
    (g.gtk_window_set_type_hint)(window, NOTIFICATION);
  }

  // The mouse goes through it all, set as it realizes; else the frames shape it.
  if !hits {
    take_pointer(window, &[]);
  }

  // Not loaded on X11, where it has nothing to do.
  let Some(ls) = layer(anchor) else { return };
  // SAFETY: the layer shell's calls on a toplevel not realized yet.
  unsafe {
    (ls.gtk_layer_init_for_window)(window);
    (ls.gtk_layer_set_namespace)(window, c"overlay".as_ptr());
    (ls.gtk_layer_set_layer)(window, OVERLAY);
    (ls.gtk_layer_set_keyboard_interactivity)(window, FALSE);
    if let Some((edge, _)) = edge(anchor) {
      (ls.gtk_layer_set_anchor)(window, edge, TRUE);
    }
  }

  margin(window, anchor, zoom);
}

/// Lets the pointer through overlay `window` but over `rects`, what it draws, in GTK's units: its
/// input shape, which X11 sets at once and Wayland with the next frame's commit.
pub fn take_pointer(window: P, rects: &[IRect]) {
  let g = gdk();
  let rects: Vec<[c_int; 4]> =
    rects.iter().map(|r| [r.x0, r.y0, r.x1 - r.x0, r.y1 - r.y0]).collect();
  // SAFETY: cairo's rects (x, y, width, height) and their count; a region made here, which GTK
  // copies.
  unsafe {
    let region = (g.cairo_region_create_rectangles)(rects.as_ptr(), rects.len() as c_int);
    (g.gtk_widget_input_shape_combine_region)(window, region);
    (g.cairo_region_destroy)(region);
  }
}

/// Sets a layer surface's margin from its edge to `anchor`'s at `zoom`; nothing for the others.
pub fn margin(window: P, anchor: Anchor, zoom: f32) {
  let Some(ls) = layer(anchor) else { return };
  if let Some((edge, m)) = edge(anchor) {
    unsafe { (ls.gtk_layer_set_margin)(window, edge, (m * zoom).round() as c_int) };
  }
}

/// The layer shell's edge of `anchor`, and its margin in points: an icon's is the top, with no
/// XWayland to place it at the icon.
fn edge(anchor: Anchor) -> Option<(c_int, f32)> {
  match anchor {
    Anchor::Top(m) => Some((TOP, m)),
    Anchor::Center => None,
    Anchor::Bottom(m) => Some((BOTTOM, m)),
    Anchor::Icon(_) => Some((TOP, 0.0)),
  }
}

/// Raises overlay `window`, shown already, over the others (X11; the compositor's on Wayland).
pub fn raise(window: P) {
  let g = gdk();
  let w = unsafe { (g.gtk_widget_get_window)(window) };
  if !w.is_null() {
    unsafe { (g.gdk_window_raise)(w) };
  }
}

/// Moves overlay `window` of `size` to `anchor` in the work area of the monitor with the
/// pointer, or of its own unless `pointer`, or of an icon's, at `zoom`; nothing on Wayland, where
/// the compositor places it.
pub fn place(window: P, size: Size, anchor: Anchor, pointer: bool, zoom: f32) {
  let g = gdk();
  let display = unsafe { (g.gtk_widget_get_display)(window) };
  if is_wayland(display) {
    return;
  }

  let z = zoom;
  let mut area = [0; 4];
  // SAFETY: GDK's calls on the window's display and the window; out-pointers to locals.
  unsafe {
    let monitor = match anchor {
      Anchor::Icon(r) => {
        let (x, y) = ((r.x + r.w / 2.0) * z, (r.y + r.h / 2.0) * z);
        (g.gdk_display_get_monitor_at_point)(display, x as c_int, y as c_int)
      }
      _ if pointer => {
        let pointer = (g.gdk_seat_get_pointer)((g.gdk_display_get_default_seat)(display));
        let (mut x, mut y) = (0, 0);
        (g.gdk_device_get_position)(pointer, std::ptr::null_mut(), &mut x, &mut y);
        (g.gdk_display_get_monitor_at_point)(display, x, y)
      }
      _ => match (g.gtk_widget_get_window)(window) {
        w if w.is_null() => return,
        w => (g.gdk_display_get_monitor_at_window)(display, w),
      },
    };

    if monitor.is_null() {
      return;
    }

    (g.gdk_monitor_get_workarea)(monitor, &mut area);
  }

  // The work area in points at the zoom, the place back in GTK's units.
  let [x, y, w, h] = area.map(|v| v as f32 / z);
  let area = Rect::new(x, y, w, h);
  let at =
    if super::panel::is_panel(window) { anchor.at(area, size) } else { anchor.flush(area, size) };
  let (x, y) = ((at.x * z).round() as c_int, (at.y * z).round() as c_int);
  // SAFETY: GTK's and GDK's calls on a window of ours.
  unsafe {
    (g.gtk_window_move)(window, x, y);
    // GTK moves a shown window without noting it (`info->last`, gtkwindow.c, gtk-3-24): hidden,
    // asked its last noted place again, it moves nothing as it shows. Its GDK window goes now.
    let w = (g.gtk_widget_get_window)(window);
    if !w.is_null() {
      (g.gdk_window_move)(w, x, y);
    }
  }
}
