// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The tray on Windows: a notification area icon (`Shell_NotifyIconW`, `NOTIFYICON_VERSION_4`)
//! whose callbacks reach the shell's hidden window ([super::shell::WM_TRAY]), and a popup menu
//! built from [Menu] ([super::menu]) that a left or right click opens, after the app's
//! `on_open`. The icon is the template drawn white on a dark taskbar and black on a light one
//! (`SystemUsesLightTheme`), at the small icon size of the system DPI; it is drawn again when
//! the colours change, and added again when Explorer restarts (`TaskbarCreated`).

use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetObjectW};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::super::panel::{points, scale_at};
use super::super::{hicon, settings, wide};
use super::host;
use super::menu::{Popup, build, track};
use super::shell::WM_TRAY;
use crate::Menu;
use crate::geom::Rect;
use crate::tray::{Set, State, TrayIcon, window};

/// `NIN_KEYSELECT`: the icon chosen with the keyboard.
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;

struct Inner {
  /// The icon's `uID`, unique in the process.
  id: u32,
  /// Not in the notification area (tests).
  detached: bool,
  icon: RefCell<TrayIcon>,
  hicon: Cell<HICON>,
  /// The icon's side in pixels.
  side: Cell<i32>,
  tip: RefCell<String>,
  /// The menu as built.
  popup: RefCell<Popup>,
  /// Open while the menu shows.
  state: State,
}

impl Drop for Inner {
  fn drop(&mut self) {
    if !self.detached {
      notify_icon(NIM_DELETE, self);
    }

    unsafe { DestroyIcon(self.hicon.get()) };
  }
}

#[derive(Clone)]
pub struct Tray(Rc<Inner>);

thread_local! {
  /// The trays shown, for the shell window's callbacks.
  static TRAYS: RefCell<Vec<Weak<Inner>>> = const { RefCell::new(Vec::new()) };
  static NEXT: Cell<u32> = const { Cell::new(0) };
}

fn trays() -> Vec<Tray> {
  TRAYS.with_borrow_mut(|ts| {
    ts.retain(|t| t.strong_count() > 0);
    ts.iter().filter_map(Weak::upgrade).map(Tray).collect()
  })
}

/// The first icon in the notification area, whose balloons the app's notifications are
/// ([super::notification]).
pub(super) fn first() -> Option<u32> {
  trays().first().map(|t| t.0.id)
}

/// Windows always has a notification area.
pub fn available() -> Result<(), String> {
  Ok(())
}

impl Tray {
  pub fn new(icon: TrayIcon, tooltip: &str) -> Self {
    let tray = Self::make(icon, tooltip, false);
    tray.add();
    TRAYS.with_borrow_mut(|ts| ts.push(Rc::downgrade(&tray.0)));
    tray
  }

  pub fn detached(icon: TrayIcon, tooltip: &str) -> Self {
    Self::make(icon, tooltip, true)
  }

  fn make(icon: TrayIcon, tooltip: &str, detached: bool) -> Self {
    let id = NEXT.with(|n| n.replace(n.get() + 1) + 1);
    let inner = Inner {
      id,
      detached,
      icon: RefCell::new(icon),
      hicon: Cell::new(null_mut()),
      side: Cell::new(0),
      tip: RefCell::new(tooltip.into()),
      popup: RefCell::new(build(&[], 1.0)),
      state: State::default(),
    };
    let tray = Self(Rc::new(inner));
    tray.draw_icon();
    tray
  }

  /// Puts the icon in the notification area, with version 4's callbacks.
  fn add(&self) {
    if self.0.detached {
      return;
    }

    notify_icon(NIM_ADD, &self.0);
    notify_icon(NIM_SETVERSION, &self.0);
  }

