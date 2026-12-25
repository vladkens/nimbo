// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The input method's bundle ([super]): the Info.plist it needs ([info_plist], [check]), whether
//! the installed copy is the app's ([Bundle::same_as]) and the copy over it ([copy]), made beside
//! it and renamed into place, so macOS never sees half a bundle.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use super::CONTROLLER;
use crate::platform;

/// An Info.plist's values that [check] reads: text and flags; anything else is `Other`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Value {
  Text(String),
  Flag(bool),
  Other,
}

/// An Info.plist's top-level keys.
pub(crate) type Plist = BTreeMap<String, Value>;

/// The input method's bundle in the app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Bundle {
  pub path: PathBuf,
  /// `CFBundleIdentifier`, also the input source's id.
  pub id: String,
}

impl Bundle {
  /// The bundle at `path` with its [check]ed Info.plist.
  pub fn new(path: &Path, plist: &Plist) -> Result<Self, String> {
    path.file_name().ok_or_else(|| format!("{} has no name", path.display()))?;
    let id = text(plist, "CFBundleIdentifier").ok_or("no CFBundleIdentifier")?;
    Ok(Self { path: path.to_path_buf(), id: id.to_string() })
  }

  /// Its folder's name, `Example Input.app`, which its installed copy keeps.
  pub fn dir_name(&self) -> &std::ffi::OsStr {
    self.path.file_name().unwrap_or_default()
  }

  /// Whether the bundle at `other` has the same files, by their paths, sizes and times (the copy
  /// keeps the times); `None` when there is none.
  pub fn same_as(&self, other: &Path) -> Option<bool> {
    let theirs = listing(other).ok()?;
    Some(listing(&self.path).is_ok_and(|ours| ours == theirs))
  }
}

/// A file of a bundle as [Bundle::same_as] compares it: a symlink by its target.
#[derive(Debug, PartialEq, Eq)]
enum Entry {
  File { len: u64, modified: Option<std::time::SystemTime> },
  Link(PathBuf),
}

/// Every file under `root` by its path in it; dirs only by what they hold.
fn listing(root: &Path) -> io::Result<BTreeMap<PathBuf, Entry>> {
  let mut out = BTreeMap::new();
  let mut dirs = vec![root.to_path_buf()];
  while let Some(dir) = dirs.pop() {
    for e in fs::read_dir(&dir)? {
      let e = e?;
      let (path, kind) = (e.path(), e.file_type()?);
      let rel = path.strip_prefix(root).unwrap_or(&path).to_path_buf();
      if kind.is_dir() {
        dirs.push(path);
      } else if kind.is_symlink() {
        out.insert(rel, Entry::Link(fs::read_link(&path)?));
      } else {
        let meta = e.metadata()?;
        out.insert(rel, Entry::File { len: meta.len(), modified: meta.modified().ok() });
      }
    }
  }

  Ok(out)
}

/// Copies the bundle `from` to `to` over what is there: into a hidden folder beside `to` first,
/// then renamed into place, the old one renamed away and deleted after. The files keep their
/// times and modes; the download's quarantine mark is dropped (macOS would ask the person before
/// starting the input method otherwise).
pub(crate) fn copy(from: &Path, to: &Path) -> io::Result<()> {
  let parent = to.parent().ok_or_else(|| io::Error::other("no parent folder"))?;
  let name = to.file_name().ok_or_else(|| io::Error::other("no name"))?.to_string_lossy();
  fs::create_dir_all(parent)?;
  let fresh = parent.join(format!(".{name}.new"));
  let old = parent.join(format!(".{name}.old"));
  for leftover in [&fresh, &old] {
    if leftover.exists() {
      fs::remove_dir_all(leftover)?;
    }
  }

  copy_tree(from, &fresh)?;
  let had = fs::symlink_metadata(to).is_ok();
  if had {
    fs::rename(to, &old)?;
  }

  if let Err(e) = fs::rename(&fresh, to) {
    // The old one back in place: an install that failed leaves the one that worked.
    if had {
      let _ = fs::rename(&old, to);
    }

    let _ = fs::remove_dir_all(&fresh);
    return Err(e);
  }

  let _ = fs::remove_dir_all(&old);
  Ok(())
}

fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
  fs::create_dir(to)?;
  for e in fs::read_dir(from)? {
    let e = e?;
    let (src, dst, kind) = (e.path(), to.join(e.file_name()), e.file_type()?);
    if kind.is_dir() {
      copy_tree(&src, &dst)?;
    } else if kind.is_symlink() {
      symlink(&fs::read_link(&src)?, &dst)?;
    } else {
      fs::copy(&src, &dst)?;
      let modified = e.metadata()?.modified()?;
      fs::File::options().write(true).open(&dst)?.set_modified(modified)?;
      platform::input_method::unquarantine(&dst);
    }
  }

  Ok(())
}

#[cfg(unix)]
fn symlink(target: &Path, at: &Path) -> io::Result<()> {
  std::os::unix::fs::symlink(target, at)
}

#[cfg(not(unix))]
fn symlink(_target: &Path, _at: &Path) -> io::Result<()> {
  Err(io::Error::other("a symlink in an input method bundle"))
}

fn text<'a>(plist: &'a Plist, key: &str) -> Option<&'a str> {
  match plist.get(key) {
    Some(Value::Text(s)) => Some(s),
    _ => None,
  }
}

/// Why an Info.plist is not an input method nimbo runs: the first key [info_plist] writes that
/// it lacks or has otherwise.
pub(crate) fn check(plist: &Plist) -> Result<(), String> {
  let id = text(plist, "CFBundleIdentifier").ok_or("no CFBundleIdentifier")?;
  if !id.contains(".inputmethod.") {
    return Err(format!("CFBundleIdentifier {id} has no .inputmethod. in it"));
  }

  text(plist, "CFBundleExecutable").ok_or("no CFBundleExecutable")?;
  let connection = format!("{id}_Connection");
  let texts = [
    ("TISInputSourceID", id),
    ("InputMethodType", "palette"),
    ("InputMethodServerControllerClass", CONTROLLER),
    ("InputMethodConnectionName", &connection),
  ];
  for (key, want) in texts {
    if text(plist, key) != Some(want) {
      return Err(format!("{key} is not {want}"));
    }
  }

  for key in ["ComponentInvisibleInSystemUI", "LSBackgroundOnly"] {
    if plist.get(key) != Some(&Value::Flag(true)) {
      return Err(format!("{key} is not true"));
    }
  }

  Ok(())
}

