// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Where an app keeps its files, per user, by its id ([crate::AppInfo::id], reverse DNS), and
//! the user's own folders, as each OS lays them out:
//!
//! | | macOS | Windows | Linux |
//! |---|---|---|---|
//! | [data_dir] | `~/Library/Application Support/<id>` | `%LOCALAPPDATA%\<id>` | `$XDG_DATA_HOME/<id>` (`~/.local/share`) |
//! | [config_dir] | `~/Library/Application Support/<id>` | `%APPDATA%\<id>` | `$XDG_CONFIG_HOME/<id>` (`~/.config`) |
//! | [cache_dir] | `~/Library/Caches/<id>` | `%LOCALAPPDATA%\<id>\cache` | `$XDG_CACHE_HOME/<id>` (`~/.cache`) |
//! | [logs_dir] | `~/Library/Logs/<id>` | `%LOCALAPPDATA%\<id>\logs` | `$XDG_STATE_HOME/<id>/logs` (`~/.local/state`) |
//! | [temp_dir] | `$TMPDIR`, the user's own | `%TEMP%`, the user's own | `$TMPDIR`, else `/tmp`, shared |
//! | [documents], [desktop], [downloads], [pictures], [music], [videos] | `~/Documents` … `~/Music`, `~/Movies` | the Known Folder | `XDG_*_DIR` in `user-dirs.dirs`, else `~/Documents` … `~/Videos` |
//!
//! Nothing is created: the app's folders come from the environment alone; the user's folders
//! read the user's settings too (on Linux
//! [xdg-user-dirs](https://www.freedesktop.org/wiki/Software/xdg-user-dirs/)) and are only
//! folders that exist. [display] writes a path as the user reads it: `~/…` under the home folder
//! on macOS and Linux.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[cfg(windows)]
use crate::platform;

/// The OS whose layout a path follows: [OS] in use, another in tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Os {
  Mac,
  Windows,
  Linux,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
  Data,
  Config,
  Cache,
  Logs,
}

/// One of the user's own folders: its Known Folder on Windows, its `user-dirs.dirs` key on Linux.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Folder {
  Desktop,
  Documents,
  Downloads,
  Music,
  Pictures,
  Videos,
}

impl Folder {
  /// Its key in `user-dirs.dirs`.
  fn key(self) -> &'static str {
    match self {
      Folder::Desktop => "XDG_DESKTOP_DIR",
      Folder::Documents => "XDG_DOCUMENTS_DIR",
      Folder::Downloads => "XDG_DOWNLOAD_DIR",
      Folder::Music => "XDG_MUSIC_DIR",
      Folder::Pictures => "XDG_PICTURES_DIR",
      Folder::Videos => "XDG_VIDEOS_DIR",
    }
  }

  /// Its name in the home folder: macOS's, and the default of xdg-user-dirs and Windows.
  fn name(self, os: Os) -> &'static str {
    match self {
      Folder::Desktop => "Desktop",
      Folder::Documents => "Documents",
      Folder::Downloads => "Downloads",
      Folder::Music => "Music",
      Folder::Pictures => "Pictures",
      Folder::Videos if os == Os::Mac => "Movies",
      Folder::Videos => "Videos",
    }
  }
}

pub(crate) const OS: Os = match () {
  _ if cfg!(target_os = "macos") => Os::Mac,
  _ if cfg!(windows) => Os::Windows,
  _ => Os::Linux,
};

/// The app's data: databases, downloads, what the user would miss.
pub fn data_dir(id: &str) -> PathBuf {
  dir(OS, Kind::Data, id, &|k| std::env::var_os(k))
}

/// The app's settings.
pub fn config_dir(id: &str) -> PathBuf {
  dir(OS, Kind::Config, id, &|k| std::env::var_os(k))
}

/// What the app can make again; the OS may clear it.
pub fn cache_dir(id: &str) -> PathBuf {
  dir(OS, Kind::Cache, id, &|k| std::env::var_os(k))
}

