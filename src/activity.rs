// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Work the person waits for or watches ([begin]), as `ProcessInfo.beginActivity(options:reason:)`:
//! an export at full speed and the system awake ([ActivityOptions::USER_INITIATED]), or a video, a
//! presentation or a recording with the screen kept on too
//! ([ActivityOptions::IDLE_DISPLAY_SLEEP_DISABLED]). Its [Activity], held on any thread, holds
//! them until it is dropped or the app quits.
//!
//! | | user-initiated | display on |
//! |---|---|---|
//! | macOS | `NSProcessInfo` `beginActivityWithOptions:` `NSActivityUserInitiated`: no App Nap (an Accessory app out of view is otherwise throttled), no idle sleep | `NSActivityIdleDisplaySleepDisabled`, a `PreventUserIdleDisplaySleep` assertion (`pmset -g assertions`) |
//! | Windows | a power request (`PowerCreateRequest`), the system required: no idle sleep | the display required too (`powercfg /requests`) |
//! | Linux | the portal's `Inhibit` of suspend, else GNOME's session manager's | of idle too, else the screensaver's `Inhibit` |

use std::ops::BitOr;

use crate::platform::activity as imp;

/// What an activity holds, combined with `|`, named as `ProcessInfo.ActivityOptions`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActivityOptions(u8);

impl ActivityOptions {
  /// Work the person started and waits for: the system doesn't slow the app (App Nap) nor sleep
  /// while the person is away.
  pub const USER_INITIATED: Self = Self(1);
  /// The screen stays on, neither dimmed nor turned off while the person doesn't touch the
  /// computer, and so the system awake: a video, a presentation, a recording.
  pub const IDLE_DISPLAY_SLEEP_DISABLED: Self = Self(2);

  pub const fn contains(self, other: Self) -> bool {
    self.0 & other.0 == other.0
  }
}

impl BitOr for ActivityOptions {
  type Output = Self;

  fn bitor(self, other: Self) -> Self {
    Self(self.0 | other.0)
  }
}

/// Work under way; it ends when dropped. `Send`: begun on one thread, held and dropped on
/// another.
#[must_use = "the activity ends when dropped"]
pub struct Activity(Option<imp::Token>);

/// Starts an activity holding `options`, `reason` saying what for, as the system's tools show it
/// (`pmset -g assertions`, `powercfg /requests`, `gnome-session-inhibit --list`).
pub fn begin(options: ActivityOptions, reason: &str) -> Activity {
  Activity(Some(imp::begin(options, reason)))
}

impl Drop for Activity {
  fn drop(&mut self) {
    if let Some(t) = self.0.take() {
      imp::end(t);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::ActivityOptions as O;

  /// An activity begun on one thread ends on another.
  #[test]
  fn an_activity_moves_across_threads() {
    let a = super::begin(O::USER_INITIATED, "nimbo test");
    std::thread::spawn(move || drop(a)).join().unwrap();
  }

  /// One holding the display too begins and ends.
  #[test]
  fn an_activity_holds_the_display() {
    let a = super::begin(O::USER_INITIATED | O::IDLE_DISPLAY_SLEEP_DISABLED, "nimbo test");
    drop(a);
  }

  /// The options combine, each found in the union and neither in the other alone.
  #[test]
  fn the_options_combine() {
    let (user, display) = (O::USER_INITIATED, O::IDLE_DISPLAY_SLEEP_DISABLED);
    let both = user | display;
    assert!(both.contains(user) && both.contains(display) && both.contains(both));
    assert!(!user.contains(display) && !display.contains(user) && !user.contains(both));
    assert_eq!(user | user, user);
  }
}
