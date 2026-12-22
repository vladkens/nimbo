// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What an app needs on Linux besides its windows: GTK's loop with no window and windows on demand
//! ([shell]), each window's menu bar ([bar]), a StatusNotifierItem with its menu ([tray]), hotkeys
//! through X11's grab ([grab]) or the GlobalShortcuts portal on Wayland ([hotkey]), a window's
//! context menus ([gtk_menu]), an XDG autostart entry ([autostart]) and launcher entry ([desktop]),
//! links and files opened ([open]), shortcuts posted to the app in focus ([post]) and where the
//! user types on X11 ([focus]), and the clipboard for a paste ([paste]), both through the
//! RemoteDesktop portal on Wayland ([remote]), the keys through the compositor's virtual keyboard
//! where it has one ([vkbd]); the tray, the portals and the file manager speak D-Bus through GIO
//! ([super::dbus]); what an uninstall removes ([uninstall]); secrets in the Secret Service
//! ([keychain]); the desktop's notifications ([notification]); the lid and the audio inputs'
//! changes ([hardware]), with the session's sleep and lock ([session]), the network ([network]) and
//! the displays ([displays]); the OS's name and version from its `os-release` ([os_version]).

pub mod activity;
pub mod autostart;
pub(super) mod bar;
mod datactl;
pub mod desktop;
pub mod displays;
mod ending;
pub mod focus;
mod grab;
pub(super) mod gtk_menu;
pub mod hardware;
pub mod hotkey;
pub mod input_source;
pub mod keychain;
mod menu;
mod network;
pub mod notification;
pub mod open;
pub mod paste;
pub mod post;
mod remote;
mod session;
pub mod shell;
pub mod spell;
mod toplevel;
pub mod tray;
pub mod uninstall;
mod vkbd;
mod wl;

use std::cell::Cell;
use std::ffi::{c_char, c_int, c_long, c_uint, c_ulong, c_void};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use super::dl::{Lib, fns};
use super::{Fp, P};
use crate::info::AppInfo;
use crate::platform::OsVersion;

// Xlib, for posted keys, the hotkey's grab and the active window on X11.
fns!(#[expect(non_snake_case, reason = "Xlib's names")] X11 {
  fn XOpenDisplay(name: *const c_char) -> P;
  fn XCloseDisplay(d: P) -> c_int;
  fn XQueryKeymap(d: P, keys: *mut u8) -> c_int;
  fn XKeysymToKeycode(d: P, sym: c_ulong) -> u8;
  fn XkbKeycodeToKeysym(d: P, code: u8, group: c_int, level: c_int) -> c_ulong;
  fn XkbGetState(d: P, device: c_uint, state: *mut u8) -> c_int;
  fn XFlush(d: P) -> c_int;
  fn XDisplayKeycodes(d: P, min: *mut c_int, max: *mut c_int) -> c_int;
  fn XDefaultRootWindow(d: P) -> c_ulong;
  fn XInternAtom(d: P, name: *const c_char, only_if_exists: c_int) -> c_ulong;
  fn XGetWindowProperty(
    d: P,
    w: c_ulong,
    property: c_ulong,
    offset: c_long,
    length: c_long,
    delete: c_int,
    kind: c_ulong,
    actual_kind: *mut c_ulong,
    actual_format: *mut c_int,
    items: *mut c_ulong,
    after: *mut c_ulong,
    data: *mut *mut u8,
  ) -> c_int;
  fn XFree(p: P) -> c_int;
  fn XSync(d: P, discard: c_int) -> c_int;
  fn XSetErrorHandler(handler: Fp) -> Fp;
  fn XGrabKey(d: P, code: c_int, mods: c_uint, w: c_ulong, owner: c_int, pointer: c_int,
    keyboard: c_int) -> c_int;
  fn XUngrabKey(d: P, code: c_int, mods: c_uint, w: c_ulong) -> c_int;
  fn XPending(d: P) -> c_int;
  fn XNextEvent(d: P, event: *mut [c_long; 24]) -> c_int;
  fn XConnectionNumber(d: P) -> c_int;
  fn XkbSetDetectableAutoRepeat(d: P, on: c_int, supported: *mut c_int) -> c_int;
  fn XkbQueryExtension(d: P, opcode: *mut c_int, event: *mut c_int, error: *mut c_int,
    major: *mut c_int, minor: *mut c_int) -> c_int;
  fn XkbSelectEventDetails(d: P, device: c_uint, kind: c_uint, affect: c_ulong, details: c_ulong)
    -> c_int;
  fn XSelectInput(d: P, w: c_ulong, mask: c_long) -> c_int;
});

/// `libX11`, loaded at the first use.
fn x11() -> Option<&'static X11> {
  static X11: OnceLock<Option<X11>> = OnceLock::new();
  X11.get_or_init(|| X11::load(&Lib::open(&[c"libX11.so.6"])?)).as_ref()
}

/// Where the OS names itself, the first that is there
/// (<https://www.freedesktop.org/software/systemd/man/latest/os-release.html>, as of 2026-11): the
/// host's in a Flatpak or a container, then the system's.
const OS_RELEASE: [&str; 3] = ["/run/host/os-release", "/etc/os-release", "/usr/lib/os-release"];

