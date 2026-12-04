// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The session on Windows ([crate::system]): sleep and wake from `WM_POWERBROADCAST`, which every
//! top-level window gets, the shell's too (`PBT_APMSUSPEND`; `PBT_APMRESUMEAUTOMATIC` after every
//! wake and `PBT_APMRESUMESUSPEND` after one the user brought); the screen's lock from
//! `WM_WTSSESSION_CHANGE` to the shell's window once it is registered, and the lock as it is from
//! the session's `WTSSessionInfoEx`.

use std::cell::Cell;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::RemoteDesktop::{
  NOTIFY_FOR_THIS_SESSION, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTS_SESSIONSTATE_LOCK,
  WTSFreeMemory, WTSINFOEXW, WTSQuerySessionInformationW, WTSRegisterSessionNotification,
  WTSSessionInfoEx, WTSUnRegisterSessionNotification,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
  PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND, WTS_SESSION_LOCK,
  WTS_SESSION_UNLOCK,
};

use crate::system::{Change, State, told};

thread_local! {
  /// The shell's window is registered for the session's changes.
  static REGISTERED: Cell<bool> = const { Cell::new(false) };
}

/// Watches `kind`: the sleep and the wake come to the shell's window anyway, the lock once it is
/// registered.
pub fn watch(kind: Change) -> Result<(), String> {
  if kind != Change::ScreenLock || REGISTERED.get() {
    return Ok(());
  }

  if unsafe { WTSRegisterSessionNotification(super::host(), NOTIFY_FOR_THIS_SESSION) } == 0 {
    let e = unsafe { GetLastError() };
    return Err(format!("WTSRegisterSessionNotification failed ({e})"));
  }

  REGISTERED.set(true);
  Ok(())
}

pub fn unwatch() {
  if REGISTERED.replace(false) {
    unsafe { WTSUnRegisterSessionNotification(super::host()) };
  }
}

/// `WM_POWERBROADCAST`'s event to the shell's window.
pub(super) fn power(event: u32) {
  if let Some(asleep) = asleep(event) {
    told(State::Asleep, asleep);
  }
}

/// `WM_WTSSESSION_CHANGE`'s event to the shell's window.
pub(super) fn session(event: u32) {
  if let Some(on) = locked(event) {
    told(State::Locked, on);
  }
}

/// Whether a power event is a sleep or a wake; the rest (power settings, the battery) neither.
fn asleep(event: u32) -> Option<bool> {
  match event {
    PBT_APMSUSPEND => Some(true),
    PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => Some(false),
    _ => None,
  }
}

/// Whether a session event is a lock or an unlock; the rest (connects, logons) neither.
fn locked(event: u32) -> Option<bool> {
  match event {
    WTS_SESSION_LOCK => Some(true),
    WTS_SESSION_UNLOCK => Some(false),
    _ => None,
  }
}

/// The session's flags as `WTSSessionInfoEx` gives them (Windows 7 swapped the two, 8 on is
/// right); unlocked when the query fails.
pub fn screen_locked() -> bool {
  let (mut info, mut n) = (null_mut::<u16>(), 0);
  let (server, session) = (WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION);
  let ok =
    unsafe { WTSQuerySessionInformationW(server, session, WTSSessionInfoEx, &mut info, &mut n) };
  if ok == 0 || info.is_null() {
    return false;
  }

  // SAFETY: a `WTSINFOEXW` the call allocated, freed once after it is read.
  let ex = unsafe { &*info.cast::<WTSINFOEXW>() };
  let locked = ex.Level == 1
    && unsafe { ex.Data.WTSInfoExLevel1.SessionFlags } == WTS_SESSIONSTATE_LOCK as i32;
  unsafe { WTSFreeMemory(info.cast()) };
  locked
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn power_and_session_events() {
    assert_eq!(asleep(PBT_APMSUSPEND), Some(true));
    assert_eq!(asleep(PBT_APMRESUMEAUTOMATIC), Some(false));
    assert_eq!(asleep(PBT_APMRESUMESUSPEND), Some(false));
    assert_eq!(asleep(0x8013), None, "a power setting");
    assert_eq!(locked(WTS_SESSION_LOCK), Some(true));
    assert_eq!(locked(WTS_SESSION_UNLOCK), Some(false));
    assert_eq!(locked(5), None, "a logon");
    // The test's session: whatever it is, it is read.
    let _ = screen_locked();
  }
}
