// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app on AppKit: NSApplication with its menu bar ([bar]) and its delegate, the windows by id
//! (an NSWindow each, its content our [View] with its own runtime, its own delegate), the
//! activation policy that follows [Presence], and work posted for [crate::Proxy] ([super::queue]).
//!
//! The app ends one of two ways, its quit hook ([Main::on_quit]) running in both. [quit] stops
//! the loop and `run` returns. A quit asked by the system (the Dock's Quit, logout, Activity
//! Monitor, AppleScript `quit`) comes as `terminate:`, which never returns to `run`: it asks
//! `applicationShouldTerminate:`, which answers «later», and spins the run loop in the modal
//! panel mode, posted work included, until
//! `replyToApplicationShouldTerminate:`; a yes there ends the process. So the app's answer
//! ([Main::on_quit_request]), the hook and the windows' close run as posted work, then the
//! reply: at once, or when the app answers a quit it held ([quit], [cancel_quit]). SIGTERM (a
//! `kill`, launchd's `launchctl bootout`) quits as [quit] does while the loop runs ([term]).
//!
//! All of it is in a thread local of the main thread. No borrow of it is held while app code
//! runs (a callback, an app's `with`), so that code may open, close and front windows.

use std::any::TypeId;
use std::cell::{Cell, RefCell};
use std::time::Duration;

use dispatch2::MainThreadBound;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
  NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication,
  NSApplicationDelegate, NSApplicationTerminateReply, NSBackingStoreType, NSEvent,
  NSEventModifierFlags, NSEventType, NSFloatingWindowLevel, NSMenuItem, NSNormalWindowLevel,
  NSSystemColorsDidChangeNotification, NSWindow, NSWindowDelegate, NSWindowLevel,
  NSWindowStyleMask, NSWindowTitleVisibility, NSWorkspace,
  NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_foundation::{
  NSArray, NSDictionary, NSNotification, NSNotificationCenter, NSNumber, NSObject,
  NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, NSURL, NSUserDefaults, ns_string,
};

pub use super::alert::alert;
pub use super::app::{
  cancel_attention_request, is_main, post, request_attention, send, set_badge, set_icon,
  set_presence,
};
use super::view::View;
use super::{Pasteboard, activate, appearance, bar, mtm, overlay, panel, spell, term, titlebar};
use crate::app::{App, Clock, ColorScheme, Event, Runtime};
use crate::commands::{Bar, Commands};
use crate::geom::Rect;
use crate::open::Opened;
use crate::shell::{Anchor, AppInfo, Main, Presence, QuitReply};
use crate::window::{Control, WindowLevel, WindowState};
use crate::{Config, runloop, shell, tray};

struct Win {
  id: u64,
  window: Retained<NSWindow>,
  view: Retained<View>,
  _delegate: Retained<WindowDelegate>,
  /// Shown and not hidden since: it counts for the Dock. Never an overlay or a tray window.
  shown: bool,
  overlay: Option<Anchor>,
  /// A tray window's icon ([panel]).
  tray: Option<Rect>,
}

/// What a closed window leaves: let go after AppKit's call that closed it ([release]).
struct Gone {
  window: Retained<NSWindow>,
  _view: Retained<View>,
  _delegate: Retained<WindowDelegate>,
}

#[derive(Default)]
struct Shell {
  windows: Vec<Win>,
  /// Closed windows not yet let go.
  gone: Vec<Gone>,
  next: u64,
  /// [quit] ran: the loop ends, or does not start.
  quitting: bool,
  /// The system asked to quit (`applicationShouldTerminate:` answered «later») and the app's
  /// hook held it: the reply waits for [quit] or [cancel_quit].
  held: bool,
  /// The system asked to quit and the app let it: the process ends once the app has finished.
  terminating: bool,
  /// The app (its name for the menu bar, its version and credits for About) and its delegate,
  /// the menu bar's target, and whether the app set the bar ([set_commands]).
  info: Option<AppInfo>,
  delegate: Option<Retained<Delegate>>,
  commands: bool,
}

thread_local! {
  static SHELL: RefCell<Shell> = RefCell::default();
}

