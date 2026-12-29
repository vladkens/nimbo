// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app on Win32: the message loop with no window ([run]), the windows by id over the
//! platform's windows by handle, and a hidden top-level window of the shell's own (never shown,
//! out of the taskbar) that runs posted work ([post]: a message carrying the boxed closure, or a
//! timer for a delay), takes the tray's callbacks and the broadcasts only top-level windows get:
//! the session ending (`WM_QUERYENDSESSION`, which asks the app ([query_end]), and
//! `WM_ENDSESSION`, which runs the quit hook and exits), `TaskbarCreated`
//! (Explorer restarted: the tray icons are added again) and colour changes (the icons retinted,
//! the menus' mode refreshed: [settings::menus_follow]);
//! the lid's power setting while it is watched ([hardware]), sleep and wake, and the session's
//! lock once it is watched ([session]). Modal loops (a menu, a live
//! resize) dispatch its messages too, so posts run under them.
//!
//! Windows has no Dock: the taskbar shows the windows only, so [set_presence] changes nothing, a
//! request for attention flashes the windows' buttons ([request_attention]) and the count on the
//! app's icon goes on each window's button ([set_badge]); a second launch starts a second process
//! (the reopen hook never runs yet).

use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::POWERBROADCAST_SETTING;
use windows_sys::Win32::System::Shutdown::{ShutdownBlockReasonCreate, ShutdownBlockReasonDestroy};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::HiDpi::{
  DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub use super::super::alert::alert;
pub use super::super::settings::set_color_scheme;
use super::super::{
  Timer, control, create, panel, run_loop, set_icon as set_window_icon, settings, show_overlay,
  wide, with_window,
};
use super::{badge, bar, displays, hardware, host, notification, paste, session, tray};
use crate::app::{App, Event};
use crate::commands::Bar;
use crate::platform::attention;
use crate::shell::{AppInfo, Main, Presence, QuitReply, UserAttentionType};
use crate::tray::window;
use crate::window::{Control, ShownIcon, WindowState};
use crate::{Config, Png, shell, t};

type Job = Box<dyn FnOnce() + Send>;

/// Work from any thread: lParam is a `Box<Job>`.
const WM_POST: u32 = WM_APP + 2;
/// The tray icons' callback message ([tray]).
pub(super) const WM_TRAY: u32 = WM_APP + 3;

#[derive(Default)]
struct Shell {
  /// The app, for the menu bar and its About.
  info: Option<AppInfo>,
  /// The windows by id.
  windows: Vec<(u64, HWND)>,
  next: u64,
  /// Work waiting for its delay, by timer id.
  later: Vec<(usize, Job)>,
  next_timer: usize,
  quitting: bool,
  /// The message loop runs: [quit] posts WM_QUIT to end it.
  looping: bool,
  terminating: bool,
}

thread_local! {
  static SHELL: RefCell<Shell> = RefCell::default();
}

fn shell<R>(f: impl FnOnce(&mut Shell) -> R) -> R {
  SHELL.with_borrow_mut(f)
}

/// The thread `run` runs on.
static MAIN: AtomicU32 = AtomicU32::new(0);
pub fn is_main() -> bool {
  MAIN.load(Ordering::Relaxed) == unsafe { GetCurrentThreadId() }
}

/// Sets the app up, runs `start`, then the message loop until [quit].
pub fn run(info: &AppInfo, start: impl FnOnce(&mut Main)) {
  MAIN.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
  unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
  shell(|s| *s = Shell { info: Some(*info), ..Shell::default() });
  settings::menus_follow();
  let hwnd = make_host(info.name);
  super::HOST.store(hwnd as isize, Ordering::Release);

  start(&mut Main::here());
  if !shell(|s| s.quitting) {
    shell(|s| s.looping = true);
    run_loop(&Timer::new());
  }

  shell::finish(close);
  tray::removed();
  notification::removed();
  // Work posted after the loop is dropped unrun: the closures are let go here.
  super::HOST.store(0, Ordering::Release);

  let mut msg: MSG = unsafe { std::mem::zeroed() };
  while unsafe { PeekMessageW(&mut msg, hwnd, WM_POST, WM_POST, PM_REMOVE) } != 0 {
    drop(unsafe { Box::from_raw(msg.lParam as *mut Job) });
  }

  unsafe { DestroyWindow(hwnd) };
  SHELL.take();
}

/// The shell's hidden window: top-level, so broadcasts reach it, as a tool window out of the
/// taskbar and Alt-Tab.
fn make_host(name: &str) -> HWND {
  let hinstance = unsafe { GetModuleHandleW(null()) };
  let class = wide("nimbo-app");
  let wc = WNDCLASSW {
    lpfnWndProc: Some(host_proc),
    hInstance: hinstance,
    lpszClassName: class.as_ptr(),
    ..unsafe { std::mem::zeroed() }
  };
  unsafe { RegisterClassW(&wc) };
  let title = wide(name);
  let (ex, style) = (WS_EX_TOOLWINDOW, WS_POPUP);
  let hwnd = unsafe {
    CreateWindowExW(
      ex,
      class.as_ptr(),
      title.as_ptr(),
      style,
      0,
      0,
      0,
      0,
      null_mut(),
      null_mut(),
      hinstance,
      null(),
    )
  };
  assert!(!hwnd.is_null(), "nimbo: CreateWindowExW failed for the app's window");
  // It owns the tray's menu.
  settings::allow_dark(hwnd);
  hwnd
}

/// An overlay is a popup shown without activation: it never takes the focus from the active
/// window.
pub fn overlay_takes_focus() -> bool {
  false
}

/// A window kept above the others ([crate::WindowLevel::Floating]): a topmost one.
pub fn floating() -> Result<(), String> {
  Ok(())
}

/// Ends the loop after the message in progress; the windows close after it.
pub fn quit() {
  unblock();
  let looping = shell(|s| !std::mem::replace(&mut s.quitting, true) && s.looping);
  if looping {
    unsafe { PostQuitMessage(0) };
  }
}

/// Windows has no Dock: the taskbar follows the windows (see the module docs).
pub fn set_presence(_: Presence) {}

/// Help's About ([bar::about]), over the window of the app's in front, else none.
pub fn show_about() {
  let (front, mut pid) = (unsafe { GetForegroundWindow() }, 0);
  unsafe { GetWindowThreadProcessId(front, &mut pid) };
  bar::about(if pid == std::process::id() { front } else { null_mut() });
}

/// The windows' taskbar buttons flash ([flash]); `None` while a window of the app's is in front,
/// or with none to flash.
pub fn request_attention(kind: UserAttentionType) -> Option<i64> {
  let mut pid = 0;
  unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
  if pid == std::process::id() || shell(|s| s.windows.is_empty()) {
    return None;
  }

  Some(attention::request(kind, flash))
}

pub fn cancel_attention_request(id: i64) {
  attention::cancel(id, flash);
}

/// What the requests open show on every window's taskbar button: it flashes until the window
/// comes to the front, only a few times for an informational request, and is lit after. None
/// stops it, flashing again first: Windows 11 leaves a button lit once its flashes ended, which
/// `FLASHW_STOP` alone keeps. Overlays have no button.
fn flash(kind: Option<UserAttentionType>) {
  let steps: &[(u32, u32)] = match kind {
    Some(UserAttentionType::Critical) => &[(FLASHW_TRAY | FLASHW_TIMERNOFG, 0)],
    Some(UserAttentionType::Informational) => &[(FLASHW_TRAY | FLASHW_TIMERNOFG, 3)],
    None => &[(FLASHW_TRAY | FLASHW_TIMERNOFG, 0), (FLASHW_STOP, 0)],
  };

  for hwnd in shell(|s| s.windows.iter().map(|w| w.1).collect::<Vec<_>>()) {
    for &(flags, count) in steps {
      let size = size_of::<FLASHWINFO>() as u32;
      let info = FLASHWINFO { cbSize: size, hwnd, dwFlags: flags, uCount: count, dwTimeout: 0 };
      unsafe { FlashWindowEx(&info) };
    }
  }
}

/// The count on every window's taskbar button ([badge]); a window opened later gets it as the
/// taskbar makes its button.
pub fn set_badge(count: Option<u32>) {
  let hwnds: Vec<HWND> = shell(|s| s.windows.iter().map(|w| w.1).collect());
  badge::set(count, &hwnds);
}

/// Each window's icon: the app's, or its own.
pub fn set_icon(_: Option<Png>, windows: &[ShownIcon]) {
  for &(id, icon) in windows {
    let hwnd = shell(|s| s.windows.iter().find(|w| w.0 == id).map(|w| w.1));
    hwnd.into_iter().for_each(|hwnd| set_window_icon(hwnd, icon));
  }
}

/// The app's menu bar from `make` for its name, on each window with a title bar ([bar]).
pub fn set_commands(make: &dyn Fn(&str) -> Bar) {
  let windows: Vec<_> = shell(|s| s.windows.iter().map(|w| w.1).collect());
  let name = info().name();
  bar::set(make(name), &windows);
}

/// The app running; outside it, one named after nimbo.
pub(super) fn info() -> AppInfo {
  shell(|s| s.info).unwrap_or(AppInfo::new("nimbo", "nimbo"))
}

pub fn terminating() -> bool {
  shell(|s| s.terminating)
}

/// Runs `f` on the main thread after `delay`: a message to the shell's window, which schedules a
/// timer for a delay. Dropped when no app runs.
pub fn post(delay: Duration, f: Job) {
  let job: Job = match delay.is_zero() {
    true => f,
    false => Box::new(move || later(delay, f)),
  };

  let raw = Box::into_raw(Box::new(job));
  let h = host();
  let sent = !h.is_null() && unsafe { PostMessageW(h, WM_POST, 0, raw as LPARAM) } != 0;
  if !sent {
    drop(unsafe { Box::from_raw(raw) });
  }
}

/// Runs `f` once `delay` passed: a timer of the shell's window. On the main thread.
fn later(delay: Duration, f: Job) {
  let id = shell(|s| {
    s.next_timer += 1;
    s.later.push((s.next_timer, f));
    s.next_timer
  });
  let ms = delay.as_millis().clamp(1, u32::MAX as u128) as u32;
  unsafe { SetTimer(host(), id, ms, None) };
}

/// The shell's window: posted work, delays, the tray, the app coming to the front, power and the
/// session, colour changes.
unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
  displays::changed(msg, wp);
  match msg {
    WM_POST => {
      // SAFETY: `post` boxed it for this message, which is taken once.
      let job = unsafe { Box::from_raw(lp as *mut Job) };
      job();
      0
    }

    WM_TIMER => {
      unsafe { KillTimer(hwnd, wp) };
      let job = shell(|s| {
        let i = s.later.iter().position(|(id, _)| *id == wp)?;
        Some(s.later.remove(i).1)
      });
      if let Some(job) = job {
        job();
      }

      0
    }

    WM_TRAY => {
      tray::notify(wp, lp);
      0
    }

    WM_POWERBROADCAST if wp == PBT_POWERSETTINGCHANGE as WPARAM => {
      // SAFETY: the message's setting, a header and its data.
      hardware::power(unsafe { &*(lp as *const POWERBROADCAST_SETTING) });
      1
    }

    WM_POWERBROADCAST => {
      session::power(wp as u32);
      1
    }

    WM_WTSSESSION_CHANGE => {
      session::session(wp as u32);
      0
    }

    WM_RENDERFORMAT | WM_RENDERALLFORMATS => {
      paste::render(hwnd, msg == WM_RENDERALLFORMATS);
      0
    }

    WM_DESTROYCLIPBOARD => {
      paste::destroyed();
      0
    }

    // Sent to every top-level window of the app as it comes to the front: the requests end, their
    // flashing with them (the system's own).
    WM_ACTIVATEAPP if wp != 0 => {
      attention::activated(|_| {});
      0
    }

    WM_QUERYENDSESSION => query_end(lp),
    WM_ENDSESSION if wp == 0 => {
      unblock();
      0
    }

    WM_ENDSESSION => {
      // The session ends: the process may be ended at any moment after this returns.
      shell(|s| s.terminating = true);
      shell::finish(close);
      std::process::exit(0);
    }

    m if m == tray::taskbar_created() => {
      tray::added_again();
      notification::added_again();
      0
    }

    m if settings::changed(m, wp, lp) => {
      tray::retint();
      settings::menus_follow();
      unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
  }
}

// MARK: The session's end

thread_local! {
  /// The window that says why the app holds the session's end, while it does.
  static HELD: Cell<HWND> = const { Cell::new(null_mut()) };
}

/// `WM_QUERYENDSESSION` with `lp`'s flags: whether the session may end, as the app's hook answers
/// ([crate::Main::on_quit_request]), once per end. Held, the app's first visible window says why
/// (`ShutdownBlockReasonCreate`) and Windows lists the app on its screen of those that keep it
/// from signing out or shutting down, with its button to go on anyway. An app with no visible
/// window can't hold it (Windows ends it anyway), nor can any a critical end: not asked then.
fn query_end(lp: LPARAM) -> LRESULT {
  if !HELD.get().is_null() {
    return 0;
  }

  let shown = |&(_, h): &(u64, HWND)| unsafe { IsWindowVisible(h) } != 0;
  let Some((_, hwnd)) = shell(|s| s.windows.iter().copied().find(shown)) else { return 1 };
  if lp as u32 & ENDSESSION_CRITICAL != 0 {
    return 1;
  }

  match shell::quit_requested() {
    QuitReply::Now => return 1,
    // No, answered in the hook: no block to lift later.
    QuitReply::Cancel => return 0,
    QuitReply::Later => {}
  }

  let name = info().name();
  let why = t!("{name} is asking a question before it quits", name);
  unsafe { ShutdownBlockReasonCreate(hwnd, wide(&why).as_ptr()) };
  HELD.set(hwnd);
  0
}

/// The app answered the end it held ([quit], [cancel_quit]), or the end was cancelled: the block
/// goes; once the app quits, Windows goes on by itself.
fn unblock() {
  let hwnd = HELD.replace(null_mut());
  if !hwnd.is_null() {
    unsafe { ShutdownBlockReasonDestroy(hwnd) };
  }
}

/// A quit the app held: the session's end it held is let go, the screen that lists the app left
/// for the user to cancel.
pub fn cancel_quit() {
  unblock();
}

/// Windows asks at every session's end: nothing to set up.
pub fn ask_at_session_end() {}

// MARK: Windows

/// Opens a window running `app` (an app of type `ty`), in front unless `cfg.hidden`.
pub fn open(cfg: &Config, app: Box<dyn App>, ty: TypeId) -> u64 {
  let hwnd = create(cfg, app);
  bar::attach(hwnd);
  let id = shell(|s| {
    s.next += 1;
    s.windows.push((s.next, hwnd));
    s.next
  });
  shell::opened(id, ty);
  if cfg.tray.is_some() {
    window::opened(id);
  }

  if !cfg.hidden {
    front(id);
  }

  id
}

fn hwnd(id: u64) -> Option<HWND> {
  shell(|s| s.windows.iter().find(|w| w.0 == id).map(|w| w.1))
}

/// The id of window `hwnd`.
pub(in super::super) fn id(hwnd: HWND) -> Option<u64> {
  shell(|s| s.windows.iter().find(|w| w.1 == hwnd).map(|w| w.0))
}

/// Shows the window, restored if minimized, and asks for the foreground (which Windows grants
/// when the app has it or the user just used it: a tray menu, not a hotkey from the background).
pub fn front(id: u64) {
  let Some(hwnd) = hwnd(id) else { return };
  if let Some(anchor) = with_window(hwnd, |w| w.overlay).flatten() {
    return show_overlay(hwnd, anchor);
  }

  if with_window(hwnd, |w| w.tray.is_some()) == Some(true) {
    return panel::show(hwnd);
  }

  let show = match () {
    _ if unsafe { IsIconic(hwnd) } != 0 => SW_RESTORE,
    _ if control::shows_zoomed(hwnd) => SW_SHOWMAXIMIZED,
    _ => SW_SHOW,
  };

  super::super::shown(hwnd);
  unsafe {
    ShowWindow(hwnd, show);
    SetForegroundWindow(hwnd);
  }
}

pub fn hide(id: u64) {
  if let Some(hwnd) = hwnd(id) {
    unsafe { ShowWindow(hwnd, SW_HIDE) };
    with_window(hwnd, |w| w.hidden = true);
  }
}

/// Closes window `id`: WM_DESTROY drops its runtime and runs its close callback ([destroyed]).
pub fn close(id: u64) {
  if let Some(hwnd) = hwnd(id) {
    unsafe { DestroyWindow(hwnd) };
  }
}

/// Window `hwnd` was destroyed: its entry goes, then its close callback runs. Nothing for a
/// window the shell didn't open.
pub(in super::super) fn destroyed(hwnd: HWND) {
  // A zoom asked while hidden goes with it, not to a window that gets its handle next.
  control::shows_zoomed(hwnd);
  let id = shell(|s| {
    let i = s.windows.iter().position(|w| w.1 == hwnd)?;
    Some(s.windows.remove(i).0)
  });
  if let Some(f) = id.and_then(shell::closed) {
    f(&mut Main::here());
  }
}

/// Sends `ev` to window `id`'s runtime, its modal timer following; `None` when it is busy up
/// the stack or gone.
pub fn send(id: u64, ev: Event) -> Option<bool> {
  with_window(hwnd(id)?, |w| {
    let used = w.send(ev);
    w.sync_modal();
    used
  })
}

/// Asks window `id` for `c` as its app would ([crate::Runtime::control]), done at once; while it
/// is busy up the stack, tried again a moment later from the loop.
pub fn control(id: u64, c: Control) {
  let Some(hwnd) = hwnd(id) else { return };
  let mut c = Some(c);
  with_window(hwnd, |w| c.take().map(|c| w.rt.control(c)));
  match c {
    Some(c) => post(Duration::from_millis(16), Box::new(move || control(id, c))),
    None => _ = super::super::control::apply_resize(hwnd) | super::super::control::apply(hwnd),
  }
}

/// Window `id` as the OS last told its app ([crate::WindowControl::state]); `None` while it is
/// busy up the stack or gone.
pub fn state(id: u64) -> Option<WindowState> {
  with_window(hwnd(id)?, |w| w.rt.window_state())
}

/// Runs `f` on window `id`'s app if it is not busy, then redraws the window.
pub fn with_app(id: u64, f: &mut dyn FnMut(&mut dyn App)) -> bool {
  let Some(hwnd) = hwnd(id) else { return false };
  let done = with_window(hwnd, |w| {
    f(&mut *w.rt.app);
    w.rt.redraw();
    // In a live resize's or a menu's loop, frames come from its timer: started for the redraw.
    w.sync_modal();
  });
  done.is_some()
}
