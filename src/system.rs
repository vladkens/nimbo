// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Changes in the system an app may show, on one channel: the kinds an app watches
//! ([Main::watch]), told by the OS from any thread, coalesced per kind and delivered on the main
//! thread to the app's hook, then to every open window as [Event::System].
//!
//! A change says what to read again (the audio devices through the app's audio library,
//! [crate::hardware::transport], [crate::hardware::lid_closed], [screen_locked], [online]), not
//! the new value; a device's can come when nothing the app shows changed (an output came, a
//! monitor source), so it is read again, never trusted to differ. A burst of one kind (a headset
//! connecting) comes as one change, 250 ms after its last notice or 1 s after its first; kinds due
//! together come one by one, in [Change]'s order. The screen's lock and the network come only when
//! their state differs from the one delivered last: a burst that ends where it began (a cable out
//! and back) gives none. Sleep and wake are moments, not states: each comes at once, once per
//! sleep, on the main thread before the OS goes on where it waits. The OS's light or dark look is
//! not here: it is a value the runtime keeps itself ([Event::Appearance]).
//!
//! An app with a tray and windows: the hook updates what lives outside the windows (the tray's
//! menu, a model the windows read), then each window's [App::event] reads its own data again on
//! the kinds it shows and returns true to redraw. A window busy up the stack (a nested loop: a
//! dialog, a paste waiting) gets the event once it is free; nothing is dropped.
//!
//! ```no_run
//! use nimbo::system::Change;
//! use nimbo::{App, AppInfo, Cx, Event, Presence};
//!
//! struct Recorder {
//!   lid: Option<bool>,
//! }
//!
//! impl App for Recorder {
//!   fn event(&mut self, _cx: &mut Cx, ev: &Event) -> bool {
//!     match ev {
//!       Event::System(Change::Lid) => {
//!         self.lid = nimbo::hardware::lid_closed();
//!         true
//!       }
//!       // The devices read again (cpal…).
//!       Event::System(Change::AudioInputs | Change::DefaultInput) => true,
//!       _ => false,
//!     }
//!   }
//! }
//!
//! const INFO: AppInfo = AppInfo::new("com.example.rec", "Rec").presence(Presence::Accessory);
//! nimbo::app(INFO, |main| {
//!   let kinds = [Change::AudioInputs, Change::DefaultInput, Change::Lid];
//!   // The tray's menu built again here; the windows hear it after.
//!   if let Err(e) = main.watch(&kinds, |_main, change| eprintln!("changed: {change:?}")) {
//!     eprintln!("system: {e}");
//!   }
//! });
//! ```
//!
//! | | audio inputs, default input | lid | input source |
//! |---|---|---|---|
//! | macOS | CoreAudio's property listeners on the system object | IOPMrootDomain's clamshell message | TIS's distributed notifications |
//! | Windows | `IMMNotificationClient` | `GUID_LIDSWITCH_STATE_CHANGE` | a poll of the layout |
//! | Linux | PulseAudio's subscription (PipeWire through `pipewire-pulse`) | UPower's `LidIsClosed` | GNOME's GSettings, Plasma's D-Bus |
//!
//! | | sleep, wake | screen lock | network |
//! |---|---|---|---|
//! | macOS | `NSWorkspace`'s `willSleep`, `didWake` | `com.apple.screenIsLocked`, `NSWorkspace`'s session resigned; `CGSessionCopyCurrentDictionary` | `NWPathMonitor` |
//! | Windows | `WM_POWERBROADCAST`'s `PBT_APMSUSPEND`, `PBT_APMRESUME*` | `WTSRegisterSessionNotification`; `WTSSessionInfoEx` | `INetworkListManagerEvents` |
//! | Linux | logind's `PrepareForSleep`, a delay inhibitor held | logind's `LockedHint`, else the screensaver's `ActiveChanged` | GIO's `GNetworkMonitor` (netlink, NetworkManager or the portal) |
//!
//! The displays ([displays]): macOS `NSApplicationDidChangeScreenParametersNotification`, Windows
//! `WM_DISPLAYCHANGE` and `WM_SETTINGCHANGE` of the work area, Linux GdkScreen's
//! `monitors-changed` and `size-changed`.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::diag::say;
use crate::geom::Rect;
use crate::platform::hardware as imp;
#[cfg(doc)]
use crate::{App, Event, Main};
use crate::{platform, runloop};

