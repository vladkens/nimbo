// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The clipboard: what text edits copy to and paste from ([Clipboard], an in-memory one for
//! tests), its types read and written together ([Contents]: plain text, HTML and a PNG image),
//! and the system clipboard outside a window ([SystemClipboard]): the same as each window has it,
//! and for a paste of the app's own into another app, the whole clipboard taken and put back
//! ([Snapshot]) around text that tells when it is read ([SystemClipboard::offer]).
//!
//! A paste goes: [SystemClipboard::snapshot], [SystemClipboard::offer] the text, post the paste
//! shortcut ([crate::keys::post]), and once the text was read (or after a while) put the snapshot
//! back with [SystemClipboard::restore] if the clipboard still [holds](SystemClipboard::holds) the
//! offer: what the user copied meanwhile stays. [crate::paste::text] does it all.
//!
//! The types per OS, as browsers and the OS's own apps put them. Text: macOS
//! `public.utf8-plain-text`, Windows `CF_UNICODETEXT`, Linux `UTF8_STRING`,
//! `text/plain;charset=utf-8` and `text/plain`. HTML: `public.html`, Windows' `HTML Format` (a
//! header of offsets around the fragment, which a read hands out), `text/html` (read as UTF-8, or
//! UTF-16 after its byte order mark, as older Firefox wrote it). An image: `public.png` (read:
//! else `public.tiff`, as Preview and screenshots put it); Windows' registered `PNG` with a
//! `CF_DIB` beside it, the image over white, for the apps that take only a bitmap (Paint, Office;
//! read: else a `CF_DIB`, as Paint and the screenshot tools put it, as a BMP file); `image/png`
//! (read: else another `image/` target). macOS holds several items: a read takes the first that
//! has the type.
//!
//! Per OS (all called on the main thread, while the app runs on Windows and Linux): macOS the
//! general `NSPasteboard`, read off the main thread within a second unless it holds the app's own
//! promise, every item with every type (UTIs), its `changeCount`, and an offer as a promise
//! its owner provides when read. Windows the clipboard through the app's hidden window, its
//! formats as one item (format names, `#<n>` for the standard ones; GDI handles such as
//! `CF_BITMAP` aren't bytes and are left out: `CF_DIB` brings them back), the sequence number, and
//! an offer by delayed rendering (`WM_RENDERFORMAT`). Linux GTK's CLIPBOARD selection: its targets
//! as one item, no change count (X11 and Wayland keep none), an offer served by GTK, which
//! asks for it at each read, and a restore served by the app, kept after it quits only where a
//! clipboard manager takes it. On Wayland, where GTK can't set the clipboard without the keyboard
//! focus, the RemoteDesktop portal's clipboard does the same (its types MIME types) once the
//! desktop gave it, its session started by the first call on Wayland (the desktop asks the user
//! once).

mod system;

pub(crate) use sealed::Sealed;
pub use system::{Offer, Snapshot, SystemClipboard};

mod sealed {
  /// Keeps [super::Clipboard] to the crate's own clipboards: public in a private module.
  pub trait Sealed {}
}

/// A clipboard text edits use, as [crate::Ui::clipboard] hands it: the window's system clipboard,
/// or an in-memory one in the harness. Sealed: nimbo's own are the only ones, so it may gain
/// methods.
pub trait Clipboard: Sealed {
  /// Its plain text.
  fn read(&self) -> Option<String>;

  /// Its HTML, the markup an app copied beside its text (a browser's selection, a word
  /// processor's): on Windows the fragment copied, without the document around it.
  fn read_html(&self) -> Option<String>;

  /// Its image, as the bytes of an image file: a PNG, or what the app that copied it put (TIFF
  /// on macOS, BMP on Windows, any of gdk-pixbuf's on Linux), which [crate::Bitmap::decode] reads
  /// at the size the app shows: `Bitmap::decode(&file, 600)`, off the main thread for a large one.
  fn read_image(&self) -> Option<Vec<u8>>;

  /// Replaces what it holds with `contents`, its types in one write, so each app that reads it
  /// takes the one it understands: `cb.write("text".into())`, or
  /// `cb.write(Contents::new().html("<b>Hi</b>").text("Hi"))`. Empty contents empty it.
  fn write(&mut self, contents: Contents);

  /// Whether it holds text, without reading it (macOS asks the user before an app reads what
  /// another one copied): an edit menu's Paste.
  fn has_text(&self) -> bool {
    self.read().is_some_and(|s| !s.is_empty())
  }
}

/// What one write puts on the clipboard, as AppKit's `writeObjects` and Electron's
/// `clipboard.write` take it: text, HTML and a PNG, any together. HTML goes with its text for the
/// apps that paste text only: `Contents::new().html("<b>Hi</b>").text("Hi")`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Contents {
  pub text: Option<String>,
  pub html: Option<String>,
  /// A PNG file's bytes.
  pub png: Option<Vec<u8>>,
}

impl Contents {
  pub fn new() -> Self {
    Self::default()
  }

  pub fn text(self, text: impl Into<String>) -> Self {
    Self { text: Some(text.into()), ..self }
  }

  pub fn html(self, html: impl Into<String>) -> Self {
    Self { html: Some(html.into()), ..self }
  }

  /// A PNG file, `include_bytes!("logo.png")` or one the app wrote: put as it is; Windows adds a
  /// bitmap decoded from it.
  pub fn png(self, file: impl Into<Vec<u8>>) -> Self {
    Self { png: Some(file.into()), ..self }
  }
}

impl From<&str> for Contents {
  fn from(text: &str) -> Self {
    Self::new().text(text)
  }
}

impl From<String> for Contents {
  fn from(text: String) -> Self {
    Self::new().text(text)
  }
}

/// An in-memory clipboard: the harness uses it so tests never touch the real pasteboard.
#[derive(Default)]
pub struct MemClipboard(pub Contents);

impl Sealed for MemClipboard {}

impl Clipboard for MemClipboard {
  fn read(&self) -> Option<String> {
    self.0.text.clone()
  }

  fn read_html(&self) -> Option<String> {
    self.0.html.clone()
  }

  fn read_image(&self) -> Option<Vec<u8>> {
    self.0.png.clone()
  }

  fn write(&mut self, contents: Contents) {
    self.0 = contents;
  }
}

/// An in-memory one, until the runtime puts its own in.
impl Default for Box<dyn Clipboard> {
  fn default() -> Self {
    Box::new(MemClipboard::default())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A write replaces every type: text after HTML and an image leaves only the text.
  #[test]
  fn a_write_replaces_every_type() {
    let mut cb = MemClipboard::default();
    cb.write(Contents::new().html("<b>Hi</b>").text("Hi").png(*b"\x89PNG"));
    assert_eq!(cb.read().as_deref(), Some("Hi"));
    assert_eq!(cb.read_html().as_deref(), Some("<b>Hi</b>"));
    assert_eq!(cb.read_image().as_deref(), Some(&b"\x89PNG"[..]));
    cb.write("plain".into());
    assert_eq!(
      (cb.read().as_deref(), cb.read_html(), cb.read_image()),
      (Some("plain"), None, None)
    );
    cb.write(Contents::new());
    assert!(!cb.has_text());
  }
}
