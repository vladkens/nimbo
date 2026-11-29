// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Popup menus on Windows built from [crate::Menu]: the tray's ([super::tray]) and the context menu
//! a window's view asks for ([crate::Ui::context_menu]), opened at its point by `TrackPopupMenuEx`
//! outside the window's borrow, the choice sent back as [Event::Menu]. A command id is one more
//! than the item's index in [choices]. The menus are light or dark as the app's look: Win32 menus
//! follow it only through uxtheme's undocumented ordinals (`settings.rs`). An item's icon is its
//! `hbmpItem`, a 32-bit premultiplied DIB (the alpha counts only then) in the menu's text colour,
//! which shares the check marks' column (`MNS_CHECKORBMP`).

use std::cell::Cell;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::super::{settings, wide, with_window};
use crate::menu::Item;
use crate::platform::icon_alpha;
use crate::{Event, Icon};

// A context menu shows: one asked for meanwhile (in a frame of its modal timer) gets `None`.
thread_local!(static OPEN: Cell<bool> = const { Cell::new(false) });

/// Shows the context menu window `hwnd` asked for ([crate::Runtime::take_context_menu]) at its
/// point and sends the answer as [Event::Menu]: the item chosen, `None` when dismissed or while
/// one is open; whether it asked. The menu's loop runs the thread's messages until it closes,
/// the window's frames coming from its modal timer meanwhile (WM_ENTERMENULOOP, which the menu
/// sends its owner, starts it).
pub(crate) fn apply(hwnd: HWND) -> bool {
  let asked = with_window(hwnd, |w| w.rt.take_context_menu().map(|m| (m, w.scale)));
  let Some(((on, at, menu), k)) = asked.flatten() else { return false };
  let item = (!OPEN.replace(true)).then(|| {
    let mut p = POINT { x: (at.x * k).round() as i32, y: (at.y * k).round() as i32 };
    unsafe { ClientToScreen(hwnd, &mut p) };
    let popup = build(&menu.items, k);
    let cmd = track(popup.menu, TPM_RIGHTBUTTON, p, hwnd);
    drop(popup);
    OPEN.set(false);
    (cmd as usize).checked_sub(1)
  });
  with_window(hwnd, |w| w.send(Event::Menu { on, item: item.flatten() }));
  true
}

/// Runs `menu` at screen pixel `p`, owned by `owner`, dropping to the side the system's
/// handedness wants (`SM_MENUDROPALIGNMENT`): the command chosen, 0 for none.
pub(super) fn track(menu: HMENU, flags: TRACK_POPUP_MENU_FLAGS, p: POINT, owner: HWND) -> u32 {
  settings::menus_follow();
  let right = unsafe { GetSystemMetrics(SM_MENUDROPALIGNMENT) } != 0;
  let flags = flags | TPM_RETURNCMD | if right { TPM_RIGHTALIGN } else { 0 };
  unsafe { TrackPopupMenuEx(menu, flags, p.x, p.y, owner, null()) }.max(0) as u32
}

/// A popup menu as built, and its items' icons, which the menu doesn't own: both go as it drops.
pub(super) struct Popup {
  pub menu: HMENU,
  bitmaps: Vec<HBITMAP>,
}

impl Drop for Popup {
  fn drop(&mut self) {
    unsafe { DestroyMenu(self.menu) };
    for &b in &self.bitmaps {
      unsafe { DeleteObject(b) };
    }
  }
}

/// A popup menu of `items`, each command its action's number + 1, the icons drawn for `scale`
/// pixels a point; a section's title, greyed, chooses nothing.
pub(super) fn build(items: &[Item<usize>], scale: f32) -> Popup {
  let mut bitmaps = Vec::new();
  let menu = fill(items, scale, &mut bitmaps);
  Popup { menu, bitmaps }
}

/// [build]'s menu of `items` and its submenus, the icons' bitmaps put in `bitmaps`; a window's
/// menu bar's menus too ([super::bar]).
pub(super) fn fill(items: &[Item<usize>], scale: f32, bitmaps: &mut Vec<HBITMAP>) -> HMENU {
  let menu = unsafe { CreatePopupMenu() };
  for (i, it) in items.iter().enumerate() {
    let text = wide(&text(it));
    let id = match it {
      Item::Submenu { menu, .. } => fill(&menu.items, scale, bitmaps) as usize,
      it => it.action().map_or(0, |&n| n + 1),
    };

    let divider = matches!(it, Item::Divider);
    unsafe { AppendMenuW(menu, flags(it), id, if divider { null() } else { text.as_ptr() }) };
    let Some(icon) = it.image() else { continue };
    let bitmap = bitmap(icon, scale, icon_color(it.is_enabled()));
    if bitmap.is_null() {
      continue;
    }

    bitmaps.push(bitmap);
    let mut mi: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    (mi.cbSize, mi.fMask, mi.hbmpItem) = (size_of::<MENUITEMINFOW>() as u32, MIIM_BITMAP, bitmap);
    unsafe { SetMenuItemInfoW(menu, i as u32, 1, &mi) };
  }

  // The icons in the check marks' column, as Explorer's, not in one beside it.
  if items.iter().any(|it| it.image().is_some()) {
    let mut info: MENUINFO = unsafe { std::mem::zeroed() };
    (info.cbSize, info.fMask, info.dwStyle) =
      (size_of::<MENUINFO>() as u32, MIM_STYLE, MNS_CHECKORBMP);
    unsafe { SetMenuInfo(menu, &info) };
  }

  menu
}