/// A kind of change in the system: what to read again, or a moment (sleep, wake). More kinds may
/// come, so a `match` on it keeps a `_` arm.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Change {
  /// An audio input came or went (a microphone plugged, a Bluetooth headset connected); outputs
  /// may tell too.
  AudioInputs,
  /// The system's default audio input changed.
  DefaultInput,
  /// The laptop's lid opened or closed ([crate::hardware::lid_closed]).
  Lid,
  /// The keyboard input source in use changed, or the ones the user can switch to
  /// ([crate::input_source]).
  InputSource,
  /// The system is going to sleep: told at once, the app's hook and windows run before the OS
  /// goes on where it waits (Windows about 2 s; Linux while logind's delay lasts, 5 s by default;
  /// macOS doesn't wait, the app may run on after the notice or only once awake). [Change::Wake]
  /// follows, once.
  Sleep,
  /// The system woke from sleep, once after each [Change::Sleep].
  Wake,
  /// The screen locked or unlocked, or the session went to another user and back
  /// ([screen_locked]).
  ScreenLock,
  /// The network went down or came back ([online]).
  Network,
  /// A display came or went, or was rearranged, resized or rescaled, or its visible frame
  /// changed (the Dock or the taskbar moved) ([displays]).
  Displays,
}

/// A state the OS tells, kept to notice only when it flips.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
  /// Going to sleep, or awake: [Change::Sleep] or [Change::Wake].
  Asleep,
  /// [Change::ScreenLock].
  Locked,
  /// [Change::Network].
  Online,
}

impl State {
  /// The kind whose bit keeps the state.
  fn kind(self) -> Change {
    match self {
      State::Asleep => Change::Sleep,
      State::Locked => Change::ScreenLock,
      State::Online => Change::Network,
    }
  }
}

const KINDS: usize = Change::ALL.len();

impl Change {
  /// Every kind, in the enum's order: a new kind goes here too.
  const ALL: &[Change] = &[
    Change::AudioInputs,
    Change::DefaultInput,
    Change::Lid,
    Change::InputSource,
    Change::Sleep,
    Change::Wake,
    Change::ScreenLock,
    Change::Network,
    Change::Displays,
  ];

  fn bit(self) -> u32 {
    1 << self as u32
  }

  /// A moment, delivered at once: never coalesced with a later notice.
  fn at_once(self) -> bool {
    matches!(self, Change::Sleep | Change::Wake)
  }

  /// A state delivered only when it differs from the one delivered last.
  fn stateful(self) -> bool {
    matches!(self, Change::ScreenLock | Change::Network)
  }

  fn settle(self) -> Duration {
    if self.at_once() { Duration::ZERO } else { SETTLE }
  }
}

/// A burst ends when its kind is quiet this long…
const SETTLE: Duration = Duration::from_millis(250);
/// …or this long after it began.
const CAP: Duration = Duration::from_secs(1);

/// Whether a burst that began at `first` and was last told at `last` is delivered at `now`
/// (nanoseconds) when its kind settles after `settle`, else how long it waits.
fn due(first: u64, last: u64, now: u64, settle: Duration) -> Result<(), Duration> {
  let at = (last + settle.as_nanos() as u64).min(first + CAP.as_nanos() as u64);
  match now >= at {
    true => Ok(()),
    false => Err(Duration::from_nanos(at - now)),
  }
}

