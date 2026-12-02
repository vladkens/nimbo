// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What moves between apps ([Transfer], as SwiftUI's `Transferable` payloads): files, text, HTML
//! and a PNG image, any together, each app taking the type it understands. One type for both
//! ways out: a drag ([draggable](crate::Ui::draggable)) and the clipboard
//! ([crate::clipboard::Clipboard::write]); and for the way in, a drop on the window
//! ([crate::Event::Drop]).
//!
//! The types per OS, as the file managers, browsers and editors take them: files as macOS file
//! URLs (`public.file-url`, an item each), Windows `CF_HDROP` (with `Preferred DropEffect` a
//! copy), Linux `text/uri-list` and GNOME's `x-special/gnome-copied-files`; text as
//! `public.utf8-plain-text`, `CF_UNICODETEXT`, `UTF8_STRING`, `text/plain;charset=utf-8` and
//! `text/plain`; HTML as `public.html`, Windows' `HTML Format`, `text/html`; the image as
//! `public.png`, the registered `PNG` with a `CF_DIB` decoded from it, `image/png`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What one drag, copy or drop carries, any together, as AppKit's pasteboard items take them:
/// `Transfer::from(path)`, `"Hello".into()`, `Transfer::new().png(file).text("Sunset")`,
/// `Transfer::new().html("<b>Hi</b>").text("Hi")` (the text for apps that take no HTML).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Transfer {
  /// Absolute paths of files or folders the app has on disk.
  pub files: Vec<PathBuf>,
  pub text: Option<String>,
  /// A fragment of markup, as a browser's selection: `<b>Hi</b>`.
  pub html: Option<String>,
  /// A PNG file's bytes, shared: a view hands the same one each frame without copying it.
  pub png: Option<Arc<[u8]>>,
}

impl Transfer {
  pub fn new() -> Self {
    Self::default()
  }

  /// Adds the file or folder at `path`: several are dragged together.
  pub fn file(mut self, path: impl Into<PathBuf>) -> Self {
    self.files.push(path.into());
    self
  }

  pub fn text(self, text: impl Into<String>) -> Self {
    Self { text: Some(text.into()), ..self }
  }

  pub fn html(self, html: impl Into<String>) -> Self {
    Self { html: Some(html.into()), ..self }
  }

  /// A PNG file, one the app ships (`include_bytes!`, copied) or keeps as an `Arc<[u8]>`: put as
  /// it is; Windows adds a bitmap decoded from it.
  pub fn png(self, file: impl Into<Arc<[u8]>>) -> Self {
    Self { png: Some(file.into()), ..self }
  }

  /// Whether it carries nothing: no drag begins with it, and a write of it empties the
  /// clipboard.
  pub fn is_empty(&self) -> bool {
    self.files.is_empty() && self.text.is_none() && self.html.is_none() && self.png.is_none()
  }
}

impl From<&str> for Transfer {
  fn from(text: &str) -> Self {
    Self::new().text(text)
  }
}

impl From<String> for Transfer {
  fn from(text: String) -> Self {
    Self::new().text(text)
  }
}

impl From<&Path> for Transfer {
  fn from(path: &Path) -> Self {
    Self::new().file(path)
  }
}

impl From<PathBuf> for Transfer {
  fn from(path: PathBuf) -> Self {
    Self::new().file(path)
  }
}

impl From<Vec<PathBuf>> for Transfer {
  fn from(files: Vec<PathBuf>) -> Self {
    Self { files, ..Self::default() }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Each way in carries what it names and nothing else; empty carries nothing.
  #[test]
  fn each_type_comes_in_alone_or_together() {
    assert!(Transfer::new().is_empty());
    assert_eq!(Transfer::from("Hi").text.as_deref(), Some("Hi"));
    assert_eq!(Transfer::from(Path::new("/tmp/a")).files, [PathBuf::from("/tmp/a")]);
    let both = Transfer::new().file("/tmp/a").file("/tmp/b").png(&b"\x89PNG"[..]).text("Hi");
    assert_eq!(both.files.len(), 2);
    assert_eq!(both.png.as_deref(), Some(&b"\x89PNG"[..]));
    assert!(!both.is_empty() && Transfer::from(String::new()).text == Some(String::new()));
    assert!(!Transfer::new().html("<b>Hi</b>").is_empty());
  }
}
