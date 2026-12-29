// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app around the windows: an event loop that runs with no window ([app]), windows opened and
//! closed on demand ([Main::open]), each with its own runtime, where the app shows besides them
//! ([Presence]), and the way other threads reach the main thread ([Proxy]).
//!
//! Everything here runs on the main thread: [Main] is its token, given to the start closure, to
//! [Proxy]'s closures and to the callbacks, and never leaves it. Each OS implements it in
//! `platform/<os>` (macOS: `shell.rs`; Windows and Linux: `app/shell.rs`); what they keep alike
//! (each window's app type and close callback, the reopen, open and quit hooks, the app's one
//! instance that [Main::serve] keeps, the count on its icon) is kept here.

use std::any::TypeId;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::io;
use std::marker::PhantomData;
use std::mem::{replace, take};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::geom::Point;
pub use crate::info::{AppInfo, Credit, Presence};
use crate::instance::{Instance, Message, OPEN, QUIT};
use crate::keys::Shortcut;
use crate::locale::{self, Locale, Localizations};
#[cfg(doc)]
use crate::open::OPEN_ARG;
use crate::open::{self, Opened};
#[cfg(any(windows, target_os = "linux"))]
use crate::platform;
use crate::platform::shell as imp;
use crate::system::{self, Change};
pub use crate::window::Anchor;
#[cfg(doc)]
use crate::window::WindowControl;
use crate::window::{Control, ShownIcon, WindowIcon, WindowLevel, WindowState};
use crate::{
  Alert, AlertAnswer, App, ColorScheme, Commands, Config, Error, Event, Png, defaults,
  frame_autosave, paste, paths, runloop, t,
};

/// Runs the event loop with no window: `start` opens what the app needs (windows, a
/// [crate::tray::Tray], [crate::hotkey::Hotkeys]), then the loop runs until [Main::quit].
/// Closing the last window does not quit. Returns after the loop ends; [Main::quit] inside
/// `start` returns at once, without running the loop.
///
/// The app's cleanup goes into [Main::on_quit], not after `app`: when the system quits the app
/// (macOS: the Dock's Quit, logout, all `terminate:`; Windows: the session ends), the hook runs
/// from the loop and the process exits after it, so `app` does not return. After [Main::quit]
/// the hook runs once the loop has stopped, then `app` returns, as it does at Linux's session end
/// and on SIGTERM (macOS, Linux; a second one kills).
pub fn app(info: AppInfo, start: impl FnOnce(&mut Main)) {
  defaults::start(paths::config_dir(info.id).join("defaults.json"));
  running(|| {
    // What the command line opens, kept for [Main::on_open].
    opened_with(&mut Main::here(), open::args(std::env::args_os()));
    imp::run(&info, start);
  });
}

/// Runs the loop ([runloop]): [Proxy]'s work runs only in the loop it was posted to.
fn running(run: impl FnOnce()) {
  runloop::running(imp::post, || {
    HOOKS.take();
    run();
    system::unwatch();
    defaults::finish();
    HOOKS.take();
  });
}

pub(crate) type OnMain = Box<dyn FnOnce(&mut Main)>;
/// The app's answer to an item of its own chosen in the menu bar, by the action's number.
type OnChosen = Box<dyn FnMut(&mut Main, usize)>;
type OnReopen = Box<dyn FnMut(&mut Main)>;
type OnOpen = Box<dyn FnMut(&mut Main, &[Opened])>;
type OnMessage = Box<dyn FnMut(&mut Main, &Message)>;
type OnChange = Box<dyn FnMut(&mut Main, Change)>;
type OnQuitRequest = Box<dyn FnMut(&mut Main) -> bool>;
/// A system alert's answer with no window: the number of the button chosen, or none, and the
/// check box.
pub(crate) type OnAlert = Box<dyn FnOnce(Option<usize>, bool)>;

/// What every platform's loop keeps alike: the open windows by id with their app's type and close
/// callback, the reopen and quit hooks, the open hook with the batches it has yet to see and
/// whether it runs, the instance served with its handler, the messages that came while one runs,
/// the activation token of the one it handles (and whether a window used it), the hook of the
/// system's changes and those that came meanwhile, the app icon's count, the alerts with no window
/// waiting to show, the answer to the menu bar's items with those chosen while it runs, and the
/// answer to a quit asked for with the press-twice guard's state.
#[derive(Default)]
struct Hooks {
  /// Each window's id, its app's type, its close callback and its own icon ([Config::icon]).
  windows: Vec<(u64, TypeId, Option<OnMain>, Option<WindowIcon>)>,
  reopen: Option<OnReopen>,
  open: Option<OnOpen>,
  opened: VecDeque<Vec<Opened>>,
  opening: bool,
  quit: Option<OnMain>,
  instance: Option<Instance>,
  command: Option<OnMessage>,
  queued: Option<VecDeque<Message>>,
  token: Option<(String, bool)>,
  change: Option<OnChange>,
  changes: Option<VecDeque<Change>>,
  badge: Option<u32>,
  icon: Option<Png>,
  /// The alerts with no window asked for ([Main::alert]), until the loop shows them, and whether
  /// one shows now.
  alerts: VecDeque<(Alert<usize>, OnAlert)>,
  alert_up: bool,
  chosen: Option<OnChosen>,
  picked: Option<VecDeque<usize>>,
  /// [Main::on_quit_request]'s hook, and where a quit asked of it is.
  quit_request: Option<OnQuitRequest>,
  asked: Asked,
  /// [Main::set_warn_before_quitting], and until when a first press waits for the second.
  warn: bool,
  pressed: Option<Instant>,
}

thread_local! {
  static HOOKS: RefCell<Hooks> = RefCell::default();
}

fn hooks<R>(f: impl FnOnce(&mut Hooks) -> R) -> R {
  HOOKS.with_borrow_mut(f)
}

/// The platform opened window `id`, running an app of type `ty`: kept where the platform keeps
/// it, before the window can run app code.
pub(crate) fn opened(id: u64, ty: TypeId) {
  hooks(|h| h.windows.push((id, ty, None, None)));
}

/// Window `id` is open.
pub(crate) fn is_open(id: u64) -> bool {
  type_of(id).is_some()
}

/// The type of window `id`'s app; `None` once it closed.
fn type_of(id: u64) -> Option<TypeId> {
  hooks(|h| h.windows.iter().find(|w| w.0 == id).map(|w| w.1))
}

fn on_close(id: u64, f: OnMain) {
  hooks(|h| {
    if let Some(w) = h.windows.iter_mut().find(|w| w.0 == id) {
      w.2 = Some(f);
    }
  });
}

fn windows() -> Vec<u64> {
  hooks(|h| h.windows.iter().map(|w| w.0).collect())
}

/// Window `id` closes: it is no longer open, and its close callback is given back, for the
/// platform to run once it has let the window go.
pub(crate) fn closed(id: u64) -> Option<OnMain> {
  frame_autosave::closed(id);
  hooks(|h| {
    let i = h.windows.iter().position(|w| w.0 == id)?;
    h.windows.remove(i).2
  })
}

/// The app was opened again: its reopen hook runs, kept for the next time.
pub(crate) fn reopened() {
  let Some(mut f) = hooks(|h| h.reopen.take()) else { return };
  f(&mut Main::here());
  hooks(|h| _ = h.reopen.get_or_insert(f));
}

/// The OS opened the app with `items` ([Main::on_open]): its open hook runs with them, after the
/// batches before. While the hook runs (a nested loop up the stack) they wait for it, and with
/// no hook yet for one.
pub(crate) fn opened_with(main: &mut Main, items: Vec<Opened>) {
  if !items.is_empty() {
    hooks(|h| h.opened.push_back(items));
  }

  if hooks(|h| replace(&mut h.opening, true)) {
    return;
  }

  let next = |h: &mut Hooks| {
    h.open.as_ref()?;
    let items = h.opened.pop_front()?;
    Some((h.open.take()?, items))
  };
  while let Some((mut f, items)) = hooks(next) {
    f(main, &items);
    // Kept unless it set another.
    hooks(|h| _ = h.open.get_or_insert(f));
  }

  hooks(|h| h.opening = false);
}