/// The kinds watched and those told, with each kind's burst, all atomics: the OS tells from its
/// own threads, which must never wait (Windows' audio callbacks). One instance runs the app
/// ([WATCHER]); tests make their own.
pub(crate) struct Watcher {
  watched: AtomicU32,
  pending: AtomicU32,
  /// Each [State] as last told, on its kind's bit, and as last delivered (stateful kinds).
  told: AtomicU32,
  shown: AtomicU32,
  /// A job to deliver them is posted.
  scheduled: AtomicBool,
  first: [AtomicU64; KINDS],
  last: [AtomicU64; KINDS],
}

impl Watcher {
  pub(crate) const fn new() -> Self {
    Self {
      watched: AtomicU32::new(0),
      pending: AtomicU32::new(0),
      told: AtomicU32::new(0),
      shown: AtomicU32::new(0),
      scheduled: AtomicBool::new(false),
      first: [const { AtomicU64::new(0) }; KINDS],
      last: [const { AtomicU64::new(0) }; KINDS],
    }
  }

  /// `kind` was told at `now`: true when the caller posts a job to deliver it. An unwatched
  /// kind is ignored. A burst's first notice stores its start after its bit is set, so a job
  /// between the two reads the last burst's start and delivers early: never late, never lost.
  pub(crate) fn notice(&self, kind: Change, now: u64) -> bool {
    let (bit, i) = (kind.bit(), kind as usize);
    if self.watched.load(Ordering::Acquire) & bit == 0 {
      return false;
    }

    self.last[i].store(now, Ordering::Release);
    if self.pending.fetch_or(bit, Ordering::AcqRel) & bit != 0 {
      return false;
    }

    self.first[i].store(now, Ordering::Release);
    !self.scheduled.swap(true, Ordering::AcqRel)
  }

  /// `state` is `on` now: the kind to notice when it flipped (from what [Watcher::keep] or the
  /// last tell set), else `None`. Asleep's flips are [Change::Sleep] and [Change::Wake].
  fn flip(&self, state: State, on: bool) -> Option<Change> {
    let bit = state.kind().bit();
    let was = match on {
      true => self.told.fetch_or(bit, Ordering::AcqRel),
      false => self.told.fetch_and(!bit, Ordering::AcqRel),
    };

    if (was & bit != 0) == on {
      return None;
    }

    Some(match (state, on) {
      (State::Asleep, false) => Change::Wake,
      _ => state.kind(),
    })
  }

  /// `state` is `on` as watching starts: told and delivered, so only a flip from it comes.
  fn keep(&self, state: State, on: bool) {
    let bit = state.kind().bit();
    for v in [&self.told, &self.shown] {
      match on {
        true => v.fetch_or(bit, Ordering::AcqRel),
        false => v.fetch_and(!bit, Ordering::AcqRel),
      };
    }
  }

  /// Whether a due `kind` is delivered: a stateful one only when its state differs from the one
  /// delivered last, which it becomes (on the main thread alone).
  fn shows(&self, kind: Change) -> bool {
    let bit = kind.bit();
    if !kind.stateful() {
      return true;
    }

    let differs = (self.told.load(Ordering::Acquire) ^ self.shown.load(Ordering::Acquire)) & bit;
    self.shown.fetch_xor(differs, Ordering::AcqRel);
    differs != 0
  }

