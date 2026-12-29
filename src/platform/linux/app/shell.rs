// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app on GTK: its main loop with no window, windows by id opened and closed on demand (the
//! window layer is the parent module), and work posted from other threads as GLib sources on
//! the default main context, which GLib makes safe to add from any thread and wakes for.
//!
//! Linux has no Dock: [Presence] changes nothing, the panel's task list shows the windows, and
//! marks them for a request for attention ([request_attention]) as docks mark the app's icon; the
//! docks that draw a count on the app's icon take it from Unity's launcher API ([set_badge]). A
//! second launch is a second process (the reopen hook runs for its "open" to the instance
//! [Main::serve] keeps), and the session's end and SIGTERM quit it as [quit] does ([ending]).

use std::any::TypeId;
use std::ffi::c_int;
use std::sync::OnceLock;
use std::thread::{self, ThreadId};
use std::time::Duration;

pub use super::super::alert::alert;
use super::super::dbus::{self, V};
pub use super::super::settings::set_color_scheme;
use super::super::{
  FALSE, Fp, P, Slot, WINS, as_window, display, gtk, load, set_icon as set_window_icon, slot,
};
use super::ending;
use crate::app::{App, Event};
use crate::commands::Bar;
use crate::platform::attention;
use crate::shell::{AppInfo, Main, Presence, UserAttentionType};
use crate::tray::window;
use crate::window::{Control, ShownIcon, WindowState};
use crate::{Config, Png, shell};

/// The thread GTK runs on.
static MAIN: OnceLock<ThreadId> = OnceLock::new();

/// Opens the display, runs `start`, then GTK's loop until [quit]; the quit hook, then the
/// windows close.
pub fn run(info: &AppInfo, start: impl FnOnce(&mut Main)) {
  let _ = MAIN.set(thread::current().id());
  if let Err(e) = super::super::init(info.id) {
    eprintln!("nimbo: {e}");
    std::process::exit(1);
  }

  super::INFO.set(Some(*info));
  ending::catch_term();
  start(&mut Main::here());
  super::super::started();
  super::super::main_loop();
  ending::let_term();
  shell::finish(|id| closed(id, false));

  super::super::reap();
  super::INFO.set(None);
}

/// Opens a window running `app` (an app of type `ty`), in front unless `cfg.hidden`.
pub fn open(cfg: &Config, app: Box<dyn App>, ty: TypeId) -> u64 {
  let id = super::super::open(cfg, app).unwrap_or_else(|e| panic!("nimbo: the window title: {e}"));
  shell::opened(id, ty);
  if cfg.tray.is_some() {
    window::opened(id);
  }

  id
}

pub fn front(id: u64) {
  super::super::front(id);
}

pub fn hide(id: u64) {
  super::super::hide(id);
}

pub fn close(id: u64) {
  closed(id, true);
}

/// Window `id` goes ([super::super::close]), then its close callback runs.
fn closed(id: u64, defer: bool) {
  let on_close = shell::closed(id);
  super::super::close(id, defer);
  if let Some(f) = on_close {
    f(&mut Main::here());
  }
}

/// Sends `ev` to window `id`'s runtime; `None` when it is busy up the stack or gone.
pub fn send(id: u64, ev: Event) -> Option<bool> {
  let win = slot(id, |s| s.win.clone())?;
  as_window(id, || {
    let mut w = win.try_borrow_mut().ok()?;
    let used = w.send(ev);
    w.sync();
    Some(used)
  })
}

/// Asks window `id` for `c` as its app would ([crate::Runtime::control]), done at once (GTK asks
/// the window manager); while it is busy up the stack, tried again a moment later.
pub fn control(id: u64, c: Control) {
  let Some(win) = slot(id, |s| s.win.clone()) else { return };
  as_window(id, || match win.try_borrow_mut() {
    Ok(mut w) => {
      w.rt.control(c);
      w.sync();
    }
    Err(_) => post(Duration::from_millis(16), Box::new(move || control(id, c))),
  });
}

/// Window `id` as the OS last told its app ([crate::WindowControl::state]); `None` while it is
/// busy up the stack or gone.
pub fn state(id: u64) -> Option<WindowState> {
  let win = slot(id, |s| s.win.clone())?;
  win.try_borrow().ok().map(|w| w.rt.window_state())
}

