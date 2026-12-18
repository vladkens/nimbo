// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Overlays on macOS ([crate::Config::overlay]): a borderless non-activating `NSPanel` at the
//! status bar level that ignores the mouse unless it allows hit testing (clicks then act without
//! activating the app, as the view takes the first mouse), never becomes key or main (a
//! borderless window can't), joins every Space and shows over full-screen apps, placed on the
//! screen with the pointer and ordered in front without activating the app.

use std::sync::Once;

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
  NSBackingStoreType, NSColor, NSEvent, NSPanel, NSScreen, NSStatusWindowLevel, NSWindow,
  NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CFBoolean, CFString};
use objc2_foundation::{NSMouseInRect, NSPoint, NSRect};

use super::link::{RTLD_LAZY, RTLD_LOCAL, dlopen, sym};
use crate::scene::Size;
use crate::shell::Anchor;

/// The panel of an overlay with `frame` as its content rect, transparent where the view's layer
/// is, taking the pointer if `hits`.
pub fn panel(mtm: MainThreadMarker, frame: NSRect, hits: bool) -> Retained<NSWindow> {
  let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
  let panel = NSPanel::initWithContentRect_styleMask_backing_defer(
    NSPanel::alloc(mtm),
    frame,
    style,
    NSBackingStoreType::Buffered,
    false,
  );
  panel.setLevel(NSStatusWindowLevel);
  panel.setIgnoresMouseEvents(!hits);
  if hits {
    cursor_in_background();
  }

  panel.setOpaque(false);
  panel.setBackgroundColor(Some(&NSColor::clearColor()));
  // The app draws its own shadow, inside the panel.
  panel.setHasShadow(false);
  panel.setHidesOnDeactivate(false);
  // Not `setFloatingPanel:`, which would bring the level down to floating.
  panel.setBecomesKeyOnlyIfNeeded(true);
  panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
  panel.setCollectionBehavior(
    NSWindowCollectionBehavior::CanJoinAllSpaces
      | NSWindowCollectionBehavior::FullScreenAuxiliary
      | NSWindowCollectionBehavior::Stationary
      | NSWindowCollectionBehavior::IgnoresCycle,
  );
  Retained::into_super(panel)
}

/// Places the overlay on the screen with the pointer and orders it in front, activating nothing.
pub fn show(window: &NSWindow, anchor: Anchor) {
  place(window, anchor, true);
  window.orderFrontRegardless();
}

/// Moves the overlay to `anchor` in the visible frame (no menu bar, no Dock) of the screen with
/// the pointer, or of its own screen unless `pointer`.
pub fn place(window: &NSWindow, anchor: Anchor, pointer: bool) {
  let mtm = window.mtm();
  let screen = match pointer {
    true => {
      let p = NSEvent::mouseLocation();
      NSScreen::screens(mtm).iter().find(|s| NSMouseInRect(p, s.frame(), false))
    }
    false => window.screen(),
  };

  let Some(screen) = screen.or_else(|| NSScreen::mainScreen(mtm)) else { return };

  let (area, size) = (screen.visibleFrame(), window.frame().size);
  let points = |w: f64, h: f64| Size::new(w as f32, h as f32);
  let at =
    anchor.offset(points(area.size.width, area.size.height), points(size.width, size.height));
  // AppKit's y goes up from the bottom of the screen.
  let top = area.origin.y + area.size.height - at.y as f64;
  window.setFrameOrigin(NSPoint::new(area.origin.x + at.x as f64, top - size.height));
}

/// Lets the app set the cursor while another app is active, as an overlay that takes the pointer
/// needs for its pointing hand: the WindowServer connection's private `SetsCursorInBackground`
/// property, its calls looked up at run time; nothing where they are gone.
fn cursor_in_background() {
  type Main = unsafe extern "C" fn() -> i32;
  type Set = unsafe extern "C" fn(i32, i32, &CFString, &CFBoolean) -> i32;
  static ONCE: Once = Once::new();
  ONCE.call_once(|| {
    let path = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
    // SAFETY: a NUL-terminated path; the handle stays open for the process; each function has the
    // type the SkyLight framework's callers give it.
    unsafe {
      let lib = dlopen(path.as_ptr(), RTLD_LAZY | RTLD_LOCAL);
      if lib.is_null() {
        return;
      }

      let main = sym::<Main>(lib, c"CGSMainConnectionID");
      let Some((main, set)) = main.zip(sym::<Set>(lib, c"CGSSetConnectionProperty")) else {
        return;
      };

      let id = main();
      set(id, id, &CFString::from_static_str("SetsCursorInBackground"), CFBoolean::new(true));
    }
  });
}