/// The app's logs: where Console finds them on macOS, the XDG state folder on Linux.
pub fn logs_dir(id: &str) -> PathBuf {
  dir(OS, Kind::Logs, id, &|k| std::env::var_os(k))
}

/// The OS's folder for temporary files ([std::env::temp_dir]): the user's own on macOS
/// (`/var/folders/…/T/`) and Windows (`%TEMP%`), `/tmp` on Linux, which other users share, so
/// a file there gets a name no one guesses. The OS clears it, at a restart or after a few days.
pub fn temp_dir() -> PathBuf {
  std::env::temp_dir()
}

/// The user's Documents folder, or `None` when there's none on disk.
pub fn documents() -> Option<PathBuf> {
  folder(Folder::Documents)
}

/// The user's Desktop folder, or `None` when there's none on disk.
pub fn desktop() -> Option<PathBuf> {
  folder(Folder::Desktop)
}

/// The user's Downloads folder, or `None` when there's none on disk; the others alike. Windows:
/// the Known Folder, wherever the user moved it. Linux: `XDG_DOWNLOAD_DIR` of `user-dirs.dirs`,
/// in the session's language (`~/Загрузки`); none where it is the home folder (turned off).
pub fn downloads() -> Option<PathBuf> {
  folder(Folder::Downloads)
}

/// The user's Pictures folder, or `None` when there's none on disk.
pub fn pictures() -> Option<PathBuf> {
  folder(Folder::Pictures)
}

/// The user's Music folder, or `None` when there's none on disk.
pub fn music() -> Option<PathBuf> {
  folder(Folder::Music)
}

/// The user's Videos folder (`~/Movies` on macOS), or `None` when there's none on disk.
pub fn videos() -> Option<PathBuf> {
  folder(Folder::Videos)
}

/// `path` as the user reads it: under the home folder `~/…` on macOS and Linux (`~` itself for
/// it), as a shell writes it; whole on Windows, which has no such form.
pub fn display(path: &Path) -> String {
  display_in(OS, path, std::env::var_os("HOME").map(PathBuf::from).as_deref())
}

fn display_in(os: Os, path: &Path, home: Option<&Path>) -> String {
  let home = home.filter(|h| os != Os::Windows && h.is_absolute() && h.parent().is_some());
  match home.and_then(|h| path.strip_prefix(h).ok()) {
    Some(rest) if rest.as_os_str().is_empty() => "~".into(),
    Some(rest) => format!("~/{}", rest.display()),
    None => path.display().to_string(),
  }
}

fn dir(os: Os, kind: Kind, id: &str, env: &dyn Fn(&str) -> Option<OsString>) -> PathBuf {
  // Set and absolute, as the XDG spec asks of its variables.
  let var = |k: &str| env(k).map(PathBuf::from).filter(|p| p.is_absolute());
  let home = var(if os == Os::Windows { "USERPROFILE" } else { "HOME" });
  let home = || home.clone().unwrap_or_else(|| PathBuf::from("/"));
  match (os, kind) {
    (Os::Mac, Kind::Data | Kind::Config) => home().join("Library/Application Support").join(id),
    (Os::Mac, Kind::Cache) => home().join("Library/Caches").join(id),
    (Os::Mac, Kind::Logs) => home().join("Library/Logs").join(id),
    (Os::Windows, Kind::Config) => {
      var("APPDATA").unwrap_or_else(|| home().join("AppData").join("Roaming")).join(id)
    }
    (Os::Windows, kind) => {
      let local = var("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local"));
      match kind {
        Kind::Cache => local.join(id).join("cache"),
        Kind::Logs => local.join(id).join("logs"),
        _ => local.join(id),
      }
    }
    (Os::Linux, kind) => {
      let (name, fallback) = match kind {
        Kind::Data => ("XDG_DATA_HOME", ".local/share"),
        Kind::Config => ("XDG_CONFIG_HOME", ".config"),
        Kind::Cache => ("XDG_CACHE_HOME", ".cache"),
        Kind::Logs => ("XDG_STATE_HOME", ".local/state"),
      };

      let dir = var(name).unwrap_or_else(|| home().join(fallback)).join(id);
      if kind == Kind::Logs { dir.join("logs") } else { dir }
    }
  }
}