/// An item's icon colour, a COLORREF, as its text: the system's menu text in a light menu, white
/// in a dark one ([settings::menus_dark]), whose text the system colours don't know; dimmed when
/// disabled.
fn icon_color(enabled: bool) -> u32 {
  match (settings::menus_dark(), enabled) {
    (true, true) => 0x00ff_ffff,
    (true, false) => 0x006d_6d6d,
    (false, on) => unsafe { GetSysColor(if on { COLOR_MENUTEXT } else { COLOR_GRAYTEXT }) },
  }
}

/// `icon` as a 16 point square of premultiplied BGRA at `scale`, in `color` (a COLORREF,
/// `0x00bbggrr`); null when GDI makes none.
fn bitmap(icon: Icon, scale: f32, color: u32) -> HBITMAP {
  let (side, alpha) = icon_alpha(icon, 16.0, scale);
  let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
  info.bmiHeader = BITMAPINFOHEADER {
    biSize: size_of::<BITMAPINFOHEADER>() as u32,
    biWidth: side as i32,
    biHeight: -(side as i32),
    biPlanes: 1,
    biBitCount: 32,
    biCompression: BI_RGB,
    ..unsafe { std::mem::zeroed() }
  };
  let mut bits = null_mut();
  // SAFETY: a new section of `side²` pixels, filled before the menu draws it.
  unsafe {
    let bitmap = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if !bitmap.is_null() {
      let dst = std::slice::from_raw_parts_mut(bits.cast::<[u8; 4]>(), alpha.len());
      for (d, &a) in dst.iter_mut().zip(&alpha) {
        *d = premultiplied(color, a);
      }
    }

    bitmap
  }
}

/// COLORREF `color` at alpha `a`, premultiplied, as a DIB's BGRA.
fn premultiplied(color: u32, a: u8) -> [u8; 4] {
  let c = |shift: u32| ((color >> shift & 0xff) * a as u32 + 127) / 255;
  [c(16) as u8, c(8) as u8, c(0) as u8, a]
}

/// What an item is to `AppendMenuW`: a separator, a submenu, checked, greyed.
fn flags(it: &Item<usize>) -> MENU_ITEM_FLAGS {
  let on = |c: bool, f| if c { f } else { 0 };
  match it {
    Item::Divider => MF_SEPARATOR,
    Item::Section(_) => MF_STRING | MF_GRAYED,
    Item::Submenu { .. } => MF_STRING | MF_POPUP | on(!it.is_enabled(), MF_GRAYED),
    _ => MF_STRING | on(it.is_on(), MF_CHECKED) | on(!it.is_enabled(), MF_GRAYED),
  }
}

/// An item's text: its label with `&` doubled (one alone marks the access key), then its key
/// after a tab, which menus show right-aligned.
fn text(it: &Item<usize>) -> String {
  let (label, key) = (it.label().replace('&', "&&"), it.key_label());
  if key.is_empty() { label } else { format!("{label}\t{key}") }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Menu;
  use crate::keys::Shortcut;

  #[test]
  fn items_become_flags_and_text() {
    let quit = Item::button(0, "Save & Quit").key(Shortcut::char('q').cmd());
    assert_eq!(text(&quit), "Save && Quit\tCtrl+Q");
    assert_eq!(flags(&quit), MF_STRING);
    assert_eq!(
      flags(&Item::toggle(1, "A", true).enabled(false)),
      MF_STRING | MF_CHECKED | MF_GRAYED
    );
    assert_eq!(flags(&Item::Divider), MF_SEPARATOR);
    assert_eq!(flags(&Item::submenu("S", Menu::default())), MF_STRING | MF_POPUP);
    assert_eq!(flags(&Item::section("H").enabled(true)), MF_STRING | MF_GRAYED, "a header");
  }

  /// An item's icon is its bitmap, 16 points at the scale, premultiplied in the text colour;
  /// one without has none, and the menu's icons share the check marks' column.
  #[test]
  fn icons_are_premultiplied_bitmaps() {
    assert_eq!(premultiplied(0x00336699, 255), [0x33, 0x66, 0x99, 255]);
    assert_eq!(premultiplied(0x00ffffff, 128), [128, 128, 128, 128]);
    assert_eq!(premultiplied(0x00ffffff, 0), [0; 4]);

    let items = [Item::button(0, "Copy").icon(Icon::COPY), Item::button(1, "Paste")];
    let popup = build(&items, 1.5);
    let mut mi: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    (mi.cbSize, mi.fMask) = (size_of::<MENUITEMINFOW>() as u32, MIIM_BITMAP);
    unsafe { GetMenuItemInfoW(popup.menu, 0, 1, &mut mi) };
    let mut bm: BITMAP = unsafe { std::mem::zeroed() };
    unsafe { GetObjectW(mi.hbmpItem, size_of::<BITMAP>() as i32, (&raw mut bm).cast()) };
    assert_eq!((bm.bmWidth, bm.bmHeight, bm.bmBitsPixel), (24, 24, 32));

    unsafe { GetMenuItemInfoW(popup.menu, 1, 1, &mut mi) };
    assert!(mi.hbmpItem.is_null());

    let mut info: MENUINFO = unsafe { std::mem::zeroed() };
    (info.cbSize, info.fMask) = (size_of::<MENUINFO>() as u32, MIM_STYLE);
    unsafe { GetMenuInfo(popup.menu, &mut info) };
    assert_eq!(info.dwStyle & MNS_CHECKORBMP, MNS_CHECKORBMP);
    assert_eq!(popup.bitmaps.len(), 1);
  }
}
