// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The CLIPBOARD selection as GTK keeps it ([Clip]): plain text through GTK's own text calls,
//! HTML (`text/html`) and an image (`image/png`, else another `image/` target) read target by
//! target, and several types written as targets the app serves ([paste::write]).

use std::ffi::{CStr, c_int};

use super::app::{paste, running};
use super::{CLIPBOARD, P, gtk, load};
use crate::clipboard::{Clipboard, Contents, Sealed};

const HTML: &str = "text/html";
const PNG: &str = "image/png";

/// The CLIPBOARD selection: GTK serves our text to readers; a paste waits for the owner in a
/// nested main loop, whose callbacks find the window busy.
pub(super) struct Clip(pub(super) P);

impl Sealed for Clip {}

impl Clipboard for Clip {
  fn read(&self) -> Option<String> {
    let g = gtk();
    let s = unsafe { (g.gtk_clipboard_wait_for_text)(self.0) };
    if s.is_null() {
      return None;
    }

    let text = unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned();
    unsafe { (g.g_free)(s.cast()) };
    Some(text)
  }

  fn read_html(&self) -> Option<String> {
    paste::contents_of(self.0, HTML).map(|b| html_text(&b))
  }

  fn read_image(&self) -> Option<Vec<u8>> {
    let targets = paste::targets(self.0)?;
    let image = targets.iter().find(|t| *t == PNG);
    let image = image.or_else(|| targets.iter().find(|t| t.starts_with("image/")))?;
    paste::contents_of(self.0, image)
  }

  /// Text alone through GTK, which also serves it to old X clients as Latin-1 and compound
  /// text; with other types, each served as its target.
  fn write(&mut self, contents: Contents) {
    if let Contents { text: Some(s), html: None, png: None } = &contents {
      let len = s.len().min(c_int::MAX as usize) as c_int;
      unsafe { (gtk().gtk_clipboard_set_text)(self.0, s.as_ptr().cast(), len) };
      return;
    }

    let mut types = Vec::new();
    if let Some(text) = contents.text {
      types.extend(paste::TEXT.iter().map(|t| (t.to_string(), text.clone().into_bytes())));
    }

    types.extend(contents.html.map(|html| (HTML.to_string(), html.into_bytes())));
    types.extend(contents.png.map(|file| (PNG.to_string(), file)));
    paste::write(self.0, types);
  }

  /// The owner asked for its targets only, not its text (a shorter nested wait).
  fn has_text(&self) -> bool {
    unsafe { (gtk().gtk_clipboard_wait_is_text_available)(self.0) != 0 }
  }
}

/// The system clipboard outside a window, GTK's CLIPBOARD selection: on the main thread while
/// the app runs (GTK initialized), `None` elsewhere.
pub fn clipboard() -> Option<impl Clipboard> {
  if !running() {
    return None;
  }

  Some(Clip(unsafe { (load()?.gtk_clipboard_get)(CLIPBOARD) }))
}

/// `text/html`'s bytes as text: UTF-16 after a byte order mark (older Firefox wrote it so), else
/// UTF-8; without the NULs some writers end it with.
fn html_text(bytes: &[u8]) -> String {
  let utf16 = |rest: &[u8], unit: fn([u8; 2]) -> u16| {
    String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|&u| unit(u)).collect::<Vec<_>>())
  };
  let text = match bytes {
    [0xff, 0xfe, rest @ ..] => utf16(rest, u16::from_le_bytes),
    [0xfe, 0xff, rest @ ..] => utf16(rest, u16::from_be_bytes),
    _ => String::from_utf8_lossy(bytes).into_owned(),
  };

  text.trim_end_matches('\0').to_owned()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn html_reads_utf8_and_utf16() {
    let html = "<b>Grüße</b> ✓";
    assert_eq!(html_text(html.as_bytes()), html);
    assert_eq!(html_text(&[html.as_bytes(), b"\0"].concat()), html);
    let le: Vec<u8> =
      [0xff, 0xfe].into_iter().chain(html.encode_utf16().flat_map(u16::to_le_bytes)).collect();
    let be: Vec<u8> =
      [0xfe, 0xff].into_iter().chain(html.encode_utf16().flat_map(u16::to_be_bytes)).collect();
    assert_eq!(html_text(&le), html);
    assert_eq!(html_text(&be), html);
  }
}
