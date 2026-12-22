// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The tray on macOS: an NSStatusItem with an NSMenu built from [Menu], its delegate asking the
//! app as it opens (`menuNeedsUpdate:`) and taking the chosen item (`chosen:`, by tag); the icon
//! a template NSImage, from RGBA through CoreGraphics, or path data filled whenever AppKit draws
//! it, one with a path in its own colour no template, its other paths in `labelColor` resolved
//! as it is drawn; the title beside it in the menu bar's font, its digits of one width. A menu set
//! while the menu is open (`menuWillOpen:` to `menuDidClose:`) changes its items in place when they
//! are the same ([super::menu::update]), or waits for it to close: rebuilding an open NSMenu closes
//! its open submenus. The menu closes from the main queue after `menuDidClose:`, where AppKit
//! forbids changing the menu, and after the chosen item's action, which still finds its id: the
//! app's `on_close` runs and the menu that waited is built.
//!
//! Once the app takes clicks ([crate::tray::Tray::on_click]) the item has no menu: its button
//! acts on a click, a left one going to the app with the button's window's frame, a right one
//! (or with Control) opening the menu under it.

use std::cell::RefCell;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use block2::RcBlock;
use dispatch2::{DispatchQueue, MainThreadBound};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, ProtocolObject};
use objc2::{
  AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel,
};
use objc2_app_kit::{
  NSAppearanceCustomization, NSApplication, NSBezierPath, NSCellImagePosition, NSColor,
  NSControlStateValueOn, NSEventMask, NSEventModifierFlags, NSEventType, NSFont,
  NSFontWeightRegular, NSImage, NSMenu, NSMenuDelegate, NSMenuItem, NSStatusBar, NSStatusItem,
  NSVariableStatusItemLength, NSWindingRule,
};
use objc2_core_foundation::CFRunLoop;
use objc2_core_graphics::{
  CGBitmapContextCreate, CGBitmapContextCreateImage, CGBitmapContextGetBytesPerRow,
  CGBitmapContextGetData, CGColorSpace, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString};

use super::super::mtm;
use super::super::panel::to_points;
use super::menu::{chooses, fill, update};
use crate::Menu;
use crate::geom::Rect;
use crate::svg::flatten;
use crate::tray::{Set, State, TrayIcon, TrayPath, window};

/// The menu bar's icon box, in points.
const SIZE: NSSize = NSSize::new(18.0, 18.0);

struct Inner {
  mtm: MainThreadMarker,
  /// `None` for a detached tray (tests): nothing on screen.
  item: Option<Retained<NSStatusItem>>,
  menu: Retained<NSMenu>,
  delegate: Retained<Delegate>,
  image: RefCell<Retained<NSImage>>,
  /// Beside the icon; empty for none.
  title: RefCell<String>,
  /// Open from `menuWillOpen:` to the main queue's work `menuDidClose:` leaves.
  state: State,
}

impl Drop for Inner {
  fn drop(&mut self) {
    if let Some(item) = &self.item {
      NSStatusBar::systemStatusBar().removeStatusItem(item);
    }
  }
}

#[derive(Clone)]
pub struct Tray(Rc<Inner>);

thread_local! {
  /// The trays made, for [follow_app].
  static TRAYS: RefCell<Vec<Weak<Inner>>> = RefCell::default();
}

/// Each tray's menu in the app's light or dark ([crate::Main::set_color_scheme]), not the menu
/// bar's it would inherit; set before it opens, as AppKit reads it as the click comes.
pub(crate) fn follow_app() {
  let look = NSApplication::sharedApplication(mtm()).appearance();
  TRAYS.with_borrow_mut(|all| {
    all.retain(|t| t.strong_count() > 0);
    for t in all.iter().filter_map(Weak::upgrade) {
      t.menu.setAppearance(look.as_deref());
    }
  });
}