/// The Info.plist of an input method bundle that runs [super::serve], as XML: `id` its bundle id,
/// with `.inputmethod.` in it (`com.example.inputmethod.example`); `name` the one the consent
/// sheet shows; `executable` the binary's name in `Contents/MacOS`; `version` the app's.
pub fn info_plist(id: &str, name: &str, executable: &str, version: &str) -> String {
  let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
  let (id, name, executable, version) = (esc(id), esc(name), esc(executable), esc(version));
  let texts = [
    ("CFBundleDevelopmentRegion", "en"),
    ("CFBundleExecutable", &executable),
    ("CFBundleIdentifier", &id),
    ("CFBundleInfoDictionaryVersion", "6.0"),
    ("CFBundleName", &name),
    ("CFBundlePackageType", "APPL"),
    ("CFBundleShortVersionString", &version),
    ("CFBundleVersion", &version),
    ("InputMethodConnectionName", &format!("{id}_Connection")),
    ("InputMethodServerControllerClass", CONTROLLER),
    ("InputMethodType", "palette"),
    ("LSMinimumSystemVersion", "11.0"),
    ("NSPrincipalClass", "NSApplication"),
    ("TISInputSourceID", &id),
    ("TISIntendedLanguage", "en"),
  ];
  let mut keys: String =
    texts.iter().map(|(k, v)| format!("  <key>{k}</key><string>{v}</string>\n")).collect();
  for k in ["ComponentInvisibleInSystemUI", "LSBackgroundOnly"] {
    keys += &format!("  <key>{k}</key><true/>\n");
  }

  format!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST \
     1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist \
     version=\"1.0\">\n<dict>\n{keys}</dict>\n</plist>\n"
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The keys of an XML plist as [info_plist] writes it: a key, then a string or a flag.
  fn parse(xml: &str) -> Plist {
    let mut out = Plist::new();
    for line in xml.lines() {
      let Some(rest) = line.trim().strip_prefix("<key>") else { continue };
      let (key, value) = rest.split_once("</key>").unwrap();
      let value = match value {
        "<true/>" => Value::Flag(true),
        "<false/>" => Value::Flag(false),
        v => v
          .strip_prefix("<string>")
          .and_then(|v| v.strip_suffix("</string>"))
          .map_or(Value::Other, |v| {
            Value::Text(v.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"))
          }),
      };
      out.insert(key.to_string(), value);
    }

    out
  }

  #[test]
  fn the_written_plist_passes_the_check() {
    let xml = info_plist("com.example.inputmethod.x", "X & Y <Input>", "x-input", "1.2.3");
    let plist = parse(&xml);
    assert_eq!(check(&plist), Ok(()));
    assert_eq!(text(&plist, "CFBundleName"), Some("X & Y <Input>"));
    assert_eq!(
      text(&plist, "InputMethodConnectionName"),
      Some("com.example.inputmethod.x_Connection")
    );
    assert_eq!(text(&plist, "CFBundleVersion"), Some("1.2.3"));
  }

  #[test]
  fn the_check_names_the_wrong_key() {
    let good = parse(&info_plist("com.example.inputmethod.x", "X", "x", "1"));
    let with = |key: &str, value: Option<Value>| {
      let mut p = good.clone();
      match value {
        Some(v) => p.insert(key.into(), v),
        None => p.remove(key),
      };
      check(&p).unwrap_err()
    };
    let flag = |b| Some(Value::Flag(b));
    let s = |v: &str| Some(Value::Text(v.into()));
    assert!(with("CFBundleIdentifier", s("com.example.x")).contains(".inputmethod."));
    assert!(
      with("TISInputSourceID", s("com.example.inputmethod.y")).starts_with("TISInputSourceID")
    );
    assert!(with("InputMethodType", None).starts_with("InputMethodType"));
    assert!(with("InputMethodServerControllerClass", s("Mine")).contains(CONTROLLER));
    assert!(with("InputMethodConnectionName", s("x_Connection")).starts_with("InputMethodConn"));
    assert!(with("ComponentInvisibleInSystemUI", flag(false)).starts_with("ComponentInvisible"));
    assert!(with("LSBackgroundOnly", s("1")).starts_with("LSBackgroundOnly"));
    assert!(with("CFBundleExecutable", None).contains("CFBundleExecutable"));
  }

  fn bundle_in(dir: &Path, exe: &[u8]) -> Bundle {
    let path = dir.join("X Input.app");
    fs::create_dir_all(path.join("Contents/MacOS")).unwrap();
    fs::write(path.join("Contents/Info.plist"), "plist").unwrap();
    fs::write(path.join("Contents/MacOS/x"), exe).unwrap();
    Bundle { path, id: "com.example.inputmethod.x".into() }
  }

  #[test]
  fn a_copy_is_the_same_until_the_app_changes() {
    let tmp = crate::paths::temp_dir().join(format!("nimbo-im-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let ours = bundle_in(&tmp.join("app"), b"one");
    let installed = tmp.join("Input Methods/X Input.app");
    assert_eq!(ours.same_as(&installed), None, "not there");

    copy(&ours.path, &installed).unwrap();
    assert_eq!(ours.same_as(&installed), Some(true));
    assert_eq!(fs::read(installed.join("Contents/MacOS/x")).unwrap(), b"one");

    // A new build of the app: another size; then a file more.
    fs::write(ours.path.join("Contents/MacOS/x"), b"three").unwrap();
    assert_eq!(ours.same_as(&installed), Some(false));
    copy(&ours.path, &installed).unwrap();
    assert_eq!(ours.same_as(&installed), Some(true));
    fs::write(ours.path.join("Contents/extra"), b"").unwrap();
    assert_eq!(ours.same_as(&installed), Some(false));

    // A copy cut short before leaves its folder behind: the next one starts clean.
    fs::create_dir_all(tmp.join("Input Methods/.X Input.app.new/junk")).unwrap();
    copy(&ours.path, &installed).unwrap();
    assert_eq!(ours.same_as(&installed), Some(true));
    let names: Vec<_> =
      fs::read_dir(tmp.join("Input Methods")).unwrap().flatten().map(|e| e.file_name()).collect();
    assert_eq!(names, ["X Input.app"], "nothing left beside it");
    fs::remove_dir_all(&tmp).unwrap();
  }
}
