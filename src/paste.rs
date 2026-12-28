// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A paste of the app's own text where the user types in another app, as a dictation app does:
//! the text goes on the clipboard as an offer that tells when it is read
//! ([SystemClipboard::offer]), the paste shortcut goes to the app in focus ([post]), and the
//! clipboard the user had comes back half a second after the read (some apps read more than
//! once), or 8 seconds after the paste when nothing reads it; only while the clipboard still holds
//! the text: what the user copied meanwhile stays, unless it is the same text (with a Windows PC's
//! line ends: a remote desktop's clipboard sync writes it back), which counts as the paste's (that
//! check reads the clipboard: up to a second on macOS for an app that gives its text late, as long
//! as such an app takes on Windows, as the read before the paste does there). A
//! restore still waiting runs when the app quits. The clipboard is read before the offer, waiting
//! up to 5 s for an app that gives its data at the read (Universal Clipboard, a remote desktop),
//! less while the caller's deadline needs it; a clipboard given back in part or not at all says
//! so on stderr in one `nimbo: paste:` line, with why. Ported from wavo-app's `src/app.rs` (same
//! author, MIT).
//!
//! The shortcut is ⌘V on macOS and Ctrl+V elsewhere, Ctrl+Shift+V into a terminal on Linux (Ctrl+V
//! is the shell's quoted insert there), known by its `/proc/<pid>/comm` where the focus is known
//! (X11; on Sway and Hyprland by its `app_id`). Posting it needs Accessibility on macOS; on Wayland
//! the first paste starts the RemoteDesktop portal's session (unless [crate::keys::ready]), whose
//! dialog waits for the user's answer, up to 60 s: [text] returns after it, so a caller off the
//! main thread ([crate::Proxy::call]) waits [PORTAL_WAIT] there.
//!
//! ```no_run
//! use nimbo::paste::{self, Paste};
//!
//! // Where the user typed when they asked (a dictation's start)...
//! let target = nimbo::focus::current();
//! // ...and later, on the main thread, the text goes there if the focus is still there, and the
//! // caller still waits for it.
//! let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
//! if let Err(e) = paste::text("Hello", Paste::new(target).deadline(deadline)) {
//!   eprintln!("not pasted: {e}");
//! }
//! ```

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::clipboard::{Clipboard, Offer, READ, Snapshot, SystemClipboard};
use crate::focus::{self, Focused};
use crate::keys::{CMD, Key, Shortcut};
pub use crate::keys::{post, ready};
use crate::{Error, Modifiers, keys, permissions, platform, runloop};

/// How long after the offer's read the clipboard comes back: some apps read it more than once.
pub(crate) const RESTORE: Duration = Duration::from_millis(500);
/// How long after the paste the clipboard comes back when nothing reads the offer.
pub(crate) const CAP: Duration = Duration::from_secs(8);
/// How long the clipboard's read may take at least, whatever the deadline; and what the focus
/// check and the shortcut keep of the time to the deadline.
const READ_LEAST: Duration = Duration::from_secs(1);
const MARGIN: Duration = Duration::from_millis(300);
/// How long a caller off the main thread waits for [text] on Wayland ([crate::focus::hidden]),
/// where the first paste waits for the user's answer to the desktop's dialog (nimbo gives it 60 s).
pub const PORTAL_WAIT: Duration = Duration::from_secs(65);

const PASTE: Shortcut = Shortcut { key: Key::Char('v'), mods: CMD };

/// Linux terminals that paste with Ctrl+Shift+V, by `/proc/<pid>/comm`, which keeps 15 bytes:
/// gnome-terminal-server is `gnome-terminal-`.
#[rustfmt::skip]
const TERMINALS: [&str; 20] = [
  "gnome-terminal-", "kgx", "ptyxis", "konsole", "kitty", "alacritty", "wezterm-gui", "ghostty",
  "terminator", "tilix", "xfce4-terminal", "mate-terminal", "lxterminal", "qterminal", "foot",
  "terminology", "guake", "tilda", "blackbox", "st",
];

/// How [text] pastes: `Paste::new(target)`, the clipboard given back after.
#[derive(Clone, Debug, PartialEq)]
pub struct Paste {
  pub(crate) restore: bool,
  pub(crate) target: Option<Focused>,
  pub(crate) deadline: Option<Instant>,
  pub(crate) trusted: bool,
}

impl Paste {
  /// To `target`, where the user typed as [focus::current] found it when they asked: the paste
  /// is refused when the focus moved from it since. `None` (not known) refuses it, unless the OS
  /// hides the focus ([focus::hidden]: Wayland): then it goes wherever the focus is. The
  /// clipboard comes back after, and the caller waits as long as it takes.
  pub fn new(target: Option<Focused>) -> Self {
    Self { restore: true, target, deadline: None, trusted: false }
  }