fn shell<R>(f: impl FnOnce(&mut Shell) -> R) -> R {
  SHELL.with_borrow_mut(f)
}

// MARK: The app

define_class!(
  // SAFETY: NSObject has no subclassing requirements; we implement only delegate methods.
  #[unsafe(super(NSObject))]
  #[thread_kind = MainThreadOnly]
  #[name = "NimboDelegate"]
  struct Delegate;

  unsafe impl NSObjectProtocol for Delegate {}

  unsafe impl NSApplicationDelegate for Delegate {
    /// `terminate:` (the Dock's Quit, logout, Activity Monitor, AppleScript): the app finishes
    /// from posted work, which AppKit keeps running while it waits for the answer, then
    /// answers yes and the process exits (see the module docs).
    #[unsafe(method(applicationShouldTerminate:))]
    fn should_terminate(&self, _app: &NSApplication) -> NSApplicationTerminateReply {
      // One under way or held already: it waits for that answer.
      if shell(|s| s.terminating || std::mem::replace(&mut s.held, true)) {
        return NSApplicationTerminateReply::TerminateLater;
      }

      defer(|| {
        if shell(|s| s.held) && shell::quit_requested() == QuitReply::Now {
          terminate();
        }
      });
      NSApplicationTerminateReply::TerminateLater
    }

    /// Windows close; the app quits only through [quit] (an example quits when its window
    /// closes: `examples/common/example.rs`).
    #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
    fn should_terminate_after_last(&self, _app: &NSApplication) -> bool {
      false
    }

    /// Opened again while it runs (the Dock icon, Finder, `open`): LaunchServices starts no
    /// second process but tells ([reopen]).
    #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
    fn should_handle_reopen(&self, _app: &NSApplication, _visible: bool) -> bool {
      reopen(defer)
    }

    /// Documents and links the app is opened with, at launch (during `finishLaunching`, after
    /// `start`) and while it runs: Finder's double click and "Open With", a drop on the Dock
    /// icon, `open`, a link of the app's scheme (AppKit's `kAEGetURL` comes here too). The app's
    /// hook runs from posted work ([crate::Main::on_open]).
    #[unsafe(method(application:openURLs:))]
    fn open_urls(&self, _app: &NSApplication, urls: &NSArray<NSURL>) {
      let items = urls.iter().filter_map(|u| opened(&u)).collect();
      defer(move || shell::opened_with(&mut Main::here(), items));
    }
  }

  impl Delegate {
    /// The accent colour (`NSSystemColorsDidChangeNotification`) or reduce motion
    /// (`NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification`) changed. Light and dark
    /// reach each view itself (`viewDidChangeEffectiveAppearance`).
    #[unsafe(method(appearanceChanged:))]
    fn appearance_changed(&self, _note: &NSNotification) {
      for view in views() {
        view.send(Event::Appearance(appearance()));
      }
    }

    /// The app menu's Quit, by its key (not its autorepeats, nor Return in the open menu) or
    /// otherwise: the app's answer, then [quit] ([shell::quit_chosen]).
    #[unsafe(method(quit:))]
    fn quit_item(&self, _sender: Option<&AnyObject>) {
      let ns_app = NSApplication::sharedApplication(mtm());
      // Its key equivalent holds ⌘; Return in the open menu doesn't.
      let by_key = |e: &NSEvent| {
        e.r#type() == NSEventType::KeyDown
          && e.modifierFlags().contains(NSEventModifierFlags::Command)
      };
      let event = ns_app.currentEvent().filter(|e| by_key(e));
      if event.as_ref().is_some_and(|e| e.isARepeat()) {
        return;
      }

      let on = ns_app.keyWindow().and_then(|w| id_of(&w));
      shell::quit_chosen(on, event.is_some());
    }

    /// The app menu's About ([show_about]).
    #[unsafe(method(about:))]
    fn about(&self, _sender: Option<&AnyObject>) {
      show_about();
    }

    /// An item of the app's own in the menu bar ([set_commands]), by its action's number.
    #[unsafe(method(chosen:))]
    fn chosen(&self, sender: Option<&AnyObject>) {
      if let Some(item) = sender.and_then(|s| s.downcast_ref::<NSMenuItem>()) {
        shell::chosen(item.tag() as usize);
      }
    }
  }
);

