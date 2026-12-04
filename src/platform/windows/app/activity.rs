// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Activities on Windows ([crate::activity]): a power request keeping the system awake, and the
//! display on when asked. A request, unlike `SetThreadExecutionState`, isn't tied to the thread
//! that made it, and `powercfg /requests` shows its reason.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Power::{
  POWER_REQUEST_TYPE, PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired,
  PowerRequestSystemRequired, PowerSetRequest,
};
use windows_sys::Win32::System::Threading::{
  POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};

use super::super::wide;
use crate::activity::ActivityOptions;

/// The request's handle, null when it couldn't be made, and whether it holds the display.
pub struct Token(HANDLE, bool);

// SAFETY: a power request is a kernel handle, not tied to a thread.
unsafe impl Send for Token {}

/// The request's kinds: the system required always (a Mac with its screen kept on stays awake
/// too), the display when it is held.
fn kinds(display: bool) -> &'static [POWER_REQUEST_TYPE] {
  match display {
    true => &[PowerRequestSystemRequired, PowerRequestDisplayRequired],
    false => &[PowerRequestSystemRequired],
  }
}

pub fn begin(options: ActivityOptions, reason: &str) -> Token {
  let mut why = wide(reason);
  let reason = REASON_CONTEXT_0 { SimpleReasonString: why.as_mut_ptr() };
  // Version 0: POWER_REQUEST_CONTEXT_VERSION.
  let ctx =
    REASON_CONTEXT { Version: 0, Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING, Reason: reason };
  let h = unsafe { PowerCreateRequest(&ctx) };
  // INVALID_HANDLE_VALUE when it fails.
  if h as isize == -1 || h.is_null() {
    return Token(null_mut(), false);
  }

  let display = options.contains(ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED);
  for &kind in kinds(display) {
    unsafe { PowerSetRequest(h, kind) };
  }

  Token(h, display)
}

pub fn end(t: Token) {
  if t.0.is_null() {
    return;
  }

  for &kind in kinds(t.1) {
    unsafe { PowerClearRequest(t.0, kind) };
  }

  unsafe { CloseHandle(t.0) };
}