  /// The job at `now`: the kinds due, in order, their bits cleared first (a notice during their
  /// delivery starts a new burst), and how long until the next job when the caller posts one.
  /// `scheduled` is cleared by a read-modify-write, as [Watcher::notice] sets it: the two are
  /// ordered on it, so either this job reads the bit that notice set before, or notice reads
  /// `scheduled` clear and posts a job of its own. A plain store here could let both read old
  /// values (store buffering), leaving a bit with no job to deliver it.
  pub(crate) fn take(&self, now: u64) -> (Vec<Change>, Option<Duration>) {
    self.scheduled.swap(false, Ordering::AcqRel);
    let pending = self.pending.load(Ordering::Acquire);
    let (mut ready, mut wait) = (Vec::new(), None::<Duration>);
    for kind in Change::ALL.iter().copied().filter(|k| pending & k.bit() != 0) {
      let i = kind as usize;
      let (first, last) =
        (self.first[i].load(Ordering::Acquire), self.last[i].load(Ordering::Acquire));
      match due(first, last, now, kind.settle()) {
        Ok(()) => {
          self.pending.fetch_and(!kind.bit(), Ordering::AcqRel);
          if self.shows(kind) {
            ready.push(kind);
          }
        }
        Err(d) => wait = Some(wait.map_or(d, |w| w.min(d))),
      }
    }

    // A notice since may have posted one already.
    let wait = wait.filter(|_| !self.scheduled.swap(true, Ordering::AcqRel));
    (ready, wait)
  }

  /// Starts telling `kind`, nothing pending of it from before.
  fn watch(&self, kind: Change) {
    self.pending.fetch_and(!kind.bit(), Ordering::AcqRel);
    self.watched.fetch_or(kind.bit(), Ordering::AcqRel);
  }

  fn unwatch(&self, kind: Change) {
    self.watched.fetch_and(!kind.bit(), Ordering::AcqRel);
    self.pending.fetch_and(!kind.bit(), Ordering::AcqRel);
  }

  fn watching(&self, kind: Change) -> bool {
    self.watched.load(Ordering::Acquire) & kind.bit() != 0
  }
}

static WATCHER: Watcher = Watcher::new();
/// Where a change goes on the main thread: the shell's delivery to its hook and windows.
static DELIVER: OnceLock<fn(Change)> = OnceLock::new();
static EPOCH: OnceLock<Instant> = OnceLock::new();
/// Each notice logged at debug (`NIMBO_TRACE`), and whether it came on the main thread: for
/// checks, not for apps (it takes stderr's or the logger's lock, which the OS's callbacks
/// shouldn't).
static TRACE: AtomicBool = AtomicBool::new(false);

/// Nanoseconds since the first watch.
fn now() -> u64 {
  EPOCH.get().map_or(0, |e| e.elapsed().as_nanos() as u64)
}

/// The OS told `kind`, from any thread: atomics and, once a burst, a post to the main thread. A
/// moment ([Change::Sleep], [Change::Wake]) is delivered at once: right here on the main thread,
/// where the OS waits for its callback to return, else posted with no delay.
pub(crate) fn notice(kind: Change) {
  let main = platform::shell::is_main();
  if TRACE.load(Ordering::Relaxed) && WATCHER.watching(kind) {
    say!(Debug, "system raw {kind:?}{}", if main { " (main thread)" } else { "" });
  }

  let post = WATCHER.notice(kind, now());
  match kind.at_once() && WATCHER.watching(kind) {
    true if main => job(),
    true => runloop::after(Duration::ZERO, job),
    false if post => runloop::after(SETTLE, job),
    false => {}
  }
}

/// The OS told that `state` is `on`, from any thread: its kind noticed when it flipped, as the OS
/// tells some twice (macOS a lock as the screen's and the session's, Windows a wake for the
/// system and for the user).
pub(crate) fn told(state: State, on: bool) {
  if let Some(kind) = WATCHER.flip(state, on) {
    notice(kind);
  }
}

/// Whether the OS last told `state` on, for tests of what tells it.
#[cfg(test)]
pub(crate) fn is(state: State) -> bool {
  WATCHER.told.load(Ordering::Acquire) & state.kind().bit() != 0
}

/// Delivers the kinds due, then posts itself again for the rest.
fn job() {
  let (ready, wait) = WATCHER.take(now());
  if let Some(wait) = wait {
    runloop::after(wait, job);
  }

  let Some(deliver) = DELIVER.get() else { return };
  for kind in ready {
    if TRACE.load(Ordering::Relaxed) {
      say!(Debug, "system delivered {kind:?}");
    }

    deliver(kind);
  }
}