define_class!(
  // SAFETY: NSObject has no subclassing requirements; we implement only delegate methods.
  #[unsafe(super(NSObject))]
  #[thread_kind = MainThreadOnly]
  #[name = "NimboTrayDelegate"]
  #[ivars = RefCell<Weak<Inner>>]
  struct Delegate;

  unsafe impl NSObjectProtocol for Delegate {}

  unsafe impl NSMenuDelegate for Delegate {
    #[unsafe(method(menuNeedsUpdate:))]
    fn menu_needs_update(&self, _menu: &NSMenu) {
      if let Some(tray) = self.tray() {
        tray.0.state.opening(&tray);
      }
    }

    #[unsafe(method(menuWillOpen:))]
    fn menu_will_open(&self, _menu: &NSMenu) {
      if let Some(tray) = self.tray() {
        tray.0.state.set_open(true);
      }
    }

    #[unsafe(method(menuDidClose:))]
    fn menu_did_close(&self, _menu: &NSMenu) {
      let Some(tray) = self.tray() else { return };
      let weak = MainThreadBound::new(Rc::downgrade(&tray.0), tray.0.mtm);
      DispatchQueue::main().exec_async(move || {
        let mtm = MainThreadMarker::new().unwrap();
        let Some(tray) = weak.into_inner(mtm).upgrade().map(Tray) else { return };
        if let Some(menu) = tray.0.state.closed(&tray) {
          tray.build(&menu);
        }
      });
    }
  }

  impl Delegate {
    /// A click on the icon once the app takes clicks ([Tray::clicks]): a right one, or a left one
    /// with Control, opens the menu; a left one goes to the app.
    #[unsafe(method(clicked:))]
    fn clicked(&self, _sender: Option<&AnyObject>) {
      let Some(tray) = self.tray() else { return };
      let event = NSApplication::sharedApplication(tray.0.mtm).currentEvent();
      let menu = event.is_some_and(|e| {
        e.r#type() == NSEventType::RightMouseUp
          || e.modifierFlags().contains(NSEventModifierFlags::Control)
      });
      if !menu && tray.0.state.clicks() {
        let frame = tray.frame().unwrap_or_default();
        return tray.0.state.clicked(&tray, frame);
      }

      let Some(button) = tray.0.item.as_ref().and_then(|i| i.button(tray.0.mtm)) else { return };
      window::close_all();
      // Under the button, held down while it tracks, as the item's own menu.
      let h = button.bounds().size.height;
      let at = NSPoint::new(0.0, if button.isFlipped() { h + 5.0 } else { -5.0 });
      button.highlight(true);
      tray.0.menu.popUpMenuPositioningItem_atLocation_inView(None, at, Some(&button));
      button.highlight(false);
    }

    #[unsafe(method(chosen:))]
    fn chosen(&self, sender: Option<&AnyObject>) {
      let Some(item) = sender.and_then(|s| s.downcast_ref::<NSMenuItem>()) else { return };
      let Some(tray) = self.tray() else { return };
      tray.0.state.chosen(&tray, item.tag() as usize);
    }
  }
);

impl Delegate {
  fn new(mtm: MainThreadMarker) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(RefCell::default());
    unsafe { msg_send![super(this), init] }
  }

  fn tray(&self) -> Option<Tray> {
    self.ivars().borrow().upgrade().map(Tray)
  }
}

/// The menu bar always has room for a status item.
pub fn available() -> Result<(), String> {
  Ok(())
}

impl Tray {
  pub fn new(icon: TrayIcon, tooltip: &str) -> Self {
    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    let tray = Self::make(mtm(), Some(item), icon, tooltip);
    if let Some(item) = &tray.0.item {
      item.setMenu(Some(&tray.0.menu));
    }

    tray
  }

  pub fn detached(icon: TrayIcon, tooltip: &str) -> Self {
    Self::make(mtm(), None, icon, tooltip)
  }