/// An item of the app's own was chosen in the menu bar, by its action's number: the answer
/// [Main::set_commands] set runs with it. One chosen while it runs (in a nested loop: a dialog) is
/// queued and runs after it, by the bar set by then.
pub(crate) fn chosen(n: usize) {
  let busy = hooks(|h| h.picked.as_mut().map(|q| q.push_back(n)).is_some());
  if busy {
    return;
  }

  hooks(|h| h.picked = Some(VecDeque::new()));
  let mut next = Some(n);
  while let Some(n) = next {
    if let Some(mut f) = hooks(|h| h.chosen.take()) {
      f(&mut Main::here(), n);
      // Kept unless it set another.
      hooks(|h| _ = h.chosen.get_or_insert(f));
    }

    next = hooks(|h| h.picked.as_mut().and_then(VecDeque::pop_front));
  }

  hooks(|h| h.picked = None);
}

/// A message came to the instance [Main::serve] keeps: for an [OPEN], the open hook with what it
/// opens, or the reopen hook when it opens nothing or there is no open hook; then the handler,
/// the message's activation token kept meanwhile, then [Main::quit] for [QUIT]. One
/// that comes while another runs (from a nested loop: a dialog, a paste waiting for the portal)
/// is queued and runs after it. `quit` is [Main::quit], a test's fake in tests.
fn command(main: &mut Main, cmd: Message, quit: &dyn Fn(&mut Main)) {
  let busy = hooks(|h| h.queued.as_mut().map(|q| q.push_back(cmd.clone())).is_some());
  if busy {
    return;
  }

  hooks(|h| h.queued = Some(VecDeque::new()));
  let mut next = Some(cmd);
  while let Some(cmd) = next {
    handle(main, &cmd, quit);
    next = hooks(|h| h.queued.as_mut().and_then(VecDeque::pop_front));
  }

  hooks(|h| h.queued = None);
}

/// One message, as [command] says.
fn handle(main: &mut Main, cmd: &Message, quit: &dyn Fn(&mut Main)) {
  hooks(|h| h.token = cmd.token.clone().map(|t| (t, false)));
  if cmd.name == OPEN {
    if cmd.opened.is_empty() || hooks(|h| h.open.is_none()) {
      reopened();
    }

    opened_with(main, cmd.opened.clone());
  }

  if let Some(mut f) = hooks(|h| h.command.take()) {
    f(main, cmd);
    hooks(|h| _ = h.command.get_or_insert(f));
  }

  if cmd.name == QUIT {
    quit(main);
  }

  // No window came forward with the token: the launcher stops its busy cursor (Linux).
  let _unused = hooks(|h| h.token.take()).filter(|t| !t.1);
  #[cfg(target_os = "linux")]
  if let Some((token, _)) = _unused {
    platform::startup_complete(&token);
  }
}

/// A watched change of the system ([Main::watch]): the hook, then every open window. One that
/// comes while the hook runs (a nested loop up the stack) is queued and delivered after it.
pub(crate) fn changed(main: &mut Main, change: Change) {
  deliver(main, change, imp::send, post);
}

/// The platform's send of an event to a window: `None` when it is busy up the stack or gone.
type SendFn = fn(u64, Event) -> Option<bool>;
/// Work for the main thread after a delay: [Proxy::after], a fake in tests.
type PostFn = fn(Duration, Later);
type Later = Box<dyn FnOnce() + Send>;

fn post(delay: Duration, f: Later) {
  Proxy(()).after(delay, move |_| f());
}

/// [changed] with the platform's `send` to a window and the loop's `post`.
fn deliver(main: &mut Main, change: Change, send: SendFn, post: PostFn) {
  let busy = hooks(|h| h.changes.as_mut().map(|q| q.push_back(change)).is_some());
  if busy {
    return;
  }

  hooks(|h| h.changes = Some(VecDeque::new()));
  let mut next = Some(change);
  while let Some(change) = next {
    if let Some(mut f) = hooks(|h| h.change.take()) {
      f(main, change);
      // Kept unless the hook set another.
      hooks(|h| _ = h.change.get_or_insert(f));
    }

    retry(windows(), change, send, post);
    next = hooks(|h| h.changes.as_mut().and_then(VecDeque::pop_front));
  }

  hooks(|h| h.changes = None);
}

/// Sends `change` to the windows `ids` still open; those busy are tried again after
/// [RETRY], until they take it or close.
fn retry(ids: Vec<u64>, change: Change, send: SendFn, post: PostFn) {
  let open = windows();
  let ids = ids.into_iter().filter(|id| open.contains(id));
  let missed: Vec<_> = ids.filter(|&id| send(id, Event::System(change)).is_none()).collect();
  if !missed.is_empty() {
    post(RETRY, Box::new(move || retry(missed, change, send, post)));
  }
}

/// A window busy up the stack is tried again after this.
const RETRY: Duration = Duration::from_millis(100);

/// Redraws the windows `ids` still open; those busy are tried again after [RETRY].
fn redraw(ids: Vec<u64>) {
  let open = windows();
  let ids = ids.into_iter().filter(|id| open.contains(id));
  let busy: Vec<_> = ids.filter(|&id| !imp::with_app(id, &mut |_| {})).collect();
  if !busy.is_empty() {
    post(RETRY, Box::new(move || redraw(busy)));
  }
}

/// Shows the first alert with no window waiting ([Main::alert]): from the loop's own work, outside
/// any callback's borrow, as AppKit's and Windows' alerts run a modal loop until they close.
fn show_alert() {
  show_alerts(imp::alert);
}

/// The platform's alert with no window ([show_alert]), a fake in tests.
type AlertFn = fn(Alert<usize>, OnAlert);

/// The next alert waiting, once the one up is answered: a modal one's loop runs posted work, the
/// next one's showing too, and Linux's answers after it returns.
fn show_alerts(show: AlertFn) {
  if hooks(|h| h.alert_up) {
    return;
  }

  let Some((alert, done)) = hooks(|h| h.alerts.pop_front()) else { return };
  hooks(|h| h.alert_up = true);
  show(
    alert,
    Box::new(move |button, suppressed| {
      hooks(|h| h.alert_up = false);
      done(button, suppressed);
      show_alerts(show);
    }),
  );
}

/// Where a quit asked of the hook ([Main::on_quit_request]) is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Asked {
  #[default]
  Not,
  /// The hook runs.
  Running,
  /// The hook runs, and the app answered already: yes ([Main::quit]) or no.
  Answered(bool),
  /// The hook said no: held until the app answers ([quit_answered]).
  Held,
}

/// The hook's answer to a quit ([quit_requested]), as AppKit's `NSApplicationTerminateReply`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum QuitReply {
  /// It quits now.
  Now,
  /// Held: the app answers later ([Main::quit], [Main::cancel_quit]), the platform holding the
  /// system's quit meanwhile.
  Later,
  /// No, answered in the hook: nothing to hold.
  Cancel,
}

/// The app is asked to quit, by the user or the system: as its hook answers
/// ([Main::on_quit_request]); now with none. Asked again while the hook runs (a nested loop up the
/// stack) or while the quit it held waits for the app's answer, held: as after `.terminateLater`.
pub(crate) fn quit_requested() -> QuitReply {
  if hooks(|h| h.asked != Asked::Not) {
    return QuitReply::Later;
  }

  hooks(|h| h.asked = Asked::Running);

  let yes = match hooks(|h| h.quit_request.take()) {
    Some(mut f) => {
      let yes = f(&mut Main::here());
      // Kept unless it set another.
      hooks(|h| _ = h.quit_request.get_or_insert(f));
      yes
    }
    None => true,
  };

  // The app's answer in the hook goes over the hook's no.
  let asked = hooks(|h| take(&mut h.asked));
  match (yes, asked) {
    (true, _) | (false, Asked::Answered(true)) => QuitReply::Now,
    (false, Asked::Answered(false)) => QuitReply::Cancel,
    (false, _) => {
      hooks(|h| h.asked = Asked::Held);
      QuitReply::Later
    }
  }
}