  /// Whether the clipboard the user had comes back after the paste (the default); otherwise the
  /// text stays on it, as if copied (on Wayland marked for clipboard managers to skip: only the
  /// paste's own way reaches the clipboard there).
  pub fn restore(self, restore: bool) -> Self {
    Self { restore, ..self }
  }

  /// When the caller stops waiting for the paste, best about 100 ms before it gives up: past it
  /// once the clipboard is read and the focus checked, nothing changes, and past it after the
  /// offer (Wayland's portal dialog) the clipboard comes back; no shortcut goes either way (a
  /// paste a minute late lands wherever the focus is by then).
  pub fn deadline(self, deadline: Instant) -> Self {
    Self { deadline: Some(deadline), ..self }
  }

  /// The app knows that it has Accessibility, so [permissions::accessibility] isn't asked: macOS
  /// may answer a running app as before the access was given. Without it nothing is pasted and
  /// macOS shows its dialog.
  pub fn trusted(self, trusted: bool) -> Self {
    Self { trusted, ..self }
  }
}

/// Why [text] did not paste.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NotPasted {
  /// Called off the main thread.
  NotMain,
  /// Another paste is under way: called from a nested loop it runs (a clipboard read, the
  /// portal's dialog).
  Busy,
  /// The app in focus is not known: when the user asked ([Paste::new] of `None`), or now.
  Unknown,
  /// The focus moved from the target to another app, or another window of it.
  FocusMoved { from: String, to: String },
  /// A password field has the focus.
  SecureField,
  /// The app in focus did not tell `what` (its focused window or element), as it did before or
  /// must.
  Unanswered { app: String, what: &'static str, why: String },
  /// No Accessibility access (macOS): the shortcut can't be posted.
  NoAccess,
  /// The clipboard can't be reached, or did not take the text (another app holds it open:
  /// Windows).
  NoClipboard,
  /// The shortcut (`key`, its label) was not posted.
  NotSent { key: String, why: String },
  /// Past [Paste::deadline] before the clipboard changed: reading it or the focus took too long.
  Late,
}

impl std::fmt::Display for NotPasted {
  fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
    match self {
      Self::NotMain => write!(f, "a paste runs on the main thread"),
      Self::Busy => write!(f, "another paste is under way"),
      Self::Unknown => write!(f, "the app in focus is unknown"),
      Self::FocusMoved { from, to } => write!(f, "the focus moved from {from} to {to}"),
      Self::SecureField => write!(f, "the focused field is a password field"),
      Self::Unanswered { app, what, why } => write!(f, "{app} did not tell its {what} ({why})"),
      Self::NoAccess => write!(f, "no Accessibility access: {} can't be sent", PASTE.label()),
      Self::NoClipboard => write!(f, "the clipboard can't be reached"),
      Self::NotSent { key, why } => write!(f, "{key} was not sent: {why}"),
      Self::Late => write!(f, "past the caller's deadline"),
    }
  }
}

impl std::error::Error for NotPasted {}

/// Pastes `text` where the user types (see the module docs), on the main thread while the app
/// runs ([NotPasted::NotMain] elsewhere). Refused before the clipboard changes when the focus is
/// not where `opts` says, or it is a password field (or Secure Input is on and the app in focus
/// can't tell).
pub fn text(text: &str, opts: Paste) -> Result<(), NotPasted> {
  if !platform::shell::is_main() {
    return Err(NotPasted::NotMain);
  }

  paste(SYSTEM, text, opts)
}

/// The paste's clipboard comes back at quit: an internal hook of [crate::shell]'s end.
pub(crate) fn finish() {
  settle(SYSTEM, None);
}

type OnRead = Box<dyn FnMut()>;

/// What a paste reaches outside the app: the system's, or a test's.
#[derive(Clone, Copy)]
struct Sys {
  /// The clipboard's contents, read within the wait; why not, also where it may not be read
  /// without asking.
  snapshot: fn(Duration) -> Result<Snapshot, String>,
  offer: fn(&str, Option<OnRead>) -> Option<Offer>,
  /// Writes the text as if copied; `false` when the clipboard doesn't hold it after.
  write: fn(&str) -> bool,
  /// The clipboard still holds the offer: nothing was written since.
  holds: fn(Offer) -> bool,
  /// The clipboard's plain text.
  read: fn() -> Option<String>,
  /// Puts the snapshot back: the types the clipboard refused, or why it took none.
  restore: fn(&Snapshot) -> Result<Vec<String>, String>,
  /// Other apps can paste the offer.
  reaches: fn(Offer) -> bool,
  post: fn(Shortcut) -> Result<(), Error>,
  focus: fn() -> Option<Focused>,
  hidden: fn() -> bool,
  /// An app in the background reaches the clipboard only through the offer, not a write.
  offer_only: fn() -> bool,
  accessibility: fn() -> bool,
  secure_input: fn() -> bool,
  /// Runs a closure on the main thread after a delay.
  after: fn(Duration, Box<dyn FnOnce() + Send>),
  /// Says what became of the user's clipboard, one line.
  log: fn(String),
}