/// The user's folder `f` where it is on disk: Windows' Known Folder, else (and where the shell
/// has none) the one [folder_in] finds.
fn folder(f: Folder) -> Option<PathBuf> {
  #[cfg(windows)]
  let known = platform::known_folder(f);
  #[cfg(not(windows))]
  let known: Option<PathBuf> = None;
  let env = |k: &str| std::env::var_os(k);
  let dir = known.or_else(|| folder_in(OS, f, &env, &|p| std::fs::read_to_string(p).ok()));
  dir.filter(|d| d.is_dir())
}

/// The user's folder `f` by the environment and the files `read` gives, before it is checked on
/// disk: on Linux the entry of `user-dirs.dirs`, else the folder of its English name in the home
/// folder; none where it is the home folder itself.
fn folder_in(
  os: Os,
  f: Folder,
  env: &dyn Fn(&str) -> Option<OsString>,
  read: &dyn Fn(&Path) -> Option<String>,
) -> Option<PathBuf> {
  let home = env(if os == Os::Windows { "USERPROFILE" } else { "HOME" });
  let home = home.map(PathBuf::from).filter(|h| h.is_absolute())?;
  let file = dir(os, Kind::Config, "user-dirs.dirs", env);
  let set = (os == Os::Linux).then(|| read(&file)).flatten();
  let dir = set.and_then(|t| user_dir(&t, f.key(), &home));
  Some(dir.unwrap_or_else(|| home.join(f.name(os)))).filter(|d| *d != home)
}