/// The app answered a quit with `yes` ([Main::quit]) or no ([Main::cancel_quit]): the next asks
/// the hook again.
fn quit_answered(yes: bool) {
  hooks(|h| h.asked = if h.asked == Asked::Running { Asked::Answered(yes) } else { Asked::Not });
}

/// How long the press-twice hint shows, and the second press may come.
const WARN: Duration = Duration::from_millis(1500);

/// The menu bar's Quit chosen, by its key or not (the platform drops autorepeats), window `on` the
/// key one: with [Main::set_warn_before_quitting], the key's first press only shows the hint; else
/// the hook answers ([quit_requested]), then the app quits.
pub(crate) fn quit_chosen(on: Option<u64>, key: bool) {
  if key && !pressed_again(Instant::now()) {
    return hint(on);
  }

  if quit_requested() == QuitReply::Now {
    imp::quit();
  }
}

/// Whether a press of Quit's key at `now` quits: with the warning on, only a second press within
/// [WARN] of the first, which starts the wait.
fn pressed_again(now: Instant) -> bool {
  hooks(|h| match h.pressed.take() {
    _ if !h.warn => true,
    Some(until) if now < until => true,
    _ => {
      h.pressed = Some(now + WARN);
      false
    }
  })
}

/// The overlay the hint shows on with no window: a HUD in the middle of the screen with the
/// pointer, transparent but for the hint.
const HUD: Config = Config::new("", 480.0, 120.0).overlay(Anchor::Center);

/// The app of [HUD]'s window: the runtime draws the hint over its empty view.
struct Hud;

impl App for Hud {}

/// The press-twice hint over window `on`, or with none (macOS, where the menu bar stays) over an
/// overlay of its own, which closes as the hint goes.
fn hint(on: Option<u64>) {
  let shortcut = Shortcut::char('q').cmd().label();
  let text = t!("Press {shortcut} again to quit", shortcut);
  let id = on.unwrap_or_else(|| {
    let id = Main::here().open(&HUD, Hud).id.0;
    post(WARN, Box::new(move || imp::close(id)));
    id
  });
  imp::control(id, Control::Hint(text, WARN));
}

/// The user or the system asks to close window `id` ([Event::CloseRequest]): whether it closes
/// now. While its runtime is busy up the stack it stays open and is asked again after [RETRY],
/// closing then unless its app keeps it.
pub(crate) fn close_requested(id: u64) -> bool {
  ask_close(id, imp::send, post, imp::close)
}

/// [close_requested] with the platform's `send`, the loop's `post` and the platform's `close`.
fn ask_close(id: u64, send: SendFn, post: PostFn, close: fn(u64)) -> bool {
  let Some(used) = send(id, Event::CloseRequest) else {
    let again = move || {
      if is_open(id) && ask_close(id, send, post, close) {
        close(id);
      }
    };
    post(RETRY, Box::new(again));
    return false;
  };

  !used
}

/// Closes window `id` from the loop, once the event or frame that asked is done
/// ([crate::WindowControl::close]).
pub(crate) fn close_later(id: u64) {
  post(Duration::ZERO, Box::new(move || imp::close(id)));
}

/// The activation token of the message being handled, for a window that shows or comes to the
/// front meanwhile: used by it.
#[cfg_attr(
  not(any(test, target_os = "linux")),
  expect(dead_code, reason = "only Linux hands a window the token")
)]
pub(crate) fn token() -> Option<String> {
  hooks(|h| {
    let (token, used) = h.token.as_mut()?;
    *used = true;
    Some(token.clone())
  })
}

/// [Main::set_badge] with the platform's `apply`, a fake in tests: called only with a change.
fn set_badge(count: Option<u32>, apply: fn(Option<u32>)) {
  let count = count.filter(|&n| n > 0);
  if hooks(|h| replace(&mut h.badge, count)) != count {
    apply(count);
  }
}

/// The app's icon as its windows show it ([Main::set_icon]): the tile at 256 px.
fn app_icon(png: Png) -> WindowIcon {
  WindowIcon::Png(Png::icon(png.file()))
}

/// [Main::set_icon] with the platform's `apply`, a fake in tests: called only with a change, with
/// each window's icon from then on, its own with none of the app's.
fn set_icon(icon: Option<Png>, apply: fn(Option<Png>, &[ShownIcon])) {
  if hooks(|h| replace(&mut h.icon, icon)) == icon {
    return;
  }

  let shown = icon.map(app_icon);
  let windows: Vec<_> = hooks(|h| h.windows.iter().map(|w| (w.0, shown.or(w.3))).collect());
  apply(icon, &windows);
}

/// The app ends: its quit hook runs (once), a paste's clipboard comes back ([crate::paste]), the
/// settings are written ([crate::defaults]), then the platform's `close` closes each window.
pub(crate) fn finish(close: impl Fn(u64)) {
  if let Some(f) = hooks(|h| h.quit.take()) {
    f(&mut Main::here());
  }

  paste::finish();
  defaults::finish();

  for id in windows() {
    close(id);
  }
}

/// Prints to the console of the command line that started the app, on Windows, where an app
/// built as a GUI program (`windows_subsystem = "windows"`) has none; nothing elsewhere, where it
/// prints there anyway. Call it only on the app's command-line paths (a command, `--help`, a
/// mistake in the arguments), not for a launch that runs the app: attached, its output would show
/// after the prompt, and closing that console would end it without its quit hook.
pub fn attach_console() {
  #[cfg(windows)]
  platform::attach_console();
}

/// The main thread while the app runs: only code on it gets one (`start`, [Proxy]'s closures,
/// the callbacks). Not `Send`.
pub struct Main {
  _main: PhantomData<*mut ()>,
}

impl Main {
  /// The token; the caller is on the main thread.
  pub(crate) fn here() -> Self {
    Self { _main: PhantomData }
  }

  /// Opens a window running `app` with its own runtime, in front unless `cfg` is
  /// [hidden](Config::hidden).
  pub fn open<A: App + 'static>(&mut self, cfg: &Config, app: A) -> Window<A> {
    locale::provide(cfg.localizations);
    let (place, autosave) = frame_autosave::open(cfg);
    // Placed before it shows.
    let icon = hooks(|h| h.icon).map(app_icon).or(cfg.icon);
    let hidden = Config { hidden: cfg.hidden || place.is_some(), icon, ..*cfg };
    let id = imp::open(&hidden, Box::new(app), TypeId::of::<A>());
    hooks(|h| h.windows.iter_mut().filter(|w| w.0 == id).for_each(|w| w.3 = cfg.icon));
    if let Some(p) = place {
      imp::control(id, Control::Frame(p.at, p.size, p.zoomed, p.scale));
    }

    if let Some(name) = autosave {
      frame_autosave::opened(name, id);
      imp::control(id, Control::Autosave(name));
    }

    // Zoomed, it shows from the loop: a menu bar the app sets next takes its room in the frame
    // it comes back to before the window manager keeps that frame (X11's, as it maps).
    match place {
      Some(p) if p.zoomed && !cfg.hidden => post(Duration::ZERO, Box::new(move || imp::front(id))),
      Some(_) if !cfg.hidden => imp::front(id),
      _ => {}
    }

