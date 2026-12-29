// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What a menu-bar app needs on macOS besides its windows ([super::shell]): the status item and its
//! menu ([tray]), context menus ([menu]), global hotkeys ([hotkey]: an event tap with Carbon's
//! hotkeys as the fallback), launch at login ([autostart]: SMAppService), notifications
//! ([notification]), work from other threads on the main thread ([post()]), and the Dock
//! ([Presence], its icon bouncing for attention, its badge and icon); links and files opened
//! ([open]), Accessibility, Secure Input and the microphone ([permissions]), secrets in the
//! keychain ([keychain]), shortcuts posted to the app in focus ([post]), where the user types
//! ([focus]) and with which input source ([input_source]), the pasteboard for a paste ([paste]),
//! what an uninstall resets ([uninstall]), and a microphone's transport and the lid and their
//! changes ([hardware]), with the session's sleep and lock ([session]), the network ([network]) and
//! the displays ([displays]).

pub mod activity;
pub mod autostart;
pub mod desktop;
mod displays;
pub mod focus;
pub mod hardware;
pub mod hotkey;
pub mod input_method;
pub mod input_source;
pub mod keychain;
pub mod menu;
mod network;
pub mod notification;
pub mod open;
pub mod paste;
pub mod permissions;
pub mod post;
mod session;
pub mod spell;
pub mod tray;
pub mod uninstall;

use std::cell::{Cell, RefCell};
use std::time::Duration;

use objc2::rc::Retained;
use objc2::{AllocAnyThread, MainThreadMarker};
use objc2_app_kit::{
  NSApplication, NSApplicationActivationPolicy, NSImage, NSRequestUserAttentionType,
};
use objc2_core_graphics::CGEventFlags;
use objc2_foundation::{NSBundle, NSData, NSString};

use crate::shell::{Presence, UserAttentionType};
use crate::window::ShownIcon;
use crate::{Event, Modifiers, Png};

thread_local! {
  static PRESENCE: Cell<Presence> = const { Cell::new(Presence::Regular) };
  /// The app's icon in place of the bundle's ([set_icon]).
  static ICON: RefCell<Option<Retained<NSImage>>> = const { RefCell::new(None) };
}

pub fn set_presence(p: Presence) {
  PRESENCE.set(p);
  sync_presence();
}

/// Regular while the app is or a window is shown, else accessory (no Dock icon, no ⌘Tab).
pub(super) fn sync_presence() {
  let regular = PRESENCE.get() == Presence::Regular || super::shell::any_shown();
  let policy = match regular {
    true => NSApplicationActivationPolicy::Regular,
    false => NSApplicationActivationPolicy::Accessory,
  };

  let ns_app = NSApplication::sharedApplication(super::mtm());
  if ns_app.activationPolicy() != policy {
    ns_app.setActivationPolicy(policy);
    // The Dock makes the tile with the bundle's icon, a moment later: one taken away and made
    // again at once loses an icon set in its first 0.3 s (macOS 27.2, 2026-12-29).
    if regular && ICON.with_borrow(Option::is_some) {
      post(Duration::ZERO, Box::new(show_icon));
      post(Duration::from_secs(1), Box::new(show_icon));
    }
  }
}

/// The Dock icon bounces, AppKit's request's number to cancel it by; `None` while the app is
/// active, where AppKit asks nothing.
pub fn request_attention(kind: UserAttentionType) -> Option<i64> {
  let ns_app = NSApplication::sharedApplication(super::mtm());
  if ns_app.isActive() {
    return None;
  }

  let kind = match kind {
    UserAttentionType::Critical => NSRequestUserAttentionType::CriticalRequest,
    UserAttentionType::Informational => NSRequestUserAttentionType::InformationalRequest,
  };

  Some(ns_app.requestUserAttention(kind) as i64)
}

pub fn cancel_attention_request(id: i64) {
  NSApplication::sharedApplication(super::mtm()).cancelUserAttentionRequest(id as isize);
}

/// The Dock icon's badge: the number as its label, which the Dock draws in its red badge.
pub fn set_badge(count: Option<u32>) {
  let label = count.map(|n| NSString::from_str(&n.to_string()));
  let tile = NSApplication::sharedApplication(super::mtm()).dockTile();
  tile.setBadgeLabel(label.as_deref());
}

/// The Dock's icon, the PNG whole as the Dock draws a bundle's, with its margin; `None`, the
/// bundle's again. A window has none.
pub fn set_icon(icon: Option<Png>, _: &[ShownIcon]) {
  ICON.set(icon.map(|png| {
    let data = NSData::with_bytes(png.file());
    NSImage::initWithData(NSImage::alloc(), &data).expect("nimbo: the icon is not an image")
  }));
  show_icon();
}

/// The app's icon in place of the bundle's, for what AppKit draws with the bundle's.
pub(super) fn icon() -> Option<Retained<NSImage>> {
  ICON.with_borrow(Clone::clone)
}

fn show_icon() {
  let ns_app = NSApplication::sharedApplication(super::mtm());
  // SAFETY: an image, or none for the bundle's.
  ICON.with_borrow(|i| unsafe { ns_app.setApplicationIconImage(i.as_deref()) });
}

/// The process runs from an app bundle with an identifier: what launch at login and notifications
/// need.
pub(super) fn in_bundle() -> bool {
  let bundle = NSBundle::mainBundle();
  bundle.bundleIdentifier().is_some() && bundle.bundlePath().to_string().ends_with(".app")
}

/// Sends `ev` to window `id`'s runtime; `None` when it is busy up the stack or gone.
pub fn send(id: u64, ev: Event) -> Option<bool> {
  super::shell::view(id).filter(|v| !v.busy()).map(|v| v.send(ev))
}

pub fn is_main() -> bool {
  MainThreadMarker::new().is_some()
}

/// Runs `f` on the main thread after `delay`: in every run-loop mode, menu tracking and modal
/// loops included ([super::queue]).
pub fn post(delay: Duration, f: Box<dyn FnOnce() + Send>) {
  super::queue::post(delay, f);
}

/// The posted events' source user data: the hotkey tap passes them on unjudged.
const POSTED: i64 = u32::from_be_bytes(*b"nmbo") as i64;

/// The event tap's modifier flags for a chord's modifiers.
fn tap_flags(mods: Modifiers) -> u64 {
  let flags = [
    (Modifiers::CONTROL, CGEventFlags::MaskControl),
    (Modifiers::ALT, CGEventFlags::MaskAlternate),
    (Modifiers::SHIFT, CGEventFlags::MaskShift),
    (Modifiers::META, CGEventFlags::MaskCommand),
  ];
  flags.iter().filter(|(m, _)| mods.contains(*m)).fold(0, |all, (_, f)| all | f.0)
}