impl Delegate {
  fn new(mtm: MainThreadMarker) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(());
    unsafe { msg_send![super(this), init] }
  }
}

/// A file URL as its path (a file reference URL too), another as its string.
fn opened(url: &NSURL) -> Option<Opened> {
  if let Some(path) = url.filePathURL().and_then(|u| u.path()) {
    return Some(Opened::File(path.to_string().into()));
  }

  url.absoluteString().map(|s| Opened::Url(s.to_string()))
}

/// The answer to a reopen: the app's hook runs from `later` ([shell::reopened]), and AppKit goes
/// on with its own (yes), as a Mac app does: with no window on screen a minimized one comes back,
/// hook or not.
fn reopen(later: impl FnOnce(fn())) -> bool {
  later(shell::reopened);
  true
}

/// AppKit's About panel with the app's version and credits ([bar::about]).
pub fn show_about() {
  if let Some(info) = shell(|s| s.info) {
    // In front, as an alert: an accessory app's would open behind the app in front.
    activate(mtm());
    bar::about(mtm(), &info);
  }
}

/// The menu bar from `bar` for the app's name: the app's commands ([crate::Main::set_commands]),
/// which replace the standard bar set after `start`.
pub fn set_commands(bar: &dyn Fn(&str) -> Bar) {
  let set = shell(|s| {
    s.commands = true;
    Some((s.info?.name(), s.delegate.clone()?))
  });
  if let Some((name, delegate)) = set {
    let mtm = mtm();
    NSApplication::sharedApplication(mtm).setMainMenu(Some(&bar::menu(mtm, bar(name), &delegate)));
  }
}

/// Sets the app up, runs `start`, then the AppKit loop until [quit].
pub fn run(info: &AppInfo, start: impl FnOnce(&mut Main)) {
  // AppKit's AutoFill heuristics off before any text input: a nimbo field is never a login,
  // address or one-time-code form, and with them on macOS starts an "AutoFill (<app>)" helper
  // process once a field takes focus. The keys are undocumented:
  // `NSAutoFillHeuristicControllerEnabled` (found in AppKit by Ghostty, ghostty-org/ghostty#8625,
  // 2025-09-14; Zed and Chromium set it too) and `NSAutoFillHeuristicsEnabled`, reportedly the
  // one macOS 27 reads (kstackhq/kstack#510). Registered, not written: a value the person set
  // wins.
  let no = NSNumber::new_bool(false);
  let keys =
    [ns_string!("NSAutoFillHeuristicControllerEnabled"), ns_string!("NSAutoFillHeuristicsEnabled")];
  let defaults =
    NSDictionary::<NSString, AnyObject>::from_slices(&keys, &[no.as_ref(), no.as_ref()]);
  // SAFETY: strings to numbers, property list values as the registration domain takes them.
  unsafe { NSUserDefaults::standardUserDefaults().registerDefaults(&defaults) };

  let mtm = mtm();
  let ns_app = NSApplication::sharedApplication(mtm);
  let delegate = Delegate::new(mtm);
  ns_app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));

  let center = NSNotificationCenter::defaultCenter();
  let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
  // SAFETY: the delegate lives until the app ends and has the selector, taking a notification;
  // two names AppKit exports.
  unsafe {
    let sel = sel!(appearanceChanged:);
    let display = NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification;
    center.addObserver_selector_name_object(
      &delegate,
      sel,
      Some(NSSystemColorsDidChangeNotification),
      None,
    );
    workspace.addObserver_selector_name_object(&delegate, sel, Some(display), None);
  };

  let name = info.name;
  shell(|s| *s = Shell { info: Some(*info), delegate: Some(delegate.clone()), ..Shell::default() });
  super::app::set_presence(info.get_presence());
  if info.get_presence() == Presence::Regular {
    activate(mtm);
  }

  term::catch_term();
  start(&mut Main::here());
  // After `start`: in the language it chose, from the translations its windows gave.
  if !shell(|s| s.commands) {
    let (standard, _) = Commands::<()>::new().bar(name);
    ns_app.setMainMenu(Some(&bar::menu(mtm, standard, &delegate)));
  }

  if !shell(|s| s.quitting) {
    ns_app.run();
  }

  term::let_term();
  // Posted work isn't run once the loop ends: the closed windows go now.
  shell::finish(close);
  release();
  // SAFETY: the observer is the delegate, added above.
  unsafe {
    center.removeObserver(&delegate);
    workspace.removeObserver(&delegate);
  }
  ns_app.setDelegate(None);
  SHELL.take();
}