    Window::new(WindowId(id))
  }

  /// The window `id` if it is open and runs an `A`: for a [Proxy] closure, which gets the id
  /// from another thread.
  pub fn window<A: App + 'static>(&self, id: WindowId) -> Option<Window<A>> {
    (type_of(id.0)? == TypeId::of::<A>()).then(|| Window::new(id))
  }

  /// The About window, as the app menu's About opens it, from a click of the app's own (a
  /// version line, an About button): the app's name, version and credits ([AppInfo::credits]) in
  /// AppKit's standard panel (macOS), GTK's about dialog (Linux), a message box (Windows).
  pub fn show_about(&mut self) {
    // From the loop's own work, outside the caller's borrow: Windows' box runs a modal loop.
    post(Duration::ZERO, Box::new(imp::show_about));
  }

  /// Where the app shows besides its windows ([Presence]).
  pub fn set_presence(&mut self, p: Presence) {
    imp::set_presence(p);
  }

  /// Asks for the user's attention while the app is in the background, as AppKit's
  /// `requestUserAttention(_:)`: a call coming in, a long job done. `None`, nothing asked, while
  /// the app is active or where nothing could show it. It ends as the user comes to the app, or
  /// with [Main::cancel_attention_request]. As each OS shows it:
  ///
  /// - macOS: the Dock icon bounces, once for [UserAttentionType::Informational], until the app is
  ///   active for [UserAttentionType::Critical].
  /// - Windows: the taskbar buttons of the windows open flash (`FlashWindowEx`), a few times or
  ///   until a window comes to the front, and stay lit till then. A tray app with no window:
  ///   `None`.
  /// - Linux, both kinds alike: GNOME shows "… is ready" for the windows open, from X11's urgency
  ///   hint, or on Wayland from a request to come to the front (`xdg-activation`), which a cancel
  ///   can't take back; Unity's launcher entry for `<id>.desktop` ([AppInfo::id]) turns urgent for
  ///   the docks that read it.
  pub fn request_attention(&mut self, kind: UserAttentionType) -> Option<AttentionRequest> {
    imp::request_attention(kind).map(AttentionRequest)
  }

  /// Ends `request` ([Main::request_attention]) before the user comes to the app: the bouncing,
  /// flashing and marks stop, unless another request still open keeps them. Nothing for one that
  /// ended already.
  pub fn cancel_attention_request(&mut self, request: AttentionRequest) {
    imp::cancel_attention_request(request.0);
  }

  /// The count on the app's icon, Telegram's unread messages: `None` shows none, nor does 0, on
  /// every OS (SwiftUI's `badge(_:)` and Electron's `setBadgeCount` hide a zero, as Linux's docks
  /// do; only macOS's Dock would draw one, as a label). App-wide, until changed or the app ends, as
  /// the OS draws it:
  ///
  /// - macOS: the Dock's red badge on the app's icon (`NSDockTile.badgeLabel`), the number whole; a
  ///   [Presence::Accessory] app has it only while its Dock icon shows.
  /// - Windows: an overlay on the taskbar button of each window but an overlay ([Config::overlay]),
  ///   those opened later too (`ITaskbarList3::SetOverlayIcon`): a red disc with the number in
  ///   white, "99+" past 99, drawn at the small icon's size for the window's DPI, which Narrator
  ///   reads as "3 new notifications". The taskbar has no place for an app with no window (a tray
  ///   app): it shows nothing; nor does the taskbar with badges turned off (Settings ▸
  ///   Personalization ▸ Taskbar ▸ Taskbar behaviors).
  /// - Linux: Unity's launcher API, the `com.canonical.Unity.LauncherEntry` `Update` signal for
  ///   `application://<id>.desktop` ([AppInfo::id]), which Ubuntu's dock (Dash to Dock), KDE
  ///   Plasma's task manager and Plank draw on the app's icon. They find the icon by the app's
  ///   launcher entry, `<id>.desktop`, and match its windows to it: a package installs the entry, a
  ///   bare binary or an AppImage writes it with [crate::desktop::install]. GNOME without a dock
  ///   extension shows nothing.
  pub fn set_badge(&mut self, count: Option<u32>) {
    set_badge(count, imp::set_badge);
  }

  /// The app's icon from now on, as AppKit's `NSApp.applicationIconImage`: one the user picks in
  /// the settings, as Telegram offers; `None`, the app's own again. It lasts until the app ends, so
  /// the app keeps the choice ([crate::Ui::app_storage]) and sets it as it starts. A square PNG as
  /// the app's own is, 1024 px with macOS's margin: macOS shows it whole, the others its tile
  /// ([Png::icon]). As each OS shows it:
  ///
  /// - macOS: the Dock, ⌘Tab, the app's alerts and its About. Finder shows the bundle's, as does
  ///   the Dock once the app quits.
  /// - Windows: the title bar and the taskbar button of each window, those opened later too, over
  ///   its [Config::icon]. The Start menu and Explorer show the exe's.
  /// - Linux: the same windows on X11. Wayland and the launcher show the `.desktop` entry's: an app
  ///   that writes its own gives [crate::desktop::install] the same icon.
  pub fn set_icon(&mut self, icon: Option<Png>) {
    set_icon(icon, imp::set_icon);
  }

  /// The language of the app's strings from now on ([crate::t!]), as SwiftUI's
  /// `.environment(\.locale, …)` on every window: each redraws in it, one busy up the stack (the
  /// caller's own) a moment later. [Locale::System] by default. Menus and dialogs the OS draws
  /// keep the language the app started in.
  pub fn set_locale(&mut self, locale: Locale) {
    locale::set(locale);
    redraw(windows());
  }

  /// The app's translations ([crate::t!]) from now on, its `locales.toml`'s text as a window's
  /// [Config::localizations] gives it: for strings shown before any window opens, a menu-bar
  /// app's tray menu. Empty, the keys again.
  pub fn set_localizations(&mut self, file: Localizations) {
    locale::replace(file);
    redraw(windows());
  }

  /// The app's light or dark from now on, as SwiftUI's `.preferredColorScheme` on every window
  /// and Electron's `nativeTheme.themeSource`: `Some` holds it whatever the OS's setting, `None`
  /// follows the OS's again (the default). Every window's appearance takes it ([Event::Appearance],
  /// so [crate::Theme::system] and the windows that follow the system), and so do the parts the
  /// OS draws, as each OS lets an app: macOS all (`NSApp.appearance`: title bars, menus, the
  /// tray's, panels and alerts); Windows the title bars and the menus, the tray's too (through
  /// uxtheme's undocumented dark mode, where Windows 10 1809 or later has it), not the file
  /// dialog nor the alert; Linux what GTK draws (its dark preference: context menus, alerts, the
  /// title bar on Wayland), not the tray's menu nor the file panel, which other processes draw.
  /// A window's own theme ([crate::Ui::set_theme]) stays its own.
  pub fn set_color_scheme(&mut self, scheme: Option<ColorScheme>) {
    imp::set_color_scheme(scheme);
  }

  /// `f` runs when the app is opened again while it runs (macOS: the Dock icon, Finder,
  /// Spotlight, `open`) and when a second launch sends [OPEN] to the instance [Main::serve]
  /// keeps (Windows and Linux start a second process): a menu-bar app shows its settings. A
  /// minimized window comes back from the Dock with or without it, as from the taskbar.
  pub fn on_reopen(&mut self, f: impl FnMut(&mut Main) + 'static) {
    hooks(|h| h.reopen = Some(Box::new(f)));
  }

  /// `f` runs with the files and links the OS opens the app with, a batch at a time (replacing an
  /// earlier one), as SwiftUI's `onOpenURL` and AppKit's `application(_:open:)`: documents
  /// double-clicked or picked in "Open With", files dropped on the app's icon, a link of one of
  /// its schemes. Those the app was launched with come once it is set, from the loop after
  /// `start`; a batch that comes while `f` runs (from a nested loop) waits for it.
  ///
  /// macOS hands them to the app that runs (`application:openURLs:`), at launch too, for the
  /// document types and URL schemes its `Info.plist` declares ([crate::desktop] names the keys).
  /// Windows and Linux start a process with them on its command line after [OPEN_ARG], as
  /// [crate::desktop::install] registers the app: the first launch's come here, a second one
  /// hands its own to the running instance with [crate::instance::OPEN] ([Main::serve]), where
  /// `f` runs with them in place of [Main::on_reopen]'s hook, with the launch's activation token.
  pub fn on_open(&mut self, f: impl FnMut(&mut Main, &[Opened]) + 'static) {
    hooks(|h| h.open = Some(Box::new(f)));
    if hooks(|h| !h.opened.is_empty()) {
      self.proxy().post(|main| opened_with(main, Vec::new()));
    }
  }

  /// Serves the app's one instance ([crate::instance::claim]) until the loop ends, keeping it
  /// and its lock (replacing an earlier one): `f` runs on the main thread with each message
  /// another process sends ([crate::instance::send]), one at a time; a bare [OPEN] runs
  /// [Main::on_reopen]'s hook first, and [QUIT] quits after it ([Main::quit]: the app's cleanup
  /// is in [Main::on_quit]). While they run, a window [Main::open] shows or [Window::front] brings
  /// forward comes to the front with the message's activation token (Linux; Windows lets it
  /// through the sender). `Err` when its thread can't start.
  pub fn serve(
    &mut self,
    mut instance: Instance,
    f: impl FnMut(&mut Main, &Message) + 'static,
  ) -> io::Result<()> {
    let proxy = self.proxy();
    instance.listen(move |cmd| proxy.post(move |main| command(main, cmd, &Main::quit)))?;
    let f: OnMessage = Box::new(f);
    hooks(|h| (h.instance, h.command) = (Some(instance), Some(f)));
    Ok(())
  }

  /// The menu bar: the standard menus with `commands` in place, `f` running with the action of an
  /// item of theirs chosen (both replace those set before), labels in the language of the
  /// translations given by then. macOS shows it as the app's menu bar, the standard one until then;
  /// Windows and Linux as the menu bar of each window with a title bar, under it, from then on, in
  /// their conventions ([Commands]), its shortcuts working in the window as on macOS: a key the
  /// window didn't use chooses the item it is the shortcut of. Alt and F10 open it.
  pub fn set_commands<A: Clone + 'static>(
    &mut self,
    commands: &Commands<A>,
    mut f: impl FnMut(&mut Main, A) + 'static,
  ) {
    let (_, actions) = commands.bar("");
    let chosen = move |main: &mut Main, n: usize| {
      if let Some(Some(a)) = actions.get(n) {
        f(main, a.clone());
      }
    };
    // Items chosen in the old bar have numbers of their own.
    hooks(|h| {
      h.chosen = Some(Box::new(chosen));
      h.picked.as_mut().map(VecDeque::clear)
    });
    imp::set_commands(&|name| commands.bar(name).0);
  }

  /// Closes the windows and ends the loop once the work already queued is done: [app] returns.
  /// Never asks ([Main::on_quit_request]): it is also the yes to a quit the hook held, and the
  /// system's quit that waits for it goes on (macOS: the logout; there `app` doesn't return).
  pub fn quit(&mut self) {
    quit_answered(true);
    imp::quit();
  }

  /// Whether an overlay ([crate::Config::overlay]) takes the keyboard focus as it shows or is
  /// clicked ([crate::Config::allows_hit_testing]), so keys typed meanwhile go to it, not to the
  /// app before. Only on Linux under Wayland with neither the layer shell nor XWayland (see the
  /// overlay's docs there): an app may show it less, or not at all.
  pub fn overlay_takes_focus(&self) -> bool {
    imp::overlay_takes_focus()
  }

  /// `f` runs once as the app ends, before its windows close (replacing an earlier one): after
  /// [Main::quit] once the loop has stopped, or on a quit the system asks for, after which the
  /// process exits (see [app]); once the quit is decided, as AppKit's `applicationWillTerminate`
  /// ([Main::on_quit_request] decides). The place for the app's cleanup.
  pub fn on_quit(&mut self, f: impl FnOnce(&mut Main) + 'static) {
    hooks(|h| h.quit = Some(Box::new(f)));
  }

  /// `f` answers whether the app may quit when the user or the system asks, before anything
  /// closes (replacing an earlier one), as AppKit's `applicationShouldTerminate(_:)`: the menu
  /// bar's Quit and its key, the Dock's Quit, a logout or shutdown where the OS asks (macOS;
  /// Windows from a visible window; Linux through the portal's session monitor, GNOME's, for a
  /// logout it doesn't confirm itself: one confirmed in its dialog goes on regardless). True
  /// quits now; false holds the quit, as `.terminateLater`: the app asks its question (an
  /// [Main::alert] about unsaved work), then answers with [Main::quit] to go on or
  /// [Main::cancel_quit] to stay. Asked once for a quit, not per window; with none the app
  /// quits. Not asked for [Main::quit], the tray's own items or a session's end that can't wait
  /// (Windows' critical one, SIGTERM): [Main::on_quit] runs then.
  pub fn on_quit_request(&mut self, f: impl FnMut(&mut Main) -> bool + 'static) {
    hooks(|h| h.quit_request = Some(Box::new(f)));
    imp::ask_at_session_end();
  }

  /// Answers a quit the hook held ([Main::on_quit_request]) with no: the app stays, and the
  /// system's quit that waits for it is cancelled (macOS the logout, as "… cancelled logout";
  /// Windows the block on the session's end lifted, Linux the portal's inhibitor let go, their
  /// own screens left for the user to cancel). Nothing when no quit is held.
  pub fn cancel_quit(&mut self) {
    quit_answered(false);
    imp::cancel_quit();
  }

  /// Chrome's "Warn Before Quitting", by pressing twice: the first press of the Quit item's
  /// key shows "Press ⌘Q again to quit" over the key window (macOS with none, over the screen)
  /// for 1.5 s and quits nothing; a second press within that goes on as a quit
  /// ([Main::on_quit_request]). A click on Quit, the Dock's Quit and the system's quits are never
  /// held, nor is an autorepeat taken for a press. Off by default; Windows' Exit has no key.
  pub fn set_warn_before_quitting(&mut self, on: bool) {
    hooks(|h| (h.warn, h.pressed) = (on, None));
  }

  /// The system asked the app to quit: [Main::on_quit]'s hook runs next and the process exits, or,
  /// on SIGTERM (macOS, Linux) and at Linux's session end, [app] returns.
  pub fn terminating(&self) -> bool {
    imp::terminating()
  }

  /// Shows `alert` with no window, in front of every app (the app activated for it), once the
  /// work already queued is done; `f` runs with its answer, the loop running meanwhile: what
  /// failed where no window or terminal shows it (a menu bar app that can't start:
  /// `main.alert(a, |main, _| main.quit())`), or a question with no window to ask over. In a
  /// window, [Alert::show] asks over it. macOS an app-modal `NSAlert`, Windows a task dialog,
  /// Linux a GTK message dialog; printed to stderr where none shows (GTK not loaded), answered
  /// as closed with no button. The harness can't reach it.
  pub fn alert<A: 'static>(
    &mut self,
    alert: Alert<A>,
    f: impl FnOnce(&mut Main, AlertAnswer<A>) + 'static,
  ) {
    let shown = alert.tagged();
    let done: OnAlert = Box::new(move |button, on| f(&mut Main::here(), alert.answer(button, on)));
    hooks(|h| h.alerts.push_back((shown, done)));
    imp::post(Duration::ZERO, Box::new(show_alert));
  }

  /// Watches the system's changes of `kinds` (besides those watched already) until the loop
  /// ends ([crate::system]): each, a burst of one kind coalesced into one, runs `f` on the main
  /// thread (replacing an earlier one), then reaches every open window as [Event::System].
  /// [Error::System] names the kinds the OS refused; the rest are watched. A kind registered off
  /// the main thread (macOS's audio, whose first call costs tens of milliseconds) or refused later
  /// (a sound server's subscription) can't come back here: it goes to stderr and is no longer
  /// watched, so a later call tries again.
  pub fn watch(
    &mut self,
    kinds: &[Change],
    f: impl FnMut(&mut Main, Change) + 'static,
  ) -> Result<(), Error> {
    hooks(|h| h.change = Some(Box::new(f)));
    system::watch(kinds, |change| changed(&mut Main::here(), change)).map_err(Error::System)
  }

  pub fn proxy(&self) -> Proxy {
    Proxy(())
  }
}