  fn make(
    mtm: MainThreadMarker,
    item: Option<Retained<NSStatusItem>>,
    icon: TrayIcon,
    tooltip: &str,
  ) -> Self {
    let menu = NSMenu::new(mtm);
    menu.setAppearance(NSApplication::sharedApplication(mtm).appearance().as_deref());
    menu.setAutoenablesItems(false);

    // Digits of one width, as the title's: times in rows line up, a countdown keeps its place.
    let size = NSFont::menuFontOfSize(0.0).pointSize();
    // SAFETY: a static of the AppKit framework.
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightRegular });
    // SAFETY: a font of the system's, kept by the menu.
    unsafe { menu.setFont(Some(&font)) };
    let delegate = Delegate::new(mtm);
    menu.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    let inner = Inner {
      mtm,
      item,
      menu,
      delegate,
      image: RefCell::new(image(&icon)),
      title: RefCell::default(),
      state: State::default(),
    };
    let tray = Self(Rc::new(inner));
    *tray.0.delegate.ivars().borrow_mut() = Rc::downgrade(&tray.0);
    TRAYS.with_borrow_mut(|all| all.push(Rc::downgrade(&tray.0)));
    tray.show_icon();
    tray.set_tooltip(tooltip);
    tray
  }

  fn show_icon(&self) {
    let Some(button) = self.0.item.as_ref().and_then(|i| i.button(self.0.mtm)) else { return };
    button.setImage(Some(&self.0.image.borrow()));
  }

  pub fn set_icon(&self, icon: TrayIcon) {
    let description = self.0.image.borrow().accessibilityDescription();
    let img = image(&icon);
    img.setAccessibilityDescription(description.as_deref());
    *self.0.image.borrow_mut() = img;
    self.show_icon();
  }

  pub fn set_tooltip(&self, tooltip: &str) {
    let s = NSString::from_str(tooltip);
    self.0.image.borrow().setAccessibilityDescription(Some(&s));
    if let Some(button) = self.0.item.as_ref().and_then(|i| i.button(self.0.mtm)) {
      button.setToolTip(Some(&s));
    }
  }

  pub fn set_title(&self, title: &str) {
    *self.0.title.borrow_mut() = title.into();
    let Some(button) = self.0.item.as_ref().and_then(|i| i.button(self.0.mtm)) else { return };
    // Digits of one width: a countdown doesn't move the items to its left each second.
    let size = NSFont::menuBarFontOfSize(0.0).pointSize();
    // SAFETY: a static of the AppKit framework.
    let font = NSFont::monospacedDigitSystemFontOfSize_weight(size, unsafe { NSFontWeightRegular });
    button.setFont(Some(&font));
    button.setTitle(&NSString::from_str(title));
    // `ImageLeading` is macOS 13's; the menu bar runs left to right.
    let at = if title.is_empty() {
      NSCellImagePosition::ImageOnly
    } else {
      NSCellImagePosition::ImageLeft
    };

    button.setImagePosition(at);
  }

  /// A left click goes to the app from now on: the item has no menu of its own, its button
  /// acts on a click of either button ([Delegate::clicked]).
  pub fn clicks(&self) {
    let Some(item) = &self.0.item else { return };
    item.setMenu(None);
    let Some(button) = item.button(self.0.mtm) else { return };
    // SAFETY: the delegate lives as long as the tray, `clicked:` takes a sender.
    unsafe {
      button.setTarget(Some(&self.0.delegate));
      button.setAction(Some(sel!(clicked:)));
    }

    // On the release: a menu tracked from a press's action takes its release, and the button,
    // still tracking that press, the next one.
    button.sendActionOn(NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp);
  }

  /// The status item's frame in screen points: its button's window, the menu bar's height.
  pub fn frame(&self) -> Option<Rect> {
    let window = self.0.item.as_ref()?.button(self.0.mtm)?.window()?;
    Some(to_points(self.0.mtm, window.frame()))
  }

  pub fn set_menu(&self, menu: &Menu<usize>) {
    match self.0.state.set_menu(menu, true) {
      Set::Build => self.build(menu),
      Set::Update => update(&self.0.menu, &menu.items),
      Set::Wait => {}
    }
  }

  fn build(&self, menu: &Menu<usize>) {
    self.0.menu.removeAllItems();
    fill(self.0.mtm, &self.0.menu, &menu.items, &chooses(&self.0.delegate));
  }

  pub fn state(&self) -> &State {
    &self.0.state
  }

  pub fn describe(&self) -> Vec<String> {
    fn walk(menu: &NSMenu, depth: usize, out: &mut Vec<String>) {
      for item in menu.itemArray() {
        let pad = "  ".repeat(depth);
        if item.isSeparatorItem() {
          out.push(format!("{pad}-"));
          continue;
        }

        // Below macOS 14 a header is the one item with no action and no submenu ([fill]).
        let header = match objc2::available!(macos = 14.0) {
          true => item.isSectionHeader(),
          false => item.action().is_none() && item.submenu().is_none(),
        };

        if header {
          out.push(format!("{pad}{}||off|disabled|header", item.title()));
          continue;
        }

        let key = item.keyEquivalent().to_string();
        let mods = item.keyEquivalentModifierMask();
        let held = [
          (NSEventModifierFlags::Control, "⌃"),
          (NSEventModifierFlags::Option, "⌥"),
          (NSEventModifierFlags::Shift, "⇧"),
          (NSEventModifierFlags::Command, "⌘"),
        ];
        let held: String =
          held.iter().filter(|(m, _)| !key.is_empty() && mods.contains(*m)).map(|m| m.1).collect();
        let on = if item.state() == NSControlStateValueOn { "on" } else { "off" };
        let enabled = if item.isEnabled() { "enabled" } else { "disabled" };
        let icon = item.image().map(|i| i.size());
        let icon = icon.map(|s| format!("|icon {}x{}", s.width, s.height)).unwrap_or_default();
        out.push(format!("{pad}{}|{held}{key}|{on}|{enabled}{icon}", item.title()));
        if let Some(sub) = item.submenu() {
          walk(&sub, depth + 1, out);
        }
      }
    }

    let image = self.0.image.borrow();
    let (size, template) = (image.size(), image.isTemplate());
    let mut out = vec![format!("icon {}x{} template={template}", size.width, size.height)];
    let title = self.0.title.borrow();
    if !title.is_empty() {
      out[0] += &format!(" title={title}");
    }

    walk(&self.0.menu, 0, &mut out);
    out
  }

  pub fn opening(&self) {
    let (delegate, menu) = (&*self.0.delegate, &*self.0.menu);
    let _: () = unsafe { msg_send![delegate, menuNeedsUpdate: menu] };
    let _: () = unsafe { msg_send![delegate, menuWillOpen: menu] };
  }

  /// `menuDidClose:`, then the main queue's work it left (`on_close`, the menu set meanwhile).
  pub fn closing(&self) {
    let _: () = unsafe { msg_send![&*self.0.delegate, menuDidClose: &*self.0.menu] };
    // SAFETY: a static of the CoreFoundation framework.
    let mode = unsafe { objc2_core_foundation::kCFRunLoopDefaultMode };
    for _ in 0..50 {
      if !self.0.state.is_open() {
        break;
      }

      CFRunLoop::run_in_mode(mode, 0.01, true);
    }
  }

  pub fn choose(&self, path: &[usize]) {
    let Some((last, parents)) = path.split_last() else { return };
    let mut menu = self.0.menu.clone();
    for &i in parents {
      let Some(sub) = menu.itemAtIndex(i as isize).and_then(|item| item.submenu()) else { return };
      menu = sub;
    }

    menu.performActionForItemAtIndex(*last as isize);
  }
}

