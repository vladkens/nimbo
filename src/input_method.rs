// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Text typed into the focused field of any app by an input method of the app's own, as Apple's
//! dictation does it (macOS only): no Accessibility, no admin password and no clipboard, the
//! keyboard layout and the menu bar untouched. The fallback stays [crate::paste::text].
//!
//! The input method is a hidden palette: an InputMethodKit server in a bundle of its own, selected
//! once beside whatever layout the person types with, never in the Input menu or the list of
//! input sources. macOS starts it and tells it which app's field has the focus, so a text sent to
//! it lands there in about a millisecond.
//!
//! ## Shipping it
//!
//! The app builds a second, small binary whose `main` only calls [serve], and puts it in a bundle
//! inside its own, `Contents/Library/Input Methods/<Name>.app`, with the Info.plist
//! [info_plist] writes: `InputMethodType` `palette` and `ComponentInvisibleInSystemUI` (the keys of
//! Apple's `DictationIM.app`), a bundle id with `.inputmethod.` in it as the input source's id,
//! nimbo's controller class and the connection named after the id. It is signed as the app is,
//! before the app (`codesign` signs the outer bundle over the inner one).
//!
//! ```text
//! Example.app/Contents/Library/Input Methods/Example Input.app/Contents/
//!   Info.plist                   info_plist("com.example.inputmethod.example", …)
//!   MacOS/example-input          fn main() { eprintln!("{}", nimbo::input_method::serve()) }
//! ```
//!
//! ## In the app
//!
//! [InputMethod::bundled] finds it; [InputMethod::status] says what is left to do. The person
//! allows it once:
//!
//! 1. [InputMethod::install] copies the bundle into `~/Library/Input Methods` (no admin), and
//!    copies it again over an older one ([Status::Outdated]) after an update of the app, ending the
//!    old process (macOS starts the new one at the next change of focus).
//! 2. [InputMethod::enable] asks macOS to enable it: System Settings opens on Keyboard with one
//!    sheet, "Allow “App” to enable “Example Input”?" (the same one for any input method, which may
//!    read what is typed with it, though this one takes no keys). No password. While System
//!    Settings is open already, macOS shows no sheet: `enable` asks it to quit first. Once allowed,
//!    nimbo selects it (also on the next `enable`, [Status::Unselected]), with no sheet; it stays
//!    selected. A sandboxed app keeps a list of the input sources, System Settings' Keyboard too,
//!    and macOS may leave an old one as it is when an input method comes: no sheet then, and no
//!    text into that app. `install` and `enable` drop the lists without this one; an app that had
//!    the focus with an old one has to be reopened ([NotInserted::Reopen]).
//! 3. [InputMethod::insert] sends the text; the focused field gets it as typed text (one undo step
//!    in most apps), and the answer says whether it [arrived](Inserted::confirmed). It is known to
//!    fail in some places, where the caller pastes instead ([NotInserted]).
//!
//! ```no_run
//! use nimbo::input_method::{InputMethod, NotInserted, Status};
//!
//! let Some(im) = InputMethod::bundled() else { return };
//! // At launch: a new build of the app brings a new build of it.
//! if im.status() == Status::Outdated {
//!   im.install().unwrap();
//! }
//! // From the person's click on "Allow typing":
//! if matches!(im.status(), Status::NotInstalled) {
//!   im.install().unwrap();
//! }
//! let _ = im.enable();
//! // Later, the text of a dictation:
//! match im.insert("Hello") {
//!   Ok(done) if done.confirmed => {}
//!   Ok(_) => { /* sent; the field told nothing back, or took a part */ }
//!   Err(NotInserted::NoAnswer(e)) => eprintln!("maybe typed, so no paste: {e}"),
//!   Err(e) => eprintln!("nothing typed, paste instead: {e}"),
//! }
//! ```
//!
//! ## What the caller decides
//!
//! The text goes as is, newlines too: a field decides what they mean, as for typed text. A
//! multi-line field takes them, a single-line one turns each into a space and submits nothing,
//! but a terminal runs the line (Terminal executes `echo hi\n`, a paste's bracketing doesn't
//! guard it), so a caller that keeps newlines checks [Client::bundle_id] first
//! ([InputMethod::client] asks without sending). A password field ([Client::secure]) may drop the
//! text: Chrome's does, silently, Safari's takes it.
//!
//! ## Who may type
//!
//! An input method types where Accessibility would be needed otherwise, so it takes requests only
//! from a process signed with its own Team ID, and the app sends only to one signed with the
//! app's, as the input method's bundle id: each side reads the other's signature from the
//! socket's peer (`LOCAL_PEERTOKEN`, the code signature by its audit token). An ad hoc build (a
//! developer's, no Team ID) trusts any: ship it signed.
//!
//! ## Delivery
//!
//! macOS confirms nothing: the input method reads the field's selection and length before the
//! insert and again until they moved by the text's length, up to [InputMethod::insert]'s wait.
//! Safari and Chrome apply an insert later than it returns, and Safari's text length stays 0 in a
//! web page; the selection moves in each of them. An app may tell the same whatever is typed (Rex,
//! a terminal), so an insert that never moved them gives [Inserted::confirmed] false, not an
//! error: a paste would type the text twice. The inserts known to be lost are refused before they
//! are sent, by a session that tells neither ([NotInserted::NoClient]).
//!
//! | | |
//! |---|---|
//! | macOS | InputMethodKit: `IMKServer`, an `IMKInputController` subclass, `insertText:replacementRange:` on its client; the app talks to it over a Unix socket in the user's temporary folder; Text Input Sources to register, enable and select it |
//! | Windows, Linux | none: [InputMethod::bundled] is `None`, [InputMethod::at] and [serve] say why (a TSF text service and an IBus engine could, later) |

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::{Error, platform};

