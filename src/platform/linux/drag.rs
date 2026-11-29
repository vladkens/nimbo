// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Drags out of a window ([crate::Ui::draggable]): the one a press began, run by GTK 3 from the
//! window's area (`gtk_drag_begin_with_coordinates`, the motion that began it as its event),
//! copy only, so Files copies a file. Its targets are the types it carries: `text/uri-list` for
//! the files, GTK's text targets (`UTF8_STRING`, `text/plain;charset=utf-8` and the rest) for the
//! text, `image/png`; GTK asks for the one the drop takes (`drag-data-get`), which this module
//! keeps until the drag ends (`drag-end`), outside any window's borrow. The element's look, as
//! the last frame drew it, is the drag's icon, the press's point under the pointer.
//!
//! GTK's grab takes the button's release: the drag's end lets go of the buttons the window held
//! ([Win::let_go]).

use std::cell::RefCell;
use std::ffi::{CStr, CString, c_int, c_uint};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::null_mut;
use std::sync::OnceLock;

use super::dl::fns;
use super::{ARGB32, Fp, P, S, Win, connect_id, gtk, lib, with_data};
use crate::cpu::Pixels;
use crate::transfer::Transfer;

/// `GDK_ACTION_COPY`.
const COPY: c_int = 2;
/// The targets' infos: which type `drag-data-get` asks for.
const URIS: c_uint = 0;
const TEXT: c_uint = 1;
const PNG: c_uint = 2;

// GTK 3.24's headers, as the window's ([super::Gtk]).
fns!(Dnd {
  fn gtk_target_list_new(targets: P, n: c_uint) -> P;
  fn gtk_target_list_add(list: P, target: P, flags: c_uint, info: c_uint);
  fn gtk_target_list_add_text_targets(list: P, info: c_uint);
  fn gtk_target_list_unref(list: P);
  fn gdk_atom_intern(name: S, only_if_exists: c_int) -> P;
  fn gtk_drag_begin_with_coordinates(w: P, targets: P, actions: c_int, button: c_int, ev: P,
    x: c_int, y: c_int) -> P;
  fn gtk_drag_set_icon_surface(ctx: P, surface: P);
  fn gtk_selection_data_set(sel: P, kind: P, format: c_int, data: *const u8, len: c_int);
  fn gtk_selection_data_set_text(sel: P, text: S, len: c_int) -> c_int;
  fn cairo_surface_set_device_offset(s: P, x: f64, y: f64);
});

fn dnd() -> &'static Dnd {
  static DND: OnceLock<Option<Dnd>> = OnceLock::new();
  DND.get_or_init(|| Dnd::load(&lib()?)).as_ref().expect("GTK 3 has its drag functions")
}

thread_local! {
  /// What the drag under way carries, from its start to its end: one at a time, as the pointer.
  static CARRIED: RefCell<Option<Transfer>> = const { RefCell::new(None) };
}

/// Makes `area`, window `id`'s, a drag source: GTK asks it for the data and tells it the end.
pub fn source(area: P, id: u64) {
  // SAFETY: each callback has its signal's signature.
  unsafe {
    connect_id(area, c"drag-data-get", on_data_get as Fp, 0, id);
    connect_id(area, c"drag-end", on_end as Fp, 0, id);
  }
}

impl Win {
  /// Begins the drag a press began ([crate::Runtime::take_drag]), if it did, from the event GTK
  /// is handling.
  pub(super) fn begin_drag(&mut self) {
    let Some(d) = self.rt.take_drag() else { return };
    let (g, k, scale) = (gtk(), dnd(), self.rt.scale);
    let px = self.renderer.snapshot_rect(&self.rt.scene, self.rt.size, scale, d.rect, d.radii);
    let list = targets(&d.item);
    CARRIED.set(Some(d.item));

    let (x, y) = ((d.at.x * self.zoom) as c_int, (d.at.y * self.zoom) as c_int);
    let ev = unsafe { (g.gtk_get_current_event)() };
    let ctx = unsafe { (k.gtk_drag_begin_with_coordinates)(self.area, list, COPY, 1, ev, x, y) };
    unsafe { (k.gtk_target_list_unref)(list) };
    if !ev.is_null() {
      unsafe { (g.gdk_event_free)(ev) };
    }

    match ctx.is_null() {
      true => CARRIED.set(None),
      false => {
        let hot = ((d.at.x - d.rect.x) * scale, (d.at.y - d.rect.y) * scale);
        icon(ctx, &px, hot, self.device_scale());
      }
    }
  }
}

