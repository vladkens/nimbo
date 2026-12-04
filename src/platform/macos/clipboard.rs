// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The clipboard on the general `NSPasteboard` ([Pasteboard]): plain text, HTML and an image
//! read off the main thread as [paste::read] does, and a [Transfer] written as its pasteboard
//! items ([items], a drag's too).

use std::path::Path;

use objc2_app_kit::{
  NSPasteboard, NSPasteboardTypeFileURL, NSPasteboardTypeHTML, NSPasteboardTypePNG,
  NSPasteboardTypeString, NSPasteboardTypeTIFF,
};
use objc2_foundation::{NSArray, NSString, NSURL};

use super::paste;
use crate::clipboard::{Clipboard, Sealed};
use crate::transfer::Transfer;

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

  fn write(&mut self, item: Transfer) {
    paste::write(items(&item));
  }

  fn has_text(&self) -> bool {
    let types = NSArray::from_slice(&[unsafe { NSPasteboardTypeString }]);
    NSPasteboard::generalPasteboard().availableTypeFromArray(&types).is_some()
  }
}

/// The pasteboard items of `t`, each its types (UTIs) with their bytes: one per file
/// (`public.file-url`), the text, HTML and PNG on the first (or alone); none when it is empty.
pub(super) fn items(t: &Transfer) -> Vec<Vec<(String, Vec<u8>)>> {
  // SAFETY: statics of the framework.
  let (url, text, html, png) = unsafe {
    (NSPasteboardTypeFileURL, NSPasteboardTypeString, NSPasteboardTypeHTML, NSPasteboardTypePNG)
  };
  let file = |path: &Path| {
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    url.absoluteString().map(|s| s.to_string().into_bytes())
  };
  let mut items: Vec<_> =
    t.files.iter().filter_map(|p| file(p)).map(|u| vec![(url.to_string(), u)]).collect();
  let mut first = Vec::new();
  for (kind, data) in [(text, &t.text), (html, &t.html)] {
    first.extend(data.as_ref().map(|s| (kind.to_string(), s.clone().into_bytes())));
  }

  first.extend(t.png.as_ref().map(|file| (png.to_string(), file.to_vec())));
  match items.first_mut() {
    Some(item) => item.extend(first),
    None if !first.is_empty() => items.push(first),
    None => {}
  }

  items
}

/// The system clipboard outside a window: the general pasteboard.
pub fn clipboard() -> Option<impl Clipboard> {
  Some(Pasteboard)
}
