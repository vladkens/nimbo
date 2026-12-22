// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app platform on Windows: the loop with no window and the windows on demand ([shell], over a
//! hidden window of its own for posts, session end and the tray's messages), the windows' menu bar
//! ([bar]), the notification area icon ([tray]), its balloons ([notification]) and the popup menus
//! ([menu]), the count on the
//! taskbar buttons ([badge]), global hotkeys on a thread of their own ([hotkey]), launch at login
//! through the registry ([autostart]), links and files opened ([open]), shortcuts posted to the app
//! in front ([post]), where the user types ([focus]) and the clipboard for a paste ([paste]); the
//! user's folders ([known_folder]), the OS's version ([os_version]), the console of the command
//! line ([attach_console]), secrets in Credential Manager ([keychain]), the uninstall's retries
//! ([uninstall]) and a microphone's transport, the lid and their changes ([hardware]), with the
//! session's sleep and lock ([session]), the network ([network]) and the displays ([displays]).

pub mod activity;
pub mod autostart;
pub mod badge;
pub mod bar;
pub mod desktop;
pub(super) mod displays;
pub mod focus;
pub mod hardware;
pub mod hotkey;
pub mod input_source;
pub mod keychain;
pub mod menu;
mod network;
pub mod notification;
pub mod open;
pub mod paste;
pub mod post;
mod session;
pub mod shell;
pub mod spell;
pub mod tray;
pub mod uninstall;

use std::cell::Cell;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};

use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows_sys::Win32::System::Ole::OleInitialize;
use windows_sys::Win32::System::Registry::{
  HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
  VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
};
use windows_sys::Win32::UI::Shell::{
  FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
  FOLDERID_Videos, KF_FLAG_DEFAULT, SHGetKnownFolderPath,
};

use super::wide;
use crate::Code;
use crate::paths::Folder;
use crate::platform::OsVersion;

/// The shell's window ([shell::run]'s), as a number for other threads; 0 when there is none. An
/// atomic, not a lock: [shell::post] runs in callbacks that must never wait (Windows' audio
/// notifications). A post that read the handle just before the loop ended sends to the window
/// being destroyed: the message fails and the work is dropped, or goes with the window and its
/// closure leaks, once, as the app ends; work posted after the loop is dropped anyway.
static HOST: AtomicIsize = AtomicIsize::new(0);

/// The shell's window: null while no app runs.
pub(super) fn host() -> HWND {
  HOST.load(Ordering::Acquire) as HWND
}

/// Starts OLE on this thread, once (it lasts as long as the app): the apartment drops need
/// ([super::files]), so it comes before any other COM start here ([hardware]).
pub(super) fn ole() {
  thread_local!(static OLE: Cell<bool> = const { Cell::new(false) });
  if !OLE.replace(true) {
    unsafe { OleInitialize(null()) };
  }
}

/// The user's folder `f`, its Known Folder by its id (wherever the user moved it):
/// [crate::paths::documents] and the others.
pub fn known_folder(f: Folder) -> Option<PathBuf> {
  let id = match f {
    Folder::Desktop => &FOLDERID_Desktop,
    Folder::Documents => &FOLDERID_Documents,
    Folder::Downloads => &FOLDERID_Downloads,
    Folder::Music => &FOLDERID_Music,
    Folder::Pictures => &FOLDERID_Pictures,
    Folder::Videos => &FOLDERID_Videos,
  };

  let mut s = null_mut::<u16>();
  // SAFETY: a known folder's id and a pointer for the string the shell allocates.
  let ok = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT as u32, null_mut(), &mut s) } >= 0;
  // SAFETY: a NUL-terminated string the shell allocated (also on failure), freed after the copy.
  let path = (ok && !s.is_null()).then(|| {
    let n = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
    PathBuf::from(OsString::from_wide(unsafe { std::slice::from_raw_parts(s, n) }))
  });
  unsafe { CoTaskMemFree(s.cast()) };
  path
}

/// Where Windows keeps its release (`DisplayVersion`, `24H2`) and update (`UBR`), under HKLM.
const CURRENT_VERSION: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";