/// How strongly [Main::request_attention] asks, as AppKit's
/// `NSApplication.RequestUserAttentionType` (Tauri's `UserAttentionType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UserAttentionType {
  /// Until the user comes to the app: a call, an alarm, a question the app waits on.
  Critical,
  /// Once: a download or an export done.
  Informational,
}

/// An attention request open ([Main::request_attention]), for [Main::cancel_attention_request]:
/// `Send`, so a thread that asked can cancel it through a [Proxy].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct AttentionRequest(pub(crate) i64);

/// A window's id: `Send`, for a [Proxy] closure to find the window again ([Main::window]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WindowId(pub(crate) u64);

/// A window running an `A`: a handle, cheap to clone; the window lives until it is closed, by
/// the user or [Window::close], whether or not handles remain. Main thread only.
pub struct Window<A> {
  id: WindowId,
  _app: PhantomData<*const A>,
}

impl<A> Clone for Window<A> {
  fn clone(&self) -> Self {
    Self { id: self.id, _app: PhantomData }
  }
}

impl<A: App + 'static> Window<A> {
  fn new(id: WindowId) -> Self {
    Self { id, _app: PhantomData }
  }

  pub fn id(&self) -> WindowId {
    self.id
  }

  /// Not closed yet.
  pub fn is_open(&self) -> bool {
    type_of(self.id.0).is_some()
  }

  /// Shows the window in front, restored if minimized, and the app with it. An overlay
  /// ([Config::overlay]) shows at its [Anchor] on the screen with the pointer instead, without
  /// activating the app or taking the keys.
  pub fn front(&self) {
    imp::front(self.id.0);
  }

  /// Hides the window without closing it: its app and state stay, no frames are drawn, and
  /// [Window::front] shows it again. How an overlay goes away.
  pub fn hide(&self) {
    imp::hide(self.id.0);
  }

  /// The window as the OS last told it ([WindowState]); `None` when it is closed, or busy further
  /// up the stack (from inside its own event or view, where [crate::Ui::window] has it).
  pub fn state(&self) -> Option<WindowState> {
    imp::state(self.id.0)
  }

  /// The window's title from now on ([WindowControl::set_title]), until its view asks for
  /// another.
  pub fn set_title(&self, title: impl Into<String>) {
    imp::control(self.id.0, Control::Title(title.into()));
  }

  /// Centres the window on its screen ([WindowControl::center]).
  pub fn center(&self) {
    imp::control(self.id.0, Control::Center);
  }

  /// Moves the window's top-left corner to `at` ([WindowControl::set_position]).
  pub fn set_position(&self, at: Point) {
    imp::control(self.id.0, Control::Position(at));
  }

  /// Minimizes the window ([WindowControl::minimize]); [Window::front] brings it back.
  pub fn minimize(&self) {
    imp::control(self.id.0, Control::Minimize);
  }

  /// Zooms the window to fill the screen, or back ([WindowControl::zoom]).
  pub fn zoom(&self) {
    imp::control(self.id.0, Control::Zoom);
  }

  /// Takes the window into full screen, or out of it ([WindowControl::toggle_full_screen]).
  pub fn toggle_full_screen(&self) {
    imp::control(self.id.0, Control::FullScreen);
  }

  /// The window's level from now on ([WindowControl::set_level]).
  pub fn set_level(&self, level: WindowLevel) {
    imp::control(self.id.0, Control::Level(level));
  }

  /// Closes the window: its runtime and app are dropped, its close callback runs.
  pub fn close(&self) {
    imp::close(self.id.0);
  }

  /// `f` runs when the window closes, by the user or [Window::close] (replacing an earlier one).
  pub fn on_close(&self, f: impl FnOnce(&mut Main) + 'static) {
    on_close(self.id.0, Box::new(f));
  }

  /// Redraws the window: its view runs again, showing what it reads from outside its app (a
  /// model shared with the main thread). Nothing when it is closed or busy further up the stack
  /// (called from inside its own event or view), as [Window::with].
  pub fn redraw(&self) {
    self.with(|_| {});
  }

  /// Runs `f` on the window's app now and redraws it: new data from outside the window. `None`
  /// when the window is closed, or busy further up the stack (called from inside its own event
  /// or view: there the app has itself already).
  pub fn with<R>(&self, f: impl FnOnce(&mut A) -> R) -> Option<R> {
    if type_of(self.id.0) != Some(TypeId::of::<A>()) {
      return None;
    }

    let mut f = Some(f);
    let mut out = None;
    imp::with_app(self.id.0, &mut |app| {
      // SAFETY: the window was opened with an `A` (its type id is checked against the one
      // `open` kept), so the box holds an `A`.
      let app = unsafe { &mut *(app as *mut dyn App as *mut A) };
      out = f.take().map(|f| f(app));
    });
    out
  }
}