// MARK: Icons

/// The template image of `icon`, but for one with a path in its own colour ([vector]).
fn image(icon: &TrayIcon) -> Retained<NSImage> {
  let (image, template) = match icon {
    TrayIcon::Rgba { w, h, scale, px } => (rgba(*w, *h, *scale, px), true),
    TrayIcon::Path { size, paths } => {
      (vector(*size, paths), paths.iter().all(|p| p.color.is_none()))
    }
  };

  image.setTemplate(template);
  image
}

/// RGBA pixels, premultiplied into a CGImage; a blank image for a short buffer.
fn rgba(w: u32, h: u32, scale: f32, px: &[u8]) -> Retained<NSImage> {
  let points = NSSize::new((w as f32 / scale) as f64, (h as f32 / scale) as f64);
  let blank = || NSImage::initWithSize(NSImage::alloc(), points);
  let n = (w * h * 4) as usize;
  if px.len() < n || w == 0 || h == 0 {
    return blank();
  }

  let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
  let info = CGImageAlphaInfo::PremultipliedLast.0;
  // SAFETY: no data: the context allocates and owns its buffer, which the image may share.
  let ctx = unsafe {
    CGBitmapContextCreate(null_mut(), w as usize, h as usize, 8, 0, space.as_deref(), info)
  };

  let Some(ctx) = ctx else { return blank() };
  let (dst, stride) =
    (CGBitmapContextGetData(Some(&ctx)), CGBitmapContextGetBytesPerRow(Some(&ctx)));
  if dst.is_null() {
    return blank();
  }

  // SAFETY: the context's buffer is `stride` × `h` bytes, only ours while we fill it.
  let dst = unsafe { std::slice::from_raw_parts_mut(dst.cast::<u8>(), stride * h as usize) };
  for (row, src) in dst.chunks_exact_mut(stride).zip(px[..n].chunks_exact(w as usize * 4)) {
    for (d, s) in row.as_chunks_mut::<4>().0.iter_mut().zip(src.as_chunks::<4>().0) {
      let a = s[3] as u32;
      let pre = |c: u8| ((c as u32 * a + 127) / 255) as u8;
      *d = [pre(s[0]), pre(s[1]), pre(s[2]), s[3]];
    }
  }

  match CGBitmapContextCreateImage(Some(&ctx)) {
    Some(cg) => NSImage::initWithCGImage_size(NSImage::alloc(), &cg, points),
    None => blank(),
  }
}

