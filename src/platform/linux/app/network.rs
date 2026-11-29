// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The network on Linux ([crate::system]): GIO's default `GNetworkMonitor`, which picks the
//! system's own (NetworkManager's, the portal's in a sandbox, else netlink's routes), available
//! when there is a default route; its `network-changed` connected once, at the first read or
//! watch, as the monitor lives as long as the process. It tells on GLib's default main context,
//! which GTK runs on the main thread, wherever it was made.

use std::ffi::{c_int, c_ulong};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use super::super::dl::fns;
use super::super::{Fp, P, S, lib};
use crate::system::{State, told};

fns!(Gio {
  fn g_network_monitor_get_default() -> P;
  fn g_network_monitor_get_network_available(m: P) -> c_int;
  fn g_signal_connect_data(obj: P, signal: S, cb: Fp, data: P, free: Fp, flags: c_int)
    -> c_ulong;
});

/// GIO's functions and the default monitor, with its signal connected; `None` without GTK.
fn monitor() -> Option<(&'static Gio, P)> {
  static MONITOR: OnceLock<Option<(Gio, usize)>> = OnceLock::new();
  let (gio, m) = MONITOR
    .get_or_init(|| {
      let gio = Gio::load(&lib()?)?;
      // SAFETY: GIO's singleton, never freed; the handler takes the signal's arguments.
      let m = unsafe { (gio.g_network_monitor_get_default)() };
      let signal = c"network-changed".as_ptr();
      unsafe { (gio.g_signal_connect_data)(m, signal, changed as Fp, null_mut(), null(), 0) };
      Some((gio, m as usize))
    })
    .as_ref()?;
  Some((gio, *m as P))
}

/// `network-changed(monitor, available)`: it comes as routes change, available or not.
unsafe extern "C" fn changed(_: P, available: c_int, _: P) {
  told(State::Online, available != 0);
}

pub fn watch() -> Result<(), String> {
  monitor().map(|_| ()).ok_or_else(|| "GIO did not load".into())
}

/// The monitor's `network-available`; online without GIO, as only an offline answer is sure.
pub fn online() -> bool {
  monitor().is_none_or(|(gio, m)| unsafe { (gio.g_network_monitor_get_network_available)(m) } != 0)
}
