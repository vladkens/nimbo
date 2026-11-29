// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Tray windows on macOS ([crate::Config::tray_window]): a borderless `NSPanel` of our own that
//! becomes key without activating the app (`NonactivatingPanel`, as a menu bar extra's), its
//! content rounded and the system's shadow around it, at the status bar level on the Space in
//! front, placed at its icon in the visible frame of the icon's screen; and screen points, y down
//! from the main screen's top-left corner, to AppKit's and back.

use std::cell::Cell;

use objc2::rc::Retained;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{
  NSBackingStoreType, NSColor, NSPanel, NSResponder, NSScreen, NSStatusWindowLevel, NSView,
  NSWindow, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_foundation::{NSObject, NSPoint, NSRect, NSSize};

use crate::geom::{Rect, Size};
use crate::tray::window::place as at_icon;

/// The corners' radius, a menu bar extra window's.
const RADIUS: f64 = 10.0;

define_class!(
  // SAFETY: NSPanel has no subclassing requirements; we override only what a borderless window
  // answers no to.
  #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
  #[thread_kind = MainThreadOnly]
  #[name = "NimboTrayPanel"]
  #[ivars = Cell<Rect>]
  struct Panel;

  impl Panel {
    #[unsafe(method(canBecomeKeyWindow))]
    fn can_become_key(&self) -> bool {
      true
    }

    #[unsafe(method(canBecomeMainWindow))]
    fn can_become_main(&self) -> bool {
      false
    }
  }
);

/// The panel of a tray window at `icon` with `frame` as its content rect.
pub fn panel(mtm: MainThreadMarker, frame: NSRect, icon: Rect) -> Retained<NSWindow> {
  let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
  let this = Panel::alloc(mtm).set_ivars(Cell::new(icon));
  let back = NSBackingStoreType::Buffered;
  let panel: Retained<Panel> = unsafe {
    msg_send![super(this), initWithContentRect: frame, styleMask: style, backing: back, defer: false]
  };
  panel.setLevel(NSStatusWindowLevel);
  panel.setOpaque(false);
  panel.setBackgroundColor(Some(&NSColor::clearColor()));
  panel.setHasShadow(true);
  panel.setHidesOnDeactivate(false);
  panel.setAnimationBehavior(NSWindowAnimationBehavior::UtilityWindow);
  panel.setCollectionBehavior(
    NSWindowCollectionBehavior::MoveToActiveSpace
      | NSWindowCollectionBehavior::FullScreenAuxiliary
      | NSWindowCollectionBehavior::IgnoresCycle
      | NSWindowCollectionBehavior::Transient,
  );
  Retained::into_super(Retained::into_super(panel))
}

/// Rounds the corners of the panel's content `view`, which the shadow follows.
pub fn round(view: &NSView) {
  if let Some(layer) = view.layer() {
    layer.setCornerRadius(RADIUS);
    layer.setMasksToBounds(true);
  }
}

/// Places tray window `window` at its icon and makes it key, activating nothing.
pub fn show(window: &NSWindow) {
  place(window);
  window.makeKeyAndOrderFront(None);
}

/// Moves `window`, if a tray window, to its icon in the visible frame (no menu bar, no Dock) of
/// the icon's screen, at its size now; the shadow is drawn again for its corners.
pub fn place(window: &NSWindow) {
  let Some(panel) = window.downcast_ref::<Panel>() else { return };
  let mtm = window.mtm();
  let icon = panel.ivars().get();
  let mid = from_points(mtm, Rect::new(icon.x + icon.w / 2.0, icon.y + icon.h / 2.0, 0.0, 0.0));
  let screens = NSScreen::screens(mtm);
  let inside = |s: &&Retained<NSScreen>| {
    let f = s.frame();
    let x = mid.origin.x >= f.origin.x && mid.origin.x <= f.origin.x + f.size.width;
    x && mid.origin.y >= f.origin.y && mid.origin.y <= f.origin.y + f.size.height
  };
  let Some(screen) = screens.iter().find(|s| inside(&s)).or_else(|| NSScreen::mainScreen(mtm))
  else {
    return;
  };

  let size = window.frame().size;
  let area = to_points(mtm, screen.visibleFrame());
  let at = at_icon(icon, Size::new(size.width as f32, size.height as f32), area);
  let frame = from_points(mtm, Rect::new(at.x, at.y, size.width as f32, size.height as f32));
  window.setFrameOrigin(frame.origin);
  window.invalidateShadow();
}

/// The height of the main screen (the one with the menu bar), where AppKit's y starts.
fn main_height(mtm: MainThreadMarker) -> f64 {
  NSScreen::screens(mtm).firstObject().map_or(0.0, |s| s.frame().size.height)
}

/// AppKit's `r` (y up from the main screen's bottom) in points from its top-left corner.
pub fn to_points(mtm: MainThreadMarker, r: NSRect) -> Rect {
  let top = main_height(mtm) - r.origin.y - r.size.height;
  let (w, h) = (r.size.width as f32, r.size.height as f32);
  Rect::new(r.origin.x as f32, top as f32, w, h)
}

/// `r` in points from the main screen's top-left corner, in AppKit's.
fn from_points(mtm: MainThreadMarker, r: Rect) -> NSRect {
  let y = main_height(mtm) - (r.y + r.h) as f64;
  NSRect::new(NSPoint::new(r.x as f64, y), NSSize::new(r.w as f64, r.h as f64))
}