/// A new target list of the types `t` carries, each with its info.
fn targets(t: &Transfer) -> P {
  let k = dnd();
  let list = unsafe { (k.gtk_target_list_new)(null_mut(), 0) };
  let add = |name: &CStr, info| unsafe {
    (k.gtk_target_list_add)(list, (k.gdk_atom_intern)(name.as_ptr(), 0), 0, info)
  };
  if !t.files.is_empty() {
    add(c"text/uri-list", URIS);
  }

  if t.text.is_some() {
    unsafe { (k.gtk_target_list_add_text_targets)(list, TEXT) };
  }

  if t.png.is_some() {
    add(c"image/png", PNG);
  }

  list
}

/// Makes `px` the icon of drag `ctx`, at `dev` pixels a GTK unit, its pixel `hot` under the
/// pointer.
fn icon(ctx: P, px: &Pixels, hot: (f32, f32), dev: c_int) {
  let (g, k) = (gtk(), dnd());
  let s = unsafe { (g.cairo_image_surface_create)(ARGB32, px.w as c_int, px.h as c_int) };
  if unsafe { (g.cairo_surface_status)(s) } != 0 {
    return unsafe { (g.cairo_surface_destroy)(s) };
  }

  let (dst, stride) = unsafe {
    ((g.cairo_image_surface_get_data)(s), (g.cairo_image_surface_get_stride)(s) as usize)
  };
  for (y, row) in px.data.chunks_exact(px.w * 4).enumerate() {
    // SAFETY: the surface's rows are `stride` bytes, `w` pixels of 4 as `px`'s, premultiplied
    // BGRA both.
    unsafe { std::ptr::copy_nonoverlapping(row.as_ptr(), dst.add(y * stride), row.len()) };
  }

  // The pointer is at the surface's origin, which its device offset moves to the hot pixel.
  let dev = f64::from(dev);
  unsafe {
    (g.cairo_surface_mark_dirty)(s);
    (g.cairo_surface_set_device_scale)(s, dev, dev);
    (k.cairo_surface_set_device_offset)(s, -f64::from(hot.0), -f64::from(hot.1));
    (k.gtk_drag_set_icon_surface)(ctx, s);
    (g.cairo_surface_destroy)(s);
  }
}

/// `drag-data-get`: the type the drop asked for, of what the drag carries.
unsafe extern "C" fn on_data_get(_: P, _: P, sel: P, info: c_uint, _: u32, _: P) {
  let k = dnd();
  let set = |kind: &CStr, b: &[u8]| unsafe {
    let kind = (k.gdk_atom_intern)(kind.as_ptr(), 0);
    (k.gtk_selection_data_set)(sel, kind, 8, b.as_ptr(), b.len() as c_int)
  };
  CARRIED.with_borrow(|t| match (t, info) {
    (Some(t), URIS) => {
      let list: String = t.files.iter().map(|p| uri(p) + "\r\n").collect();
      set(c"text/uri-list", list.as_bytes());
    }
    (Some(Transfer { text: Some(text), .. }), TEXT) => {
      if let Ok(c) = CString::new(text.as_str()) {
        unsafe { (k.gtk_selection_data_set_text)(sel, c.as_ptr(), -1) };
      }
    }
    (Some(Transfer { png: Some(png), .. }), PNG) => set(c"image/png", png),
    _ => {}
  });
}

/// `drag-end`: dropped or cancelled, the drag lets go of what it carried, and the window of the
/// buttons its grab took the release of.
unsafe extern "C" fn on_end(_: P, _: P, data: P) {
  CARRIED.set(None);
  with_data(data, (), Win::let_go);
}

/// The `file://` URI of absolute path `p`, percent-encoding all but RFC 3986's unreserved
/// characters and `/`.
fn uri(p: &Path) -> String {
  let mut out = String::from("file://");
  for &b in p.as_os_str().as_bytes() {
    match b {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
        out.push(b as char)
      }
      b => out.push_str(&format!("%{b:02X}")),
    }
  }

  out
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn paths_encode_to_file_uris() {
    assert_eq!(uri(Path::new("/home/me/My Notes.txt")), "file:///home/me/My%20Notes.txt");
    assert_eq!(uri(Path::new("/tmp/ф#%")), "file:///tmp/%D1%84%23%25");
  }
}
