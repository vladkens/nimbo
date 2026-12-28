// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What the OS lets the app do to other apps and devices, where it asks the user first: macOS's
//! Privacy & Security. Accessibility is what an event tap ([crate::hotkey]) and posting keys
//! ([crate::keys::post]) need; Secure Input, which a password field turns on, keeps keys from
//! both; the microphone is AVFoundation's to grant (AVFoundation loaded at the first call, not
//! at launch); recording the system's audio (a Core Audio process tap, macOS 14.4+) is TCC's, read
//! and asked through its private calls, as Apple offers none. Windows and Linux are taken as asking
//! nothing: everything is granted there, no pane opens and Secure Input is never on (Windows'
//! microphone switch in Settings › Privacy isn't read yet).

use crate::{Error, open, platform};

/// A pane of System Settings › Privacy & Security.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Pane {
  /// Controlling the computer: event taps that change events, posting keys, reading other apps'
  /// windows. System & App Protection Override on macOS 27.3+ (Device Control and Data Access on
  /// 27.0 to 27.2), at the same URL.
  Accessibility,
  Microphone,
  /// Listening to the keyboard while other apps have it (a listen-only event tap).
  InputMonitoring,
  /// Paste from Other Apps (macOS 15.4+): reading the clipboard without asking
  /// ([crate::clipboard::SystemClipboard::readable]).
  Pasteboard,
  /// Screen & System Audio Recording's System Audio Recording Only list (macOS 14.4+):
  /// [system_audio].
  SystemAudio,
}

impl Pane {
  /// The pane's URL, which [open_pane] opens.
  pub fn url(self) -> &'static str {
    match self {
      Self::Accessibility => {
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
      }
      Self::Microphone => {
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"
      }
      Self::InputMonitoring => {
        "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent"
      }
      Self::Pasteboard => {
        "x-apple.systempreferences:com.apple.preference.security?Privacy_Pasteboard"
      }
      // The anchor System Settings lists for "Allow applications to record your system audio"
      // (its PrivacySecurity.searchTerms on macOS 27.2); not opened on 14.4 to 26 yet.
      Self::SystemAudio => {
        "x-apple.systempreferences:com.apple.preference.security?Privacy_AudioCapture"
      }
    }
  }
}

/// Whether the app has Accessibility access; always on Windows and Linux. On macOS 27.3+ that is
/// System & App Protection Override with Override System Protections, control of every app:
/// Choose Apps, control of some, is not enough for an event tap or posted keys, and reads false.
/// Asks nothing. It is Apple's own check, which may answer a running app as before the access was
/// given, on 27.3+ always: such an app offers to start itself again.
pub fn accessibility() -> bool {
  platform::permissions::accessibility(false)
}

/// [accessibility], and when the app has not got it, macOS shows its dialog pointing the user
/// to System Settings (once per launch is enough: the answer comes later, in System Settings).
///
/// macOS 27.3+ shows no dialog to an app that isn't an assistive technology, and notes it as
/// recently denied: this opens System Settings at System & App Protection Override instead, where
/// the user adds the app by hand. Not listed there, the app is under "+" › Recently Requested;
/// they pick Override System Protections, not Choose Apps, confirm each of the four warnings with
/// OK (all four are one grant), then Allow and their password. Call it from a button the user
/// clicks, not at launch.
pub fn request_accessibility() -> bool {
  let trusted = platform::permissions::accessibility(true);
  if !trusted && !platform::permissions::accessibility_prompts() {
    let _ = open_pane(Pane::Accessibility);
  }

  trusted
}

/// Whether [request_accessibility] shows the system's dialog: false on macOS 27.3+, where it
/// opens System Settings and the user adds the app by hand, so an app says how; true elsewhere.
pub fn accessibility_prompts() -> bool {
  platform::permissions::accessibility_prompts()
}

/// Opens `pane` in System Settings, for the user to allow the app there; nothing elsewhere.
pub fn open_pane(pane: Pane) -> Result<(), Error> {
  match cfg!(target_os = "macos") {
    true => open::url(pane.url()),
    false => Ok(()),
  }
}

/// Some app holds Secure Input (a password field, a terminal's secure keyboard entry): keys
/// don't reach event taps, and posted ones may not arrive.
pub fn secure_input() -> bool {
  platform::permissions::secure_input()
}

/// What the user decided about a device the app asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Access {
  Granted,
  /// The user said no; System Settings changes it ([open_pane]).
  Denied,
  /// A policy (parental controls, a device profile) keeps it, or the system has no such
  /// permission ([system_audio] before macOS 14.4); the user can't change it.
  Restricted,
  /// Never asked: the first use (or [request_microphone], [request_system_audio]) shows the
  /// system's prompt.
  NotDetermined,
}

/// Whether the app may record from the microphone; asks nothing.
pub fn microphone() -> Access {
  platform::permissions::microphone()
}

/// Shows the system's prompt for the microphone, once ever per app (later calls answer at once
/// with the decision); `done` gets the answer on the main thread, while the app runs. Elsewhere
/// `done` gets true at once.
pub fn request_microphone(done: impl FnOnce(bool) + Send + 'static) {
  platform::permissions::request_microphone(Box::new(done));
}

/// Whether the app may record other apps' sound (System Audio Recording Only); asks nothing.
/// [Access::Restricted] before macOS 14.4, [Access::NotDetermined] when macOS lacks the private
/// calls for it (a denied process tap then records zeros). Granted elsewhere.
pub fn system_audio() -> Access {
  platform::permissions::system_audio()
}

/// Shows the system's prompt for recording other apps' sound, with the app's
/// `NSAudioCaptureUsageDescription`, once ever per app; `done` gets the answer on the main thread,
/// and false at once where macOS can't ask ([system_audio]). Elsewhere `done` gets true at once.
pub fn request_system_audio(done: impl FnOnce(bool) + Send + 'static) {
  platform::permissions::request_system_audio(Box::new(done));
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn panes_are_privacy_anchors() {
    for (pane, anchor) in [
      (Pane::Accessibility, "Privacy_Accessibility"),
      (Pane::Microphone, "Privacy_Microphone"),
      (Pane::InputMonitoring, "Privacy_ListenEvent"),
      (Pane::Pasteboard, "Privacy_Pasteboard"),
      (Pane::SystemAudio, "Privacy_AudioCapture"),
    ] {
      let url = pane.url();
      assert!(url.starts_with("x-apple.systempreferences:com.apple.preference.security?"));
      assert!(url.ends_with(&format!("?{anchor}")), "{url}");
    }
  }

  /// Reading needs no permission and never prompts.
  #[test]
  fn reading_never_prompts() {
    let (trusted, secure, mic) = (accessibility(), secure_input(), microphone());
    let audio = system_audio();
    if !cfg!(target_os = "macos") {
      assert!(trusted && !secure && mic == Access::Granted && audio == Access::Granted);
    }
  }
  /// Elsewhere nothing asks: the request is granted and no pane opens.
  #[cfg(not(target_os = "macos"))]
  #[test]
  fn elsewhere_nothing_asks() {
    assert!(request_accessibility());
    assert_eq!(open_pane(Pane::Accessibility), Ok(()));
    let (tx, rx) = std::sync::mpsc::channel();
    request_system_audio(move |granted| tx.send(granted).unwrap());
    assert_eq!(rx.try_recv(), Ok(true));
  }
}
