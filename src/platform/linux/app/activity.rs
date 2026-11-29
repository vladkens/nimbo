// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Activities on Linux ([crate::activity]), over the session bus: the portal's
//! `org.freedesktop.portal.Inhibit` of suspend, and of idle for the display (GNOME's, KDE's and
//! GTK's portals), held until its request is closed; without it GNOME's
//! `org.gnome.SessionManager.Inhibit`, then for the display `org.freedesktop.ScreenSaver.Inhibit`
//! (KDE, Xfce), each let go by its cookie. Every one ends with the app's connection, when it
//! quits. The desktops don't slow a background app, so nothing more is held.

use std::ffi::c_int;

use super::super::dbus::{self, PORTAL, PORTAL_PATH, V};
use crate::activity::ActivityOptions;

/// How long a call waits for the portal or the session.
const MS: c_int = 2000;
/// The inhibit flags of the portal and of GNOME's session manager.
const SUSPEND: u32 = 4;
const IDLE: u32 = 8;
const GNOME: [&str; 3] =
  ["org.gnome.SessionManager", "/org/gnome/SessionManager", "org.gnome.SessionManager"];
const SCREENSAVER: [&str; 3] =
  ["org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver", "org.freedesktop.ScreenSaver"];

/// What holds the activity, to let it go.
pub enum Token {
  /// The portal's request object.
  Portal(String),
  /// A cookie of GNOME's session manager, or of the screensaver.
  Gnome(u32),
  ScreenSaver(u32),
  /// Nothing took it: no bus, or no desktop service that inhibits.
  None,
}

/// The inhibit flags `options` take: suspend always (the screen kept on keeps the system awake
/// too, as on macOS), idle for the display.
fn flags(options: ActivityOptions) -> u32 {
  match options.contains(ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED) {
    true => SUSPEND | IDLE,
    false => SUSPEND,
  }
}

/// The portal's `Inhibit(s window, u flags, a{sv} options)`, no window.
fn portal_args(flags: u32, reason: &str) -> V {
  V::Tuple(vec![V::s(""), V::U(flags), V::dict(vec![("reason", V::s(reason))])])
}

/// GNOME's `Inhibit(s app_id, u toplevel_xid, s reason, u flags)`, no window.
fn gnome_args(app: &str, flags: u32, reason: &str) -> V {
  V::Tuple(vec![V::s(app), V::U(0), V::s(reason), V::U(flags)])
}

/// The app's name as the desktop lists who inhibits: its executable's.
fn app() -> String {
  let exe = std::env::current_exe().ok();
  let name = exe.as_deref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().into_owned());
  name.unwrap_or_else(|| "nimbo".into())
}

pub fn begin(options: ActivityOptions, reason: &str) -> Token {
  let Ok(bus) = dbus::session() else { return Token::None };
  let flags = flags(options);
  let iface = "org.freedesktop.portal.Inhibit";
  let held = dbus::call(bus, PORTAL, PORTAL_PATH, iface, "Inhibit", portal_args(flags, reason), MS);
  if let Ok(r) = held {
    return Token::Portal(r.child(0).str());
  }

  let [dest, path, iface] = GNOME;
  let args = gnome_args(&app(), flags, reason);
  if let Ok(r) = dbus::call(bus, dest, path, iface, "Inhibit", args, MS) {
    return Token::Gnome(r.child(0).u32());
  }

  if flags & IDLE == 0 {
    return Token::None;
  }

  let [dest, path, iface] = SCREENSAVER;
  let args = V::Tuple(vec![V::s(&app()), V::s(reason)]);
  match dbus::call(bus, dest, path, iface, "Inhibit", args, MS) {
    Ok(r) => Token::ScreenSaver(r.child(0).u32()),
    Err(_) => Token::None,
  }
}

pub fn end(t: Token) {
  let Ok(bus) = dbus::session() else { return };
  let request = "org.freedesktop.portal.Request";
  let _ = match t {
    Token::Portal(path) => dbus::call(bus, PORTAL, &path, request, "Close", V::Tuple(vec![]), MS),
    Token::Gnome(c) => {
      let [dest, path, iface] = GNOME;
      dbus::call(bus, dest, path, iface, "Uninhibit", V::Tuple(vec![V::U(c)]), MS)
    }
    Token::ScreenSaver(c) => {
      let [dest, path, iface] = SCREENSAVER;
      dbus::call(bus, dest, path, iface, "UnInhibit", V::Tuple(vec![V::U(c)]), MS)
    }
    Token::None => return,
  };
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_calls_types_and_flags() {
    assert_eq!(flags(ActivityOptions::USER_INITIATED), 4);
    let both = ActivityOptions::USER_INITIATED | ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED;
    assert_eq!(flags(both), 12);
    assert_eq!(flags(ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED), 12);
    assert_eq!(portal_args(12, "Playing").ty(), "(sua{sv})");
    assert_eq!(gnome_args("app", 12, "Playing").ty(), "(susu)");
  }
}
