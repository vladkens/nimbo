// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Notifications on macOS ([crate::notification]): `UNUserNotificationCenter`, sent by name, its
//! framework loaded at the first use as AVFoundation is ([super::permissions]: most apps never
//! post, and it would load at every launch). The center exists only for an app bundle (in a bare
//! binary it raises an exception), and its delegate has a notification shown while the app is in
//! front too. Its answers come on a queue of its own.

use std::ptr::NonNull;
use std::sync::{Mutex, Once, OnceLock, mpsc};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use block2::{Block, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObject};
use objc2::{AnyThread, class, define_class, msg_send};
use objc2_foundation::{NSBundle, NSError, NSString, ns_string};

use super::in_bundle;
use crate::diag::say;
use crate::permissions::Access;

/// `UNAuthorizationOptionSound | UNAuthorizationOptionAlert`.
const ASK: usize = 1 << 1 | 1 << 2;
/// `UNNotificationPresentationOptionSound | List | Banner` (`List` and `Banner`: macOS 11).
const SHOWN: usize = 1 << 1 | 1 << 3 | 1 << 4;

define_class!(
  // SAFETY: NSObject has no subclassing requirements, and `Delegate` does not implement `Drop`.
  #[unsafe(super = NSObject)]
  #[name = "NimboNotificationDelegate"]
  struct Delegate;

  impl Delegate {
    /// A notification of the app's while it is in front: shown as it would be in the
    /// background, not dropped.
    #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
    fn will_present(&self, _: &AnyObject, _: &AnyObject, done: &Block<dyn Fn(usize)>) {
      done.call((SHOWN,));
    }
  }
);

/// UserNotifications, loaded at the first use; false when it can't be.
fn loaded() -> bool {
  static LOADED: OnceLock<bool> = OnceLock::new();
  let path = ns_string!("/System/Library/Frameworks/UserNotifications.framework");
  // SAFETY: a system framework, whose initializers are Apple's.
  let load = || NSBundle::bundleWithPath(path).is_some_and(|b| unsafe { b.load() });
  *LOADED.get_or_init(load)
}

pub fn available() -> Result<(), String> {
  if !in_bundle() {
    return Err("notifications need the app bundle; this runs as a bare binary".into());
  }

  match loaded() {
    true => Ok(()),
    false => Err("UserNotifications.framework did not load".into()),
  }
}

/// The app's notification center, with our delegate from its first use on (kept for the
/// process: the center holds it weakly).
fn center() -> Retained<AnyObject> {
  static DELEGATE: Once = Once::new();
  // SAFETY: a class method of the framework loaded ([available]), in an app bundle.
  let center: Retained<AnyObject> =
    unsafe { msg_send![class!(UNUserNotificationCenter), currentNotificationCenter] };
  DELEGATE.call_once(|| {
    // SAFETY: a plain NSObject subclass.
    let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(), init] };
    // SAFETY: an object that answers the delegate's one method it implements.
    let _: () = unsafe { msg_send![&*center, setDelegate: &*delegate] };
    std::mem::forget(delegate);
  });
  center
}

fn describe(e: *mut NSError) -> String {
  // SAFETY: an error the framework passes, or null.
  match unsafe { e.as_ref() } {
    Some(e) => format!("{} (code {})", e.localizedDescription(), e.code()),
    None => "no error given".into(),
  }
}

/// Asks for the user's leave (a prompt only the first time), then `then` with the answer and
/// the error, on the center's queue.
fn ask(then: impl Fn(bool, *mut NSError) + 'static) {
  let block = RcBlock::new(move |granted: Bool, e: *mut NSError| then(granted.as_bool(), e));
  // SAFETY: the options and a block, which the method copies.
  let _: () = unsafe {
    msg_send![&*center(), requestAuthorizationWithOptions: ASK, completionHandler: &*block]
  };
}

/// The request of a notification: its content (title, body, the default sound) under its id, a
/// fresh one without, delivered now (no trigger).
fn request(title: &str, body: &str, id: Option<&str>) -> Retained<AnyObject> {
  let id = id.map(str::to_owned).unwrap_or_else(|| {
    let t = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("nimbo.{}", t.as_nanos())
  });
  // SAFETY: the framework's classes, loaded ([available]); setters taking strings and a sound.
  unsafe {
    let content: Retained<AnyObject> = msg_send![class!(UNMutableNotificationContent), new];
    let _: () = msg_send![&*content, setTitle: &*NSString::from_str(title)];
    let _: () = msg_send![&*content, setBody: &*NSString::from_str(body)];
    let sound: Retained<AnyObject> = msg_send![class!(UNNotificationSound), defaultSound];
    let _: () = msg_send![&*content, setSound: &*sound];
    let id = NSString::from_str(&id);
    let none: Option<&AnyObject> = None;
    msg_send![class!(UNNotificationRequest), requestWithIdentifier: &*id, content: &*content,
      trigger: none]
  }
}

pub fn post(title: &str, body: &str, id: Option<&str>) -> Result<(), String> {
  let request = request(title, body, id);
  ask(move |granted, e| {
    if !granted {
      let why = match e.is_null() {
        true => "not allowed: System Settings → Notifications".into(),
        false => describe(e),
      };

      return say!(Warn, "notification: {why}");
    }

    let done = RcBlock::new(|e: *mut NSError| {
      if !e.is_null() {
        say!(Warn, "notification: {}", describe(e));
      }
    });
    // SAFETY: a request and a block, which the method copies.
    let _: () = unsafe {
      msg_send![&*center(), addNotificationRequest: &*request, withCompletionHandler: &*done]
    };
  });
  Ok(())
}

/// The center's `authorizationStatus`, waited for; provisional and ephemeral leave count as
/// granted, as they show.
pub fn access() -> Access {
  let (tx, rx) = mpsc::channel();
  let block = RcBlock::new(move |settings: NonNull<AnyObject>| {
    // SAFETY: the settings the framework passes; a plain getter.
    let status: isize = unsafe { msg_send![settings.as_ref(), authorizationStatus] };
    let _ = tx.send(status);
  });
  // SAFETY: a block, which the method copies.
  let _: () =
    unsafe { msg_send![&*center(), getNotificationSettingsWithCompletionHandler: &*block] };
  match rx.recv_timeout(Duration::from_secs(5)) {
    Ok(1) => Access::Denied,
    Ok(2..) => Access::Granted,
    _ => Access::NotDetermined,
  }
}

/// `done` goes to the main thread from the center's queue.
pub fn request_access(done: Box<dyn FnOnce(bool) + Send>) {
  let done = Mutex::new(Some(done));
  ask(move |granted, _| {
    if let Some(done) = done.lock().ok().and_then(|mut d| d.take()) {
      super::post(Duration::ZERO, Box::new(move || done(granted)));
    }
  });
}

#[cfg(test)]
mod tests {
  use objc2::ClassType;

  use super::*;

  /// The test binary is no bundle: the center, which would raise, is never reached.
  #[test]
  fn unavailable_unbundled() {
    assert!(available().unwrap_err().contains("bare binary"));
  }

  #[test]
  fn the_delegate_class_registers() {
    assert_eq!(Delegate::class().name().to_str(), Ok("NimboNotificationDelegate"));
  }
}