  /// The icon at the small icon size, tinted for the taskbar.
  fn draw_icon(&self) {
    let side = unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }.max(16);
    let tint = if taskbar_light() { [0, 0, 0] } else { [255, 255, 255] };
    let px = self.0.icon.borrow().pixels(side as u32, tint);
    let old = self.0.hicon.replace(hicon(side, &px));
    self.0.side.set(side);
    unsafe { DestroyIcon(old) };
  }

  pub fn set_icon(&self, icon: TrayIcon) {
    *self.0.icon.borrow_mut() = icon;
    self.draw_icon();
    self.modify();
  }

  pub fn set_tooltip(&self, tooltip: &str) {
    *self.0.tip.borrow_mut() = tooltip.into();
    self.modify();
  }

  fn modify(&self) {
    if !self.0.detached {
      notify_icon(NIM_MODIFY, &self.0);
    }
  }

  /// Nothing to change: the callbacks of a click say which it was ([notify]).
  pub fn clicks(&self) {}

  /// The icon's frame (`Shell_NotifyIconGetRect`) in points of its monitor; in the overflow's
  /// flyout while hidden there.
  pub fn frame(&self) -> Option<Rect> {
    if self.0.detached {
      return None;
    }

    let id = NOTIFYICONIDENTIFIER {
      cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
      hWnd: host(),
      uID: self.0.id,
      ..unsafe { std::mem::zeroed() }
    };
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { Shell_NotifyIconGetRect(&id, &mut r) } < 0 {
      return None;
    }

    Some(points(r, scale_at(r)))
  }

  /// The notification area has no text beside an icon.
  pub fn set_title(&self, _title: &str) {}

  pub fn set_menu(&self, menu: &Menu<usize>) {
    if let Set::Build = self.0.state.set_menu(menu, false) {
      self.build(menu);
    }
  }

  /// The menu built anew, its icons at the system DPI's scale, where the menu shows.
  fn build(&self, menu: &Menu<usize>) {
    let scale = unsafe { GetDpiForSystem() } as f32 / 96.0;
    *self.0.popup.borrow_mut() = build(&menu.items, scale);
  }

  fn hmenu(&self) -> HMENU {
    self.0.popup.borrow().menu
  }

  pub fn state(&self) -> &State {
    &self.0.state
  }

  /// The app refreshes the menu, and it counts as open from here.
  pub fn opening(&self) {
    self.0.state.opening(self);
    self.0.state.set_open(true);
  }

  /// The menu closed: the app's `on_close` runs and the one set while it was open is built.
  pub fn closing(&self) {
    if let Some(menu) = self.0.state.closed(self) {
      self.build(&menu);
    }
  }

  /// Runs `on_item` with the action of command `cmd`.
  fn chosen(&self, cmd: u32) {
    self.run((cmd as usize).checked_sub(1));
  }

  /// Runs `on_item` with action number `n`; nothing for none (the menu dismissed), the callback
  /// kept.
  fn run(&self, n: Option<usize>) {
    if let Some(n) = n {
      self.0.state.chosen(self, n);
    }
  }

  pub fn choose(&self, path: &[usize]) {
    let Some((last, parents)) = path.split_last() else { return };
    let mut menu = self.hmenu();
    for &i in parents {
      menu = unsafe { GetSubMenu(menu, i as i32) };
    }

    let cmd = unsafe { GetMenuItemID(menu, *last as i32) };
    if !menu.is_null() && cmd != u32::MAX {
      self.chosen(cmd);
    }
  }

  /// Opens the menu at `x`, `y` (screen pixels), as a click on the icon does, and runs the app's
  /// callbacks around it.
  fn show(&self, x: i32, y: i32) {
    window::close_all();
    self.opening();
    let host = host();
    let flags = TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN;
    // The menu closes when the user clicks elsewhere only if its window is in front (the docs of
    // TrackPopupMenu), and needs a message after to settle.
    let cmd = unsafe {
      SetForegroundWindow(host);
      // Its loop runs the messages: the app's windows keep drawing from their timers.
      super::super::modal(1);
      let cmd = track(self.hmenu(), flags, POINT { x, y }, host);
      super::super::modal(-1);
      PostMessageW(host, WM_NULL, 0, 0);
      cmd
    };
    // The item chosen, run by the actions of the menu shown, before closing builds one set
    // meanwhile (or by the app now), whose actions go with it.
    self.run((cmd as usize).checked_sub(1));
    self.closing();
  }

  pub fn describe(&self) -> Vec<String> {
    let side = self.0.side.get();
    let mut out = vec![format!("icon {side}x{side}")];
    describe(self.hmenu(), 0, &mut out);
    out
  }
}

/// Adds, changes, deletes or versions `t`'s icon.
fn notify_icon(op: NOTIFY_ICON_MESSAGE, t: &Inner) -> bool {
  let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
  nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
  nid.hWnd = host();
  nid.uID = t.id;
  nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
  nid.uCallbackMessage = WM_TRAY;
  nid.hIcon = t.hicon.get();
  let tip: Vec<u16> = t.tip.borrow().encode_utf16().take(nid.szTip.len() - 1).collect();
  nid.szTip[..tip.len()].copy_from_slice(&tip);
  nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
  !nid.hWnd.is_null() && unsafe { Shell_NotifyIconW(op, &nid) } != 0
}

