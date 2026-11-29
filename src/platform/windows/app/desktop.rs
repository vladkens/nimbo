// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What the app opens ([crate::desktop]) on Windows, under HKCU `Software\Classes`: the ProgID
//! `<id>` that runs `"<exe>" --open "%1"` (its name, icon and command), named in each document
//! extension's `OpenWithProgids`, and each URL scheme's key (`URL Protocol`) that runs the same.
//! The ProgID's `NimboOpens` value lists them (`.md;myapp`), so a later install or the uninstall
//! removes those no longer wanted; Explorer hears of a change (`SHChangeNotify`). There is no
//! launcher entry: the executable carries the name and icon.

use std::ptr::null;

use windows_sys::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows_sys::Win32::System::Registry::{
  HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

use super::super::wide;
use super::autostart::value;
use crate::AppInfo;
use crate::desktop::Launcher;
use crate::open::OPEN_ARG;

const CLASSES: &str = r"Software\Classes";
/// The ProgID's list of what it registered.
const RECORD: &str = "NimboOpens";

/// A value under `Software\Classes`: its key, its name (empty for the key's default), its data.
type Value = (String, String, String);

pub fn install(app: &AppInfo, l: &Launcher) -> Result<bool, String> {
  let (wanted, old) = (opens(l), recorded(app));
  if wanted.is_empty() && old.is_empty() {
    return Ok(false);
  }

  let exe = std::env::current_exe().map_err(|e| format!("the executable's path: {e}"))?;
  // Those no longer wanted go first: a scheme moved between lists is written again after.
  let gone: Vec<&String> = old.iter().filter(|o| !wanted.contains(o)).collect();
  let mut wrote = !gone.is_empty();
  for o in gone {
    unregister(app, o)?;
  }

  if wanted.is_empty() {
    delete_tree(app.id)?;
  }

  for (key, name, data) in values(app, &wanted, &exe.to_string_lossy()) {
    let key = format!(r"{CLASSES}\{key}");
    if string(&key, &name).is_some_and(|d| d == data) {
      continue;
    }

    set(&key, &name, &data)?;
    wrote = true;
  }

  if wrote {
    notify();
  }

  Ok(wrote)
}

pub fn uninstall(app: &AppInfo) -> Result<(), String> {
  let old = recorded(app);
  for o in &old {
    unregister(app, o)?;
  }

  delete_tree(app.id)?;
  if !old.is_empty() {
    notify();
  }

  Ok(())
}

/// What `l` opens as the record lists it, sorted: each extension with its dot, each scheme,
/// in lowercase as Windows matches them.
fn opens(l: &Launcher) -> Vec<String> {
  let types = l.get_document_types().iter().flat_map(|t| t.extensions());
  let exts = types.map(|e| format!(".{}", e.trim_start_matches('.').to_lowercase()));
  let schemes = l.get_url_schemes().iter().map(|s| s.to_lowercase());
  let mut opens: Vec<String> = exts.chain(schemes).filter(|o| o.len() > 1).collect();
  opens.sort();
  opens.dedup();
  opens
}

/// The values that register `opens` for the executable `exe`; none for nothing.
fn values(app: &AppInfo, opens: &[String], exe: &str) -> Vec<Value> {
  if opens.is_empty() {
    return Vec::new();
  }

  let (id, name) = (app.id, app.name);
  let command = format!("\"{exe}\" {OPEN_ARG} \"%1\"");
  let icon = format!("\"{exe}\",0");
  let v = |key: String, name: &str, data: &str| (key, name.to_owned(), data.to_owned());
  let mut out = vec![
    v(id.into(), "", name),
    v(id.into(), RECORD, &opens.join(";")),
    v(format!(r"{id}\Application"), "ApplicationName", name),
    v(format!(r"{id}\DefaultIcon"), "", &icon),
    v(format!(r"{id}\shell\open\command"), "", &command),
  ];
  for o in opens {
    match o.starts_with('.') {
      true => out.push(v(format!(r"{o}\OpenWithProgids"), id, "")),
      false => out.extend([
        v(o.clone(), "", &format!("URL:{name}")),
        v(o.clone(), "URL Protocol", ""),
        v(format!(r"{o}\DefaultIcon"), "", &icon),
        v(format!(r"{o}\shell\open\command"), "", &command),
      ]),
    }
  }

  out
}

/// What the ProgID's record lists: the last install's.
fn recorded(app: &AppInfo) -> Vec<String> {
  let record = string(&format!(r"{CLASSES}\{}", app.id), RECORD).unwrap_or_default();
  record.split(';').filter(|o| !o.is_empty()).map(String::from).collect()
}

/// An extension's mention of the ProgID, or a scheme's key; gone already is fine.
fn unregister(app: &AppInfo, o: &str) -> Result<(), String> {
  if !o.starts_with('.') {
    return delete_tree(o);
  }

  let (key, name) = (wide(&format!(r"{CLASSES}\{o}\OpenWithProgids")), wide(app.id));
  // SAFETY: NUL-terminated strings.
  let err = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
  checked(err, o)
}

/// The key `Software\Classes\<key>` with all under it; gone already is fine.
fn delete_tree(key: &str) -> Result<(), String> {
  let path = wide(&format!(r"{CLASSES}\{key}"));
  // SAFETY: a NUL-terminated string.
  checked(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, path.as_ptr()) }, key)
}

