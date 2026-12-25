// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Notifications the OS shows for the app: a banner with a title and a body ([Notification]),
//! posted from any thread ([post]) while [crate::app] runs; macOS and Linux keep it in their list
//! of them. One posted with the id of an earlier one replaces it ([Notification::id]): a reminder
//! and its update take one place.
//!
//! | | shown by | when not [available] | the user's choice |
//! |---|---|---|---|
//! | macOS | `UNUserNotificationCenter`: a banner, then Notification Center, with the default sound | a bare binary: it needs the app bundle the process runs from (`cargo run` is none) | asked once ([request_access], else the first [post]); System Settings → Notifications |
//! | Windows | a balloon of the app's tray icon (`Shell_NotifyIconW`, `NIF_INFO`), shown as a toast on Windows 10 and 11, not kept in the notification center (Windows 11 24H2); with no tray, of an icon of its own, kept in the notification area until the app ends | — | Settings → System → Notifications; Do Not Disturb (Focus Assist) holds it |
//! | Linux | `org.freedesktop.Notifications` on the session bus (GIO): the desktop's notification server, the app named by its desktop entry | — | the desktop's settings |
//!
//! macOS shows one while the app is in front too, as Windows and Linux do. Windows shows one
//! balloon at a time: each replaces the one showing, and the id goes unused. Where the OS turns
//! one down later (macOS: the user said no, or Launch Services doesn't know the bundle, as one
//! under `/tmp`; Linux: no server runs), it shows nothing and logs the error as a warning.
//!
//! In a process that never runs [crate::app] (tests, the [crate::Harness]) none is posted:
//! [available] says so.

use std::time::Duration;

use crate::diag::say;
use crate::permissions::Access;
use crate::platform::notification as imp;
use crate::{Error, runloop};

/// A notification to [post]: its title, the text under it and the id of the one it replaces.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notification {
  pub(crate) title: String,
  pub(crate) body: String,
  pub(crate) id: Option<String>,
}

impl Notification {
  /// A notification with this title and no body.
  pub fn new(title: impl Into<String>) -> Self {
    Self { title: title.into(), body: String::new(), id: None }
  }

  /// The text under the title.
  pub fn body(self, body: impl Into<String>) -> Self {
    Self { body: body.into(), ..self }
  }

  /// Replaces the one posted with this id, shown or listed, and shows anew (macOS: the request's
  /// identifier; Linux: the earlier one closed); without one, each adds its own. Windows keeps no
  /// id: each balloon replaces the one showing.
  pub fn id(self, id: impl Into<String>) -> Self {
    Self { id: Some(id.into()), ..self }
  }
}

/// [Error::Unsupported] with the reason when this process can't post: no app runs, or macOS
/// runs it as a bare binary, not from an app bundle.
pub fn available() -> Result<(), Error> {
  if !runloop::started() {
    return Err(Error::Unsupported("notifications need the app running: nimbo::app".into()));
  }

  imp::available().map_err(Error::Unsupported)
}

/// Shows `n`, from any thread: handed to the main thread's loop, which posts it to the OS. The
/// first one on macOS asks the user to allow them ([request_access]) and shows once allowed.
pub fn post(n: Notification) -> Result<(), Error> {
  available()?;
  runloop::after(Duration::ZERO, move || {
    if let Err(e) = imp::post(&n.title, &n.body, n.id.as_deref()) {
      say!(Warn, "notification: {e}");
    }
  });
  Ok(())
}

/// Whether the user lets the app post; asks nothing. [Access::Restricted] where it can't
/// ([available]); granted on Windows and Linux, which ask nothing.
pub fn access() -> Access {
  match available() {
    Ok(()) => imp::access(),
    Err(_) => Access::Restricted,
  }
}

/// Asks the user to allow notifications (macOS shows its prompt once ever per app; later calls
/// answer at once with the decision); `done` gets the answer on the main thread. False at once
/// where the app can't post ([available]); elsewhere `done` gets true at once.
pub fn request_access(done: impl FnOnce(bool) + Send + 'static) {
  match available() {
    Ok(()) => imp::request_access(Box::new(done)),
    Err(_) => done(false),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn built_by_its_fields() {
    let n = Notification::new("Export finished").body("12 photos").id("export");
    assert_eq!((n.title.as_str(), n.body.as_str()), ("Export finished", "12 photos"));
    assert_eq!(n.id.as_deref(), Some("export"));
    assert_eq!(Notification::new("Saved").id, None);
  }

  /// A test runs no app: nothing is posted, asked or shown.
  #[test]
  fn unavailable_without_an_app() {
    assert!(matches!(available(), Err(Error::Unsupported(_))));
    assert!(matches!(post(Notification::new("Hidden")), Err(Error::Unsupported(_))));
    assert_eq!(access(), Access::Restricted);
    let (tx, rx) = std::sync::mpsc::channel();
    request_access(move |granted| tx.send(granted).unwrap());
    assert_eq!(rx.try_recv(), Ok(false));
  }
}
