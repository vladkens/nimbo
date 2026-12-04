// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Opening what lives outside the app: a link or a file in the app the OS picks for it ([url],
//! [path]), and a file or folder shown in the file manager ([reveal]), whose name a "Show in …"
//! button reads from [file_manager]. None of them waits for the other app to start. The other
//! way, what the OS opens with the app comes to [crate::Main::on_open] as [Opened].
//!
//! | | [url], [path] | [reveal] | [file_manager] |
//! |---|---|---|---|
//! | macOS | `NSWorkspace` `openURL:` | Finder, the item selected | Finder |
//! | Windows | `ShellExecuteW` | `explorer /select,` | Explorer |
//! | Linux | `xdg-open` | `org.freedesktop.FileManager1.ShowItems`, else its folder through `xdg-open` | by the desktop: Files (GNOME), Dolphin (KDE), … |

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::platform::open as imp;
use crate::{Error, platform};

/// The argument after which a command line lists what the app is opened with (Windows and
/// Linux): `app --open "C:\Notes\a.txt"`, `app --open file:///home/me/a.txt myapp://chat/7`.
/// What [crate::desktop::install] registers puts it before the OS's own (`"%1"`, `%U`), so a link
/// is never read as one of the app's flags.
pub const OPEN_ARG: &str = "--open";

/// A file or a link the OS opened the app with ([crate::Main::on_open]).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Opened {
  /// A file or folder by its absolute path: double-clicked, picked in "Open With", dropped on the
  /// app's icon.
  File(PathBuf),
  /// A link: one of the app's own schemes (`myapp://chat/7`, an OAuth return), or a file on
  /// another machine as the file manager names it (`sftp://…`).
  Url(String),
}

impl Opened {
  /// A command line's argument: a URL by its scheme (two characters or more, so `C:\a` is a
  /// path), a local `file://` one as its path; else a path, made absolute.
  pub(crate) fn arg(arg: OsString) -> Option<Self> {
    if let Some(s) = arg.to_str()
      && let Some((scheme, _)) = s.split_once(':')
      && scheme.len() > 1
      && scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
      && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
    {
      return Some(Self::uri(s));
    }

    std::path::absolute(PathBuf::from(arg)).ok().map(Self::File)
  }

  /// A URI as [Opened::to_uri] gives it.
  pub(crate) fn uri(uri: &str) -> Self {
    platform::file_path(uri).map_or_else(|| Self::Url(uri.into()), Self::File)
  }

  /// One line's worth: a file as its `file://` URI; `None` for a URL with a control character.
  pub(crate) fn to_uri(&self) -> Option<String> {
    match self {
      Self::File(path) => Some(platform::file_uri(path)),
      Self::Url(url) => (!url.contains(char::is_control)).then(|| url.clone()),
    }
  }
}

/// What a command line opens the app with: every argument after the first [OPEN_ARG].
pub(crate) fn args(args: impl IntoIterator<Item = OsString>) -> Vec<Opened> {
  let args = args.into_iter().skip_while(|a| a != OPEN_ARG).skip(1);
  args.filter_map(Opened::arg).collect()
}

/// Opens `url` (`https://…`, `mailto:…`, a settings pane's scheme) in the app the OS has for it;
/// [Error::Invalid] when it is no URL, [Error::System] when nothing could be started.
pub fn url(url: &str) -> Result<(), Error> {
  if !url.contains(':') {
    return Err(Error::Invalid(format!("{url:?} is not a URL")));
  }

  imp::url(url).map_err(Error::System)
}

/// Opens the file or folder at `path` in its app: a folder in the file manager, a document in
/// its editor.
pub fn path(path: &Path) -> Result<(), Error> {
  imp::path(&absolute(path)?).map_err(Error::System)
}

/// Shows the file or folder at `path` in the file manager, selected in its folder where the file
/// manager can (Finder, Explorer, the file managers of GNOME and KDE); else its folder opens.
pub fn reveal(path: &Path) -> Result<(), Error> {
  let path = absolute(path)?;
  if !path.exists() {
    return Err(Error::Invalid(format!("{} does not exist", path.display())));
  }

  imp::reveal(&path).map_err(Error::System)
}

/// The file manager's name as the user knows it, for a button: `format!("Show in {}",
/// open::file_manager())`. On Linux the desktop's own (`XDG_CURRENT_DESKTOP`), "Files" for
/// GNOME and the ones not known.
pub fn file_manager() -> &'static str {
  imp::file_manager()
}

fn absolute(path: &Path) -> Result<std::path::PathBuf, Error> {
  std::path::absolute(path).map_err(|e| Error::System(format!("{}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
  use super::*;

  /// After `--open`: URLs by their scheme, local files as paths, the rest as paths made absolute;
  /// nothing without it.
  #[test]
  fn a_command_line_opens_what_follows_its_flag() {
    let os = |v: &[&str]| v.iter().map(OsString::from).collect::<Vec<_>>();
    let file = |p: &Path| Opened::File(p.to_owned());
    let tmp = std::env::temp_dir().join("My Notes 100%.txt");
    let uri = platform::file_uri(&tmp);
    let here = std::env::current_dir().unwrap().join("a.txt");
    let got = args(os(&["app", "--size", "2", OPEN_ARG, "myapp://chat/7?x=1", &uri, "a.txt"]));
    assert_eq!(got, [Opened::Url("myapp://chat/7?x=1".into()), file(&tmp), file(&here)]);
    assert_eq!(args(os(&["app", "myapp://x", "a.txt"])), []);
    assert_eq!(args(os(&["app", OPEN_ARG])), []);

    // A drive's letter is no scheme; another machine's file is a URL.
    assert!(matches!(&args(os(&[OPEN_ARG, "C:/a.txt"]))[..], [Opened::File(_)]));
    let remote = "sftp://host/home/a.txt";
    assert_eq!(args(os(&[OPEN_ARG, remote])), [Opened::Url(remote.into())]);
    assert_eq!(Opened::uri(&uri), file(&tmp));
    assert_eq!(Opened::Url("a\tb".into()).to_uri(), None);
  }

  #[test]
  fn what_is_no_url_is_refused() {
    assert!(url("example.com").is_err());
    assert!(reveal(Path::new("/no/such/place/at/all")).is_err());
  }

  #[test]
  fn the_file_manager_has_a_name() {
    let want = if cfg!(target_os = "macos") { "Finder" } else { "Explorer" };
    if !cfg!(target_os = "linux") {
      assert_eq!(file_manager(), want);
    }

    assert!(!file_manager().is_empty());
  }
}
