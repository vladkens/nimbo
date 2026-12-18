// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The system's file panel, asked for by a window ([crate::Ui::file_dialog]): a panel over it
//! that opens files or folders, one or several, or saves one, the window drawing on, its answer
//! coming back to the window as [crate::Event::FileDialog]. The harness answers it as a test says
//! ([crate::Harness::file_dialog]).
//!
//! Per OS: macOS `NSOpenPanel` / `NSSavePanel` as a sheet; Windows `IFileOpenDialog` /
//! `IFileSaveDialog` owned by the window; Linux the XDG desktop portal's `FileChooser`.

use std::path::{Path, PathBuf};

/// Which panel a [FileDialog] is: SwiftUI's `fileImporter` of files, of folders (its
/// `allowedContentTypes: [.folder]`), and its `fileExporter`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum FileDialogKind {
  /// Opens files of its types.
  #[default]
  Open,
  /// Opens folders: the types and the name are not for it.
  Folder,
  /// Saves a file, under the name it suggests.
  Save,
}

/// An open or a save panel, plain data: `FileDialog::open("Import").types(&["tar"])`,
/// `FileDialog::folder("Add Folders").multiple(true)`, `FileDialog::save("Export").name("a.tar")`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileDialog {
  pub(crate) kind: FileDialogKind,
  pub(crate) title: String,
  /// The extensions it takes, without the dot; any file when empty.
  pub(crate) types: Vec<String>,
  /// The folder it starts in; the OS's choice (the last one used) when `None`.
  pub(crate) dir: Option<PathBuf>,
  /// The name a save panel suggests.
  pub(crate) name: Option<String>,
  /// Whether an open panel picks several at once.
  pub(crate) multiple: bool,
}

impl FileDialog {
  pub fn open(title: &str) -> Self {
    Self { title: title.into(), ..Self::default() }
  }

  pub fn folder(title: &str) -> Self {
    Self { kind: FileDialogKind::Folder, ..Self::open(title) }
  }

  pub fn save(title: &str) -> Self {
    Self { kind: FileDialogKind::Save, ..Self::open(title) }
  }

  pub fn types(self, types: &[&str]) -> Self {
    Self { types: types.iter().map(|t| t.to_string()).collect(), ..self }
  }

  pub fn name(self, name: &str) -> Self {
    Self { name: Some(name.into()), ..self }
  }

  /// The folder it starts in; `None` (the default) the OS's choice, the last one used.
  pub fn dir(self, dir: impl Into<Option<PathBuf>>) -> Self {
    Self { dir: dir.into(), ..self }
  }

  /// Whether it picks several files or folders at once, SwiftUI's `allowsMultipleSelection`;
  /// one (`false`) by default. A save panel saves one.
  pub fn multiple(self, multiple: bool) -> Self {
    Self { multiple, ..self }
  }

  pub fn kind(&self) -> FileDialogKind {
    self.kind
  }

  pub fn get_types(&self) -> &[String] {
    &self.types
  }

  pub fn get_name(&self) -> Option<&str> {
    self.name.as_deref()
  }

  /// The folder it opens in ([FileDialog::dir]), `None` for the system's choice.
  pub fn get_dir(&self) -> Option<&Path> {
    self.dir.as_deref()
  }

  /// Whether it picks several at once: asked so ([FileDialog::multiple]) and not a save panel.
  pub fn is_multiple(&self) -> bool {
    self.multiple && self.kind != FileDialogKind::Save
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_save_panel_reads_back_what_was_asked() {
    let d = FileDialog::save("Export").types(&["zip"]).name("a.zip").dir(PathBuf::from("/tmp"));
    assert_eq!(
      (d.kind(), d.get_types(), d.get_name()),
      (FileDialogKind::Save, &["zip".into()][..], Some("a.zip"))
    );
    assert_eq!(d.get_dir(), Some(Path::new("/tmp")));
  }

  #[test]
  fn only_open_panels_pick_several() {
    let kinds = [FileDialog::open("a"), FileDialog::folder("b"), FileDialog::save("c")];
    let several = kinds.map(|d| d.multiple(true).is_multiple());
    assert_eq!(several, [true, true, false]);
    assert!(!FileDialog::folder("d").is_multiple(), "one by default");
    assert_eq!(FileDialog::folder("e").kind(), FileDialogKind::Folder);
  }
}
