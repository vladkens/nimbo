// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The session on macOS ([crate::system]): sleep and wake from `NSWorkspace`'s notifications, the
//! screen's lock from the distributed `com.apple.screenIsLocked` and `com.apple.screenIsUnlocked`
//! and the workspace's session resigned or active (another user's in front), and the lock as it
//! is from `CGSessionCopyCurrentDictionary`.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{AnyThread, define_class, msg_send, sel};
use objc2_app_kit::{
  NSWorkspace, NSWorkspaceDidWakeNotification, NSWorkspaceSessionDidBecomeActiveNotification,
  NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceWillSleepNotification,
};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::{
  NSDistributedNotificationCenter, NSNotification, NSNotificationSuspensionBehavior, NSString,
};

use crate::system::{Change, State, told};

define_class!(
  // SAFETY: NSObject has no subclassing requirements, and `Observer` does not implement `Drop`.
  #[unsafe(super = NSObject)]
  #[name = "NimboSessionObserver"]
  struct Observer;

  impl Observer {
    #[unsafe(method(willSleep:))]
    fn will_sleep(&self, _: &NSNotification) {
      told(State::Asleep, true);
    }

    #[unsafe(method(didWake:))]
    fn did_wake(&self, _: &NSNotification) {
      told(State::Asleep, false);
    }

    #[unsafe(method(locked:))]
    fn locked(&self, _: &NSNotification) {
      told(State::Locked, true);
    }

    #[unsafe(method(unlocked:))]
    fn unlocked(&self, _: &NSNotification) {
      told(State::Locked, false);
    }
  }
);

thread_local! {
  /// The observers while watched (on the main thread, where the centers call them back): the
  /// sleep's, for both its kinds, and the lock's.
  static SLEEP: RefCell<Option<Retained<Observer>>> = const { RefCell::new(None) };
  static LOCK: RefCell<Option<Retained<Observer>>> = const { RefCell::new(None) };
}

/// Starts telling `kind`: the sleep and the wake both for either, as a sleep is known over only
/// once its wake came.
pub fn watch(kind: Change) -> Result<(), String> {
  match kind {
    Change::Sleep | Change::Wake => watch_sleep(),
    _ => watch_lock(),
  }

  Ok(())
}

fn watch_sleep() {
  if SLEEP.with_borrow(Option::is_some) {
    return;
  }

  let observer = observer();
  let center = NSWorkspace::sharedWorkspace().notificationCenter();
  // SAFETY: two notification names AppKit exports.
  let names = unsafe { [NSWorkspaceWillSleepNotification, NSWorkspaceDidWakeNotification] };
  for (name, sel) in names.into_iter().zip([sel!(willSleep:), sel!(didWake:)]) {
    // SAFETY: the observer has the method, taking a notification; `unwatch` removes it.
    unsafe { center.addObserver_selector_name_object(&observer, sel, Some(name), None) };
  }

  SLEEP.set(Some(observer));
}

/// The screen's lock, delivered at once as a menu-bar app is always in the background, where the
/// distributed center holds back notifications by default; and the session's.
fn watch_lock() {
  if LOCK.with_borrow(Option::is_some) {
    return;
  }

  let observer = observer();
  let center = NSDistributedNotificationCenter::defaultCenter();
  let now = NSNotificationSuspensionBehavior::DeliverImmediately;
  let screen =
    [("com.apple.screenIsLocked", sel!(locked:)), ("com.apple.screenIsUnlocked", sel!(unlocked:))];
  for (name, sel) in screen {
    let name = NSString::from_str(name);
    // SAFETY: as in `watch_sleep`.
    unsafe {
      center.addObserver_selector_name_object_suspensionBehavior(
        &observer,
        sel,
        Some(&name),
        None,
        now,
      );
    }
  }

  let center = NSWorkspace::sharedWorkspace().notificationCenter();
  // SAFETY: two notification names AppKit exports.
  let names = unsafe {
    [NSWorkspaceSessionDidResignActiveNotification, NSWorkspaceSessionDidBecomeActiveNotification]
  };
  for (name, sel) in names.into_iter().zip([sel!(locked:), sel!(unlocked:)]) {
    // SAFETY: as in `watch_sleep`.
    unsafe { center.addObserver_selector_name_object(&observer, sel, Some(name), None) };
  }

  LOCK.set(Some(observer));
}

fn observer() -> Retained<Observer> {
  // SAFETY: NSObject's `init`.
  unsafe { msg_send![Observer::alloc(), init] }
}

/// Stops both, each observer removed from every center it was added to.
pub fn unwatch() {
  let workspace = NSWorkspace::sharedWorkspace().notificationCenter();
  if let Some(observer) = SLEEP.take() {
    // SAFETY: the observer `watch_sleep` added, for every name.
    unsafe { workspace.removeObserver(&observer) };
  }

  if let Some(observer) = LOCK.take() {
    // SAFETY: the observer `watch_lock` added, for every name of both centers.
    unsafe { workspace.removeObserver(&observer) };
    unsafe { NSDistributedNotificationCenter::defaultCenter().removeObserver(&observer) };
  }
}

/// The session's `CGSSessionScreenIsLocked`, or its `kCGSSessionOnConsoleKey` false (another
/// user's session in front); false without a session (a process outside the window server's).
pub fn screen_locked() -> bool {
  let Some(dict) = CGSessionCopyCurrentDictionary() else { return false };
  // SAFETY: the session's dictionary has string keys.
  let dict: CFRetained<CFDictionary<CFString, CFType>> =
    unsafe { CFRetained::cast_unchecked(dict) };
  let flag = |key: &str| {
    let v = dict.get(&CFString::from_str(key))?;
    v.downcast_ref::<CFBoolean>().map(|b| b.as_bool())
  };
  flag("CGSSessionScreenIsLocked") == Some(true) || flag("kCGSSessionOnConsoleKey") == Some(false)
}

#[cfg(test)]
mod tests {
  use objc2_foundation::NSNotificationName;

  use super::*;
  use crate::system::is;

  /// The workspace's sleep and wake reach the state, as a VM can't sleep to show it (macOS 27's
  /// `pmset sleepnow` fails with 0xe00002e2); posted on this thread, they come back on it.
  #[test]
  fn the_workspace_tells_sleep_and_wake() {
    std::thread::spawn(|| {
      watch(Change::Wake).unwrap();
      let center = NSWorkspace::sharedWorkspace().notificationCenter();
      // SAFETY: AppKit's names, posted with no object.
      let post =
        |name: &NSNotificationName| unsafe { center.postNotificationName_object(name, None) };
      post(unsafe { NSWorkspaceWillSleepNotification });
      assert!(is(State::Asleep));
      post(unsafe { NSWorkspaceDidWakeNotification });
      assert!(!is(State::Asleep));
      unwatch();
      post(unsafe { NSWorkspaceWillSleepNotification });
      assert!(!is(State::Asleep), "no longer watched");
    })
    .join()
    .unwrap();
  }
}