/// An overlay is a non-activating panel: showing it, or a click on it, never takes the keys from
/// the key window.
pub fn overlay_takes_focus() -> bool {
  false
}

/// A window kept above the others ([crate::WindowLevel::Floating]): `NSWindow.level`.
pub fn floating() -> Result<(), String> {
  Ok(())
}

/// Ends the loop after the event in progress (`stop:` takes effect after the next event: one
/// that does nothing is posted).
pub fn quit() {
  if shell(|s| s.held) {
    return defer(terminate);
  }

  let mtm = mtm();
  shell(|s| s.quitting = true);
  let ns_app = NSApplication::sharedApplication(mtm);
  // Posted work runs in an app-modal alert's loop too: `stop:` ends that loop, not the app's,
  // which is stopped again a moment later, once the alert has closed (a menu held over it keeps
  // its loop going until then).
  if ns_app.modalWindow().is_some() {
    runloop::after(Duration::from_millis(16), quit);
  }

  ns_app.stop(None);
  let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(
    NSEventType::ApplicationDefined,
    NSPoint::ZERO,
    NSEventModifierFlags::empty(),
    0.0,
    0,
    None,
    0,
    0,
    0,
  );
  if let Some(event) = event {
    ns_app.postEvent_atStart(&event, false);
  }
}

pub fn terminating() -> bool {
  shell(|s| s.terminating) || term::ends()
}

/// The app's loop is asked to end ([quit]).
pub(super) fn quitting() -> bool {
  shell(|s| s.quitting)
}

/// The system's quit goes on: the app finishes, then AppKit hears yes and the process exits.
fn terminate() {
  if !shell(|s| std::mem::replace(&mut s.held, false)) {
    return;
  }

  shell(|s| s.terminating = true);
  term::let_term();
  shell::finish(close);
  release();
  NSApplication::sharedApplication(mtm()).replyToApplicationShouldTerminate(true);
}

/// A quit the app held: AppKit hears no, and a logout that waited says the app cancelled it.
pub fn cancel_quit() {
  if shell(|s| std::mem::replace(&mut s.held, false)) {
    NSApplication::sharedApplication(mtm()).replyToApplicationShouldTerminate(false);
  }
}

/// AppKit asks at every quit (`terminate:`): nothing to set up.
pub fn ask_at_session_end() {}

/// The app's light or dark ([crate::Main::set_color_scheme]): `NSApp.appearance`, Aqua, Dark Aqua
/// or nil (System Settings'), which everything AppKit draws for the app inherits; each view hears
/// it in `viewDidChangeEffectiveAppearance` and here again (the runtime drops repeats).
pub fn set_color_scheme(scheme: Option<ColorScheme>) {
  let named =
    |dark: bool| unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
  let look = scheme.and_then(|s| NSAppearance::appearanceNamed(named(s.is_dark())));
  NSApplication::sharedApplication(mtm()).setAppearance(look.as_deref());
  super::tray::follow_app();
  for view in views() {
    view.send(Event::Appearance(appearance()));
  }
}

/// A window is shown: the app is in the Dock ([super::app::sync_presence]).
pub(super) fn any_shown() -> bool {
  shell(|s| s.windows.iter().any(|w| w.shown))
}

/// Runs `f` on the main thread, after what AppKit is doing now ([post]).
fn defer(f: impl FnOnce() + 'static) {
  let f = MainThreadBound::new(f, mtm());
  post(
    Duration::ZERO,
    Box::new(move || {
      // SAFETY: posted work runs on the main thread.
      let mtm = unsafe { MainThreadMarker::new_unchecked() };
      f.into_inner(mtm)();
    }),
  );
}

// MARK: Windows

#[derive(Default)]
struct WindowIvars {
  id: Cell<u64>,
}

