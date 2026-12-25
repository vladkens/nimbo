// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A GTK window as the app controls it: the content size it asks for and the desktop's zoom it
//! follows, its least and largest size, its title, place, minimizing, maximizing, full screen and
//! level, kept above or not ([crate::WindowControl]), asked of GTK after each callback
//! ([super::Win::sync]); and its state told back to the app on `configure-event`,
//! `window-state-event` and the area's `size-allocate`, which comes after the configure with the
//! new size ([on_told]).
//!
//! The window manager does what GTK asks when it will, its answer coming as those events. On
//! Wayland an app neither knows nor sets where its window is: no position, no centring or moving,
//! no minimized state (xdg-shell has none), and no level ([crate::WindowLevel::available]).

use std::ffi::{CString, c_int};
use std::ptr::null_mut;
use std::sync::OnceLock;

use super::display::wayland;
use super::dl::fns;
use super::{
  FALSE, Fp, P, Win, app, as_window, busy, gtk, gtk_px, id_of, lib, overlay, panel, settings, with,
};
use crate::Anchor;
use crate::app::Event;
use crate::diag::say;
use crate::scene::{Point, Size};
use crate::shell::close_later;
use crate::window::{Control, WindowLevel, WindowState};

fns!(Gtk {
  fn gtk_window_get_position(w: P, x: *mut c_int, y: *mut c_int);
  fn gtk_window_move(w: P, x: c_int, y: c_int);
  fn gtk_window_iconify(w: P);
  fn gtk_window_maximize(w: P);
  fn gtk_window_unmaximize(w: P);
  fn gtk_window_fullscreen(w: P);
  fn gtk_window_unfullscreen(w: P);
  fn gtk_window_set_geometry_hints(w: P, widget: P, geometry: *const Geometry, mask: c_int);
  fn gtk_window_set_keep_above(w: P, on: c_int);
});

/// `GdkGeometry`.
#[repr(C)]
#[derive(Default)]
struct Geometry {
  min_width: c_int,
  min_height: c_int,
  max_width: c_int,
  max_height: c_int,
  base_width: c_int,
  base_height: c_int,
  width_inc: c_int,
  height_inc: c_int,
  min_aspect: f64,
  max_aspect: f64,
  win_gravity: c_int,
}

/// `GDK_HINT_MAX_SIZE`.
const MAX_SIZE: c_int = 1 << 2;
/// `GDK_WINDOW_STATE_ICONIFIED`, `_MAXIMIZED`, `_FULLSCREEN`.
const ICONIFIED: u32 = 1 << 1;
const MAXIMIZED: u32 = 1 << 2;
const FULLSCREEN: u32 = 1 << 4;

fn ours() -> &'static Gtk {
  static GTK: OnceLock<Option<Gtk>> = OnceLock::new();
  GTK.get_or_init(|| Gtk::load(&lib()?)).as_ref().expect("GTK is loaded before a window opens")
}

impl Win {
  /// GDK's state of the window: `GDK_WINDOW_STATE_*`, none before it shows.
  fn gdk_state(&self) -> u32 {
    let w = unsafe { (gtk().gtk_widget_get_window)(self.window) };
    if w.is_null() { 0 } else { unsafe { (gtk().gdk_window_get_state)(w) } }
  }

  /// The window as GTK has it now: its frame's top-left in points (none on Wayland).
  fn state(&self) -> WindowState {
    let st = self.gdk_state();
    let full_screen = st & FULLSCREEN != 0;
    let position = (!wayland()).then(|| {
      let (mut x, mut y) = (0, 0);
      unsafe { (ours().gtk_window_get_position)(self.window, &mut x, &mut y) };
      Point::new(x as f32 / self.zoom, y as f32 / self.zoom)
    });

    WindowState {
      position,
      size: self.size().0,
      minimized: st & ICONIFIED != 0,
      zoomed: st & MAXIMIZED != 0 && !full_screen,
      full_screen,
    }
  }

  /// Tells the app the window's state ([Event::Window]), which the runtime drops when the same.
  pub(super) fn tell(&mut self) {
    if self.overlay.is_some() {
      return;
    }

    // Full screen, GTK draws nothing around the area, and a largest size changed then is the one
    // it comes back to.
    if self.mapped() && self.gdk_state() & FULLSCREEN == 0 {
      let g = gtk();
      let size = |w| unsafe {
        [(g.gtk_widget_get_allocated_width)(w), (g.gtk_widget_get_allocated_height)(w)]
      };
      let ([w, h], [aw, ah]) = (size(self.window), size(self.area));
      if std::mem::replace(&mut self.edge, [w - aw, h - ah]) != self.edge {
        self.limit();
      }
    }

    let s = self.state();
    self.send(Event::Window(s));
  }