/// The folder `key` names in `text`, a `user-dirs.dirs` (xdg-user-dirs, as of 2026-10):
/// `KEY="$HOME/yyy"` or `KEY="/yyy"`, shell-escaped in double quotes, the last line winning as
/// for the shell; the spec supports no other form.
fn user_dir(text: &str, key: &str, home: &Path) -> Option<PathBuf> {
  let unescape = |s: &str| {
    let (mut out, mut chars) = (String::new(), s.chars());
    while let Some(c) = chars.next() {
      out.push(if c == '\\' { chars.next().unwrap_or(c) } else { c });
    }

    out
  };

  let mut found = None;
  for line in text.lines() {
    let value = line.trim().strip_prefix(key).and_then(|v| v.strip_prefix("=\""));
    let Some(v) = value.and_then(|v| v.strip_suffix('"')) else { continue };
    found = match v.strip_prefix("$HOME") {
      Some(rest) if rest.is_empty() || rest.starts_with('/') => {
        Some(home.join(unescape(rest.trim_start_matches('/'))))
      }
      _ if v.starts_with('/') => Some(PathBuf::from(unescape(v))),
      _ => found,
    };
  }

  found
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Unix fixtures: `/Users/me` is a relative path on Windows.
  #[cfg(unix)]
  #[test]
  fn per_os_and_kind() {
    let env = |vars: &'static [(&'static str, &'static str)]| {
      move |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| OsString::from(v))
    };
    let mac = env(&[("HOME", "/Users/me")]);
    let id = "com.example.app";
    let got = |os, kind, e: &dyn Fn(&str) -> Option<OsString>| dir(os, kind, id, e);
    let p = PathBuf::from;
    assert_eq!(
      got(Os::Mac, Kind::Data, &mac),
      p("/Users/me/Library/Application Support/com.example.app")
    );
    assert_eq!(got(Os::Mac, Kind::Config, &mac), got(Os::Mac, Kind::Data, &mac));
    assert_eq!(got(Os::Mac, Kind::Cache, &mac), p("/Users/me/Library/Caches/com.example.app"));
    assert_eq!(got(Os::Mac, Kind::Logs, &mac), p("/Users/me/Library/Logs/com.example.app"));

    let linux =
      env(&[("HOME", "/home/me"), ("XDG_CONFIG_HOME", "/cfg"), ("XDG_CACHE_HOME", "rel")]);
    assert_eq!(got(Os::Linux, Kind::Data, &linux), p("/home/me/.local/share/com.example.app"));
    assert_eq!(got(Os::Linux, Kind::Config, &linux), p("/cfg/com.example.app"));
    assert_eq!(
      got(Os::Linux, Kind::Cache, &linux),
      p("/home/me/.cache/com.example.app"),
      "relative: ignored"
    );
    assert_eq!(got(Os::Linux, Kind::Logs, &linux), p("/home/me/.local/state/com.example.app/logs"));
    let state = env(&[("HOME", "/home/me"), ("XDG_STATE_HOME", "/state")]);
    assert_eq!(got(Os::Linux, Kind::Logs, &state), p("/state/com.example.app/logs"));

    // Windows paths parse as relative on Unix: only the fallback from no variables is checked.
    let none = env(&[]);
    assert_eq!(got(Os::Windows, Kind::Data, &none), p("/AppData/Local/com.example.app"));
    assert_eq!(got(Os::Windows, Kind::Config, &none), p("/AppData/Roaming/com.example.app"));
    assert_eq!(got(Os::Windows, Kind::Cache, &none), p("/AppData/Local/com.example.app/cache"));
    assert_eq!(got(Os::Windows, Kind::Logs, &none), p("/AppData/Local/com.example.app/logs"));
    assert!(data_dir(id).ends_with(id));
  }

  /// Under the home folder as `~/…`, whole elsewhere, on Windows, or with a home of `/`.
  #[cfg(unix)]
  #[test]
  fn home_as_a_tilde() {
    let (p, home) = (Path::new, Some(Path::new("/Users/me")));
    let shown = |os, path| display_in(os, p(path), home);
    assert_eq!(shown(Os::Mac, "/Users/me/.cache/hub"), "~/.cache/hub");
    assert_eq!(shown(Os::Linux, "/Users/me"), "~");
    assert_eq!(shown(Os::Linux, "/Users/me/"), "~");
    assert_eq!(shown(Os::Mac, "/Users/meg/x"), "/Users/meg/x", "a component, not a prefix");
    assert_eq!(shown(Os::Windows, "/Users/me/x"), "/Users/me/x");
    assert_eq!(display_in(Os::Mac, p("/etc/x"), Some(p("/"))), "/etc/x");
    assert_eq!(display_in(Os::Mac, p("/Users/me/x"), None), "/Users/me/x");
  }

  #[cfg(windows)]
  #[test]
  fn windows_by_its_variables() {
    let env = |k: &str| match k {
      "APPDATA" => Some(OsString::from(r"C:\Users\me\AppData\Roaming")),
      "LOCALAPPDATA" => Some(OsString::from(r"D:\Local")),
      _ => None,
    };
    let id = "com.example.app";
    let config = dir(Os::Windows, Kind::Config, id, &env);
    assert_eq!(config, PathBuf::from(r"C:\Users\me\AppData\Roaming\com.example.app"));
    assert_eq!(
      dir(Os::Windows, Kind::Cache, id, &env),
      PathBuf::from(r"D:\Local\com.example.app\cache")
    );
    assert_eq!(
      dir(Os::Windows, Kind::Logs, id, &env),
      PathBuf::from(r"D:\Local\com.example.app\logs")
    );
  }

  /// A `user-dirs.dirs` as xdg-user-dirs writes it, localized, escaped, or turned off.
  #[cfg(unix)]
  #[test]
  fn folders_from_user_dirs() {
    let home = Path::new("/home/me");
    let dir = |text: &str| user_dir(text, "XDG_DOWNLOAD_DIR", home);
    let file = "# written by xdg-user-dirs-update\nXDG_DESKTOP_DIR=\"$HOME/Рабочий стол\"\n\
      XDG_DOWNLOAD_DIR=\"$HOME/Загрузки\"\nXDG_DOCUMENTS_DIR=\"$HOME/Документы\"\n\
      XDG_MUSIC_DIR=\"$HOME/Музыка\"\nXDG_PICTURES_DIR=\"$HOME/Изображения\"\n\
      XDG_VIDEOS_DIR=\"$HOME/Видео\"\n";
    assert_eq!(dir(file), Some(home.join("Загрузки")));
    assert_eq!(
      dir(r#"XDG_DOWNLOAD_DIR="/data/my \"dl\"""#),
      Some(PathBuf::from(r#"/data/my "dl""#))
    );
    assert_eq!(dir("XDG_DOWNLOAD_DIR=\"$HOME/\""), Some(home.into()));
    assert_eq!(
      dir("XDG_DOWNLOAD_DIR=\"$HOME/a\"\nXDG_DOWNLOAD_DIR=\"$HOME/b\""),
      Some(home.join("b"))
    );
    for skipped in [
      "",
      "# XDG_DOWNLOAD_DIR=\"/x\"",
      "XDG_DOWNLOAD_DIRS=\"/x\"",
      "XDG_DOWNLOAD_DIR=x",
      "XDG_DOWNLOAD_DIR=\"$HOMEx\"",
      "XDG_DOWNLOAD_DIR=\"rel\"",
    ] {
      assert_eq!(dir(skipped), None, "{skipped}");
    }

    // The file under XDG_CONFIG_HOME, read on Linux only; the English name without the entry,
    // none where the entry is the home folder.
    let env = |k: &str| match k {
      "HOME" => Some(OsString::from("/home/me")),
      "XDG_CONFIG_HOME" => Some(OsString::from("/cfg")),
      _ => None,
    };
    let read = |p: &Path| (p == Path::new("/cfg/user-dirs.dirs")).then(|| file.to_string());
    let linux = |f| folder_in(Os::Linux, f, &env, &read);
    let names = [
      (Folder::Desktop, "Рабочий стол"),
      (Folder::Documents, "Документы"),
      (Folder::Downloads, "Загрузки"),
      (Folder::Music, "Музыка"),
      (Folder::Pictures, "Изображения"),
      (Folder::Videos, "Видео"),
    ];
    for (f, name) in names {
      assert_eq!(linux(f), Some(home.join(name)), "{f:?}");
    }

    let mac = |f| folder_in(Os::Mac, f, &env, &read);
    assert_eq!(mac(Folder::Downloads), Some(home.join("Downloads")));
    assert_eq!(mac(Folder::Videos), Some(home.join("Movies")));
    let bare = |f| folder_in(Os::Linux, f, &env, &|_| None);
    assert_eq!(bare(Folder::Downloads), Some(home.join("Downloads")));
    assert_eq!(bare(Folder::Videos), Some(home.join("Videos")));
    let off = |_: &Path| Some("XDG_DOWNLOAD_DIR=\"$HOME\"".to_string());
    assert_eq!(folder_in(Os::Linux, Folder::Downloads, &env, &off), None);
    assert_eq!(folder_in(Os::Linux, Folder::Downloads, &|_| None, &read), None, "no home");
  }

  /// Windows' folders when the shell has none: the English name in the profile.
  #[cfg(windows)]
  #[test]
  fn windows_folders_in_the_profile() {
    let env = |k: &str| (k == "USERPROFILE").then(|| OsString::from(r"C:\Users\me"));
    let got = folder_in(Os::Windows, Folder::Videos, &env, &|_| None);
    assert_eq!(got, Some(PathBuf::from(r"C:\Users\me\Videos")));
    assert!(temp_dir().is_absolute());
  }
}