define_class!(
  // SAFETY: NSObject has no subclassing requirements; we implement only delegate methods.
  #[unsafe(super(NSObject))]
  #[thread_kind = MainThreadOnly]
  #[name = "NimboWindowDelegate"]
  #[ivars = WindowIvars]
  struct WindowDelegate;

  unsafe impl NSObjectProtocol for WindowDelegate {}

  unsafe impl NSWindowDelegate for WindowDelegate {
    #[unsafe(method(windowDidBecomeKey:))]
    fn did_become_key(&self, _note: &NSNotification) {
      if let Some(view) = view(self.ivars().id.get()) {
        view.focus(true);
      }
    }

    /// A tray window closes as it loses the keys, once AppKit is done.
    #[unsafe(method(windowDidResignKey:))]
    fn did_resign_key(&self, _note: &NSNotification) {
      let id = self.ivars().id.get();
      if let Some(view) = view(id) {
        view.focus(false);
      }

      if shell(|s| s.windows.iter().any(|w| w.id == id && w.tray.is_some())) {
        tray::window::dismissed(id);
        defer(move || close(id));
      }
    }

    #[unsafe(method(windowDidChangeOcclusionState:))]
    fn did_change_occlusion(&self, _note: &NSNotification) {
      if let Some(view) = view(self.ivars().id.get()) {
        view.occlusion_changed();
      }
    }

    #[unsafe(method(windowDidChangeScreen:))]
    fn did_change_screen(&self, _note: &NSNotification) {
      if let Some(view) = view(self.ivars().id.get()) {
        view.screen_changed();
      }
    }

    /// A toolbar hides before full screen, where AppKit would show it over the content
    /// ([titlebar]); after, or when full screen failed, the next frame shows it again.
    #[unsafe(method(windowWillEnterFullScreen:))]
    fn will_enter_full_screen(&self, _note: &NSNotification) {
      if let Some(window) = window(self.ivars().id.get()) {
        titlebar::sync(&window, false);
      }
    }

    #[unsafe(method(windowDidExitFullScreen:))]
    fn did_exit_full_screen(&self, _note: &NSNotification) {
      self.wake();
      self.changed();
    }

    #[unsafe(method(windowDidEnterFullScreen:))]
    fn did_enter_full_screen(&self, _note: &NSNotification) {
      self.changed();
    }

    #[unsafe(method(windowDidMove:))]
    fn did_move(&self, _note: &NSNotification) {
      self.changed();
    }

    #[unsafe(method(windowDidResize:))]
    fn did_resize(&self, _note: &NSNotification) {
      self.changed();
    }

    #[unsafe(method(windowDidMiniaturize:))]
    fn did_miniaturize(&self, _note: &NSNotification) {
      self.changed();
    }

    #[unsafe(method(windowDidDeminiaturize:))]
    fn did_deminiaturize(&self, _note: &NSNotification) {
      self.changed();
    }

    #[unsafe(method(windowDidFailToEnterFullScreen:))]
    fn did_fail_to_enter_full_screen(&self, _note: &NSNotification) {
      self.wake();
    }

    /// The close button, Cmd-W, the Window menu's Close (`performClose:`): the app may keep
    /// the window ([shell::close_requested]).
    #[unsafe(method(windowShouldClose:))]
    fn should_close(&self, _sender: &NSWindow) -> bool {
      shell::close_requested(self.ivars().id.get())
    }

    #[unsafe(method(windowWillClose:))]
    fn will_close(&self, _note: &NSNotification) {
      closed(self.ivars().id.get());
    }
  }

  impl WindowDelegate {
    /// AppKit moved the traffic lights ([titlebar::watch]), maybe after the last frame: the
    /// next one reads them.
    #[unsafe(method(buttonsMoved:))]
    fn buttons_moved(&self, _note: &NSNotification) {
      self.wake();
    }
  }
);