/// Runs `f` on window `id`'s app if it is not busy, then redraws the window.
pub fn with_app(id: u64, f: &mut dyn FnMut(&mut dyn App)) -> bool {
  let Some(win) = slot(id, |s| s.win.clone()) else { return false };
  as_window(id, || {
    let Ok(mut w) = win.try_borrow_mut() else { return false };
    f(&mut *w.rt.app);
    w.rt.redraw();
    w.sync();
    true
  })
}

pub fn set_presence(_: Presence) {}

/// GTK's about dialog, as Help's About shows it, over the app's active window, else none.
pub fn show_about() {
  let g = gtk();
  let active = windows().into_iter().find(|&w| unsafe { (g.gtk_window_is_active)(w) } != 0);
  super::bar::about(active.unwrap_or(std::ptr::null_mut()));
}

/// The windows marked urgent and the app's launcher entry with them ([mark]); on Wayland, where
/// GTK 3 marks nothing, each window asks to come to the front with no valid token, which the
/// compositor shows as a request for attention (GNOME's "… is ready"). `None` while a window of
/// the app's is active.
pub fn request_attention(kind: UserAttentionType) -> Option<i64> {
  let g = gtk();
  if windows().iter().any(|&w| unsafe { (g.gtk_window_is_active)(w) } != 0) {
    return None;
  }

  let id = attention::request(kind, mark);
  if display::wayland() {
    for w in windows() {
      unsafe { (g.gtk_window_present)(w) };
    }
  }

  Some(id)
}

pub fn cancel_attention_request(id: i64) {
  attention::cancel(id, mark);
}

/// A window of the app's took the focus: its requests for attention end.
pub(in super::super) fn activated() {
  attention::activated(mark);
}

/// The windows shown, not overlays: those a request for attention marks.
fn windows() -> Vec<P> {
  let shown = |s: &&Slot| s.shown && s.overlay.is_none();
  WINS.with_borrow(|ws| ws.iter().filter(shown).map(|s| s.window).collect())
}

/// What the requests open show, both kinds alike: the windows' urgency hint (X11's; set anew, so
/// the panel marks them again for a new request) and the launcher entry's `urgent`.
fn mark(kind: Option<UserAttentionType>) {
  let g = gtk();
  for w in windows() {
    unsafe { (g.gtk_window_set_urgency_hint)(w, FALSE) };
    if kind.is_some() {
      unsafe { (g.gtk_window_set_urgency_hint)(w, 1) };
    }
  }

  let id = super::info().id;
  match dbus::session() {
    Ok(bus) => dbus::emit(bus, &launcher_path(id), LAUNCHER, "Update", urgent(id, kind.is_some())),
    Err(e) => eprintln!("nimbo: the request for attention: {e}"),
  }
}

/// Unity's launcher API's `Update` arguments for the app's launcher entry: its URI, then `urgent`
/// alone, which leaves the entry's other properties (its count) as they are.
fn urgent(id: &str, on: bool) -> V {
  let props = V::dict(vec![("urgent", V::B(on))]);
  V::Tuple(vec![V::S(format!("application://{id}.desktop")), props])
}

const LAUNCHER: &str = "com.canonical.Unity.LauncherEntry";

/// The object the signal comes from, the app's own as libunity names it; the docks take it from
/// any.
fn launcher_path(id: &str) -> String {
  let id: String = id.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
  format!("/com/canonical/unity/launcherentry/{id}")
}

/// Unity's launcher API's `Update` signal for the app's launcher entry, on the session bus GIO
/// shares: it lasts as long as the process, and a dock lets the count go when its sender leaves.
pub fn set_badge(count: Option<u32>) {
  let id = super::info().id;
  match dbus::session() {
    Ok(bus) => dbus::emit(bus, &launcher_path(id), LAUNCHER, "Update", launcher_entry(id, count)),
    Err(e) => eprintln!("nimbo: the badge: {e}"),
  }
}

/// `Update`'s arguments: the launcher entry's URI, then its count (an `int64`) and whether it
/// shows.
fn launcher_entry(id: &str, count: Option<u32>) -> V {
  let props =
    vec![("count", V::X(count.unwrap_or(0).into())), ("count-visible", V::B(count.is_some()))];
  V::Tuple(vec![V::S(format!("application://{id}.desktop")), V::dict(props)])
}

