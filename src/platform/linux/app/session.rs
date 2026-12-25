// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The session on Linux ([crate::system]), over D-Bus: sleep and wake from logind's
//! `PrepareForSleep` on the system bus, with a delay inhibitor held while awake, so logind waits
//! for the app to hear the sleep (up to its `InhibitDelayMaxSec`, 5 s by default), taken again at
//! the wake; the screen's lock from the graphical session's `LockedHint`, which the desktop's
//! locker sets (GNOME, Plasma), or without logind from the screensaver's `ActiveChanged` on the
//! session bus, GNOME's or the freedesktop name's.

use std::cell::RefCell;
use std::ffi::c_int;
use std::os::fd::OwnedFd;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use super::super::dbus::{self, Gv, V};
use super::super::{Fp, P, S};
use crate::diag::say;
use crate::system::{Change, State, told};

const LOGIN1: &str = "org.freedesktop.login1";
const MANAGER_PATH: &str = "/org/freedesktop/login1";
const MANAGER: &str = "org.freedesktop.login1.Manager";
const SESSION: &str = "org.freedesktop.login1.Session";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
/// The screensavers that tell `ActiveChanged`, by their name, path and interface alike.
const SAVERS: [(&str, &str); 2] = [
  ("org.gnome.ScreenSaver", "/org/gnome/ScreenSaver"),
  ("org.freedesktop.ScreenSaver", "/org/freedesktop/ScreenSaver"),
];
/// How long a call waits for logind or the screensaver.
const MS: c_int = 500;

/// A signal's subscription: its bus and id.
type Sub = (P, u32);

thread_local! {
  /// `PrepareForSleep`'s subscription and the delay inhibitor held while awake, while either
  /// sleep kind is watched.
  static SLEEP: RefCell<Option<(Sub, Option<OwnedFd>)>> = const { RefCell::new(None) };
  /// The lock's subscriptions while it is watched: logind's, or the screensavers'.
  static LOCK: RefCell<Vec<Sub>> = const { RefCell::new(Vec::new()) };
}

/// Watches `kind` on the main thread, where the signals come.
pub fn watch(kind: Change) -> Result<(), String> {
  match kind {
    Change::Sleep | Change::Wake => watch_sleep(),
    _ => watch_lock(),
  }
}

/// Both sleep kinds at once, as a sleep is known over only once its wake came.
fn watch_sleep() -> Result<(), String> {
  if SLEEP.with_borrow(Option::is_some) {
    return Ok(());
  }

  let bus = dbus::system()?;
  let path = Some(MANAGER_PATH);
  let cb = on_sleep as Fp;
  let id = dbus::subscribe(bus, LOGIN1, MANAGER, "PrepareForSleep", path, cb, (null_mut(), null()));
  SLEEP.set(Some(((bus, id), inhibit(bus))));
  Ok(())
}

/// A delay inhibitor of sleep, whose descriptor logind waits for to close before the system
/// sleeps; `None` when refused (logind's policy, or no logind): the sleep comes as it goes.
fn inhibit(bus: P) -> Option<OwnedFd> {
  let name = super::info().name;
  let why = "Tells the app the system is going to sleep";
  let args = V::Tuple(["sleep", name, why, "delay"].map(V::s).into());
  let fd = dbus::call_fd(bus, LOGIN1, MANAGER_PATH, MANAGER, "Inhibit", args, MS);
  fd.map_err(|e| say!(Warn, "system: no sleep inhibitor: {e}")).ok()
}

/// `PrepareForSleep(going)`: the sleep told (and delivered, on this thread) before the inhibitor
/// is let go; the wake, then a new inhibitor for the next sleep.
unsafe extern "C" fn on_sleep(_: P, _: S, _: S, _: S, _: S, args: P, _: P) {
  let going = Gv::borrowed(args).child(0).bool();
  told(State::Asleep, going);
  SLEEP.with_borrow_mut(|s| {
    if let Some(((bus, _), held)) = s {
      *held = if going { None } else { inhibit(*bus) };
    }
  });
}