impl WindowDelegate {
  fn new(mtm: MainThreadMarker, id: u64) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(WindowIvars { id: Cell::new(id) });
    unsafe { msg_send![super(this), init] }
  }

  /// A frame for the window: its title bar is read again and the toolbar shown or hidden
  /// ([titlebar]).
  fn wake(&self) {
    if let Some(view) = view(self.ivars().id.get()) {
      view.wake();
    }
  }

  /// The window's state changed: the app hears of it ([crate::Event::Window]).
  fn changed(&self) {
    if let Some(view) = view(self.ivars().id.get()) {
      view.window_changed();
    }
  }
}

pub(super) fn view(id: u64) -> Option<Retained<View>> {
  shell(|s| s.windows.iter().find(|w| w.id == id).map(|w| w.view.clone()))
}

/// The id of `window`, one of the shell's.
pub(super) fn id_of(window: &NSWindow) -> Option<u64> {
  shell(|s| s.windows.iter().find(|w| &*w.window == window).map(|w| w.id))
}

fn window(id: u64) -> Option<Retained<NSWindow>> {
  shell(|s| s.windows.iter().find(|w| w.id == id).map(|w| w.window.clone()))
}

fn views() -> Vec<Retained<View>> {
  shell(|s| s.windows.iter().map(|w| w.view.clone()).collect())
}

/// Opens a window running `app` (an app of type `ty`), in front unless `cfg.hidden`.
pub fn open(cfg: &Config, app: Box<dyn App>, ty: TypeId) -> u64 {
  let mtm = mtm();
  let size = NSSize::new(cfg.size.w as f64, cfg.size.h as f64);
  let frame = NSRect::new(NSPoint::new(0.0, 0.0), size);
  let window = match (cfg.overlay, cfg.tray) {
    (Some(_), _) => overlay::panel(mtm, frame, cfg.hit_testing),
    (None, Some(icon)) => panel::panel(mtm, frame, icon),
    (None, None) => {
      let mut style =
        NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable;
      style.set(NSWindowStyleMask::Resizable, cfg.resizable);
      style.set(NSWindowStyleMask::FullSizeContentView, cfg.unified);

      let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
          NSWindow::alloc(mtm),
          frame,
          style,
          NSBackingStoreType::Buffered,
          false,
        )
      };
      window.setLevel(level(cfg.level));
      window
    }
  };
  // SAFETY: the shell keeps the window until it closes.
  unsafe { window.setReleasedWhenClosed(false) };
  window.setTitle(&NSString::from_str(cfg.title));
  // A unified window draws its title bar: AppKit's turns clear, its title hidden.
  window.setTitlebarAppearsTransparent(cfg.unified);
  window.setTitleVisibility(NSWindowTitleVisibility(cfg.unified as _));

  let min = cfg.min();
  window.setContentMinSize(NSSize::new(min.w as f64, min.h as f64));
  if let Some(max) = cfg.max() {
    window.setContentMaxSize(NSSize::new(max.w as f64, max.h as f64));
  }

  let scale = window.backingScaleFactor() as f32;
  let mut rt = Runtime::new(app, cfg.size, scale, Clock::real(), Box::new(Pasteboard));
  rt.event(Event::Appearance(appearance()));
  rt.set_native_menus(true);
  rt.set_spell_checker(spell::checker);
  let view = View::new(mtm, frame, rt, cfg.overlay, cfg.hit_testing);
  window.setContentView(Some(&view));
  if cfg.tray.is_some() {
    panel::round(&view);
  }

  // The title bar over the content, read again before each frame.
  if cfg.unified {
    let bar = titlebar::read(&view, &window);
    view.try_runtime(|rt| rt.set_titlebar(Some(bar)));
  }

  let id = shell(|s| {
    s.next += 1;
    s.next
  });
  let delegate = WindowDelegate::new(mtm, id);
  window.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
  if cfg.unified {
    titlebar::watch(&window, &delegate, sel!(buttonsMoved:));
  }

  view.prepare();
  window.center();
  view.window_changed();
  window.makeFirstResponder(Some(&view));
  let (shown, overlay, tray) = (false, cfg.overlay, cfg.tray);
  let win = Win { id, window, view, _delegate: delegate, shown, overlay, tray };
  shell(|s| s.windows.push(win));
  shell::opened(id, ty);
  if cfg.tray.is_some() {
    tray::window::opened(id);
  }

  if !cfg.hidden {
    front(id);
  }

  id
}

