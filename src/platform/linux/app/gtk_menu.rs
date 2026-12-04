// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Context menus on Linux as GtkMenus ([crate::Ui::context_menu]): the menu a window asked for
//! ([crate::Runtime::take_context_menu]) is built as it asks, which runs none of our callbacks,
//! and popped up from an idle, with no window borrowed, at the point asked, the secondary press
//! that asked for it as its trigger event (the seat and button GTK grabs with, which Wayland's
//! `xdg_popup` grab needs).
//!
//! GTK doesn't block while the menu is up: frames and timers go on. It emits `deactivate` before
//! the chosen item's `activate` (`gtk_menu_shell_activate_item` in GTK 3.24's `gtkmenushell.c`,
//! read 2026-10-29), so the answer ([Event::Menu]) is sent from an idle after both, once the
//! window is free. A request while a menu is up replaces it, the old one answered `None`. GTK 3
//! menus have no destructive style: such an item shows plain; a header is a disabled item.
//!
//! The menu's grab takes the keys from its window (X11's FocusOut of the grab, Wayland's
//! keyboard leave for the popup), which GTK takes for the window losing them. AppKit's and
//! Win32's menus leave their window key, so here the window keeps them while its menu is up
//! ([is_up]): a tray window stays open ([super::super::panel]) and the app gets no
//! [Event::Focus] pair ([super::super::input]). Once the menu went and the focus came back
//! from the server, a window still not active loses the keys then ([on_settled]).
//!
//! An item's icon: `GtkImageMenuItem` is deprecated, so a menu with icons puts a box in each
//! item, a drawing area before the label (empty where the item has none, lining the labels up),
//! which draws the icon's coverage in the colour its style has now: the label's, white on
//! Adwaita's highlight, dimmed when disabled.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_int, c_uint};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use super::super::dl::fns;
use super::super::keys::keysym;
use super::super::{
  FALSE, Fp, P, S, TRUE, connect_id, gtk, lib, panel, slot, window_busy, with_data,
};
use super::bar;
use crate::app::Event;
use crate::keys::Shortcut;
use crate::platform::icon_alpha;
use crate::scene::Point;
use crate::ui::Id;
use crate::{Icon, Item, Menu};

/// `GDK_GRAVITY_NORTH_WEST` and `SOUTH_EAST`: the menu's corner at the point's, as
/// `gtk_menu_popup_at_pointer` places it.
const NORTH_WEST: c_int = 1;
const SOUTH_EAST: c_int = 9;
/// `GDK_KEY_VoidSymbol`: a keysym name GDK doesn't know.
const VOID: c_uint = 0xffffff;
/// `CAIRO_FORMAT_A8`: a byte of coverage a pixel.
const A8: c_int = 2;
/// An icon's side, and its gap to the label, in GTK's units.
const ICON: c_int = 16;
const GAP: c_int = 8;

fns!(Menus {
  fn gtk_menu_new() -> P;
  fn gtk_menu_item_new() -> P;
  fn gtk_menu_item_new_with_label(label: S) -> P;
  fn gtk_check_menu_item_new() -> P;
  fn gtk_check_menu_item_new_with_label(label: S) -> P;
  fn gtk_box_new(orientation: c_int, spacing: c_int) -> P;
  fn gtk_box_pack_start(b: P, child: P, expand: c_int, fill: c_int, padding: c_uint);
  fn gtk_accel_label_new(label: S) -> P;
  fn gtk_label_set_xalign(label: P, x: f32);
  fn gtk_widget_get_style_context(w: P) -> P;
  fn gtk_style_context_get_state(ctx: P) -> c_uint;
  fn gtk_style_context_get_color(ctx: P, state: c_uint, color: *mut [f64; 4]);
  fn cairo_set_source_rgba(cr: P, r: f64, g: f64, b: f64, a: f64);
  fn cairo_mask_surface(cr: P, s: P, x: f64, y: f64);
  fn gtk_check_menu_item_set_active(item: P, on: c_int);
  fn gtk_separator_menu_item_new() -> P;
  fn gtk_menu_shell_append(shell: P, item: P);
  fn gtk_menu_shell_deactivate(shell: P);
  fn gtk_menu_item_set_submenu(item: P, menu: P);
  fn gtk_menu_attach_to_widget(menu: P, widget: P, detach: Fp);
  fn gtk_menu_popup_at_rect(menu: P, window: P, rect: *const [c_int; 4], anchor: c_int,
    menu_anchor: c_int, trigger: P);
  fn gtk_widget_set_sensitive(w: P, on: c_int);
  fn gtk_widget_get_visible(w: P) -> c_int;
  fn gtk_bin_get_child(bin: P) -> P;
  fn gtk_accel_label_set_accel(label: P, key: c_uint, mods: c_uint);
  fn gdk_keyval_from_name(name: S) -> c_uint;
  fn g_object_ref_sink(obj: P) -> P;
  fn gdk_display_sync(display: P);
  fn gtk_widget_get_display(w: P) -> P;
});