fn checked(err: u32, what: &str) -> Result<(), String> {
  match err {
    0 | ERROR_FILE_NOT_FOUND => Ok(()),
    e => Err(format!(r"Software\Classes\{what}: error {e}")),
  }
}

/// The string value `name` under HKCU `key`; `None` when missing.
fn string(key: &str, name: &str) -> Option<String> {
  let bytes = value(key, name, RRF_RT_REG_SZ)?;
  let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
  Some(String::from_utf16_lossy(&units).trim_end_matches('\0').to_owned())
}

fn set(key: &str, name: &str, data: &str) -> Result<(), String> {
  let (k, n, d) = (wide(key), wide(name), wide(data));
  let bytes = (d.len() * 2) as u32;
  // SAFETY: NUL-terminated strings, the data `bytes` long with its NUL.
  let err = unsafe {
    RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), n.as_ptr(), REG_SZ, d.as_ptr().cast(), bytes)
  };
  match err {
    0 => Ok(()),
    e => Err(format!("{key}: error {e}")),
  }
}

/// Explorer reads the associations again.
fn notify() {
  // SAFETY: no items with this event.
  unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Png;
  use crate::desktop::DocumentType;

  /// The ProgID runs the exe with `--open` before the item, each extension names it, each scheme
  /// runs the same; the record lists them all.
  #[test]
  fn what_it_opens_is_registered_by_its_progid() {
    const APP: AppInfo = AppInfo::new("com.example.app", "Example");
    let types = [DocumentType::new("text/markdown", &["md", ".MD", "markdown"])];
    let l = Launcher::new(Png::new(&[])).document_types(&types).url_schemes(&["MyApp"]);
    let opens = opens(&l);
    assert_eq!(opens, [".markdown", ".md", "myapp"]);

    let got = values(&APP, &opens, r"C:\Apps\Ex ample.exe");
    let has = |k: &str, n: &str, d: &str| got.contains(&(k.into(), n.into(), d.into()));
    let command = r#""C:\Apps\Ex ample.exe" --open "%1""#;
    assert!(has(r"com.example.app\shell\open\command", "", command));
    assert!(has("com.example.app", RECORD, ".markdown;.md;myapp"));
    assert!(has(r".md\OpenWithProgids", "com.example.app", ""));
    assert!(has("myapp", "URL Protocol", "") && has("myapp", "", "URL:Example"));
    assert!(has(r"myapp\shell\open\command", "", command));
    assert!(values(&APP, &[], "app.exe").is_empty());
  }
}
