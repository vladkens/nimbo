// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The session's end on Linux ([crate::Main::on_quit_request]): the XDG portal's session monitor
//! (`org.freedesktop.portal.Inhibit.CreateMonitor`, GNOME's portal has one), whose
//! `StateChanged` tells a logout or shutdown about to happen and the session ending, and SIGTERM,
//! which the session manager sends last (systemd, a `kill`). About to end, the app's hook asks,
//! once per end; held or refused, the app holds an inhibitor of logout with its reason, which
//! GNOME lists as busy with its button to go on anyway, until the app answers or the user cancels
//! the end; then `QueryEndResponse`, due within a second, a moment after an inhibitor: GNOME's
//! portal hands it on to the session manager behind its answer, which would otherwise come first
//! and end the session. Ending, or on SIGTERM, the app quits as [crate::Main::quit] does. Where the
//! portal has no monitor (KDE's, wlroots'), the app isn't asked: SIGTERM quits it.

use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_uint};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use super::super::dbus::{self, Gv, PORTAL, PORTAL_PATH, V};
use super::super::dl::fns;
use super::super::{FALSE, Fp, P, S, TRUE, gtk, lib};
use crate::diag::say;
use crate::shell::QuitReply;
use crate::{shell, t};

fns!(Glib {
  fn g_unix_signal_add(signum: c_int, f: Fp, data: P) -> c_uint;
});

const INHIBIT: &str = "org.freedesktop.portal.Inhibit";
/// The inhibit flag of logout, and the monitor's session states running, about to end and ending.
const LOGOUT: u32 = 1;
const RUNNING: u32 = 1;
const QUERY_END: u32 = 2;
const ENDING: u32 = 3;
/// How long a call waits for the portal: the answer is due within a second.
const MS: c_int = 500;
const SIGTERM: c_int = 15;
/// How long the answer waits after an inhibitor, in ms: well within the second it is due in.
const SETTLE: c_uint = 300;

thread_local! {
  /// The monitor's `StateChanged` subscription, once made.
  static MONITOR: Cell<c_uint> = const { Cell::new(0) };
  /// The inhibitor's request while the app holds the end.
  static HELD: RefCell<Option<String>> = const { RefCell::new(None) };
  /// The session ends or SIGTERM came: the system quits the app.
  static ENDS: Cell<bool> = const { Cell::new(false) };
  /// SIGTERM's GLib source while the loop runs.
  static TERM: Cell<c_uint> = const { Cell::new(0) };
  /// The session to answer once the inhibitor is in ([answer]).
  static ANSWER: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// SIGTERM quits the app from GTK's loop, its quit hook running, rather than killing it.
pub fn catch_term() {
  static GLIB: OnceLock<Option<Glib>> = OnceLock::new();
  if let Some(g) = GLIB.get_or_init(|| Glib::load(&lib()?)) {
    // SAFETY: GLib's source on the default main context; the handler takes its data.
    TERM.set(unsafe { (g.g_unix_signal_add)(SIGTERM, on_term as Fp, null_mut()) });
  }
}

/// The loop stopped: SIGTERM ends the process again, as GLib gives the signal back once its
/// last source goes.
pub fn let_term() {
  let id = TERM.replace(0);
  if id != 0 {
    unsafe { (gtk().g_source_remove)(id) };
  }
}

unsafe extern "C" fn on_term(_: P) -> c_int {
  ENDS.set(true);
  super::shell::quit();
  TRUE
}

/// The system quits the app ([crate::Main::terminating]).
pub fn ends() -> bool {
  ENDS.get()
}

/// The portal's session monitor, made once: the app asked to be asked.
pub fn monitor() {
  let Ok(bus) = dbus::session() else { return };
  if MONITOR.get() != 0 {
    return;
  }

  let (cb, none) = (changed as Fp, (null_mut(), null()));
  let sub = dbus::subscribe(bus, PORTAL, INHIBIT, "StateChanged", None, cb, none);
  let token = format!("nimbo{}", std::process::id());
  let opts = vec![("handle_token", V::s(&token)), ("session_handle_token", V::s(&token))];
  let args = V::Tuple(vec![V::s(""), V::dict(opts)]);
  match dbus::call(bus, PORTAL, PORTAL_PATH, INHIBIT, "CreateMonitor", args, MS) {
    Ok(_) => MONITOR.set(sub),
    Err(e) => {
      dbus::unsubscribe(bus, sub);
      say!(Warn, "no session monitor, the app isn't asked at logout: {e}");
    }
  }
}

/// `StateChanged(o session, a{sv} state)`: about to end, the app answers (once per end); ending,
/// it quits; running again, the end was cancelled and an inhibitor left goes.
unsafe extern "C" fn changed(_: P, _: S, _: S, _: S, _: S, args: P, _: P) {
  let args = Gv::borrowed(args);
  let state = args.child(1).get("session-state").map_or(0, |v| v.u32());
  match state {
    QUERY_END => {
      let session = args.child(0).str();
      // Held already, or yes. A no, held or answered in the hook, keeps an inhibitor: an answer
      // alone is a yes to GNOME.
      if HELD.with_borrow(Option::is_some) || shell::quit_requested() == QuitReply::Now {
        return respond(session);
      }

      hold();
      ANSWER.set(Some(session));
      unsafe { (gtk().g_timeout_add)(SETTLE, answer as Fp, null_mut()) };
    }
    ENDING => {
      ENDS.set(true);
      super::shell::quit();
    }
    RUNNING => release(),
    _ => {}
  }
}

unsafe extern "C" fn answer(_: P) -> c_int {
  if let Some(session) = ANSWER.take() {
    respond(session);
  }

  FALSE
}

/// The app answered the monitor's `session` about to end.
fn respond(session: String) {
  let Ok(bus) = dbus::session() else { return };
  let session = V::Tuple(vec![V::O(session)]);
  let _ = dbus::call(bus, PORTAL, PORTAL_PATH, INHIBIT, "QueryEndResponse", session, MS);
}

/// The app holds the end: an inhibitor of logout with its reason, which the desktop shows.
fn hold() {
  let Ok(bus) = dbus::session() else { return };
  let name = super::info().name();
  let why = t!("{name} is asking a question before it quits", name);
  let args = V::Tuple(vec![V::s(""), V::U(LOGOUT), V::dict(vec![("reason", V::s(&why))])]);
  match dbus::call(bus, PORTAL, PORTAL_PATH, INHIBIT, "Inhibit", args, MS) {
    Ok(r) => HELD.set(Some(r.child(0).str())),
    Err(e) => say!(Warn, "the session's end not held: {e}"),
  }
}

/// The app answered the end it held: the inhibitor goes, its request closed.
pub fn release() {
  let Some(path) = HELD.take() else { return };
  let Ok(bus) = dbus::session() else { return };
  let request = "org.freedesktop.portal.Request";
  let _ = dbus::call(bus, PORTAL, &path, request, "Close", V::Tuple(Vec::new()), MS);
}