/// Each window's icon: the app's, or its own.
pub fn set_icon(_: Option<Png>, windows: &[ShownIcon]) {
  for &(id, icon) in windows {
    let window = slot(id, |s| s.window);
    window.into_iter().for_each(|w| set_window_icon(w, icon));
  }
}

/// The app's menu bar from `make` for its name, over each window with a title bar ([super::bar]).
pub fn set_commands(make: &dyn Fn(&str) -> Bar) {
  super::bar::set(make(super::info().name()));
}

pub fn terminating() -> bool {
  ending::ends()
}

/// A quit the app held: the inhibitor of the session's end goes, GNOME's dialog left for the
/// user to cancel.
pub fn cancel_quit() {
  ending::release();
}

/// The portal's session monitor, which asks the app at a logout ([ending]).
pub fn ask_at_session_end() {
  ending::monitor();
}

pub fn overlay_takes_focus() -> bool {
  super::super::overlay::takes_focus()
}

/// A window kept above the others ([crate::WindowLevel::Floating]): GTK's keep-above, X11's
/// `_NET_WM_STATE_ABOVE`; on Wayland GTK 3 sends none (`gdk_wayland_window_set_keep_above` is
/// empty). Off the loop's thread (the harness) yes, without calling GTK.
pub fn floating() -> Result<(), String> {
  match is_main() && display::wayland() {
    true => Err("Wayland lets no app keep its window above the others".into()),
    false => Ok(()),
  }
}

pub fn quit() {
  ending::release();
  super::super::quit();
}

pub fn is_main() -> bool {
  MAIN.get() == Some(&thread::current().id())
}

type Posted = Box<dyn FnOnce() + Send>;

/// Runs `f` on the main thread after `delay` (at most `u32::MAX` ms, GLib's timeout: about 49
/// days): an idle or timeout source, from any thread.
pub fn post(delay: Duration, f: Posted) {
  let Some(g) = load() else { return };
  let data = Box::into_raw(Box::new(f)) as P;
  // SAFETY: GLib's source functions are thread-safe; `on_post` takes the box back once.
  unsafe {
    match delay.is_zero() {
      true => (g.g_idle_add)(on_post as Fp, data),
      false => {
        let ms = delay.as_micros().div_ceil(1000).min(u32::MAX as u128) as u32;
        (g.g_timeout_add)(ms, on_post as Fp, data)
      }
    };
  }
}

unsafe extern "C" fn on_post(data: P) -> c_int {
  // SAFETY: the box `post` leaked, run once (FALSE removes the source).
  let f = unsafe { Box::from_raw(data as *mut Posted) };
  f();
  FALSE
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The signal names the app's launcher entry and its `urgent` alone, from the app's own path.
  #[test]
  fn the_launcher_entry_is_urgent_or_not() {
    let entry = |on| urgent("com.example.chat", on);
    assert_eq!(entry(true).ty(), "(sa{sv})");
    let want = |on| {
      let props = V::dict(vec![("urgent", V::B(on))]);
      V::Tuple(vec![V::s("application://com.example.chat.desktop"), props])
    };
    assert_eq!((entry(true), entry(false)), (want(true), want(false)));
    let path = launcher_path("com.example-chat");
    assert_eq!(path, "/com/canonical/unity/launcherentry/com_example_chat");
  }

  /// The signal names the app's launcher entry, its count an `int64` as Unity's API has it, shown
  /// or not.
  #[test]
  fn the_launcher_entry_carries_the_count() {
    let entry = |count| launcher_entry("com.example.chat", count);
    assert_eq!(entry(Some(3)).ty(), "(sa{sv})");
    let want = |count, shown| {
      let props = vec![("count", V::X(count)), ("count-visible", V::B(shown))];
      V::Tuple(vec![V::s("application://com.example.chat.desktop"), V::dict(props)])
    };
    assert_eq!((entry(Some(3)), entry(None)), (want(3, true), want(0, false)));
    assert_eq!(
      launcher_path("com.example-chat"),
      "/com/canonical/unity/launcherentry/com_example_chat"
    );
  }
}