const SYSTEM: Sys = Sys {
  snapshot: |wait| match SystemClipboard.readable() {
    true => platform::paste::snapshot(wait),
    false => Err("Paste from Other Apps doesn't let the app read it".into()),
  },
  offer: |text, on_read| SystemClipboard.offer(text, on_read),
  // Windows' write does nothing while another app holds the clipboard open: the count changed,
  // or where the OS keeps none (Linux) the text reads back.
  write: |text| {
    let before = SystemClipboard.change_count();
    SystemClipboard.write(text.into());
    match before {
      Some(before) => SystemClipboard.change_count() != Some(before),
      None => SystemClipboard.read().as_deref() == Some(text),
    }
  },
  holds: |offer| SystemClipboard.holds(offer),
  read: || SystemClipboard.read(),
  restore: |old| platform::paste::restore(old.clone()),
  reaches: |offer| SystemClipboard.reaches(offer),
  post: |s| keys::send(s, true),
  focus: focus::current,
  hidden: focus::hidden,
  offer_only: platform::paste::offer_only,
  accessibility: permissions::accessibility,
  secure_input: permissions::secure_input,
  after: |delay, f| runloop::after(delay, f),
  log: |line| eprintln!("nimbo: paste: {line}"),
};

/// The paste whose clipboard has yet to come back: its id, offer, text and the snapshot to put
/// back, and why its last try failed.
struct Pending {
  id: u64,
  offer: Offer,
  text: String,
  snapshot: Snapshot,
  failed: Option<String>,
}