fn menus() -> &'static Menus {
  static MENUS: OnceLock<Option<Menus>> = OnceLock::new();
  MENUS.get_or_init(|| Menus::load(&lib()?)).as_ref().expect("GTK 3 has its menu functions")
}

/// A menu of ours, by number: its window and element, the action number chosen; the GtkMenu (our
/// reference), the press that asked for it (a GdkEvent copy, ours; null once shown, or for none),
/// the rect it shows at, and its items' icons, which their drawing areas draw by index.
struct Up {
  n: u64,
  win: u64,
  on: Id,
  chosen: Option<usize>,
  menu: P,
  press: P,
  at: [c_int; 4],
  icons: Vec<Icon>,
}

thread_local! {
  static UP: RefCell<Vec<Up>> = const { RefCell::new(Vec::new()) };
  static NEXT: Cell<u64> = const { Cell::new(0) };
  /// The windows with a menu of theirs up, an entry a menu, from its request until the focus
  /// settled after it ([on_settled]).
  static OWN: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
}

/// Window `win` has a context menu of its own up, or one gone whose focus hasn't settled: the
/// keys it lost went to its menu.
pub fn is_up(win: u64) -> bool {
  OWN.with_borrow(|o| o.contains(&win))
}

/// Window `win` (its area `area`) asks for `menu` on `on` at `at` (in GTK's units), after the
/// secondary `press` (a copy, now ours): built now, it pops up from an idle, outside the
/// window's borrow.
pub fn ask(win: u64, area: P, press: P, on: Id, at: Point, menu: &Menu<usize>) {
  let (f, n) = (menus(), NEXT.get() + 1);
  NEXT.set(n);
  // SAFETY: GTK's calls on the main thread; the menu is ours (its floating reference sunk)
  // until [on_done]. Building it runs no callback of ours.
  let mut icons = Vec::new();
  let m = unsafe {
    let m = (f.g_object_ref_sink)((f.gtk_menu_new)());
    fill(m, &menu.items, n, &mut icons);
    (f.gtk_menu_attach_to_widget)(m, area, null());
    connect_id(m, c"deactivate", on_deactivate as Fp, 0, n);
    m
  };
  let at = [at.x.round() as c_int, at.y.round() as c_int, 1, 1];
  let up = Up { n, win, on, chosen: None, menu: m, press, at, icons };
  UP.with_borrow_mut(|u| u.push(up));

  // Its window keeps the keys from now: the grab comes with the popup.
  OWN.with_borrow_mut(|o| o.push(win));
  unsafe { (gtk().g_idle_add)(on_ask as Fp, n as usize as P) };
}

/// Pops menu `data` up, the others closing first (a request while one is up replaces it, the
/// old one answered `None`); one that can't show (its window gone, the pointer grabbed by
/// another client) is answered `None`.
unsafe extern "C" fn on_ask(data: P) -> c_int {
  let (g, f, n) = (gtk(), menus(), data as usize as u64);
  let others: Vec<P> = UP.with_borrow(|u| u.iter().filter(|u| u.n != n).map(|u| u.menu).collect());
  for m in others {
    unsafe { (f.gtk_menu_shell_deactivate)(m) };
  }

  let take = |u: &mut Up| (u.win, u.menu, std::mem::replace(&mut u.press, null_mut()), u.at);
  let up = UP.with_borrow_mut(|u| u.iter_mut().find(|u| u.n == n).map(take));
  let Some((win, menu, press, at)) = up else { return FALSE };
  // SAFETY: GTK's calls on our menu, over the window's area while it is open.
  unsafe {
    let window = slot(win, |s| s.area).map_or(null_mut(), |a| (g.gtk_widget_get_window)(a));
    if !window.is_null() {
      (f.gtk_menu_popup_at_rect)(menu, window, &at, SOUTH_EAST, NORTH_WEST, press);
    }

    if !press.is_null() {
      (g.gdk_event_free)(press);
    }

    // GTK shows the menu only once its grab took; it never deactivates one that didn't.
    if (f.gtk_widget_get_visible)(menu) == FALSE {
      on_deactivate(menu, data);
    }
  }

  FALSE
}