/// The OS's name, version and the two as the user reads them ([crate::os]): `NAME`,
/// `VERSION_ID` and `PRETTY_NAME` of its `os-release`, "Linux" without them.
pub fn os_version() -> OsVersion {
  let text = OS_RELEASE.iter().find_map(|p| std::fs::read_to_string(p).ok());
  os_release(&text.unwrap_or_default())
}

/// [os_version] from an `os-release`: `KEY=value` lines, the value in single or double quotes or
/// none, `\` escaping the next character; a comment or another line skipped, the last of a key
/// wins.
fn os_release(text: &str) -> OsVersion {
  let value = |key: &str| {
    let mut found = None;
    for line in text.lines() {
      let Some(v) = line.trim().strip_prefix(key).and_then(|v| v.strip_prefix('=')) else {
        continue;
      };
      let quoted = ['"', '\''].into_iter().find_map(|q| v.strip_prefix(q)?.strip_suffix(q));
      let (mut out, mut chars) = (String::new(), quoted.unwrap_or(v).chars());
      while let Some(c) = chars.next() {
        out.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
      }

      found = Some(out).filter(|s| !s.is_empty());
    }

    found
  };

  let name = value("NAME").unwrap_or_else(|| "Linux".into());
  let version = value("VERSION_ID");
  let pretty = value("PRETTY_NAME").unwrap_or_else(|| match &version {
    Some(v) => format!("{name} {v}"),
    None => name.clone(),
  });
  OsVersion { name, version, pretty }
}

/// The file in the app's config folder that keeps the RemoteDesktop portal's approval ([remote]).
const TOKEN: &str = "remote-desktop.token";

thread_local! {
  /// The app running, which [shell::run] sets.
  static INFO: Cell<Option<AppInfo>> = const { Cell::new(None) };
}

/// The app running ([crate::app]'s info); outside it, one named after the executable.
fn info() -> AppInfo {
  INFO.get().unwrap_or(AppInfo::new("nimbo", "nimbo"))
}

/// The app runs and this is its thread, GTK's ([shell::run], from before `start` to after its
/// loop).
pub(super) fn running() -> bool {
  INFO.get().is_some()
}

/// The desktop session is Wayland's (`XDG_SESSION_TYPE`, which the login manager sets): the
/// hotkey and a paste go through the portals.
fn wayland() -> bool {
  std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland")
}

/// Runs `f`, which makes requests on display `d`, with `d`'s X errors caught, not Xlib's default
/// handler's (which exits on a window gone): what `f` returns and the code of the first error,
/// 0 for none. The handler is the process's: one call at a time, put back after (another
/// display's errors meanwhile are ignored).
fn trap<R>(x: &X11, d: P, f: impl FnOnce() -> R) -> (R, u8) {
  static ONE: Mutex<()> = Mutex::new(());
  static OURS: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
  static CODE: AtomicU8 = AtomicU8::new(0);

  /// `XErrorHandler`; the event an `XErrorEvent`, its code at byte 32 (LP64).
  unsafe extern "C" fn on_error(d: P, e: *const u8) -> c_int {
    if d == OURS.load(Ordering::Acquire) {
      let _ = CODE.compare_exchange(0, unsafe { *e.add(32) }, Ordering::AcqRel, Ordering::Acquire);
    }

    0
  }

  let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
  OURS.store(d, Ordering::Release);
  CODE.store(0, Ordering::Release);
  let before = unsafe { (x.XSetErrorHandler)(on_error as Fp) };
  let out = f();
  unsafe {
    (x.XSync)(d, 0);
    (x.XSetErrorHandler)(before);
  }

  (out, CODE.load(Ordering::Acquire))
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Ubuntu's file, quoted and escaped values, a rolling one with no version, and none at all.
  #[test]
  fn the_os_from_its_os_release() {
    let ubuntu = "PRETTY_NAME=\"Ubuntu 26.04 LTS\"\nNAME=\"Ubuntu\"\nVERSION_ID=\"26.04\"\n\
      VERSION=\"26.04 LTS (Resolute Raccoon)\"\nID=ubuntu\n";
    let read = os_release;
    let own = |n: &str, v: Option<&str>, p: &str| OsVersion {
      name: n.into(),
      version: v.map(String::from),
      pretty: p.into(),
    };
    assert_eq!(read(ubuntu), own("Ubuntu", Some("26.04"), "Ubuntu 26.04 LTS"));
    let arch = "NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nBUILD_ID=rolling\n";
    assert_eq!(read(arch), own("Arch Linux", None, "Arch Linux"));
    let odd = "# a comment\nNAME='My \\\"OS\\\"'\nVERSION_ID=1.2\nNAMES=x\n";
    assert_eq!(read(odd), own("My \"OS\"", Some("1.2"), "My \"OS\" 1.2"));
    assert_eq!(read(""), own("Linux", None, "Linux"));
    assert!(!os_version().name.is_empty());
  }
}
