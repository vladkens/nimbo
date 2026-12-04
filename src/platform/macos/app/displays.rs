// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The displays on macOS ([crate::system::displays]): `NSScreen`'s, flipped to y down from the
//! primary's top-left corner, and their changes from AppKit's
//! `NSApplicationDidChangeScreenParametersNotification`.

use std::cell::RefCell;

use objc2::rc::Retained;
use objc2::runtime::NSObject;
use objc2::{AnyThread, MainThreadMarker, define_class, msg_send, sel};
use objc2_app_kit::{NSApplicationDidChangeScreenParametersNotification, NSScreen};
use objc2_foundation::{NSNotification, NSNotificationCenter, NSRect};

use crate::geom::Rect;
use crate::system::{Change, Display, notice};

define_class!(
  // SAFETY: NSObject has no subclassing requirements, and `Observer` does not implement `Drop`.
  #[unsafe(super = NSObject)]
  #[name = "NimboDisplaysObserver"]
  struct Observer;

  impl Observer {
    #[unsafe(method(changed:))]
    fn changed(&self, _: &NSNotification) {
      notice(Change::Displays);
    }
  }
);

thread_local! {
  /// The observer while watched, on the main thread, where AppKit posts the notification.
  static OBSERVER: RefCell<Option<Retained<Observer>>> = const { RefCell::new(None) };
}

/// The screens, the primary (the menu bar's, AppKit's first) first; none off the main thread.
pub fn displays() -> Vec<Display> {
  let Some(mtm) = MainThreadMarker::new() else { return Vec::new() };
  let screens = NSScreen::screens(mtm);
  let top = screens.firstObject().map_or(0.0, |s| s.frame().size.height);
  let flip = |r: NSRect| {
    let y = top - r.origin.y - r.size.height;
    Rect::new(r.origin.x as f32, y as f32, r.size.width as f32, r.size.height as f32)
  };

  let display = |s: Retained<NSScreen>| Display {
    name: s.localizedName().to_string(),
    frame: flip(s.frame()),
    visible_frame: flip(s.visibleFrame()),
    scale: s.backingScaleFactor() as f32,
  };
  screens.into_iter().map(display).collect()
}

pub fn watch() -> Result<(), String> {
  if OBSERVER.with_borrow(Option::is_some) {
    return Ok(());
  }

  // SAFETY: NSObject's `init`.
  let observer: Retained<Observer> = unsafe { msg_send![Observer::alloc(), init] };
  let name = unsafe { NSApplicationDidChangeScreenParametersNotification };
  // SAFETY: the observer has the method, taking a notification; `unwatch` removes it.
  unsafe {
    NSNotificationCenter::defaultCenter().addObserver_selector_name_object(
      &observer,
      sel!(changed:),
      Some(name),
      None,
    )
  };
  OBSERVER.set(Some(observer));
  Ok(())
}

pub fn unwatch() {
  if let Some(observer) = OBSERVER.take() {
    // SAFETY: the observer `watch` added.
    unsafe { NSNotificationCenter::defaultCenter().removeObserver(&observer) };
  }
}
