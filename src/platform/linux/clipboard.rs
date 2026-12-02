// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The CLIPBOARD selection as GTK keeps it ([Clip]): plain text through GTK's own text calls,
//! HTML (`text/html`) and an image (`image/png`, else another `image/` target) read target by
//! target, and a [Transfer] written as targets the app serves ([paste::write], [types]; a drag
//! carries the same).

use std::ffi::{CStr, c_int};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use super::app::{paste, running};
use super::{CLIPBOARD, P, gtk, load};
use crate::clipboard::{Clipboard, Sealed};
use crate::transfer::Transfer;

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
  fn write(&mut self, item: Transfer) {
    if let Transfer { text: Some(s), html: None, png: None, files, .. } = &item
      && files.is_empty()
    {
      // A compositor with data control takes it without the focus, which GTK's write needs there.
      if paste::write_text(s) {
        return;
      }

      let len = s.len().min(c_int::MAX as usize) as c_int;
      unsafe { (gtk().gtk_clipboard_set_text)(self.0, s.as_ptr().cast(), len) };
      return;
    }

    paste::write(self.0, types(&item));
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

/// The targets of `t` with their bytes, a copy's and a drag's: the files as `text/uri-list` (KDE's
/// Dolphin, a drop) and GNOME's `x-special/gnome-copied-files` (a copy Files pastes), the text as
/// [paste::text_types], `text/html`, `image/png`.
pub(super) fn types(t: &Transfer) -> Vec<(String, Vec<u8>)> {
  let mut out = Vec::new();
  if !t.files.is_empty() {
    let uris: Vec<String> = t.files.iter().map(|p| uri(p)).collect();
    out.push(("text/uri-list".into(), (uris.join("\r\n") + "\r\n").into_bytes()));
    out.push(("x-special/gnome-copied-files".into(), format!("copy\n{}", uris.join("\n")).into()));
  }

  if let Some(text) = &t.text {
    out.extend(paste::text_types(text));
  }

  out.extend(t.html.as_ref().map(|html| (HTML.to_string(), html.clone().into_bytes())));
  out.extend(t.png.as_ref().map(|file| (PNG.to_string(), file.to_vec())));
  out
}

/// The `file://` URI of absolute path `p`, percent-encoding all but RFC 3986's unreserved
/// characters and `/`.
fn uri(p: &Path) -> String {
  let mut out = String::from("file://");
  for &b in p.as_os_str().as_bytes() {
    match b {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => {
        out.push(b as char)
      }
      b => out.push_str(&format!("%{b:02X}")),
    }
  }

  out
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
  fn paths_encode_to_file_uris() {
    assert_eq!(uri(Path::new("/home/me/My Notes.txt")), "file:///home/me/My%20Notes.txt");
    assert_eq!(uri(Path::new("/tmp/ф#%")), "file:///tmp/%D1%84%23%25");
  }

  /// Files go as a list of URIs and as GNOME's copy; text as each text target; nothing for
  /// nothing.
  #[test]
  fn a_transfer_as_targets() {
    let t = Transfer::new().file("/a b").file("/c").text("hi").html("<b>hi</b>");
    let types = types(&t);
    let get = |k: &str| types.iter().find(|(n, _)| n == k).map(|(_, b)| b.as_slice());
    assert_eq!(get("text/uri-list"), Some(&b"file:///a%20b\r\nfile:///c\r\n"[..]));
    assert_eq!(get("x-special/gnome-copied-files"), Some(&b"copy\nfile:///a%20b\nfile:///c"[..]));
    assert_eq!((get("UTF8_STRING"), get("text/plain")), (Some(&b"hi"[..]), Some(&b"hi"[..])));
    assert_eq!((get("text/html"), get("image/png")), (Some(&b"<b>hi</b>"[..]), None));
    assert!(super::types(&Transfer::new()).is_empty());
  }

  /// `text/plain` goes as GTK gives it, ASCII with escapes and CRLF; the others as UTF-8.
  #[test]
  fn plain_text_is_ascii() {
    let types = paste::text_types("café\r1\n2 🙂");
    let get = |k: &str| types.iter().find(|(n, _)| n == k).map(|(_, b)| b.as_slice());
    assert_eq!(get("text/plain"), Some(&b"caf\\u00e9\r\n1\r\n2 \\U0001f642"[..]));
    assert_eq!(get("UTF8_STRING"), Some("café\r1\n2 🙂".as_bytes()));
  }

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
