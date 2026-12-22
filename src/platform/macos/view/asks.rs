// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What the app asked of its window in an event or a frame, done after it, outside the
//! runtime's borrow: the file panel ([crate::Ui::file_dialog]), system alerts
//! ([crate::Alert::show]), the emoji picker
//! ([crate::Ui::character_palette]), a context menu ([crate::Ui::context_menu]), a new content
//! size ([crate::Ui::set_window_size]) and the window's title, place, zoom, full screen and level
//! ([crate::WindowControl]), whose state goes back to the app as AppKit changes it.

use objc2::{DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSApplication, NSEvent, NSPanel, NSScreen, NSWindow, NSWindowStyleMask};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

use super::super::app::menu::popup;
use super::super::input::{button, flags_mods};
use super::super::shell::{id_of, level};
use super::super::{alert, files, overlay, panel};
use super::View;
use crate::app::Event;
use crate::scene::{Point, Size};
use crate::shell::close_later;
use crate::window::{Anchor, Control, WindowState};

impl View {
  /// Does what the app asked of its window in an event or a frame, in the order it asked.
  pub(in super::super) fn apply_asks(&self) {
    self.apply_resize();
    self.apply_controls();
    self.apply_panels();
    self.show_menu();
  }

  /// The window moved, resized, minimized, zoomed or went in or out of full screen: its state to
  /// the app, once the runtime is free; where its tray icon is now ([crate::Ui::tray_icon]).
  pub fn window_changed(&self) {
    if let Some(window) = self.window() {
      let icon = panel::icon_in(&window, self.ivars().overlay.get());
      self.try_runtime(|rt| rt.set_tray_icon(icon));
      self.send(Event::Window(state(&window)));
    }
  }

  /// Does what the app asked of its window ([crate::Runtime::take_controls]); an overlay only
  /// takes a title, and the level is a window's, not a panel's (an overlay's, a tray window's). A
  /// new title shows in a unified window's title bar at the next frame.
  fn apply_controls(&self) {
    let Some(window) = self.window() else { return };
    let asked = match self.ivars().state.try_borrow_mut().as_deref_mut() {
      Ok(Some(st)) => st.rt.take_controls(),
      _ => return,
    };

    // Closed once the rest is done, from the loop.
    if asked.contains(&Control::Close)
      && let Some(id) = id_of(&window)
    {
      close_later(id);
    }

    let overlay = self.ivars().overlay.get().is_some();
    let panel = window.downcast_ref::<NSPanel>().is_some();
    for c in asked {
      let s = state(&window);
      let placed = !(overlay || s.minimized || s.zoomed || s.full_screen);
      let fixed = overlay || !window.styleMask().contains(NSWindowStyleMask::Resizable);
      match c {
        Control::Title(t) => {
          window.setTitle(&NSString::from_str(&t));
          self.wake();
        }
        Control::Center if placed => window.center(),
        Control::Position(at) | Control::Place(at, _) if placed => {
          window.setFrameTopLeftPoint(NSPoint::new(at.x as f64, top(&window) - at.y as f64))
        }
        Control::Minimize if !overlay => window.miniaturize(None),
        Control::Zoom if !fixed && !s.full_screen => window.zoom(None),
        Control::FullScreen if !fixed => window.toggleFullScreen(None),
        Control::Level(l) if !panel => window.setLevel(level(l)),
        _ => {}
      }
    }
  }

  /// Shows the file panel ([crate::Runtime::take_file_dialog]), the alerts
  /// ([crate::Runtime::take_alerts]) and the emoji picker
  /// ([crate::Runtime::take_character_palette]) the app asked for; the alerts' answers come back
  /// for their ids, `None` at once out of a window. The picker works on the first
  /// responder, this view: it opens at `firstRectForCharacterRange:` of the selection and sends
  /// the emoji to `insertText:replacementRange:`, as typing does.
  pub(super) fn apply_panels(&self) {
    let (d, alerts, palette) = match self.ivars().state.try_borrow_mut().as_deref_mut() {
      Ok(Some(st)) => {
        (st.rt.take_file_dialog(), st.rt.take_alerts(), st.rt.take_character_palette())
      }
      _ => (None, Vec::new(), false),
    };

    if palette {
      NSApplication::sharedApplication(self.mtm()).orderFrontCharacterPalette(None);
    }

    if let (Some(d), Some(window)) = (d, self.window()) {
      files::show(self, &window, d);
    }

    for (on, a) in alerts {
      match self.window() {
        Some(window) => alert::sheet(self, &window, on, &a),
        None => _ = self.send(Event::Alert { on, button: None, suppressed: false }),
      }
    }
  }

