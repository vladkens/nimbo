// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The clipboard on the general `NSPasteboard` ([Pasteboard]): plain text, HTML and an image
//! read off the main thread as [paste::read] does, and written as one item with each type.

use objc2_app_kit::{
  NSPasteboard, NSPasteboardTypeHTML, NSPasteboardTypePNG, NSPasteboardTypeString,
  NSPasteboardTypeTIFF,
};
use objc2_foundation::NSArray;

use super::paste;
use crate::clipboard::{Clipboard, Contents, Sealed};

/// The system clipboard: the general pasteboard's text, HTML and image.
pub struct Pasteboard;

impl Sealed for Pasteboard {}

impl Clipboard for Pasteboard {
  fn read(&self) -> Option<String> {
    paste::read(|| {
      let pb = NSPasteboard::generalPasteboard();
      pb.stringForType(unsafe { NSPasteboardTypeString }).map(|s| s.to_string())
    })
    .flatten()
  }

  fn read_html(&self) -> Option<String> {
    paste::read(|| {
      let pb = NSPasteboard::generalPasteboard();
      pb.stringForType(unsafe { NSPasteboardTypeHTML }).map(|s| s.to_string())
    })
    .flatten()
  }

  /// PNG first; TIFF, which Preview and screenshots put beside it or alone, else.
  fn read_image(&self) -> Option<Vec<u8>> {
    paste::read(|| {
      let pb = NSPasteboard::generalPasteboard();
      let png = pb.dataForType(unsafe { NSPasteboardTypePNG });
      png.or_else(|| pb.dataForType(unsafe { NSPasteboardTypeTIFF })).map(|d| d.to_vec())
    })
    .flatten()
  }

  fn write(&mut self, contents: Contents) {
    // SAFETY: statics of the framework.
    let (text, html, png) =
      unsafe { (NSPasteboardTypeString, NSPasteboardTypeHTML, NSPasteboardTypePNG) };
    let mut types = Vec::new();
    for (kind, data) in [(text, contents.text), (html, contents.html)] {
      types.extend(data.map(|s| (kind.to_string(), s.into_bytes())));
    }

    types.extend(contents.png.map(|file| (png.to_string(), file)));
    paste::write(types);
  }

  fn has_text(&self) -> bool {
    let types = NSArray::from_slice(&[unsafe { NSPasteboardTypeString }]);
    NSPasteboard::generalPasteboard().availableTypeFromArray(&types).is_some()
  }
}

/// The system clipboard outside a window: the general pasteboard.
pub fn clipboard() -> Option<impl Clipboard> {
  Some(Pasteboard)
}
