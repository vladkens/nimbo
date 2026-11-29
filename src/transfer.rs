// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What a drag out of the window carries ([Transfer], as SwiftUI's `Transferable` payloads):
//! files, text and a PNG image, any together, each app it is dropped on taking the type it
//! understands. An element built [draggable](crate::Ui::draggable) begins the drag.
//!
//! The types per OS, as the file managers and editors take them: files as macOS file URLs
//! (`public.file-url`, an item each), Windows `CF_HDROP`, Linux `text/uri-list`; text as
//! `public.utf8-plain-text`, `CF_UNICODETEXT`, GTK's text targets (`UTF8_STRING`,
//! `text/plain;charset=utf-8`); the image as `public.png`, the registered `PNG`, `image/png`.

use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What one drag carries: files, text and a PNG file, any together, as AppKit's dragging items
/// and Electron's `startDrag` take them: `Transfer::from(path)`, `"Hello".into()`,
/// `Transfer::new().png(file).text("Sunset")`. A file manager takes the files (a copy), an editor
/// the text, an image app the PNG.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Transfer {
  /// Absolute paths of files or folders the app has on disk.
  pub files: Vec<PathBuf>,
  pub text: Option<String>,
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

  /// A PNG file, one the app ships (`include_bytes!`, copied) or keeps as an `Arc<[u8]>`.
  pub fn png(self, file: impl Into<Arc<[u8]>>) -> Self {
    Self { png: Some(file.into()), ..self }
  }

  /// Whether it carries nothing: no drag begins with it.
  pub fn is_empty(&self) -> bool {
    self.files.is_empty() && self.text.is_none() && self.png.is_none()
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
  }
}