/// An image that fills `paths` (in a `size` box) in order whenever it is drawn, flattened finely
/// enough for a Retina menu bar: black for a template, else each in its own colour or in
/// `labelColor`, resolved for the appearance it's drawn in (the menu bar's tint of a template).
fn vector(size: f32, paths: &[TrayPath]) -> Retained<NSImage> {
  let k = SIZE.width / size.max(f32::EPSILON) as f64;
  let template = paths.iter().all(|p| p.color.is_none());
  let paths: Vec<_> = paths
    .iter()
    .map(|path| {
      let mut polys = Vec::new();
      _ = flatten(&path.d, (k * 4.0) as f32, &mut polys);
      (polys, path.even_odd, path.color)
    })
    .collect();
  let draw = RcBlock::new(move |_rect: NSRect| {
    for (polys, even_odd, color) in &paths {
      match color {
        Some([r, g, b, a]) => {
          let c = |v: &f32| v.clamp(0.0, 1.0) as f64;
          NSColor::colorWithSRGBRed_green_blue_alpha(c(r), c(g), c(b), c(a))
        }
        None if template => NSColor::blackColor(),
        None => NSColor::labelColor(),
      }
      .setFill();

      let path = NSBezierPath::bezierPath();
      for poly in polys {
        let p = |i: usize| NSPoint::new(poly[i].x as f64 * k, poly[i].y as f64 * k);
        path.moveToPoint(p(0));
        for i in 1..poly.len() {
          path.lineToPoint(p(i));
        }

        path.closePath();
      }

      if *even_odd {
        path.setWindingRule(NSWindingRule::EvenOdd);
      }

      path.fill();
    }

    Bool::YES
  });
  // Flipped: the path's y grows downward.
  NSImage::imageWithSize_flipped_drawingHandler(SIZE, true, &draw)
}

#[cfg(test)]
mod tests {
  use block2::StackBlock;
  use objc2_app_kit::{
    NSAppearance, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSGraphicsContext,
  };

  use super::*;

  /// `image` drawn at 1× in light or `dark` Aqua, as AppKit draws it in a view of that
  /// appearance (the menu bar's): premultiplied sRGB RGBA, rows top-down.
  fn draw(image: &NSImage, dark: bool) -> Vec<[u8; 4]> {
    let (w, h) = (SIZE.width as usize, SIZE.height as usize);
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
    let info = CGImageAlphaInfo::PremultipliedLast.0;
    // SAFETY: no data: the context allocates and owns its buffer.
    let ctx = unsafe { CGBitmapContextCreate(null_mut(), w, h, 8, 0, space.as_deref(), info) };
    let ctx = ctx.expect("a bitmap context");
    // SAFETY: statics of the AppKit framework.
    let name = unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } };
    let look = NSAppearance::appearanceNamed(name).expect("Aqua");
    let gc = NSGraphicsContext::graphicsContextWithCGContext_flipped(&ctx, false);
    NSGraphicsContext::setCurrentContext(Some(&gc));
    let rect = NSRect::new(NSPoint::new(0.0, 0.0), SIZE);
    look.performAsCurrentDrawingAppearance(&StackBlock::new(|| image.drawInRect(rect)));
    NSGraphicsContext::setCurrentContext(None);

    let (data, stride) =
      (CGBitmapContextGetData(Some(&ctx)), CGBitmapContextGetBytesPerRow(Some(&ctx)));
    // SAFETY: the context's buffer, `stride` × `h` bytes, which nothing draws into now.
    let px = unsafe { std::slice::from_raw_parts(data.cast::<u8>(), stride * h) };
    px.chunks(stride).flat_map(|row| row.as_chunks::<4>().0[..w].to_vec()).collect()
  }

  /// A path in its own colour is drawn in it, the image no template, the others each time in the
  /// label colour of the appearance drawn in: the menu bar's tint, black or white at 85%.
  #[test]
  fn a_colored_path_keeps_its_colour_the_rest_follows_the_bar() {
    let template = TrayIcon::path(18.0, "M0 0H6V18H0Z");
    assert!(image(&template).isTemplate());
    let TrayIcon::Path { size, mut paths } = template else { unreachable!() };
    let color = Some(crate::rgb(0xff3b30));
    let dot = TrayPath { d: "M12 0H18V18H12Z".into(), even_odd: false, color };
    paths.push(dot);
    let icon = image(&TrayIcon::Path { size, paths });
    assert!(!icon.isTemplate());

    let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(&a, b)| a.abs_diff(b) <= 2);
    for dark in [false, true, false] {
      let px = draw(&icon, dark);
      let at = |x: usize| px[9 * 18 + x];
      let ink = if dark { 216 } else { 0 };
      assert!(near(at(3), [ink, ink, ink, 216]), "the template's, dark {dark}: {:?}", at(3));
      assert_eq!(at(9), [0; 4], "clear");
      assert!(near(at(15), [255, 59, 48, 255]), "its own, dark {dark}: {:?}", at(15));
    }
  }
}