/// logind's graphical session (`auto`: the caller's, or the user's display session for an app
/// started outside one, as a user service), found once; `None` without logind.
fn session() -> Option<&'static str> {
  static PATH: OnceLock<Option<String>> = OnceLock::new();
  let path = PATH.get_or_init(|| {
    let bus = dbus::system().ok()?;
    let args = V::Tuple(vec![V::s("auto")]);
    let reply = dbus::call(bus, LOGIN1, MANAGER_PATH, MANAGER, "GetSession", args, MS).ok()?;
    Some(reply.child(0).str()).filter(|p| !p.is_empty())
  });
  path.as_deref()
}

fn watch_lock() -> Result<(), String> {
  if LOCK.with_borrow(|l| !l.is_empty()) {
    return Ok(());
  }

  let subs = match session() {
    Some(path) => {
      let bus = dbus::system()?;
      let cb = on_session as Fp;
      let id =
        dbus::subscribe(bus, LOGIN1, PROPERTIES, "PropertiesChanged", Some(path), cb, none());
      vec![(bus, id)]
    }

    None => {
      let bus = dbus::session()?;
      let cb = on_saver as Fp;
      let sub = |(name, path): (&str, &str)| {
        (bus, dbus::subscribe(bus, name, name, "ActiveChanged", Some(path), cb, none()))
      };
      SAVERS.into_iter().map(sub).collect()
    }
  };

  LOCK.set(subs);
  Ok(())
}

fn none() -> (P, Fp) {
  (null_mut(), null())
}

pub fn unwatch() {
  let subs = SLEEP.take().map(|(sub, _)| sub).into_iter().chain(LOCK.take());
  for (bus, id) in subs {
    dbus::unsubscribe(bus, id);
  }
}

/// The session's `PropertiesChanged(interface, changed, invalidated)`.
unsafe extern "C" fn on_session(_: P, _: S, _: S, _: S, _: S, args: P, _: P) {
  if let Some(on) = locked_hint(&Gv::borrowed(args)) {
    told(State::Locked, on);
  }
}

/// The lock a session's change tells, when it names `LockedHint`.
fn locked_hint(args: &Gv) -> Option<bool> {
  let hint = args.child(1).get("LockedHint");
  (args.child(0).str() == SESSION).then_some(hint?.bool())
}

/// The screensaver's `ActiveChanged(active)`.
unsafe extern "C" fn on_saver(_: P, _: S, _: S, _: S, _: S, args: P, _: P) {
  told(State::Locked, Gv::borrowed(args).child(0).bool());
}

/// The session's `LockedHint`, else a screensaver's `GetActive`; false with neither.
pub fn screen_locked() -> bool {
  if let Some(path) = session() {
    let bus = dbus::system();
    let props = bus.and_then(|bus| dbus::properties(bus, LOGIN1, path, SESSION, MS));
    return props.is_ok_and(|p| p.get("LockedHint").is_some_and(|v| v.bool()));
  }

  let Ok(bus) = dbus::session() else { return false };
  let active = |(name, path): (&str, &str)| {
    let reply = dbus::call(bus, name, path, name, "GetActive", V::Tuple(vec![]), MS);
    reply.is_ok_and(|r| r.child(0).bool())
  };
  SAVERS.into_iter().any(active)
}

#[cfg(test)]
mod tests {
  use super::*;

  /// logind's `PropertiesChanged`: the lock's when it names `LockedHint`.
  #[test]
  fn session_changes() {
    // GIO comes with GTK, absent from a build host without it.
    if super::super::super::lib().is_none() {
      return;
    }

    let body = |iface: &str, key: &str, on: bool| {
      let changed = V::dict(vec![(key, V::B(on))]);
      Gv::borrowed(V::Tuple(vec![V::s(iface), changed, V::Array("s", vec![])]).build())
    };
    assert_eq!(locked_hint(&body(SESSION, "LockedHint", true)), Some(true));
    assert_eq!(locked_hint(&body(SESSION, "LockedHint", false)), Some(false));
    assert_eq!(locked_hint(&body(SESSION, "IdleHint", true)), None);
    assert_eq!(locked_hint(&body(MANAGER, "LockedHint", true)), None);
  }
}