pub(crate) mod bundle;

pub(crate) use bundle::Bundle;
use bundle::check;
pub use bundle::info_plist;

/// The input method's controller class, in every bundle's `InputMethodServerControllerClass`.
pub(crate) const CONTROLLER: &str = "NimboInputController";
/// How long [InputMethod::insert] waits for the field to show the text.
pub const WAIT: Duration = Duration::from_millis(250);

/// An input method bundle of the app's: where it is and what it is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InputMethod(pub(crate) Bundle);

/// How far the input method is from inserting, as [InputMethod::status] finds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Status {
  /// Not in `~/Library/Input Methods`, or macOS doesn't list it: [InputMethod::install].
  NotInstalled,
  /// Another build than the app's is installed: [InputMethod::install] replaces it.
  Outdated,
  /// Installed, not allowed yet: [InputMethod::enable] shows the consent sheet.
  Disabled,
  /// Allowed, not selected: [InputMethod::enable] selects it, with no sheet.
  Unselected,
  /// Allowed and selected: [InputMethod::insert] reaches the focused field.
  Ready,
}

/// The app whose field the input method types into, as macOS tells it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Client {
  /// Its bundle id: `com.apple.Terminal`; empty when it has none.
  pub bundle_id: String,
  /// Secure Input is on and that app holds it: a password field has the focus, or a terminal's
  /// Secure Keyboard Entry is on.
  pub secure: bool,
}

/// An insert that went to a field.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Inserted {
  /// Where it went.
  pub client: Client,
  /// The field showed the text: its caret moved past it, or its length grew by it. False when the
  /// field tells nothing, or the same as before (Rex, a terminal), where it most likely arrived
  /// but nothing says so, or when it changed by another length (it took a part: a length limit).
  pub confirmed: bool,
  /// From the request to the answer.
  pub took: Duration,
}

/// Why [InputMethod::insert] or [InputMethod::client] got no text in. Each but
/// [NotInserted::NoAnswer] leaves the field as it was, so the caller pastes instead.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum NotInserted {
  /// The input method isn't running: not [Status::Ready], or macOS hasn't started it again yet
  /// after an install (it does at the next change of focus).
  NotRunning,
  /// The input method isn't the app's, or the app isn't the input method's: signed by another
  /// team (an ad hoc build trusts any). Nothing was typed.
  Untrusted(String),
  /// No field has a live session with it, so nothing was sent: nothing focused, an app that
  /// takes no input methods, or a session macOS hasn't connected (it tells neither a selection
  /// nor a length): a page Safari just opened with its field focused and no click in it yet,
  /// Chrome's password fields. A paste reaches the field there.
  NoClient,
  /// The app in front, by its name, was open before it could know the input method, and has no
  /// session with it until the person quits and opens it again; nothing was sent. Told only by the
  /// process that called [InputMethod::install] or [InputMethod::enable].
  Reopen(String),
  /// Sent, and the answer didn't come in time or didn't read: the text may be in the field, so a
  /// paste may type it twice.
  NoAnswer(String),
}

impl std::fmt::Display for NotInserted {
  fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
    match self {
      Self::NotRunning => write!(f, "the input method isn't running"),
      Self::Untrusted(why) => write!(f, "not the app's input method: {why}"),
      Self::NoClient => write!(f, "no text field has the focus"),
      Self::Reopen(app) => write!(f, "{app} must be reopened to take text"),
      Self::NoAnswer(why) => write!(f, "the input method did not answer: {why}"),
    }
  }
}

impl std::error::Error for NotInserted {}