/// The OS's name, version and the two as the user reads them ([crate::os]): `RtlGetVersion`,
/// true without a manifest, as `GetVersionEx` isn't (`10.0.26100`); the release and update from
/// the registry, as `winver` shows them (`Windows 11 24H2 (26100.2033)`).
pub fn os_version() -> OsVersion {
  let mut v = OSVERSIONINFOW {
    dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
    ..Default::default()
  };
  // SAFETY: a struct with its size set, as the call asks; it can't fail then.
  unsafe { RtlGetVersion(&mut v) };
  let (major, minor, build) = (v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber);
  let release = registry(CURRENT_VERSION, "DisplayVersion", RRF_RT_REG_SZ).and_then(|b| {
    let n = b.as_chunks::<2>().0.iter().map(|&c| u16::from_ne_bytes(c)).take_while(|&c| c != 0);
    String::from_utf16(&n.collect::<Vec<_>>()).ok().filter(|s| !s.is_empty())
  });
  let update = registry(CURRENT_VERSION, "UBR", RRF_RT_REG_DWORD)
    .and_then(|b| Some(u32::from_ne_bytes(b.get(..4)?.try_into().ok()?)));
  let pretty = pretty_name(major, build, release.as_deref(), update);
  let version = Some(format!("{major}.{minor}.{build}"));
  OsVersion { name: "Windows".into(), version, pretty }
}

/// Windows as `winver` names it: 11 from build 22000, which still says 10.0.
fn pretty_name(major: u32, build: u32, release: Option<&str>, update: Option<u32>) -> String {
  let n = if major == 10 && build >= 22000 { 11 } else { major };
  let release = release.map(|r| format!(" {r}")).unwrap_or_default();
  let update = update.map(|u| format!(".{u}")).unwrap_or_default();
  format!("Windows {n}{release} ({build}{update})")
}

/// The value `name` of HKLM's `key` of the types `flags` takes, as bytes.
fn registry(key: &str, name: &str, flags: u32) -> Option<Vec<u8>> {
  let (key, name) = (wide(key), wide(name));
  let read = |buf: &mut [u8]| {
    let mut size = buf.len() as u32;
    let p = if buf.is_empty() { null_mut() } else { buf.as_mut_ptr().cast() };
    // SAFETY: NUL-terminated names, and a null with a size of 0 or `buf`, `size` bytes long.
    let err = unsafe {
      RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), name.as_ptr(), flags, null_mut(), p, &mut size)
    };
    (err == 0).then_some(size as usize)
  };
  let mut buf = vec![0; read(&mut [])?];
  let n = read(&mut buf)?;
  buf.truncate(n);
  Some(buf)
}

/// The parent's console, if it has one: [crate::attach_console].
pub fn attach_console() {
  // SAFETY: no preconditions; it fails harmlessly without a parent console.
  unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

/// The posted events' `dwExtraInfo`: the hotkey hook leaves them to the app in front.
const POSTED: usize = u32::from_be_bytes(*b"nmbo") as usize;

/// The left or right modifier key at `code`.
fn lone_vk(code: Code) -> Option<u32> {
  let vk = match code {
    Code::ControlLeft => VK_LCONTROL,
    Code::ControlRight => VK_RCONTROL,
    Code::ShiftLeft => VK_LSHIFT,
    Code::ShiftRight => VK_RSHIFT,
    Code::AltLeft => VK_LMENU,
    Code::AltRight => VK_RMENU,
    Code::MetaLeft => VK_LWIN,
    Code::MetaRight => VK_RWIN,
    _ => return None,
  };

  Some(vk as u32)
}

#[cfg(test)]
mod tests {
  use super::*;

  /// 11 from build 22000; the release and update where the registry has them.
  #[test]
  fn windows_by_its_build() {
    assert_eq!(pretty_name(10, 26100, Some("24H2"), Some(2033)), "Windows 11 24H2 (26100.2033)");
    assert_eq!(pretty_name(10, 19045, Some("22H2"), None), "Windows 10 22H2 (19045)");
    assert_eq!(pretty_name(10, 17763, None, Some(1)), "Windows 10 (17763.1)");
    let OsVersion { name, version, pretty } = os_version();
    assert_eq!(name, "Windows");
    assert!(version.is_some_and(|v| v.starts_with("10.0.")), "{pretty}");
  }
}
