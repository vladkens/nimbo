// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The network on macOS ([crate::system]): one `NWPathMonitor` for the process, started at the
//! first read or watch on a queue of its own, its path satisfied (a usable route) being online.
//! Declared by hand: Network.framework's C API, a few calls; from MacOSX.sdk 27.0's
//! `Network.framework/Headers/path_monitor.h` and `path.h` (macOS 10.14), read 2026-11-29.

use std::ffi::c_void;
use std::sync::{Condvar, Mutex, Once};
use std::time::Duration;

use block2::{Block, RcBlock};
use dispatch2::DispatchQueue;

use crate::system::{State, told};

#[link(name = "Network", kind = "framework")]
unsafe extern "C" {
  fn nw_path_monitor_create() -> *mut c_void;
  fn nw_path_monitor_set_queue(monitor: *mut c_void, queue: &DispatchQueue);
  fn nw_path_monitor_set_update_handler(monitor: *mut c_void, handler: &Block<dyn Fn(*mut c_void)>);
  fn nw_path_monitor_start(monitor: *mut c_void);
  fn nw_path_get_status(path: *mut c_void) -> i32;
}

/// `nw_path_status_satisfied`.
const SATISFIED: i32 = 1;
/// How long the first read waits for the monitor's first path: it comes within milliseconds.
const FIRST: Duration = Duration::from_millis(200);

/// The path as last told, `None` before the first, and its first's signal.
static ONLINE: Mutex<Option<bool>> = Mutex::new(None);
static TOLD: Condvar = Condvar::new();

/// The monitor, made once: it and its queue live as long as the process, as a read may come at
/// any time; its paths go to [crate::system], which drops them while the network isn't watched.
fn monitor() {
  static START: Once = Once::new();
  START.call_once(|| {
    let handler = RcBlock::new(|path: *mut c_void| {
      // SAFETY: the path the monitor passes, alive for the call.
      let on = unsafe { nw_path_get_status(path) } == SATISFIED;
      *ONLINE.lock().unwrap_or_else(|e| e.into_inner()) = Some(on);
      TOLD.notify_all();
      told(State::Online, on);
    });

    let queue = DispatchQueue::new("nimbo.network", None);
    // SAFETY: a new monitor, set up before it starts; it keeps the queue and copies the block.
    unsafe {
      let monitor = nw_path_monitor_create();
      nw_path_monitor_set_queue(monitor, &queue);
      nw_path_monitor_set_update_handler(monitor, &handler);
      nw_path_monitor_start(monitor);
    }
  });
}

pub fn watch() -> Result<(), String> {
  monitor();
  Ok(())
}

/// The last path, its first waited for at most [FIRST]; online when it never came, as only an
/// offline answer is sure.
pub fn online() -> bool {
  monitor();
  let last = ONLINE.lock().unwrap_or_else(|e| e.into_inner());
  let last = TOLD.wait_timeout_while(last, FIRST, |on| on.is_none());
  let last = last.map_or_else(|e| *e.into_inner().0, |(on, _)| *on);
  last.unwrap_or(true)
}