/// Whether the screen is locked now, or the session is another user's (fast user switching):
/// macOS `CGSessionCopyCurrentDictionary`'s lock and console, Windows the session's
/// `WTSSessionInfoEx`, Linux logind's `LockedHint` of the graphical session (false without
/// logind). From any thread; [Change::ScreenLock] tells its changes.
pub fn screen_locked() -> bool {
  imp::screen_locked()
}

/// Whether the system has a network with a route out now, as Electron's `net.isOnline`: false is
/// sure, true is no promise that a server answers (a captive portal, a firewall). macOS
/// `NWPathMonitor`'s path satisfied (its first answer waited for, a few milliseconds); Windows the
/// Network List Manager's connectivity beyond its own subnet; Linux GIO's `GNetworkMonitor`, a
/// default route. From any thread; [Change::Network] tells its changes.
pub fn online() -> bool {
  imp::online()
}

/// A display as the OS lays it out ([displays]), as AppKit's `NSScreen`; `Default` for a test's
/// own, its fields set one by one.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Display {
  /// As the OS names it: `DELL U2720Q`, `Built-in Retina Display`.
  pub name: String,
  /// In points from the primary display's top-left corner, y down, as
  /// [crate::WindowState::position] has a window's place.
  pub frame: Rect,
  /// The frame less the menu bar, the Dock, the taskbar and the panels: where windows go.
  pub visible_frame: Rect,
  /// Pixels per point.
  pub scale: f32,
}

/// The displays now, the primary first (its frame's corner at 0, 0), as AppKit's
/// `NSScreen.screens`; [Change::Displays] tells their changes. On the main thread while the app
/// runs, empty elsewhere. Windows gives each monitor's rects in pixels over its own scale, as a
/// window's place on it is told, so monitors of different scales may leave a gap or overlap;
/// Linux's frames are X11's root window's, whose corner the primary may not be at, its scale
/// GTK 3's whole number times the desktop's text scale, and Wayland tells no primary (GDK's
/// first comes first) nor panels, so the visible frame is the frame.
pub fn displays() -> Vec<Display> {
  match platform::shell::is_main() {
    true => imp::displays(),
    false => Vec::new(),
  }
}

/// Watches each of `kinds` not watched yet, on the main thread; `Err` names those the OS
/// refused, the rest watched.
pub(crate) fn watch(kinds: &[Change], deliver: fn(Change)) -> Result<(), String> {
  DELIVER.get_or_init(|| deliver);
  EPOCH.get_or_init(Instant::now);
  TRACE.store(std::env::var_os("NIMBO_TRACE").is_some(), Ordering::Relaxed);
  let mut errors = Vec::new();
  for &kind in kinds.iter().filter(|k| !WATCHER.watching(**k)) {
    // The state as it is, which only a flip from comes as a change.
    match kind {
      Change::Sleep | Change::Wake
        if !WATCHER.watching(Change::Sleep) && !WATCHER.watching(Change::Wake) =>
      {
        WATCHER.keep(State::Asleep, false)
      }
      Change::ScreenLock => WATCHER.keep(State::Locked, imp::screen_locked()),
      Change::Network => WATCHER.keep(State::Online, imp::online()),
      _ => {}
    }

    // Watched first: the OS may tell as it registers.
    WATCHER.watch(kind);
    let at = Instant::now();
    if let Err(e) = imp::watch(kind) {
      WATCHER.unwatch(kind);
      errors.push(format!("{kind:?}: {e}"));
    }

    if TRACE.load(Ordering::Relaxed) {
      say!(Debug, "system watch {kind:?} in {:.1} ms", at.elapsed().as_secs_f64() * 1e3);
    }
  }

  match errors.is_empty() {
    true => Ok(()),
    false => Err(errors.join("; ")),
  }
}

/// Stops watching everything: the loop ends.
pub(crate) fn unwatch() {
  imp::unwatch();
  for &kind in Change::ALL {
    WATCHER.unwatch(kind);
  }

  // A job posted to the loop that ended never runs: the next loop posts its own.
  WATCHER.scheduled.store(false, Ordering::Release);
}

