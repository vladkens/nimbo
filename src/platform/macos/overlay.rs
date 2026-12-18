// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Overlays on macOS ([crate::Config::overlay]): a borderless non-activating `NSPanel` at the
//! status bar level that ignores the mouse unless it allows hit testing (clicks then act without
//! activating the app, as the view takes the first mouse), never becomes key or main (a
//! borderless window can't), joins every Space and shows over full-screen apps, placed on the
//! screen with the pointer and ordered in front without activating the app.
//!
//! One that allows hit testing takes the pointer only where its frame draws ([take_pointer]):
//! the window server takes it over all of a layer-backed window, its clear pixels too, whether
//! `ignoresMouseEvents` is false or was never set (macOS 27).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::{Once, OnceLock};

use objc2::rc::Retained;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
  NSBackingStoreType, NSColor, NSEvent, NSPanel, NSScreen, NSStatusWindowLevel, NSWindow,
  NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CFBoolean, CFString};
use objc2_foundation::{NSMouseInRect, NSPoint, NSRect, NSSize};

use super::link::{RTLD_LAZY, RTLD_LOCAL, dlopen, sym};
use crate::cpu::raster::IRect;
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
    let Some(lib) = core_graphics() else { return };
    // SAFETY: each function has the type the SkyLight framework's callers give it.
    unsafe {
      let main = sym::<Main>(lib, c"CGSMainConnectionID");
      let Some((main, set)) = main.zip(sym::<Set>(lib, c"CGSSetConnectionProperty")) else {
        return;
      };

      let id = main();
      set(id, id, &CFString::from_static_str("SetsCursorInBackground"), CFBoolean::new(true));
    }
  });
}

/// The window server's calls that set the part of a window taking the pointer.
struct Shape {
  main: unsafe extern "C" fn() -> i32,
  region: unsafe extern "C" fn(*const NSRect, i32, *mut *mut c_void) -> i32,
  release: unsafe extern "C" fn(*mut c_void) -> i32,
  set: unsafe extern "C" fn(i32, i32, *mut c_void) -> i32,
}

/// Lets the pointer through overlay `window` but over `rects`, what it draws, in points from its
/// top left: its event shape, set by WindowServer's private calls looked up at run time; nothing
/// where they are gone, all the frame then taking the pointer.
pub fn take_pointer(window: &NSWindow, rects: &[IRect]) {
  static SHAPE: OnceLock<Option<Shape>> = OnceLock::new();
  let shape = SHAPE.get_or_init(|| {
    let lib = core_graphics()?;
    // SAFETY: each function has the type the SkyLight framework's callers give it.
    unsafe {
      Some(Shape {
        main: sym(lib, c"CGSMainConnectionID")?,
        region: sym(lib, c"CGSNewRegionWithRectList")?,
        release: sym(lib, c"CGSReleaseRegion")?,
        set: sym(lib, c"CGSSetWindowEventShape")?,
      })
    }
  });

  let (Some(shape), Ok(id)) = (shape, i32::try_from(window.windowNumber())) else { return };
  let rects: Vec<NSRect> = rects
    .iter()
    .map(|r| {
      let (x, y, w, h) = (r.x0.into(), r.y0.into(), (r.x1 - r.x0).into(), (r.y1 - r.y0).into());
      NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
    })
    .collect();
  let mut region = null_mut();
  // SAFETY: the rects and their count; a region made here, released once set (the window server
  // keeps its own copy).
  unsafe {
    if (shape.region)(rects.as_ptr(), rects.len() as i32, &mut region) != 0 || region.is_null() {
      return;
    }

    (shape.set)((shape.main)(), id, region);
    (shape.release)(region);
  }
}

/// CoreGraphics, opened once for the process, where the window server's private calls are
/// (SkyLight's, re-exported).
fn core_graphics() -> Option<*mut c_void> {
  static LIB: OnceLock<usize> = OnceLock::new();
  let path = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
  // SAFETY: a NUL-terminated path; the handle stays open for the process.
  let lib = *LIB.get_or_init(|| unsafe { dlopen(path.as_ptr(), RTLD_LAZY | RTLD_LOCAL) } as usize);
  (lib != 0).then_some(lib as *mut c_void)
}
