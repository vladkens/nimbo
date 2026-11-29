// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Drags out of the view ([crate::Ui::draggable]): the one a press began, run by AppKit as an
//! `NSDraggingSession` from the mouse drag that began it, the view its source (copy only, so
//! Finder copies a file). An `NSPasteboardItem` per file (`public.file-url`), the text
//! (`public.utf8-plain-text`) and the PNG (`public.png`) on the first; the element's look, as
//! the last frame drew it, the first item's image. The session takes the button's release: the
//! view sends it when the session ends.

use std::ptr::null_mut;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2::{AllocAnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
  NSApplication, NSDraggingItem, NSEvent, NSEventType, NSImage, NSPasteboardItem,
  NSPasteboardTypeFileURL, NSPasteboardTypePNG, NSPasteboardTypeString,
};
use objc2_core_graphics::{
  CGBitmapContextCreate, CGBitmapContextCreateImage, CGBitmapContextGetBytesPerRow,
  CGBitmapContextGetData, CGColorSpace, CGImageAlphaInfo, CGImageByteOrderInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSArray, NSData, NSPoint, NSRect, NSSize, NSString, NSURL};

use super::super::input::flags_mods;
use super::View;
use crate::app::{Event, MouseButton};
use crate::cpu::Pixels;
use crate::scene::Point;
use crate::transfer::Transfer;

impl View {
  /// Begins the drag a press began ([crate::Runtime::take_drag]) from the event AppKit is
  /// handling, a drag of the left button; dropped if that is gone (the button let go while the
  /// runtime was busy), the press having ended for it.
  pub(super) fn begin_drag(&self) {
    let want = match self.ivars().state.try_borrow_mut().as_deref_mut() {
      Ok(Some(st)) => st.rt.take_drag().map(|d| {
        let (rt, r) = (&st.rt, &mut st.presenter.renderer);
        let px = r.snapshot_rect(&rt.scene, rt.size, rt.scale, d.rect, d.radii);
        (d, px, rt.scale)
      }),
      _ => None,
    };

    let Some((d, px, scale)) = want else { return };
    let event = NSApplication::sharedApplication(self.mtm()).currentEvent();
    let Some(event) = event.filter(|e| e.r#type() == NSEventType::LeftMouseDragged) else {
      return;
    };

    let image = image(&px, scale);
    let contents: Option<&AnyObject> = image.as_deref().map(|i| i as &AnyObject);

    let r = d.rect;
    let frame =
      NSRect::new(NSPoint::new(r.x.into(), r.y.into()), NSSize::new(r.w.into(), r.h.into()));
    let items: Vec<_> = items(&d.item)
      .iter()
      .map(|item| {
        let writer = ProtocolObject::from_ref(&**item);
        let dragged = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
        // SAFETY: the contents are an NSImage, as the frame's.
        unsafe { dragged.setDraggingFrame_contents(frame, contents) };
        dragged
      })
      .collect();

    let source = ProtocolObject::from_ref(self);
    let items = NSArray::from_retained_slice(&items);
    let session = self.beginDraggingSessionWithItems_event_source(&items, &event, source);
    session.setAnimatesToStartingPositionsOnCancelOrFail(true);
  }

  /// The drag session ended: the left button's release, which it took, comes to the view.
  pub(super) fn drag_ended(&self) {
    let held = self.ivars().held.get();
    if held & 1 == 0 {
      return;
    }

    self.ivars().held.set(held & !1);
    let p = self.window().map_or(NSPoint::ZERO, |w| w.mouseLocationOutsideOfEventStream());
    let p = self.convertPoint_fromView(p, None);
    let pos = Point::new(p.x as f32, p.y as f32);
    let mods = flags_mods(NSEvent::modifierFlags_class());
    self.send(Event::MouseUp { pos, button: MouseButton::Left, mods });
  }
}

/// The pasteboard items of `t`: one per file, the text and the PNG on the first (or alone).
fn items(t: &Transfer) -> Vec<Retained<NSPasteboardItem>> {
  let n = t.files.len().max(1);
  let items: Vec<_> = (0..n).map(|_| NSPasteboardItem::new()).collect();
  for (item, path) in items.iter().zip(&t.files) {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    if let Some(s) = url.absoluteString() {
      item.setString_forType(&s, unsafe { NSPasteboardTypeFileURL });
    }
  }

  if let Some(text) = &t.text {
    items[0].setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString });
  }

  if let Some(png) = &t.png {
    items[0].setData_forType(&NSData::with_bytes(png), unsafe { NSPasteboardTypePNG });
  }

  items
}

/// The frame's BGRA pixels, premultiplied, as an image of their size in points at `scale`.
fn image(px: &Pixels, scale: f32) -> Option<Retained<NSImage>> {
  let (w, h) = (px.w, px.h);
  let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
  let info = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0;
  // SAFETY: no data: the context allocates and owns its buffer, which the image may share.
  let ctx = unsafe { CGBitmapContextCreate(null_mut(), w, h, 8, 0, space.as_deref(), info) }?;
  let (dst, stride) =
    (CGBitmapContextGetData(Some(&ctx)), CGBitmapContextGetBytesPerRow(Some(&ctx)));
  if dst.is_null() || w == 0 || h == 0 {
    return None;
  }

  // SAFETY: the context's buffer is `stride` × `h` bytes, only ours while we fill it.
  let dst = unsafe { std::slice::from_raw_parts_mut(dst.cast::<u8>(), stride * h) };
  for (row, src) in dst.chunks_exact_mut(stride).zip(px.data.chunks_exact(w * 4)) {
    row[..w * 4].copy_from_slice(src);
  }

  let cg = CGBitmapContextCreateImage(Some(&ctx))?;
  let size = NSSize::new((w as f32 / scale).into(), (h as f32 / scale).into());
  Some(NSImage::initWithCGImage_size(NSImage::alloc(), &cg, size))
}