/// The OS refused `kind` after [watch] returned (a registration made off the main thread): no
/// longer watched, so a later watch tries again.
#[cfg_attr(windows, expect(dead_code, reason = "Windows registers on the main thread, in watch"))]
pub(crate) fn refused(kind: Change, why: &str) {
  WATCHER.unwatch(kind);
  say!(Warn, "system: {kind:?}: {why}");
}

#[cfg(test)]
mod tests {
  use super::*;

  const MS: u64 = 1_000_000;

  /// Off the main thread, where AppKit and GDK can't be asked, there are none.
  #[test]
  fn no_displays_off_the_main_thread() {
    assert_eq!(std::thread::spawn(displays).join().unwrap(), []);
  }

  /// A burst of display changes (a monitor plugged: a mode set, then the arrangement) is one.
  #[test]
  fn display_changes_come_as_one() {
    let w = watcher(&[Change::Displays]);
    assert!(w.notice(Change::Displays, 0));
    assert!(!w.notice(Change::Displays, 100 * MS));
    assert_eq!(w.take(200 * MS), (vec![], Some(Duration::from_millis(150))));
    assert_eq!(w.take(350 * MS).0, [Change::Displays]);
  }

  /// [Change::ALL] in the enum's order: a kind's index is its bit and its slot.
  #[test]
  fn every_kind_is_at_its_index() {
    for (i, &kind) in Change::ALL.iter().enumerate() {
      assert_eq!(kind as usize, i, "{kind:?}");
    }
  }

  fn watcher(kinds: &[Change]) -> Watcher {
    let w = Watcher::new();
    for &k in kinds {
      w.watch(k);
    }

    w
  }

  #[test]
  fn a_burst_ends_quiet_or_capped() {
    assert_eq!(due(0, 0, 250 * MS, SETTLE), Ok(()));
    assert_eq!(due(0, 0, 100 * MS, SETTLE), Err(Duration::from_millis(150)));
    assert_eq!(due(0, 900 * MS, 1000 * MS, SETTLE), Ok(()), "1 s after its first");
    assert_eq!(due(0, 700 * MS, 900 * MS, SETTLE), Err(Duration::from_millis(50)));
    assert_eq!(due(0, 0, 0, Change::Sleep.settle()), Ok(()), "a moment at once");
  }

  /// Ten notices within 250 ms post one job and give one change after the last is quiet.
  #[test]
  fn a_burst_gives_one_change() {
    let w = watcher(&[Change::Lid]);
    let posts = (0..10).filter(|i| w.notice(Change::Lid, i * 20 * MS)).count();
    assert_eq!(posts, 1);
    assert_eq!(w.take(250 * MS), (vec![], Some(Duration::from_millis(180))));
    assert_eq!(w.take(430 * MS), (vec![Change::Lid], None));
    assert_eq!(w.take(500 * MS), (vec![], None), "delivered once");
  }

  /// Two kinds in one burst come one by one, in the enum's order.
  #[test]
  fn kinds_come_apart_in_order() {
    let w = watcher(&[Change::AudioInputs, Change::DefaultInput]);
    assert!(w.notice(Change::DefaultInput, 0));
    assert!(!w.notice(Change::AudioInputs, 10 * MS), "one job for both");
    assert_eq!(w.take(300 * MS).0, [Change::AudioInputs, Change::DefaultInput]);
  }

  /// Notices every 200 ms never go quiet: the burst is delivered 1 s after it began.
  #[test]
  fn a_long_burst_is_capped() {
    let w = watcher(&[Change::AudioInputs]);
    for i in 0..=4 {
      w.notice(Change::AudioInputs, i * 200 * MS);
    }

    assert_eq!(w.take(999 * MS).0, []);
    assert_eq!(w.take(1000 * MS).0, [Change::AudioInputs]);
  }