  /// Does what the app asked of its window ([crate::Runtime::take_controls]), in order; an
  /// overlay only takes a title, and the level is a window's, not an overlay's or a tray
  /// window's (those with no menu bar's box), kept above already.
  pub(super) fn apply_controls(&mut self) {
    let (g, ours) = (gtk(), ours());
    let own = self.column.is_null();
    for c in self.rt.take_controls() {
      let st = self.gdk_state();
      let (zoomed, full) = (st & MAXIMIZED != 0, st & FULLSCREEN != 0);
      let overlay = self.overlay.is_some();
      let placed = !overlay && st & (ICONIFIED | MAXIMIZED | FULLSCREEN) == 0 && !wayland();
      let fixed = overlay || !self.resizable;

      // SAFETY: GTK's calls on a window of ours.
      unsafe {
        match c {
          Control::Title(t) => match CString::new(t) {
            Ok(t) => (g.gtk_window_set_title)(self.window, t.as_ptr()),
            Err(e) => say!(Warn, "the window title: {e}"),
          },
          Control::Center if placed => {
            overlay::place(self.window, self.rt.size, Anchor::Center, false, self.zoom)
          }
          Control::Position(at) | Control::Place(at, _) if placed => {
            let (x, y) = ((at.x * self.zoom).round(), (at.y * self.zoom).round());
            (ours.gtk_window_move)(self.window, x as c_int, y as c_int);
          }
          Control::Minimize if !overlay => (ours.gtk_window_iconify)(self.window),
          Control::Zoom if !fixed && !full => match zoomed {
            true => (ours.gtk_window_unmaximize)(self.window),
            false => (ours.gtk_window_maximize)(self.window),
          },
          Control::FullScreen if !fixed => match full {
            true => (ours.gtk_window_unfullscreen)(self.window),
            false => (ours.gtk_window_fullscreen)(self.window),
          },
          Control::Level(l) if !own => set_level(self.window, l),
          Control::Close => close_later(self.id),
          _ => {}
        }
      }
    }
  }

  /// Hands GTK the largest size ([crate::Config::max]) at the zoom, if there is one: the
  /// window's, so with what GTK draws around the area ([Win::tell] keeps it up to date).
  pub(super) fn limit(&self) {
    let Some(max) = self.max.filter(|_| self.resizable) else { return };
    let [w, h] = gtk_px(max, self.zoom);
    let [max_width, max_height] = [w + self.edge[0], h + self.edge[1]];
    let geometry = Geometry { max_width, max_height, ..Default::default() };
    // SAFETY: GTK copies the geometry; no widget of the window's own.
    unsafe { (ours().gtk_window_set_geometry_hints)(self.window, null_mut(), &geometry, MAX_SIZE) };
  }

  /// Takes the size the app asked for ([crate::Runtime::take_resize]): a resizable window is
  /// resized to it (GTK leaves its own title bar out of the size), its least and largest sizes
  /// taking it in; a fixed one gets it as the area's size, which GTK fits the window to.
  pub(super) fn apply_resize(&mut self) {
    let Some(size) = self.rt.take_resize() else { return };
    if self.resizable && (self.min.w > size.w || self.min.h > size.h) {
      self.min = Size::new(self.min.w.min(size.w), self.min.h.min(size.h));
      let [w, h] = gtk_px(self.min, self.zoom);
      unsafe { (gtk().gtk_widget_set_size_request)(self.area, w, h) };
    }

    if let Some(max) = self.max.filter(|m| m.w < size.w || m.h < size.h) {
      self.max = Some(Size::new(max.w.max(size.w), max.h.max(size.h)));
      self.limit();
    }

    self.set_size(size);
  }

  /// Takes the desktop's zoom ([settings::zoom]) if it changed: the window keeps its size in
  /// points, and its least and largest size and an overlay's margin.
  pub(super) fn fit(&mut self) {
    let zoom = settings::zoom();
    if std::mem::replace(&mut self.zoom, zoom) == zoom {
      return;
    }

    if self.resizable {
      let [w, h] = gtk_px(self.min, zoom);
      unsafe { (gtk().gtk_widget_set_size_request)(self.area, w, h) };
      self.limit();
    }

    if let Some(anchor) = self.overlay {
      overlay::margin(self.window, anchor, zoom);
    }

    self.set_size(self.rt.size);
  }

  /// The app's menu bar over the area, in place of the one it had ([app::bar]); a resizable
  /// window grows or shrinks by what it takes, its area keeping its size.
  pub(super) fn set_bar(&mut self) {
    if self.column.is_null() {
      return;
    }

    let before = app::bar::height(self.bar);
    self.bar = app::bar::put(self.id, self.column, self.bar);
    if self.resizable && app::bar::height(self.bar) != before {
      self.set_size(self.rt.size);
    }
  }

  /// Sizes the window, or a fixed one's area, to `size` points, a resizable one with its menu
  /// bar; a hidden one's runtime takes them at once ([Win::size]).
  fn set_size(&mut self, size: Size) {
    let g = gtk();
    let [w, h] = gtk_px(size, self.zoom);
    match self.resizable {
      true => unsafe { (g.gtk_window_resize)(self.window, w, h + app::bar::height(self.bar)) },
      false => unsafe { (g.gtk_widget_set_size_request)(self.area, w, h) },
    }

    if !self.mapped() {
      let scale = self.device_scale() as f32 * self.zoom;
      self.rt.resize(size, scale);
    }

    if let Some(anchor) = self.overlay {
      overlay::place(self.window, size, anchor, false, self.zoom);
    }

    panel::place(self.id, size, self.zoom);
    self.rt.redraw();
  }
}

/// Keeps `window` above the others while `level` is floating ([crate::Config::window_level]), or
/// no longer: GTK's keep-above, before or after it shows.
pub(super) fn set_level(window: P, level: WindowLevel) {
  let above = c_int::from(level == WindowLevel::Floating);
  // SAFETY: GTK's call on a window of ours.
  unsafe { (ours().gtk_window_set_keep_above)(window, above) };
}

/// `configure-event` (moved or resized), `window-state-event` (minimized, maximized, full
/// screen) and the area's `size-allocate` (its new size): the window's state to the app.
pub(super) unsafe extern "C" fn on_changed(_: P, _: P, data: P) -> c_int {
  unsafe { on_told(data) }
}

/// Tells window `data` its state, as a callback or a timeout: while the window is busy up the
/// stack, again a moment later.
unsafe extern "C" fn on_told(data: P) -> c_int {
  as_window(id_of(data), || {
    if with(busy(), |w| {
      w.tell();
      false
    }) {
      unsafe { (gtk().g_timeout_add)(16, on_told as Fp, data) };
    }
  });
  FALSE
}