impl InputMethod {
  /// The input method in the app's bundle, the first one in `Contents/Library/Input Methods`;
  /// `None` without one, or off macOS.
  pub fn bundled() -> Option<Self> {
    let dir = platform::input_method::bundle_path()?.join("Contents/Library/Input Methods");
    let mut found: Vec<PathBuf> =
      std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    found.sort();
    found.into_iter().find_map(|p| Self::at(&p).ok())
  }

  /// The input method bundle at `path`: [Error::Invalid] when its Info.plist lacks what
  /// [info_plist] writes, [Error::Unsupported] off macOS.
  pub fn at(path: &Path) -> Result<Self, Error> {
    let plist = platform::input_method::info(path)?;
    check(&plist).map_err(Error::Invalid)?;
    Bundle::new(path, &plist).map(Self).map_err(Error::Invalid)
  }

  /// Its bundle id, also the input source's id.
  pub fn id(&self) -> &str {
    &self.0.id
  }

  /// Its bundle in the app.
  pub fn path(&self) -> &Path {
    &self.0.path
  }

  /// Where [InputMethod::install] puts it: `~/Library/Input Methods/<Name>.app`.
  pub fn installed_path(&self) -> PathBuf {
    platform::input_method::input_methods().join(self.0.dir_name())
  }

  /// What is left to do before it inserts; on the main thread (Text Input Sources asserts it).
  pub fn status(&self) -> Status {
    let installed = self.installed_path();
    match self.0.same_as(&installed) {
      None => Status::NotInstalled,
      Some(false) => Status::Outdated,
      Some(true) => platform::input_method::status(&self.0.id),
    }
  }

  /// Copies the bundle into `~/Library/Input Methods` over any other build there and registers it
  /// with macOS; nothing to copy when it is there already. Over another build it ends that build's
  /// process and, when selected, starts the new one and selects it again once it listens (within
  /// a second, after this returns), so the apps open sessions with it (they stay disconnected from
  /// an ended one otherwise). The sandboxed apps that keep a list of input sources without it lose
  /// that list and read a new one; one that had the focus with the old list takes no text until it
  /// is reopened ([NotInserted::Reopen]). On the main thread.
  pub fn install(&self) -> Result<(), Error> {
    let to = self.installed_path();
    if self.0.same_as(&to) == Some(true) {
      platform::input_method::register(&to)?;
      platform::input_method::drop_stale_caches(&self.0.id);
      return Ok(());
    }

    bundle::copy(&self.0.path, &to).map_err(|e| Error::System(format!("{}: {e}", to.display())))?;
    platform::input_method::ended(&self.0.id);
    platform::input_method::register(&to)?;
    platform::input_method::drop_stale_caches(&self.0.id);
    platform::input_method::restart(&to, &self.0.id);
    Ok(())
  }

  /// Allows and selects it, the status after: [Status::Disabled] while the consent sheet waits for
  /// the person (System Settings opens with it; nimbo selects the input method once they allow
  /// it, up to ten minutes later), [Status::Ready] once selected. A copy deleted by hand leaves it
  /// allowed: back again, it is selected within a second, with no sheet. [Error::Invalid] when it
  /// isn't installed. Call it from the person's click: each call (but one within 3 s of the last)
  /// quits System Settings and asks again. On the main thread.
  pub fn enable(&self) -> Result<Status, Error> {
    match self.status() {
      Status::NotInstalled | Status::Outdated => Err(Error::Invalid("not installed".into())),
      Status::Disabled => platform::input_method::enable(&self.0.id).map(|()| Status::Disabled),
      Status::Unselected => platform::input_method::select(&self.0.id).map(|()| Status::Ready),
      Status::Ready => Ok(Status::Ready),
    }
  }

  /// Turns it off and deletes its copy in `~/Library/Input Methods`, for an app's uninstall; on
  /// the main thread.
  pub fn uninstall(&self) -> Result<(), Error> {
    platform::input_method::disable(&self.0.id);
    platform::input_method::ended(&self.0.id);
    let to = self.installed_path();
    match std::fs::remove_dir_all(&to) {
      Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
        Err(Error::System(format!("{}: {e}", to.display())))
      }
      _ => Ok(()),
    }
  }

  /// Types `text` into the focused field, waiting up to [WAIT] for it to show there (see the
  /// module docs); from any thread, best not the main one, which waits that long. An empty text
  /// changes nothing (the selection stays) and is confirmed.
  pub fn insert(&self, text: &str) -> Result<Inserted, NotInserted> {
    platform::input_method::insert(&self.0.id, text)
  }

  /// The app whose field has the focus for the input method, without typing; from any thread.
  pub fn client(&self) -> Result<Client, NotInserted> {
    platform::input_method::client(&self.0.id)
  }
}

/// Runs the input method: the `main` of its binary, which macOS starts from its bundle. Returns
/// only when it can't run, with why: not started from an input method bundle, off macOS.
pub fn serve() -> Error {
  platform::input_method::serve()
}