  /// An unwatched kind is ignored; watching again drops what was pending from before.
  #[test]
  fn only_watched_kinds_are_told() {
    let w = watcher(&[Change::Lid]);
    assert!(!w.notice(Change::AudioInputs, 0));
    assert!(w.notice(Change::Lid, 0));
    w.unwatch(Change::Lid);
    w.watch(Change::Lid);
    assert_eq!(w.take(SETTLE.as_nanos() as u64).0, []);
  }

  /// A notice while its kind is delivered (its bit already cleared) starts a new burst and a
  /// new job.
  #[test]
  fn a_notice_during_delivery_starts_a_burst() {
    let w = watcher(&[Change::Lid]);
    w.notice(Change::Lid, 0);
    assert_eq!(w.take(250 * MS).0, [Change::Lid]);
    assert!(w.notice(Change::Lid, 260 * MS));
    assert_eq!(w.take(510 * MS).0, [Change::Lid]);
  }

  /// A sleep and its wake come at once, each once however often the OS tells them, in order when
  /// both are due; the wake alone is still kept when only the sleep is watched.
  #[test]
  fn sleep_and_wake_come_once_each() {
    let w = watcher(&[Change::Sleep, Change::Wake]);
    let tell = |on: bool, at: u64| w.flip(State::Asleep, on).map(|k| (k, w.notice(k, at)));
    assert_eq!(tell(false, 0), None, "awake as it starts");
    assert_eq!(tell(true, 0), Some((Change::Sleep, true)));
    assert_eq!(tell(true, MS), None, "told twice");
    assert_eq!(tell(false, 2 * MS), Some((Change::Wake, false)), "one job for both");
    assert_eq!(tell(false, 3 * MS), None, "the system's wake and the user's");
    assert_eq!(w.take(3 * MS), (vec![Change::Sleep, Change::Wake], None));

    let w = watcher(&[Change::Sleep]);
    assert_eq!(w.flip(State::Asleep, true), Some(Change::Sleep));
    assert_eq!(w.flip(State::Asleep, false), Some(Change::Wake), "noticed, then ignored");
    assert!(!w.notice(Change::Wake, 0));
    assert_eq!(w.flip(State::Asleep, true), Some(Change::Sleep), "the next sleep");
  }

  /// The lock comes when it flips from the state delivered last: a lock and an unlock within one
  /// burst give nothing, a lock told twice gives one change.
  #[test]
  fn only_a_real_lock_change_comes() {
    let w = watcher(&[Change::ScreenLock, Change::Network]);
    w.keep(State::Locked, false);
    w.keep(State::Online, true);
    let tell = |s: State, on: bool, at: u64| {
      if let Some(k) = w.flip(s, on) {
        w.notice(k, at);
      }
    };
    tell(State::Locked, true, 0);
    tell(State::Locked, true, 10 * MS);
    assert_eq!(w.take(260 * MS).0, [Change::ScreenLock]);

    tell(State::Locked, false, 300 * MS);
    tell(State::Locked, true, 350 * MS);
    assert_eq!(w.take(600 * MS).0, [], "locked as delivered");
    tell(State::Locked, false, 700 * MS);
    assert_eq!(w.take(950 * MS).0, [Change::ScreenLock]);

    tell(State::Online, true, 0);
    assert_eq!(w.pending.load(Ordering::Acquire) & Change::Network.bit(), 0, "online as kept");
    tell(State::Online, false, 1000 * MS);
    tell(State::Online, true, 1100 * MS);
    tell(State::Online, false, 1200 * MS);
    assert_eq!(w.take(1450 * MS).0, [Change::Network]);
  }

  /// What the OS tells is kept, watched or not, so watching starts from it.
  #[test]
  fn a_state_told_is_kept() {
    told(State::Locked, true);
    assert!(is(State::Locked));
    told(State::Locked, false);
    assert!(!is(State::Locked));
  }
}