  /// Pops up the context menu the app asked for ([crate::app::Runtime::take_context_menu]) and
  /// sends the answer once it closes: frames go on meanwhile (the display link runs in every mode).
  /// The menu took the press's release: the app gets it after the menu.
  pub(super) fn show_menu(&self) {
    let want = match self.ivars().state.try_borrow_mut().as_deref_mut() {
      Ok(Some(st)) => st.rt.take_context_menu(),
      _ => None,
    };

    let Some((on, at, menu)) = want else { return };
    // The press at the menu's point; one at another is no context for it.
    let press = self.ivars().press.take().filter(|e| {
      let p = self.location(e);
      (p.x - at.x).abs().max((p.y - at.y).abs()) < 1.0
    });
    // The window lives while its menu is open, even if the app closes it meanwhile.
    let _window = self.window();
    let item = popup(self, press.as_deref(), at, &menu);

    // Any button the menu took the release of: the right one, the left of a Control-click.
    let held = self.ivars().held.get();
    let gone = held & !(NSEvent::pressedMouseButtons() as u64);
    if gone != 0 {
      let p = self.window().map_or(NSPoint::ZERO, |w| w.mouseLocationOutsideOfEventStream());
      let p = self.convertPoint_fromView(p, None);
      let (pos, mods) =
        (Point::new(p.x as f32, p.y as f32), flags_mods(NSEvent::modifierFlags_class()));
      self.ivars().held.set(held & !gone);
      for n in (0..64).filter(|n| gone >> n & 1 != 0) {
        self.send(Event::MouseUp { pos, button: button(n), mods });
      }
    }

    self.send(Event::Menu { on, item });
  }

  /// Resizes the window's content to the size the app asked for
  /// ([crate::app::Runtime::take_resize]), keeping its top edge where it is, as preferences windows
  /// do when their tab changes, or an overlay at its anchor on its screen. The
  /// least content size comes down with it; a fixed window stays fixed for the user. Outside the
  /// runtime's borrow: the new frame size draws at once ([Self::render]).
  pub(super) fn apply_resize(&self) {
    // Out of its window, the size waits for it: asked again, the same size would be nothing new.
    let Some(window) = self.window() else { return };
    let want = match self.ivars().state.try_borrow_mut().as_deref_mut() {
      Ok(Some(st)) => st.rt.take_resize(),
      _ => None,
    };

    let Some(size) = want else { return };
    // An overlay dragged off its anchor stays where it was put, its top edge kept.
    let anchor = self.ivars().overlay.get().filter(|&a| at_anchor(&window, a));
    let old = window.frame();
    let content = window.contentRectForFrameRect(old);
    let rect = NSRect::new(content.origin, NSSize::new(size.w as f64, size.h as f64));
    let mut frame = window.frameRectForContentRect(rect);
    frame.origin.y = old.origin.y + old.size.height - frame.size.height;
    let (min, max) = (window.contentMinSize(), window.contentMaxSize());
    let (w, h) = (min.width.min(size.w as f64), min.height.min(size.h as f64));
    window.setContentMinSize(NSSize::new(w, h));

    let (w, h) = (max.width.max(size.w as f64), max.height.max(size.h as f64));
    window.setContentMaxSize(NSSize::new(w, h));
    window.setFrame_display(frame, true);
    if let Some(anchor) = anchor {
      overlay::place(&window, anchor, false);
    }

    panel::place(&window);
  }
}

/// Whether `window` stands where [overlay::place] puts it at `anchor`: not dragged away.
fn at_anchor(window: &NSWindow, anchor: Anchor) -> bool {
  let frame = panel::to_points(window.mtm(), window.frame());
  overlay::placed(window, anchor, false)
    .is_some_and(|p| (frame.x - p.x).abs() <= 1.0 && (frame.y - p.y).abs() <= 1.0)
}

/// The y of the main screen's top edge, where AppKit's coordinates go up from its bottom.
fn top(window: &NSWindow) -> f64 {
  NSScreen::screens(window.mtm()).firstObject().map_or(0.0, |s| s.frame().size.height)
}

/// Window `window` as AppKit has it now: its frame's top-left from the main screen's, y down,
/// the frame it comes back to while minimized; zoomed only out of full screen.
pub(in super::super) fn state(window: &NSWindow) -> WindowState {
  let frame = window.frame();
  let content = window.contentRectForFrameRect(frame).size;
  let y = top(window) - frame.origin.y - frame.size.height;
  let full_screen = window.styleMask().contains(NSWindowStyleMask::FullScreen);
  WindowState {
    position: Some(Point::new(frame.origin.x as f32, y as f32)),
    size: Size::new(content.width as f32, content.height as f32),
    minimized: window.isMiniaturized(),
    zoomed: window.isZoomed() && !full_screen,
    full_screen,
  }
}
