// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Notifications on Windows ([crate::notification]): a balloon (`Shell_NotifyIconW` with
//! `NIF_INFO`), which Windows 10 and 11 show as a toast and keep in the notification center, of
//! the app's tray icon ([super::tray]); with no tray, of an icon of its own (the executable's),
//! added for it and taken away once no balloon of it shows. Windows shows one balloon at a time,
//! each replacing the one showing; Do Not Disturb holds it (`NIIF_RESPECT_QUIET_TIME`). Main
//! thread only.

use std::cell::Cell;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, IDI_APPLICATION, LoadIconW};

use super::super::wide;
use super::host;
use super::shell::{WM_TRAY, info};
use crate::permissions::Access;

/// The own icon's `uID`: the trays' start at 1.
const OWN: u32 = 0;

thread_local! {
  /// The own icon while it is in the notification area, and whether it was extracted (ours to
  /// destroy) rather than the system's.
  static ICON: Cell<Option<(HICON, bool)>> = const { Cell::new(None) };
  /// The own icon's balloons posted and not yet gone.
  static SHOWING: Cell<u32> = const { Cell::new(0) };
}

/// Windows always has a notification area.
pub fn available() -> Result<(), String> {
  Ok(())
}

/// The data of icon `id`, the shell's window's.
fn data(id: u32) -> NOTIFYICONDATAW {
  // SAFETY: a plain C struct, all zeros a valid start.
  let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
  nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
  nid.hWnd = host();
  nid.uID = id;
  nid
}

/// `s` into a fixed buffer, cut to fit with its NUL.
fn fill(buf: &mut [u16], s: &str) {
  let s: Vec<u16> = s.encode_utf16().take(buf.len() - 1).collect();
  buf[..s.len()].copy_from_slice(&s);
}

/// The own icon in the notification area, added with the executable's small icon (the system's
/// application icon where it has none), its callbacks as the trays'.
fn own() -> Result<u32, String> {
  if ICON.get().is_some() {
    return Ok(OWN);
  }

  let exe = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
  let mut small: HICON = null_mut();
  // SAFETY: a NUL-terminated path and a slot for one small icon.
  let n = unsafe { ExtractIconExW(wide(&exe).as_ptr(), 0, null_mut(), &mut small, 1) };
  let icon = match n > 0 && !small.is_null() {
    true => (small, true),
    // SAFETY: a system icon by its id, shared (never destroyed).
    false => (unsafe { LoadIconW(null_mut(), IDI_APPLICATION) }, false),
  };

  let mut nid = data(OWN);
  nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
  nid.uCallbackMessage = WM_TRAY;
  nid.hIcon = icon.0;
  fill(&mut nid.szTip, info().name);
  nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
  // SAFETY: the data of an icon of the shell's window.
  if unsafe { Shell_NotifyIconW(NIM_ADD, &nid) } == 0 {
    destroy(icon);
    return Err("Shell_NotifyIconW did not add an icon for the balloon".into());
  }

  // SAFETY: as above.
  unsafe { Shell_NotifyIconW(NIM_SETVERSION, &nid) };
  ICON.set(Some(icon));
  Ok(OWN)
}

fn destroy((icon, ours): (HICON, bool)) {
  if ours {
    // SAFETY: an icon ExtractIconExW made for us.
    unsafe { DestroyIcon(icon) };
  }
}

/// A balloon of `title` and `body`; Windows keeps no id.
pub fn post(title: &str, body: &str, _id: Option<&str>) -> Result<(), String> {
  if host().is_null() {
    return Err("the app's loop has ended".into());
  }

  let id = match super::tray::first() {
    Some(id) => id,
    None => own()?,
  };

  let mut nid = data(id);
  nid.uFlags = NIF_INFO;
  fill(&mut nid.szInfoTitle, title);
  // An empty text would take the balloon away: a space shows the title alone.
  fill(&mut nid.szInfo, if body.is_empty() { " " } else { body });
  nid.dwInfoFlags = NIIF_NONE | NIIF_RESPECT_QUIET_TIME;
  // SAFETY: the data of an icon of the shell's window.
  if unsafe { Shell_NotifyIconW(NIM_MODIFY, &nid) } == 0 {
    if id == OWN && SHOWING.get() == 0 {
      removed();
    }

    return Err("Shell_NotifyIconW did not show the balloon".into());
  }

  if id == OWN {
    SHOWING.set(SHOWING.get() + 1);
  }

  Ok(())
}

/// A callback of the trays' message (`NOTIFYICON_VERSION_4`: the event in `LOWORD(lp)`, the icon
/// in `HIWORD(lp)`): a balloon of the own icon gone, timed out, clicked or replaced, takes the
/// icon away once none shows.
pub(super) fn notify(lp: LPARAM) {
  let (event, id) = ((lp & 0xFFFF) as u32, (lp >> 16 & 0xFFFF) as u32);
  if id != OWN || !matches!(event, NIN_BALLOONTIMEOUT | NIN_BALLOONUSERCLICK | NIN_BALLOONHIDE) {
    return;
  }

  SHOWING.set(SHOWING.get().saturating_sub(1));
  if SHOWING.get() == 0 {
    removed();
  }
}

/// The own icon leaves the notification area: no balloon shows, or the app ends.
pub(super) fn removed() {
  if let Some(icon) = ICON.take() {
    // SAFETY: the data of the icon added.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data(OWN)) };
    destroy(icon);
  }

  SHOWING.set(0);
}

/// Nothing asks: Settings turns an app's notifications off.
pub fn access() -> Access {
  Access::Granted
}

pub fn request_access(done: Box<dyn FnOnce(bool) + Send>) {
  done(true)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn text_is_cut_to_the_buffer() {
    let mut buf = [0u16; 4];
    fill(&mut buf, "abcdef");
    assert_eq!(buf, [97, 98, 99, 0]);
    let mut buf = [0u16; 4];
    fill(&mut buf, "ab");
    assert_eq!(buf, [97, 98, 0, 0]);
  }
}