/// Appends `items` to `shell` (menu `n`'s, or a submenu of it), each that can be chosen sending
/// its action number; their icons go to `icons`. A window's menu bar's too ([bar::MENU]).
pub(super) unsafe fn fill(shell: P, items: &[Item<usize>], n: u64, icons: &mut Vec<Icon>) {
  let (g, f) = (gtk(), menus());
  let boxed = items.iter().any(|it| it.image().is_some());
  for it in items {
    let label = CString::new(it.label().replace('\0', "")).unwrap_or_default();
    // SAFETY: new items of ours, appended to our menu, which owns them from then.
    unsafe {
      let toggle = matches!(it, Item::Toggle { .. });
      let (item, text) = match it {
        Item::Divider => ((f.gtk_separator_menu_item_new)(), null_mut()),
        _ if boxed => {
          let item = if toggle { (f.gtk_check_menu_item_new)() } else { (f.gtk_menu_item_new)() };
          (item, boxed_label(item, &label, it.image(), n, icons))
        }
        _ => {
          let new = match toggle {
            true => f.gtk_check_menu_item_new_with_label,
            false => f.gtk_menu_item_new_with_label,
          };

          let item = new(label.as_ptr());
          (item, (f.gtk_bin_get_child)(item))
        }
      };

      // Before `activate` is connected: setting it activates the item.
      if let Item::Toggle { is_on, .. } = it {
        (f.gtk_check_menu_item_set_active)(item, *is_on as c_int);
      }

      if let Item::Submenu { menu: sub, .. } = it {
        let menu = (f.gtk_menu_new)();
        fill(menu, &sub.items, n, icons);
        (f.gtk_menu_item_set_submenu)(item, menu);
      }

      if let Some(&tag) = it.action() {
        connect_id(item, c"activate", on_activate as Fp, 0, n << 32 | tag as u64);
        if let Some((key, mods)) = it.shortcut().and_then(accel) {
          (f.gtk_accel_label_set_accel)(text, key, mods);
        }
      }

      (f.gtk_widget_set_sensitive)(item, it.is_enabled() as c_int);
      (f.gtk_menu_shell_append)(shell, item);
      (g.gtk_widget_show_all)(item);
    }
  }
}

/// Fills `item` with a box of a drawing area of `icon` (empty for none) and an accel label of
/// `label`, which it returns; the icon goes to `icons`, its area drawing it by index in menu `n`.
unsafe fn boxed_label(
  item: P,
  label: &CStr,
  icon: Option<Icon>,
  n: u64,
  icons: &mut Vec<Icon>,
) -> P {
  let (g, f) = (gtk(), menus());
  // SAFETY: new widgets of ours, which `item` owns once added.
  unsafe {
    let row = (f.gtk_box_new)(0, GAP);
    let area = (g.gtk_drawing_area_new)();
    (g.gtk_widget_set_size_request)(area, ICON, ICON);
    if let Some(icon) = icon {
      connect_id(area, c"draw", on_draw as Fp, 0, n << 32 | icons.len() as u64);
      icons.push(icon);
    }

    let text = (f.gtk_accel_label_new)(label.as_ptr());
    (f.gtk_label_set_xalign)(text, 0.0);
    (f.gtk_box_pack_start)(row, area, FALSE, FALSE, 0);
    (f.gtk_box_pack_start)(row, text, TRUE, TRUE, 0);
    (g.gtk_container_add)(item, row);
    text
  }
}

/// Draws icon `data & 0xffffffff` of menu `data >> 32` in `area`'s colour now, centred: its
/// coverage at the area's scale, as a mask.
unsafe extern "C" fn on_draw(area: P, cr: P, data: P) -> c_int {
  let (n, i) = (data as usize as u64 >> 32, data as usize & 0xffff_ffff);
  let find = |u: &Vec<Up>| u.iter().find(|u| u.n == n).and_then(|u| u.icons.get(i).copied());
  let icon = match n & bar::MENU {
    0 => UP.with_borrow(find),
    _ => bar::icon(n & !bar::MENU, i),
  };

  let Some(icon) = icon else { return FALSE };
  let (g, f) = (gtk(), menus());
  // SAFETY: GTK's and cairo's calls on the area being drawn and a surface of ours.
  unsafe {
    let scale = (g.gtk_widget_get_scale_factor)(area).max(1);
    let (side, alpha) = icon_alpha(icon, ICON as f32, scale as f32);
    let s = (g.cairo_image_surface_create)(A8, side as c_int, side as c_int);
    if (g.cairo_surface_status)(s) != 0 {
      (g.cairo_surface_destroy)(s);
      return FALSE;
    }

    (g.cairo_surface_flush)(s);
    let stride = (g.cairo_image_surface_get_stride)(s) as usize;
    let dst = std::slice::from_raw_parts_mut((g.cairo_image_surface_get_data)(s), stride * side);
    for (row, src) in dst.chunks_exact_mut(stride).zip(alpha.chunks_exact(side)) {
      row[..side].copy_from_slice(src);
    }

    (g.cairo_surface_mark_dirty)(s);
    (g.cairo_surface_set_device_scale)(s, scale as f64, scale as f64);
    let ctx = (f.gtk_widget_get_style_context)(area);
    let mut c = [0.0; 4];
    (f.gtk_style_context_get_color)(ctx, (f.gtk_style_context_get_state)(ctx), &mut c);
    (f.cairo_set_source_rgba)(cr, c[0], c[1], c[2], c[3]);
    let w = (g.gtk_widget_get_allocated_width)(area);
    let h = (g.gtk_widget_get_allocated_height)(area);
    let (x, y) = ((w - ICON) / 2, (h - ICON) / 2);
    (f.cairo_mask_surface)(cr, s, x as f64, y as f64);
    (g.cairo_surface_destroy)(s);
  }

  FALSE
}