impl WindowLevel {
  /// [Error::Unsupported] with the reason when the OS can't keep a window at this level: floating
  /// on Wayland, where GTK 3 asks the compositor nothing of it (X11, XWayland's apps too, keeps
  /// it). [WindowLevel::Automatic] and [WindowLevel::Normal] always are.
  pub fn available(self) -> Result<(), Error> {
    match self {
      Self::Floating => imp::floating().map_err(Error::Unsupported),
      _ => Ok(()),
    }
  }
}

/// Hands work to the main thread from any thread: `Clone`, `Send` and `Sync`. It runs from the
/// loop also while a menu is open, an alert waits or a window resizes (macOS: a run-loop source
/// in every mode; Windows: a message to the app's hidden window; Linux: a GLib source). Work
/// posted after the loop ended is dropped unrun.
#[derive(Clone, Debug)]
pub struct Proxy(pub(crate) ());

impl Proxy {
  /// Runs `f` on the main thread, from the loop, after the work already queued.
  pub fn post(&self, f: impl FnOnce(&mut Main) + Send + 'static) {
    self.after(Duration::ZERO, f);
  }

  /// Runs `f` on the main thread after `delay`.
  pub fn after(&self, delay: Duration, f: impl FnOnce(&mut Main) + Send + 'static) {
    runloop::after(delay, move || f(&mut Main::here()));
  }

  /// Runs `f` on the main thread and returns what it returns: at once on the main thread;
  /// elsewhere `None` if the main thread did not get to it within `timeout` (`f` still runs
  /// later). The main thread never waits for another, so this cannot deadlock it.
  pub fn call<R: Send + 'static>(
    &self,
    f: impl FnOnce(&mut Main) -> R + Send + 'static,
    timeout: Duration,
  ) -> Option<R> {
    if imp::is_main() {
      return Some(f(&mut Main::here()));
    }

    let (tx, rx) = mpsc::sync_channel(1);
    self.post(move |main| {
      let _ = tx.send(f(main));
    });
    rx.recv_timeout(timeout).ok()
  }
}

#[cfg(test)]
mod tests {
  use std::cell::Cell;
  use std::rc::Rc;

  use super::*;

  /// The windows by id: a close callback set on one is given back once, as it closes; the quit
  /// hook runs once.
  #[test]
  fn windows_and_hooks_by_id() {
    hooks(|h| {
      h.windows.extend([(1, TypeId::of::<u8>(), None, None), (2, TypeId::of::<u16>(), None, None)])
    });
    on_close(2, Box::new(|_| {}));
    on_close(3, Box::new(|_| {}));
    assert_eq!((windows(), type_of(2), type_of(3)), (vec![1, 2], Some(TypeId::of::<u16>()), None));
    assert!(closed(1).is_none());
    assert!(closed(2).is_some());
    assert!(closed(2).is_none());
    assert_eq!((windows(), type_of(2)), (vec![], None));

    let ran = Rc::new(Cell::new(0));
    let r = ran.clone();
    Main::here().on_quit(move |_| r.set(r.get() + 1));
    hooks(|h| h.windows.push((4, TypeId::of::<u8>(), None, None)));
    let closing = Rc::new(Cell::new(0));
    finish(|id| closing.set(id));
    finish(|_| {});
    assert_eq!((ran.get(), closing.get()), (1, 4));

    // The reopen hook is kept after it runs.
    let r = ran.clone();
    Main::here().on_reopen(move |_| r.set(r.get() + 1));
    reopened();
    reopened();
    assert_eq!(ran.get(), 3);
  }