pub fn front(id: u64) {
  let mtm = mtm();
  let Some((window, overlay, tray)) = shell(|s| {
    let w = s.windows.iter_mut().find(|w| w.id == id)?;
    w.shown = w.overlay.is_none() && w.tray.is_none();
    Some((w.window.clone(), w.overlay, w.tray))
  }) else {
    return;
  };
  if let Some(anchor) = overlay {
    return overlay::show(&window, anchor);
  }

  if tray.is_some() {
    return panel::show(&window);
  }

  super::app::sync_presence();
  if window.isMiniaturized() {
    window.deminiaturize(None);
  }

  window.makeKeyAndOrderFront(None);
  activate(mtm);
}

/// Orders the window out; the Dock follows.
pub fn hide(id: u64) {
  let Some(window) = shell(|s| {
    let w = s.windows.iter_mut().find(|w| w.id == id)?;
    w.shown = false;
    Some(w.window.clone())
  }) else {
    return;
  };
  window.orderOut(None);
  super::app::sync_presence();
}

pub fn close(id: u64) {
  let Some(window) = shell(|s| s.windows.iter().find(|w| w.id == id).map(|w| w.window.clone()))
  else {
    return;
  };
  // `windowWillClose:` only comes for a window on screen: the shell lets it go itself.
  closed(id);
  window.close();
}

/// Window `id` closes: its runtime stops and goes (after AppKit's call in progress: [release]),
/// the Dock follows, then its close callback runs.
fn closed(id: u64) {
  let Some(win) = shell(|s| {
    let i = s.windows.iter().position(|w| w.id == id)?;
    Some(s.windows.remove(i))
  }) else {
    return;
  };

  let on_close = shell::closed(id);
  win.view.close();
  win.window.setDelegate(None);
  // SAFETY: the delegate is the observer `titlebar::watch` added, if any.
  unsafe { NSNotificationCenter::defaultCenter().removeObserver(&win._delegate) };
  let Win { window, view, _delegate, .. } = win;
  shell(|s| s.gone.push(Gone { window, _view: view, _delegate }));
  defer(release);
  super::app::sync_presence();
  if let Some(f) = on_close {
    f(&mut Main::here());
  }
}

/// Runs `f` on window `id`'s app if it is not busy, then redraws the window.
pub fn with_app(id: u64, f: &mut dyn FnMut(&mut dyn App)) -> bool {
  let Some(view) = view(id) else { return false };
  view.try_runtime(|rt| f(&mut *rt.app)).is_some()
}

/// Asks window `id` for `c` as its app would ([Runtime::control]), done at once; while its
/// runtime is busy up the stack, tried again a moment later from the main queue.
pub fn control(id: u64, c: Control) {
  let Some(view) = view(id) else { return };
  let mut c = Some(c);
  view.try_runtime(|rt| c.take().map(|c| rt.control(c)));
  match c {
    Some(c) => post(Duration::from_millis(16), Box::new(move || control(id, c))),
    None => view.apply_asks(),
  }
}

/// Window `id` as the OS last told its app ([crate::WindowControl::state]); `None` while it is
/// busy up the stack or gone.
pub fn state(id: u64) -> Option<WindowState> {
  view(id)?.with_ui(|ui| ui.window.state)
}

/// AppKit's level of a window at `l` ([crate::Config::window_level]).
pub(super) fn level(l: WindowLevel) -> NSWindowLevel {
  match l {
    WindowLevel::Floating => NSFloatingWindowLevel,
    _ => NSNormalWindowLevel,
  }
}

/// Lets go of the closed windows, their views and runtimes (the apps drop): from the main queue
/// after AppKit's call that closed them, or as the app ends, whichever comes first.
fn release() {
  for gone in shell(|s| std::mem::take(&mut s.gone)) {
    gone.window.setContentView(None);
    drop(gone);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A Dock click with no hook set still lets AppKit bring a minimized window back; the hook, set
  /// or not, runs later.
  #[test]
  fn reopen_lets_appkit_restore() {
    let mut hook = None;
    assert!(reopen(|f| hook = Some(f)));
    assert_eq!(hook.map(|f| f as usize), Some(shell::reopened as fn() as usize));
  }
}