/// An item's shortcut as GTK's accel label shows it: the keyval and GdkModifierType (Shift,
/// Control, Mod1 for Alt, Super).
fn accel(s: Shortcut) -> Option<(c_uint, c_uint)> {
  let name = CString::new(keysym(s.key)?).ok()?;
  let key = unsafe { (menus().gdk_keyval_from_name)(name.as_ptr()) };
  let m = |on: bool, bit: u32| (on as c_uint) << bit;
  let mods = m(s.mods.shift(), 0) | m(s.mods.ctrl(), 2) | m(s.mods.alt(), 3) | m(s.mods.meta(), 26);
  (key != VOID).then_some((key, mods))
}

/// An item of menu `data >> 32` was chosen, its number in the low half.
unsafe extern "C" fn on_activate(_: P, data: P) {
  let (n, i) = (data as usize as u64 >> 32, data as usize & 0xffff_ffff);
  if n & bar::MENU != 0 {
    return bar::activate(n & !bar::MENU, i);
  }

  let choose = |u: &mut Up| u.chosen = Some(i);
  UP.with_borrow_mut(|u| u.iter_mut().filter(|u| u.n == n).for_each(choose));
}

/// Menu `data` closed, chosen (its `activate` comes next) or dismissed: its answer goes from an
/// idle, after the `activate`.
unsafe extern "C" fn on_deactivate(_: P, data: P) {
  unsafe { (gtk().g_idle_add)(on_done as Fp, data) };
}

/// Sends menu `data`'s answer to its window and lets the menu go; while the window is in use
/// up the stack (a nested loop), the answer waits for it.
unsafe extern "C" fn on_done(data: P) -> c_int {
  let n = data as usize as u64;
  let Some(win) = UP.with_borrow(|u| u.iter().find(|u| u.n == n).map(|u| u.win)) else {
    return FALSE;
  };
  if window_busy(win) {
    unsafe { (gtk().g_timeout_add)(10, on_done as Fp, data) };
    return FALSE;
  }

  let up = UP.with_borrow_mut(|u| Some(u.remove(u.iter().position(|u| u.n == n)?)));
  let Some(up) = up else { return FALSE };
  with_data(win as usize as P, false, |w| w.send(Event::Menu { on: up.on, item: up.chosen }));
  let (g, f) = (gtk(), menus());
  // The grab ended as the menu went: a round trip to the window's display (XWayland's for a
  // tray window on Wayland) brings in the focus the server gave back, which GDK dispatches
  // before an idle runs.
  unsafe {
    (g.gtk_widget_destroy)(up.menu);
    (g.g_object_unref)(up.menu);
    if let Some(window) = slot(win, |s| s.window) {
      (f.gdk_display_sync)((f.gtk_widget_get_display)(window));
    }

    (g.g_idle_add)(on_settled as Fp, win as usize as P);
  }

  FALSE
}

/// A menu of window `data`'s went and the focus came back: with no other menu of its up, the
/// window, not active now, loses the keys it kept ([super::super::input]); a tray
/// window closes. While the window is in use up the stack, this waits for it.
unsafe extern "C" fn on_settled(data: P) -> c_int {
  let win = data as usize as u64;
  if window_busy(win) {
    unsafe { (gtk().g_timeout_add)(10, on_settled as Fp, data) };
    return FALSE;
  }

  OWN.with_borrow_mut(|o| o.iter().position(|&w| w == win).map(|i| o.remove(i)));
  if !is_up(win) {
    let active = slot(win, |s| unsafe { (gtk().gtk_window_is_active)(s.window) } != 0);
    with_data(data, (), |w| w.menu_gone(active == Some(true)));
    panel::inactive(win);
  }

  FALSE
}