/// A callback of icon `HIWORD(lp)`: a click or the keyboard opens its menu at the anchor in
/// `wp`; a left click (or Enter, Space) goes to the app instead once it takes clicks, the right
/// one (`WM_CONTEXTMENU`, the menu key) still opening the menu.
pub(super) fn notify(wp: WPARAM, lp: LPARAM) {
  let (event, id) = ((lp & 0xFFFF) as u32, (lp >> 16 & 0xFFFF) as u32);
  if !matches!(event, NIN_SELECT | NIN_KEYSELECT | WM_CONTEXTMENU) {
    return;
  }

  let (x, y) = ((wp & 0xFFFF) as i16 as i32, (wp >> 16 & 0xFFFF) as i16 as i32);
  let Some(t) = trays().into_iter().find(|t| t.0.id == id) else { return };
  match event {
    NIN_SELECT | NIN_KEYSELECT if t.0.state.clicks() => {
      t.0.state.clicked(&t, t.frame().unwrap_or_default())
    }
    _ => t.show(x, y),
  }
}

/// The message Explorer broadcasts when the taskbar is made again.
pub(super) fn taskbar_created() -> u32 {
  thread_local!(static MSG: u32 = unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) });
  MSG.with(|m| *m)
}

/// Explorer restarted: every icon is added again.
pub(super) fn added_again() {
  for t in trays() {
    t.add();
  }
}

/// The app ends: its icons leave the notification area before the shell's window goes, as
/// none could after.
pub(super) fn removed() {
  for t in trays() {
    notify_icon(NIM_DELETE, &t.0);
  }

  TRAYS.with_borrow_mut(Vec::clear);
}

/// The colours changed: every icon is drawn again for the taskbar's.
pub(super) fn retint() {
  for t in trays() {
    t.draw_icon();
    t.modify();
  }
}

/// The taskbar is light (Settings › Personalization › Colors' Windows mode); dark when unset,
/// as before Windows 10 1903.
fn taskbar_light() -> bool {
  let key = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
  settings::dword(key, "SystemUsesLightTheme") == Some(1)
}

/// `menu`'s items in the tray's shared format, a submenu's indented by `depth`.
fn describe(menu: HMENU, depth: usize, out: &mut Vec<String>) {
  let pad = "  ".repeat(depth);
  for i in 0..unsafe { GetMenuItemCount(menu) }.max(0) as u32 {
    let mut buf = [0u16; 256];
    let mut mi: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
    mi.fMask = MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_SUBMENU | MIIM_STRING | MIIM_BITMAP;
    mi.dwTypeData = buf.as_mut_ptr();
    mi.cch = buf.len() as u32 - 1;
    if unsafe { GetMenuItemInfoW(menu, i, 1, &mut mi) } == 0 {
      continue;
    }

    if mi.fType & MFT_SEPARATOR != 0 {
      out.push(format!("{pad}-"));
      continue;
    }

    let s = String::from_utf16_lossy(&buf[..mi.cch as usize]).replace("&&", "&");
    let (label, key) = s.split_once('\t').unwrap_or((&s, ""));
    let on = if mi.fState & MFS_CHECKED != 0 { "on" } else { "off" };
    let enabled = if mi.fState & MFS_DISABLED != 0 { "disabled" } else { "enabled" };
    let head = if mi.wID == 0 && mi.hSubMenu.is_null() { "|header" } else { "" };
    let mut bm: BITMAP = unsafe { std::mem::zeroed() };
    let size = size_of::<BITMAP>() as i32;
    let icon = match !mi.hbmpItem.is_null()
      && unsafe { GetObjectW(mi.hbmpItem, size, (&raw mut bm).cast()) } != 0
    {
      true => format!("|icon {}x{}", bm.bmWidth, bm.bmHeight),
      false => String::new(),
    };
    out.push(format!("{pad}{label}|{key}|{on}|{enabled}{head}{icon}"));
    if !mi.hSubMenu.is_null() {
      describe(mi.hSubMenu, depth + 1, out);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Item;
  use crate::tray::{self, TrayIcon};

  /// A menu dismissed (Escape, a click outside) chooses nothing and keeps the callback.
  #[test]
  fn a_dismissed_menu_keeps_the_callback() {
    let tray = Tray::detached(TrayIcon::path(4.0, "M0 0H4V4Z"), "t");
    let t = tray::Tray(tray.clone(), std::marker::PhantomData);
    t.set_menu(&Menu::new(vec![Item::button("a", "A")]));
    let got = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let g = got.clone();
    t.on_item(move |_, _, id: &str| g.borrow_mut().push(id.to_owned()));
    tray.run(None);
    tray.choose(&[0]);
    assert_eq!(*got.borrow(), ["a"]);
  }
}