thread_local! {
  static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

/// How often a clipboard that can't be put back (another app has it open: Windows) is tried, a
/// [RESTORE] apart.
const TRIES: u32 = 10;

thread_local! {
  static BUSY: Cell<bool> = const { Cell::new(false) };
}

/// One paste at a time: a nested loop in it (a clipboard read, the portal's dialog) may run code
/// that pastes again.
fn paste(sys: Sys, text: &str, opts: Paste) -> Result<(), NotPasted> {
  if BUSY.replace(true) {
    return Err(NotPasted::Busy);
  }

  let done = paste_now(sys, text, opts);
  BUSY.set(false);
  done
}

fn paste_now(sys: Sys, text: &str, opts: Paste) -> Result<(), NotPasted> {
  let Paste { restore, target, deadline, trusted } = opts;
  static NEXT: AtomicU64 = AtomicU64::new(1);
  if target.is_none() && !(sys.hidden)() {
    return Err(NotPasted::Unknown);
  }

  if !trusted && !(sys.accessibility)() {
    return Err(NotPasted::NoAccess);
  }

  // The user's clipboard, not the text of a paste still waiting for its restore: one that can't
  // be put back yet (another app holds the clipboard open) keeps its snapshot for this paste.
  settle(sys, None);
  let waiting = PENDING.with_borrow(|p| p.as_ref().map(|p| p.snapshot.clone()));
  let snapshot = match (restore, waiting) {
    (false, _) => Err(None),
    (true, Some(waiting)) => Ok(waiting),
    (true, None) => (sys.snapshot)(read_wait(deadline)).map_err(Some),
  };
  // Nothing of it could be read (an owner that answers nothing): a restore would empty it.
  let snapshot = snapshot.and_then(|s| match s.unreadable() {
    true => Err(Some(format!("none of its types could be read: {}", s.missing.join(", ")))),
    false => Ok(s),
  });

  // Right before the paste: the snapshot may take a while.
  if let Some(target) = &target {
    check_focus(sys, target)?;
  }

  // The snapshot and the focus may each take seconds with an app that doesn't answer.
  if deadline.is_some_and(|d| Instant::now() >= d) {
    return Err(NotPasted::Late);
  }

  let id = NEXT.fetch_add(1, Ordering::Relaxed);
  let after = move |delay| (sys.after)(delay, Box::new(move || settle(sys, Some(id))));
  match snapshot {
    Ok(snapshot) => {
      let offer = (sys.offer)(text, Some(Box::new(move || after(RESTORE))));
      let offer = offer.ok_or(NotPasted::NoClipboard)?;
      let text = text.to_owned();
      PENDING.set(Some(Pending { id, offer, text, snapshot, failed: None }));
      if !(sys.reaches)(offer) {
        settle(sys, Some(id));
        return Err(NotPasted::NoClipboard);
      }

      after(CAP);
    }
    // On Wayland only the paste's own way (the portal's clipboard) reaches the clipboard of an app
    // in the background.
    Err(None) if !(sys.offer_only)() => {
      (sys.write)(text).then_some(()).ok_or(NotPasted::NoClipboard)?
    }
    // Nothing to restore: the text stays, marked for clipboard managers to skip.
    Err(why) => {
      let offer = (sys.offer)(text, None).ok_or(NotPasted::NoClipboard)?;
      (sys.reaches)(offer).then_some(()).ok_or(NotPasted::NoClipboard)?;
      if let Some(why) = why {
        (sys.log)(format!("the clipboard is not given back, the text stays on it: {why}"));
      }
    }
  }

  // Wayland's first offer may wait for the portal's dialog.
  if deadline.is_some_and(|d| Instant::now() >= d) {
    settle(sys, Some(id));
    return Err(NotPasted::Late);
  }

  let key = paste_key(&target);
  (sys.post)(key).map_err(|why| {
    settle(sys, Some(id));
    NotPasted::NotSent { key: key.label(), why: why.to_string() }
  })
}

/// How long the clipboard's read may take: [READ], less while the deadline needs it, but at least
/// [READ_LEAST] (the deadline then refuses a paste whose read took too long).
fn read_wait(deadline: Option<Instant>) -> Duration {
  let left = deadline.map(|d| d.saturating_duration_since(Instant::now()).saturating_sub(MARGIN));
  left.unwrap_or(READ).clamp(READ_LEAST, READ)
}

/// Whether the paste may go where `target` was: the focus is still there and not in a password
/// field.
fn check_focus(sys: Sys, target: &Focused) -> Result<(), NotPasted> {
  let now = (sys.focus)().ok_or(NotPasted::Unknown)?;
  if target.moved(&now) {
    return Err(NotPasted::FocusMoved { from: target.name.clone(), to: now.name });
  }

  // The app told its window at the start: it must tell it now too. An app that answers at all
  // must tell its focused element too; one that never did can't be checked, unless Secure Input is
  // on: then it may well be a password field.
  let known = target.window.is_ok();
  let (what, why) = match (&now.window, &now.secure) {
    (Err(why), _) if known => ("focused window", why),
    (_, Ok(true)) => return Err(NotPasted::SecureField),
    (_, Err(why)) if known || (sys.secure_input)() => ("focused element", why),
    _ => return Ok(()),
  };

  Err(NotPasted::Unanswered { app: now.name.clone(), what, why: why.to_string() })
}

/// The shortcut that pastes into `target`.
fn paste_key(target: &Option<Focused>) -> Shortcut {
  let terminal = target.as_ref().is_some_and(|t| TERMINALS.contains(&t.name.as_str()));
  match cfg!(target_os = "linux") && terminal {
    true => Shortcut { mods: PASTE.mods | Modifiers::SHIFT, ..PASTE },
    false => PASTE,
  }
}

/// The clipboard of paste `id` (any for `None`) comes back if it still waits, and only while the
/// clipboard holds its offer: what was copied since stays.
fn settle(sys: Sys, id: Option<u64>) {
  settle_tries(sys, id, TRIES);
}

/// [settle], tried again `tries - 1` more times while the clipboard can't be put back, unless a
/// paste or the quit settles it first. Says what of the user's clipboard did not come back.
fn settle_tries(sys: Sys, id: Option<u64>, tries: u32) {
  let pending = PENDING.with_borrow_mut(|p| p.take_if(|p| id.is_none_or(|id| p.id == id)));
  let Some(mut pending) = pending else { return };
  // A remote desktop's clipboard sync writes the text back (folding a Windows PC's line ends):
  // still the paste's.
  // The read waits for an owner that renders late (on macOS up to a second; see the module docs).
  let held = (sys.holds)(pending.offer);
  let fold = |text: &str| text.replace("\r\n", "\n");
  let echo = !held && (sys.read)().is_some_and(|now| fold(&now) == fold(&pending.text));
  if !held && !echo {
    (sys.log)(match pending.failed {
      // A try before emptied it (Windows): it is not another app's.
      Some(why) => format!("the clipboard is not given back: {why}"),
      None => "the clipboard is not given back: another app wrote to it since".into(),
    });
    return;
  }

  let refused = match (sys.restore)(&pending.snapshot) {
    Ok(refused) => refused,
    Err(why) if tries > 1 => {
      let id = pending.id;
      pending.failed = Some(why);
      PENDING.set(Some(pending));
      (sys.after)(RESTORE, Box::new(move || settle_tries(sys, Some(id), tries - 1)));
      return;
    }
    Err(why) => return (sys.log)(format!("the clipboard is not given back: {why}")),
  };

  let missing = &pending.snapshot.missing;
  let parts = [
    echo.then(|| "over the pasted text another app wrote back to it".to_string()),
    (!missing.is_empty()).then(|| format!("without what it couldn't read: {}", missing.join(", "))),
    (!refused.is_empty()).then(|| format!("without what the OS refused: {}", refused.join(", "))),
  ];
  let parts: Vec<String> = parts.into_iter().flatten().collect();
  if !parts.is_empty() {
    (sys.log)(format!("the clipboard came back {}", parts.join("; ")));
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  type Timer = (Duration, Box<dyn FnOnce() + Send>);

  /// The clipboard (its text, and the offer it holds), the app in focus, the keys posted and
  /// the timers, on the test's thread.
  #[derive(Default)]
  struct World {
    clip: String,
    holder: Option<u64>,
    offers: u64,
    on_read: Option<Box<dyn FnMut()>>,
    /// Other apps can't paste the offers.
    unreached: bool,
    restored: usize,
    posted: Vec<Shortcut>,
    post_error: Option<String>,
    focus: Option<Focused>,
    hidden: bool,
    denied: bool,
    timers: Vec<Timer>,
    /// The clipboard can't be put back this many more times (another app has it open).
    busy: usize,
    nested: Option<Result<(), NotPasted>>,
    /// The snapshot takes this long, or none comes of it (an app that doesn't answer: macOS).
    slow: Duration,
    no_snapshot: bool,
    /// Types the snapshot couldn't read, and whether it read the text too.
    missing: Vec<String>,
    unread: bool,
    /// The wait the snapshot got.
    wait: Option<Duration>,
    /// A type the clipboard refuses at the restore.
    refuse: Option<String>,
    logged: Vec<String>,
  }

  thread_local! {
    static WORLD: RefCell<World> = RefCell::default();
  }

  fn world<R>(f: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with_borrow_mut(f)
  }

  fn write(text: &str) {
    world(|w| (w.clip, w.holder, w.on_read) = (text.into(), None, None));
  }

  const FAKE: Sys = Sys {
    snapshot: |wait| {
      std::thread::sleep(world(|w| w.slow));
      world(|w| w.wait = Some(wait));
      if world(|w| w.no_snapshot) {
        return Err("no answer".into());
      }

      let (clip, missing) = world(|w| (w.clip.clone().into_bytes(), w.missing.clone()));
      let items = if world(|w| w.unread) { vec![] } else { vec![vec![("text".into(), clip)]] };
      Ok(Snapshot { items, missing })
    },
    offer: |text, on_read| {
      world(|w| {
        w.offers += 1;
        (w.clip, w.holder, w.on_read) = (text.into(), Some(w.offers), on_read);
        Some(Offer(w.offers))
      })
    },
    write: |text| {
      let free = world(|w| w.busy == 0);
      if free {
        write(text);
      }

      free
    },
    holds: |offer| world(|w| w.holder == Some(offer.0)),
    read: || Some(world(|w| w.clip.clone())),
    restore: |snapshot| {
      if world(|w| w.busy.checked_sub(1).map(|b| w.busy = b)).is_some() {
        return Err("busy".into());
      }

      let refused = world(|w| w.refuse.clone());
      write(&String::from_utf8(snapshot.items[0][0].1.clone()).unwrap());
      world(|w| w.restored += 1);
      Ok(refused.into_iter().collect())
    },
    reaches: |_| world(|w| !w.unreached),
    post: |key| {
      world(|w| match w.post_error.clone() {
        Some(e) => Err(Error::System(e)),
        None => {
          let _: () = w.posted.push(key);
          Ok(())
        }
      })
    },
    focus: || world(|w| w.focus.clone()),
    hidden: || world(|w| w.hidden),
    offer_only: || world(|w| w.hidden),
    accessibility: || world(|w| !w.denied),
    secure_input: || false,
    after: |delay, f| world(|w| w.timers.push((delay, f))),
    log: |line| world(|w| w.logged.push(line)),
  };

  fn app(pid: u32, name: &str) -> Focused {
    Focused { pid, name: name.into(), window: Ok(None), secure: Ok(false) }
  }

  /// A clipboard holding "mine", `name` in focus.
  fn setup(name: &str) -> Paste {
    PENDING.take();
    world(|w| *w = World { clip: "mine".into(), focus: Some(app(7, name)), ..World::default() });
    Paste::new(Some(app(7, name)))
  }

  /// Runs the timers of `delay` due now.
  fn fire(delay: Duration) {
    let (due, rest) =
      world(|w| std::mem::take(&mut w.timers)).into_iter().partition(|t| t.0 == delay);
    world(|w| w.timers = rest);
    for (_, f) in due {
      f();
    }
  }

  /// An app reads the offer.
  fn read() {
    let mut on_read = world(|w| w.on_read.take()).unwrap();
    on_read();
    world(|w| w.on_read = Some(on_read));
  }

  fn clip() -> (String, usize) {
    world(|w| (w.clip.clone(), w.restored))
  }

  #[test]
  fn offers_the_text_and_posts_the_shortcut() {
    let opts = setup("TextEdit");
    assert_eq!(paste(FAKE, "hello", opts), Ok(()));
    assert_eq!(
      world(|w| (w.clip.clone(), w.holder, w.posted.clone())),
      ("hello".into(), Some(1), vec![PASTE])
    );
    let mods = if cfg!(target_os = "macos") { Modifiers::META } else { Modifiers::CONTROL };
    assert_eq!(PASTE, Shortcut { key: Key::Char('v'), mods });
  }

  #[test]
  fn restores_an_offer_out_of_reach() {
    let opts = setup("TextEdit");
    world(|w| w.unreached = true);
    assert_eq!(paste(FAKE, "hello", opts), Err(NotPasted::NoClipboard));
    assert_eq!(clip(), ("mine".into(), 1));
    assert!(world(|w| w.posted.is_empty()));
  }

  #[test]
  fn restores_after_a_read() {
    let opts = setup("TextEdit");
    paste(FAKE, "hello", opts).unwrap();
    read();
    read();
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 1), "the cap comes first here");

    let opts = setup("TextEdit");
    paste(FAKE, "hello", opts).unwrap();
    read();
    assert_eq!(clip(), ("hello".into(), 0), "not at the read itself");
    fire(RESTORE);
    assert_eq!(clip(), ("mine".into(), 1));
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 1), "once");
  }

  /// Past the caller's deadline the clipboard stays and no shortcut goes.
  #[test]
  fn nothing_is_posted_past_the_deadline() {
    let opts = setup("TextEdit");
    let past = Paste { deadline: Some(Instant::now()), ..opts.clone() };
    assert_eq!(paste(FAKE, "hello", past), Err(NotPasted::Late));
    assert_eq!(world(|w| (w.posted.len(), w.offers)), (0, 0));
    assert_eq!(clip(), ("mine".into(), 0));

    // A snapshot that outlasts it.
    world(|w| w.slow = Duration::from_millis(30));
    let soon = Some(Instant::now() + Duration::from_millis(10));
    assert_eq!(
      paste(FAKE, "hello", Paste { deadline: soon, ..opts.clone() }),
      Err(NotPasted::Late)
    );
    assert_eq!(world(|w| (w.posted.len(), w.offers)), (0, 0));

    let later = Instant::now() + Duration::from_secs(60);
    assert_eq!(paste(FAKE, "hello", Paste { deadline: Some(later), ..opts }), Ok(()));
    assert_eq!(world(|w| w.posted.len()), 1);
  }

  /// No snapshot in time: the paste goes, and the text stays, which is said.
  #[test]
  fn pastes_without_a_snapshot() {
    let opts = setup("TextEdit");
    world(|w| w.no_snapshot = true);
    assert_eq!(paste(FAKE, "hello", opts), Ok(()));
    let w = world(|w| (w.posted.len(), w.on_read.is_some(), w.timers.len(), w.clip.clone()));
    assert_eq!(w, (1, false, 0, "hello".into()));
    let said = "the clipboard is not given back, the text stays on it: no answer";
    assert_eq!(world(|w| w.logged.clone()), [said]);

    // Nothing of it read: a restore would empty it.
    let opts = setup("TextEdit");
    world(|w| (w.unread, w.missing) = (true, vec!["public.png".into(), "public.tiff".into()]));
    assert_eq!(paste(FAKE, "hello", opts), Ok(()));
    fire(CAP);
    assert_eq!(clip(), ("hello".into(), 0));
    let said = "the clipboard is not given back, the text stays on it: none of its types could be \
                read: public.png, public.tiff";
    assert_eq!(world(|w| w.logged.clone()), [said]);

    // Nor refused before the clipboard changes.
    let opts = setup("TextEdit");
    world(|w| (w.no_snapshot, w.focus) = (true, Some(app(8, "Mail"))));
    assert!(paste(FAKE, "hello", opts).is_err());
    assert!(world(|w| w.logged.is_empty()));
  }

  /// The snapshot waits for an app that gives its data at the read up to [READ], less while the
  /// caller's deadline needs it.
  #[test]
  fn the_read_waits_up_to_the_deadline() {
    let opts = setup("TextEdit");
    paste(FAKE, "hello", opts.clone()).unwrap();
    assert_eq!(world(|w| w.wait), Some(READ));

    let wait = |left: Duration| {
      let opts = Paste { deadline: Some(Instant::now() + left), ..setup("TextEdit") };
      paste(FAKE, "hello", opts).unwrap();
      world(|w| w.wait.unwrap())
    };
    let three = wait(Duration::from_secs(3));
    assert!(
      three <= Duration::from_millis(2700) && three > Duration::from_millis(2600),
      "{three:?}"
    );
    assert_eq!(wait(Duration::from_secs(60)), READ);
    assert_eq!(wait(Duration::from_millis(500)), READ_LEAST);
  }

  /// A part of it read, or taken back: the rest comes back, once, the part not, said.
  #[test]
  fn a_partial_restore_is_said() {
    let opts = setup("TextEdit");
    world(|w| w.missing = vec!["public.tiff".into(), "public.html".into()]);
    paste(FAKE, "hello", opts).unwrap();
    read();
    fire(RESTORE);
    assert_eq!(clip(), ("mine".into(), 1));
    let said = "the clipboard came back without what it couldn't read: public.tiff, public.html";
    assert_eq!(world(|w| w.logged.clone()), [said]);

    let opts = setup("TextEdit");
    world(|w| w.refuse = Some("NSStringPboardType".into()));
    paste(FAKE, "hello", opts).unwrap();
    fire(CAP);
    assert_eq!((clip(), world(|w| w.timers.len())), (("mine".into(), 1), 0), "not tried again");
    let said = "the clipboard came back without what the OS refused: NSStringPboardType";
    assert_eq!(world(|w| w.logged.clone()), [said]);
  }

  /// The text written back by another app (a remote desktop's clipboard sync, with a Windows
  /// PC's line ends) is still the paste's: the clipboard comes back, which is said.
  #[test]
  fn restores_over_the_text_written_back() {
    let opts = setup("TextEdit");
    paste(FAKE, "one\ntwo", opts).unwrap();
    write("one\r\ntwo");
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 1));
    let said = "the clipboard came back over the pasted text another app wrote back to it";
    assert_eq!(world(|w| w.logged.clone()), [said]);
  }

  /// A clipboard that takes the restore at no try is said once.
  #[test]
  fn a_refused_restore_is_said() {
    let opts = setup("TextEdit");
    paste(FAKE, "hello", opts).unwrap();
    world(|w| w.busy = TRIES as usize);
    fire(CAP);
    for _ in 1..TRIES {
      fire(RESTORE);
    }

    assert!(world(|w| w.timers.is_empty()));
    assert_eq!(world(|w| w.logged.clone()), ["the clipboard is not given back: busy"]);
  }

  #[test]
  fn restores_after_the_cap_when_nothing_reads() {
    let opts = setup("TextEdit");
    paste(FAKE, "hello", opts).unwrap();
    fire(RESTORE);
    assert_eq!(clip(), ("hello".into(), 0));
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 1));
  }

  #[test]
  fn what_was_copied_meanwhile_stays() {
    let opts = setup("TextEdit");
    paste(FAKE, "hello", opts).unwrap();
    write("copied");
    fire(CAP);
    assert_eq!(clip(), ("copied".into(), 0));
    let said = "the clipboard is not given back: another app wrote to it since";
    assert_eq!(world(|w| w.logged.clone()), [said]);
  }

  #[test]
  fn a_second_paste_snapshots_the_users_clipboard() {
    let opts = setup("TextEdit");
    paste(FAKE, "one", opts.clone()).unwrap();
    paste(FAKE, "two", opts).unwrap();
    assert_eq!(clip(), ("two".into(), 1), "the first one's restored first");
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 2));
  }

  #[test]
  fn kept_without_restore() {
    let opts = setup("TextEdit");
    paste(FAKE, "hello", Paste { restore: false, ..opts }).unwrap();
    assert_eq!(world(|w| (w.clip.clone(), w.holder, w.timers.len())), ("hello".into(), None, 0));

    // Wayland: the offer, which reaches the clipboard from the background, with nothing to put
    // back.
    let opts = setup("TextEdit");
    world(|w| w.hidden = true);
    paste(FAKE, "hello", Paste { restore: false, ..opts }).unwrap();
    assert_eq!(world(|w| (w.clip.clone(), w.holder, w.timers.len())), ("hello".into(), Some(1), 0));
  }

  /// A paste while the last one's clipboard can't be put back yet puts back the user's, not the
  /// last one's text still on it.
  #[test]
  fn a_paste_keeps_a_restore_still_waiting() {
    let opts = setup("TextEdit");
    paste(FAKE, "one", opts.clone()).unwrap();
    world(|w| w.busy = 1);
    paste(FAKE, "two", opts).unwrap();
    fire(RESTORE);
    assert_eq!(clip(), ("two".into(), 0), "the first one's retry leaves it to this one");
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 1));
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 1));
  }

  /// Text the clipboard didn't take (another app holds it open) is not pasted.
  #[test]
  fn not_pasted_when_the_write_fails() {
    let opts = setup("TextEdit");
    world(|w| w.busy = 1);
    let e = paste(FAKE, "hello", Paste { restore: false, ..opts }).unwrap_err();
    assert_eq!(e, NotPasted::NoClipboard);
    assert_eq!(world(|w| (w.clip.clone(), w.posted.len())), ("mine".into(), 0));
  }

  /// A clipboard another app holds open is put back at a later try.
  #[test]
  fn a_busy_clipboard_is_tried_again() {
    let opts = setup("TextEdit");
    paste(FAKE, "hello", opts).unwrap();
    world(|w| w.busy = 2);
    fire(CAP);
    fire(RESTORE);
    assert_eq!(clip(), ("hello".into(), 0), "busy twice");
    fire(RESTORE);
    assert_eq!(clip(), ("mine".into(), 1));
    assert!(world(|w| w.timers.is_empty()));
  }

  /// A paste from a nested loop inside another (its clipboard read) is refused: the first puts
  /// the user's clipboard back, not the nested one's text.
  #[test]
  fn one_paste_at_a_time() {
    let opts = setup("TextEdit");
    let nested = Sys {
      snapshot: |wait| {
        let inner = paste(FAKE, "inner", Paste::new(None));
        world(|w| w.nested = Some(inner));
        (FAKE.snapshot)(wait)
      },
      ..FAKE
    };
    paste(nested, "hello", opts).unwrap();
    assert_eq!(world(|w| w.nested.clone()), Some(Err(NotPasted::Busy)));
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 1));
    assert!(paste(FAKE, "again", setup("TextEdit")).is_ok(), "free again");
  }

  #[test]
  fn refused_where_the_focus_is_not() {
    let refused = |opts: Paste| {
      let e = paste(FAKE, "hello", opts).unwrap_err();
      assert_eq!(world(|w| (w.clip.clone(), w.posted.len())), ("mine".into(), 0), "{e}");
      e
    };
    let opts = setup("TextEdit");
    world(|w| w.focus = Some(app(8, "Mail")));
    let moved = NotPasted::FocusMoved { from: "TextEdit".into(), to: "Mail".into() };
    assert_eq!(refused(opts), moved);
    assert_eq!(moved.to_string(), "the focus moved from TextEdit to Mail");

    let opts = setup("TextEdit");
    world(|w| w.focus.as_mut().unwrap().secure = Ok(true));
    assert_eq!(refused(opts), NotPasted::SecureField);

    let opts = setup("TextEdit");
    world(|w| w.focus.as_mut().unwrap().window = Err(Error::System("busy".into())));
    let e = refused(opts);
    assert_eq!(e.to_string(), "TextEdit did not tell its focused window (busy)");

    let opts = setup("TextEdit");
    world(|w| w.focus = None);
    assert_eq!(refused(opts), NotPasted::Unknown);

    let opts = setup("TextEdit");
    world(|w| w.denied = true);
    assert_eq!(refused(opts), NotPasted::NoAccess);
    let opts = setup("TextEdit").trusted(true);
    world(|w| w.denied = true);
    assert_eq!(paste(FAKE, "hello", opts), Ok(()), "the app knows better");

    setup("TextEdit");
    assert_eq!(refused(Paste::new(None)), NotPasted::Unknown);
  }

  #[test]
  fn goes_where_the_focus_is_when_the_os_hides_it() {
    setup("TextEdit");
    world(|w| (w.focus, w.hidden) = (None, true));
    assert_eq!(paste(FAKE, "hello", Paste::new(None)), Ok(()));
    assert_eq!(world(|w| w.posted.clone()), [PASTE]);
  }

  #[test]
  fn restored_at_once_when_the_shortcut_fails() {
    let opts = setup("TextEdit");
    world(|w| w.post_error = Some("no XTest".into()));
    let e = paste(FAKE, "hello", opts).unwrap_err();
    assert_eq!(e, NotPasted::NotSent { key: PASTE.label(), why: "no XTest".into() });
    assert_eq!(clip(), ("mine".into(), 1));
  }

  #[test]
  fn a_pending_restore_runs_at_quit() {
    let opts = setup("TextEdit");
    paste(FAKE, "hello", opts).unwrap();
    settle(FAKE, None);
    assert_eq!(clip(), ("mine".into(), 1));
    fire(CAP);
    assert_eq!(clip(), ("mine".into(), 1));
  }

  #[test]
  fn terminals_paste_with_shift_on_linux() {
    let shift = cfg!(target_os = "linux");
    let key = |name: &str| paste_key(&Some(app(1, name))).mods.contains(Modifiers::SHIFT);
    assert_eq!(key("gnome-terminal-"), shift);
    assert_eq!(key("konsole"), shift);
    assert!(!key("firefox"));
    assert_eq!(paste_key(&None), PASTE);
  }

  /// The system's paste refuses a thread other than the main one, before it reaches anything.
  #[test]
  fn refused_off_the_main_thread() {
    let opts = Paste::new(None);
    let got = std::thread::spawn(move || text("hello", opts)).join().unwrap();
    assert_eq!(got, Err(NotPasted::NotMain));
  }
}
