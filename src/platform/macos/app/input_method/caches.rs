// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The input sources each sandboxed app keeps for itself, dropped where they don't name the input
//! method. HIToolbox caches the list in two files, one pair for all the apps without a sandbox
//! and one per sandboxed app, System Settings' Keyboard pane included; registering an input method
//! renews the first alone. With a stale pair the pane shows no consent sheet and the app opens no
//! session with the input method, also after a restart. With none, the app writes a new one when
//! it starts; one that had the focus with the stale one never opens a session, whatever it reads
//! later ([reopen]).

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;
use std::{fs, io};

use objc2_app_kit::NSWorkspace;

/// The pair: a header and the list itself, which names each input source by its id.
const HEADER: &str = "com.apple.IntlDataCache.le";
const LIST: &str = "com.apple.IntlDataCache.le.kbdx";

/// The apps whose pair went, or that ran when a deleted input method came back, by bundle id, and
/// when.
static DROPPED: Mutex<Vec<(String, SystemTime)>> = Mutex::new(Vec::new());

/// Drops every app's pair that doesn't name input method `id`.
pub fn drop_stale(id: &str) {
  let Some(root) = super::user_dir(super::USER_CACHE_DIR) else { return };
  match stale(&root, id) {
    Ok(apps) => {
      for app in apps {
        let dir = root.join(&app);
        // The list first: a header alone is no cache.
        let gone = remove(&dir.join(LIST)).and_then(|()| remove(&dir.join(HEADER)));
        match gone {
          Ok(()) => dropped().push((app, SystemTime::now())),
          Err(e) => eprintln!("nimbo: the input sources of {app}: {e}"),
        }
      }
    }
    Err(e) => eprintln!("nimbo: {}: {e}", root.display()),
  }
}

/// The frontmost app's name when, having no session, it takes no text until it is reopened: it was
/// in [DROPPED] while running, and none of its sessions came since. Known only to this process.
pub fn reopen() -> Option<String> {
  if dropped().is_empty() {
    return None;
  }

  let app = NSWorkspace::sharedWorkspace().frontmostApplication()?;
  let id = app.bundleIdentifier()?.to_string();
  let at = dropped().iter().rev().find(|(app, _)| *app == id)?.1;
  let at = at.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs_f64();
  if app.launchDate()?.timeIntervalSince1970() > at {
    return None;
  }

  app.localizedName().map(|n| n.to_string())
}

/// The input method was gone and is back: an app that had a session with the old copy opens none
/// with the new one either, whatever its pair says.
pub fn replaced() {
  let now = SystemTime::now();
  let apps = NSWorkspace::sharedWorkspace().runningApplications();
  let ids = apps.iter().filter_map(|app| app.bundleIdentifier());
  dropped().extend(ids.map(|id| (id.to_string(), now)));
}

/// App `id` has a session with the input method: no need to reopen it.
pub fn connected(id: &str) {
  dropped().retain(|(app, _)| app != id);
}

fn dropped() -> MutexGuard<'static, Vec<(String, SystemTime)>> {
  DROPPED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The folders right under `root` with a list that doesn't name `id`; not `root`'s own pair, which
/// macOS renews, and nothing through a symlink.
fn stale(root: &Path, id: &str) -> io::Result<Vec<String>> {
  let mut out = Vec::new();
  for dir in fs::read_dir(root)?.flatten() {
    let list = dir.path().join(LIST);
    let plain = dir.file_type().is_ok_and(|t| t.is_dir())
      && fs::symlink_metadata(&list).is_ok_and(|m| m.is_file());
    if !plain {
      continue;
    }

    if let (Ok(name), Ok(list)) = (dir.file_name().into_string(), fs::read(&list))
      && !names(&list, id)
    {
      out.push(name);
    }
  }

  Ok(out)
}

/// Whether a list holds `id` whole: as a C string, so not as another id's start.
fn names(list: &[u8], id: &str) -> bool {
  let id = [id.as_bytes(), b"\0"].concat();
  list.windows(id.len()).any(|w| w == id)
}

/// Removes a file or a symlink itself; one that isn't there is gone already.
fn remove(path: &Path) -> io::Result<()> {
  match fs::remove_file(path) {
    Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
    _ => Ok(()),
  }
}

#[cfg(test)]
mod tests {
  use std::os::unix::fs::symlink;

  use super::*;

  #[test]
  fn only_the_apps_whose_list_lacks_the_input_method_are_stale() {
    let root = std::env::temp_dir().join(format!("nimbo-im-caches-{}", std::process::id()));
    let put = |dir: &str, list: &[u8]| {
      fs::create_dir_all(root.join(dir)).unwrap();
      fs::write(root.join(dir).join(LIST), list).unwrap();
    };
    put("", b"none");
    put("com.example.stale", b"\0\0com.example.other\0\0");
    put("com.example.fresh", b"\0\"com.example.im\0\0/Input Methods/Im.app\0");
    // Another id begins with this one.
    put("com.example.longer", b"\0com.example.im-dev\0");
    put("com.example.deeper/inner", b"none");
    fs::create_dir_all(root.join("com.example.none")).unwrap();

    symlink(root.join("com.example.stale"), root.join("com.example.linked")).unwrap();
    fs::create_dir_all(root.join("com.example.linked-list")).unwrap();
    let list = root.join("com.example.stale").join(LIST);
    symlink(&list, root.join("com.example.linked-list").join(LIST)).unwrap();

    let mut found = stale(&root, "com.example.im").unwrap();
    found.sort();
    fs::remove_dir_all(&root).unwrap();
    assert_eq!(found, ["com.example.longer", "com.example.stale"]);
  }
}