  /// A message runs the handler with its token kept meanwhile; a bare "open" the reopen hook
  /// first, with the token too; "quit" quits after the handler.
  #[test]
  fn commands_run_their_handler_with_the_token() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    Main::here().on_reopen(move |_| s.borrow_mut().push(format!("reopen {:?}", token())));
    let s = seen.clone();
    let f =
      move |_: &mut Main, c: &Message| s.borrow_mut().push(format!("{} {:?}", c.name, token()));
    hooks(|h| h.command = Some(Box::new(f)));
    let s = seen.clone();
    let quit = move |_: &mut Main| s.borrow_mut().push("quits".into());

    command(&mut Main::here(), cmd("open", Some("t1")), &quit);
    command(&mut Main::here(), cmd("quit", None), &quit);
    command(&mut Main::here(), cmd("open now", Some("t2")), &quit);
    let want = [
      r#"reopen Some("t1")"#,
      r#"open Some("t1")"#,
      "quit None",
      "quits",
      r#"open now Some("t2")"#,
    ];
    assert_eq!(*seen.borrow(), want);
    assert_eq!(token(), None, "only while it runs");
    HOOKS.take();
  }

  /// A menu bar item chosen while the app's answer runs (in a nested loop) runs after it, and
  /// the answer is kept for the next.
  #[test]
  fn a_choice_during_the_answer_runs_after_it() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let f = move |_: &mut Main, n: usize| {
      if n == 1 {
        chosen(2);
      }

      s.borrow_mut().push(n);
    };
    hooks(|h| h.chosen = Some(Box::new(f)));
    chosen(1);
    chosen(3);
    assert_eq!(*seen.borrow(), [1, 2, 3]);
    HOOKS.take();
  }

  /// A message that comes while the handler runs (a nested loop dispatches it) waits for it,
  /// then runs with its own token; the first keeps its token meanwhile.
  #[test]
  fn a_command_during_the_handler_runs_after_it() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    let f = move |main: &mut Main, c: &Message| {
      if c.name == "first" {
        command(main, cmd("second", Some("t2")), &|_| {});
      }

      s.borrow_mut().push(format!("{} {:?}", c.name, token()));
    };
    hooks(|h| h.command = Some(Box::new(f)));
    command(&mut Main::here(), cmd("first", Some("t1")), &|_| {});
    assert_eq!(*seen.borrow(), [r#"first Some("t1")"#, r#"second Some("t2")"#]);
    assert_eq!(token(), None);
    HOOKS.take();
  }

  /// The launch's items wait for the hook; a batch that comes while it runs waits for it, then
  /// runs with the hook it set meanwhile.
  #[test]
  fn opened_batches_wait_for_the_hook() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let url = |u: &str| Opened::Url(u.into());
    opened_with(&mut Main::here(), vec![url("a://1"), url("a://2")]);
    opened_with(&mut Main::here(), Vec::new());
    assert_eq!(hooks(|h| h.opened.len()), 1, "kept, the empty one not");

    let s = seen.clone();
    let f = move |main: &mut Main, items: &[Opened]| {
      s.borrow_mut().push(format!("first {items:?}"));
      if items.len() == 2 {
        opened_with(main, vec![url("a://3")]);
        let second = s.clone();
        main.on_open(move |_, items| second.borrow_mut().push(format!("second {items:?}")));
        s.borrow_mut().push("first done".into());
      }
    };
    hooks(|h| h.open = Some(Box::new(f)));
    opened_with(&mut Main::here(), Vec::new());

    let want = [r#"first [Url("a://1"), Url("a://2")]"#, "first done", r#"second [Url("a://3")]"#];
    assert_eq!(*seen.borrow(), want);
    assert!(hooks(|h| h.opened.is_empty() && !h.opening));
    HOOKS.take();
  }

  /// A second launch's "open" with items runs the open hook with its token, not the reopen
  /// hook; without an open hook, the reopen hook, and the items wait.
  #[test]
  fn an_open_message_with_items_runs_the_open_hook() {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let s = seen.clone();
    Main::here().on_reopen(move |_| s.borrow_mut().push("reopen".to_string()));
    let items = vec![Opened::Url("myapp://x".into())];
    let open = Message { opened: items.clone(), ..cmd(OPEN, Some("t")) };
    command(&mut Main::here(), open.clone(), &|_| {});
    assert_eq!(*seen.borrow(), ["reopen"]);
    assert_eq!(hooks(|h| h.opened.len()), 1);

    hooks(|h| h.opened.clear());
    let s = seen.clone();
    let f = move |_: &mut Main, i: &[Opened]| s.borrow_mut().push(format!("{i:?} {:?}", token()));
    hooks(|h| h.open = Some(Box::new(f)));
    command(&mut Main::here(), open, &|_| {});
    command(&mut Main::here(), cmd(OPEN, None), &|_| {});
    assert_eq!(*seen.borrow(), ["reopen", r#"[Url("myapp://x")] Some("t")"#, "reopen"]);
    HOOKS.take();
  }

  thread_local! {
    static SEEN: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static BUSY: Cell<u32> = const { Cell::new(0) };
    static POSTED: RefCell<Vec<(Duration, Later)>> = RefCell::default();
  }

  fn seen(s: impl Into<String>) {
    SEEN.with_borrow_mut(|v| v.push(s.into()));
  }

  /// Window 2 is busy the first [BUSY] times it's sent to.
  fn send_busy(id: u64, ev: Event) -> Option<bool> {
    seen(format!("{id} {ev:?}"));
    let busy = id == 2 && BUSY.get() > 0;
    BUSY.set(BUSY.get().saturating_sub(busy as u32));
    (!busy).then_some(true)
  }

  fn post_later(delay: Duration, f: Later) {
    POSTED.with_borrow_mut(|p| p.push((delay, f)));
  }

  fn run_posted() -> Vec<Duration> {
    let run = |(d, f): (Duration, Later)| {
      f();
      d
    };
    POSTED.take().into_iter().map(run).collect()
  }

  /// A fake modal alert: its loop runs the next alert's posted showing, then it is answered.
  fn modal(a: Alert<usize>, done: OnAlert) {
    seen(format!("show {}", a.title));
    show_alerts(modal);
    done(Some(0), false);
  }

  thread_local! {
    static LATER: RefCell<Option<OnAlert>> = RefCell::default();
  }

  /// A fake alert answered after it returns, as Linux's: the answer waits in [LATER].
  fn modeless(a: Alert<usize>, done: OnAlert) {
    seen(format!("show {}", a.title));
    LATER.set(Some(done));
  }

  fn ask(titles: &[&'static str]) {
    for &t in titles {
      let done: OnAlert = Box::new(move |_, _| seen(format!("done {t}")));
      hooks(|h| h.alerts.push_back((Alert::new(t), done)));
    }
  }

  /// Alerts with no window show one at a time, in order, though an alert's modal loop runs the
  /// next one's showing, or it returns before its answer: each is answered before the next shows.
  #[test]
  fn alerts_show_one_at_a_time() {
    ask(&["a", "b"]);
    show_alerts(modal);
    assert_eq!(SEEN.take(), ["show a", "done a", "show b", "done b"]);

    ask(&["c", "d"]);
    show_alerts(modeless);
    show_alerts(modeless);
    assert_eq!(SEEN.take(), ["show c"]);
    LATER.take().unwrap()(None, false);
    assert_eq!(SEEN.take(), ["done c", "show d"]);
    LATER.take().unwrap()(None, false);
    assert_eq!(SEEN.take(), ["done d"]);
    assert!(!hooks(|h| h.alert_up));
  }

  fn two_windows() {
    hooks(|h| {
      h.windows.extend([(1, TypeId::of::<u8>(), None, None), (2, TypeId::of::<u8>(), None, None)])
    });
  }

  /// A change runs the hook, then each window; one delivered while the hook runs (a nested loop
  /// up the stack) waits for it.
  #[test]
  fn changes_run_the_hook_then_the_windows() {
    let hook = move |main: &mut Main, c: Change| {
      seen(format!("hook {c:?}"));
      if c == Change::AudioInputs {
        deliver(main, Change::Lid, |_, _| None, post_later);
        seen("hook done");
      }
    };
    hooks(|h| h.change = Some(Box::new(hook)));
    two_windows();
    deliver(&mut Main::here(), Change::AudioInputs, send_busy, post_later);
    let want = [
      "hook AudioInputs",
      "hook done",
      "1 System(AudioInputs)",
      "2 System(AudioInputs)",
      "hook Lid",
      "1 System(Lid)",
      "2 System(Lid)",
    ];
    assert_eq!(SEEN.take(), want);
    assert!(POSTED.take().is_empty(), "no window busy");
    HOOKS.take();
  }

  /// A busy window is tried again after the retry's delay until it takes the change; a window
  /// closed meanwhile isn't.
  #[test]
  fn a_busy_window_gets_the_change_later() {
    two_windows();
    BUSY.set(2);
    deliver(&mut Main::here(), Change::Lid, send_busy, post_later);
    assert_eq!(SEEN.take(), ["1 System(Lid)", "2 System(Lid)"]);
    assert_eq!(run_posted(), [RETRY]);
    assert_eq!(SEEN.take(), ["2 System(Lid)"], "still busy");
    assert_eq!(run_posted(), [RETRY]);
    assert_eq!(SEEN.take(), ["2 System(Lid)"], "taken");
    assert!(POSTED.with_borrow(Vec::is_empty));

    BUSY.set(1);
    deliver(&mut Main::here(), Change::Lid, send_busy, post_later);
    SEEN.take();
    closed(2);
    run_posted();
    assert!(SEEN.take().is_empty(), "closed: not tried again");
    HOOKS.take();
  }

  /// A hook that watches again with another keeps the other.
  #[test]
  fn a_hook_replaced_by_itself_stays_replaced() {
    Main::here()
      .watch(&[], move |main, _| _ = main.watch(&[], move |_, _| seen("second")))
      .unwrap();
    deliver(&mut Main::here(), Change::Lid, |_, _| Some(true), post_later);
    deliver(&mut Main::here(), Change::Lid, |_, _| Some(true), post_later);
    assert_eq!(SEEN.take(), ["second"]);
    HOOKS.take();
  }

  /// The count goes to the platform only as it changes, a zero as none.
  #[test]
  fn the_badge_goes_out_as_it_changes() {
    for c in [Some(3), Some(3), Some(0), None, Some(12)] {
      set_badge(c, |c| seen(format!("{c:?}")));
    }

    assert_eq!(SEEN.take(), ["Some(3)", "None", "Some(12)"]);
    assert_eq!(hooks(|h| h.badge), Some(12));
    HOOKS.take();
  }

  /// The icon goes to the platform only as it changes, over each window's own, which is back with
  /// none.
  #[test]
  fn the_icon_goes_over_the_windows_own() {
    const OWN: WindowIcon = WindowIcon::Pixels(1, &[9; 4]);
    let apply = |icon: Option<Png>, windows: &[ShownIcon]| {
      let shown = windows.iter().map(|(id, icon)| match icon {
        Some(WindowIcon::Png(png)) => format!("{id} {}", png.file()[0]),
        Some(WindowIcon::Pixels(..)) => format!("{id} own"),
        None => format!("{id} none"),
      });
      let shown = shown.collect::<Vec<_>>().join(", ");
      seen(format!("{:?}: {shown}", icon.map(|p| p.file()[0])));
    };
    hooks(|h| h.windows = vec![(1, TypeId::of::<()>(), None, Some(OWN))]);
    hooks(|h| h.windows.push((2, TypeId::of::<()>(), None, None)));
    for icon in [None, Some(Png::new(&[1])), Some(Png::new(&[1])), Some(Png::new(&[2])), None] {
      set_icon(icon, apply);
    }

    assert_eq!(SEEN.take(), ["Some(1): 1 1, 2 1", "Some(2): 1 2, 2 2", "None: 1 own, 2 none"]);
    HOOKS.take();
  }

  /// With no hook the app quits; the hook's answer goes, and a quit asked while it runs (a nested
  /// loop up the stack) or while the quit it held waits for the app's answer is held without
  /// asking it again.
  #[test]
  fn the_hook_answers_a_quit_once_at_a_time() {
    assert_eq!(quit_requested(), QuitReply::Now);
    let hook = |_: &mut Main| {
      seen("asked");
      quit_requested() == QuitReply::Now
    };
    hooks(|h| h.quit_request = Some(Box::new(hook)));
    assert_eq!(quit_requested(), QuitReply::Later, "no: the one inside was held");
    assert_eq!(quit_requested(), QuitReply::Later, "held till the app answers");
    assert_eq!(SEEN.take(), ["asked"]);

    quit_answered(false);
    hooks(|h| h.quit_request = Some(Box::new(|_| true)));
    assert_eq!(quit_requested(), QuitReply::Now);

    // Answered inside the hook: that answer goes, nothing held after it.
    for (yes, reply) in [(false, QuitReply::Cancel), (true, QuitReply::Now)] {
      hooks(|h| {
        h.quit_request = Some(Box::new(move |_| {
          quit_answered(yes);
          false
        }))
      });
      assert_eq!(quit_requested(), reply);
      assert_eq!(hooks(|h| h.asked), Asked::Not);
    }

    HOOKS.take();
  }

  /// Off, every press quits; on, a press only quits within [WARN] of the one before, which a
  /// press after that starts again.
  #[test]
  fn quit_s_key_goes_on_when_pressed_twice() {
    let t0 = Instant::now();
    assert!(pressed_again(t0) && pressed_again(t0));
    Main::here().set_warn_before_quitting(true);
    let at = |ms| t0 + Duration::from_millis(ms);
    assert!(!pressed_again(at(0)));
    assert!(pressed_again(at(1400)));
    assert!(!pressed_again(at(2000)), "the wait ended with the quit");
    assert!(!pressed_again(at(3600)), "too late: a first press again");
    assert!(pressed_again(at(3700)));
    HOOKS.take();
  }

  /// An unused request closes the window, a used one keeps it; a busy window is asked again after
  /// [RETRY] and closed then, unless it closed meanwhile.
  #[test]
  fn a_close_request_the_app_can_refuse() {
    two_windows();
    assert!(ask_close(1, |_, _| Some(false), post_later, |_| {}));
    assert!(!ask_close(1, |_, _| Some(true), post_later, |_| {}));

    BUSY.set(1);
    let close = |id| seen(format!("close {id}"));
    let send = |id, ev| send_busy(id, ev).map(|_| false);
    assert!(!ask_close(2, send, post_later, close));
    assert_eq!(run_posted(), [RETRY]);
    assert_eq!(SEEN.take(), ["2 CloseRequest", "2 CloseRequest", "close 2"]);

    BUSY.set(1);
    assert!(!ask_close(2, send, post_later, close));
    closed(2);
    run_posted();
    assert_eq!(SEEN.take(), ["2 CloseRequest"], "closed meanwhile: not asked again");
    HOOKS.take();
  }

  fn cmd(name: &str, token: Option<&str>) -> Message {
    Message { name: name.into(), token: token.map(Into::into), opened: Vec::new() }
  }
}
