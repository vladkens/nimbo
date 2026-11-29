// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The launcher entry on Linux ([crate::desktop]): under `$XDG_DATA_HOME` (`~/.local/share`), for
//! the executable the autostart entry runs too; once it changed, the databases of what opens what
//! are updated.

use std::path::Path;
use std::process::{Command, Stdio};

use crate::desktop::{Launcher, install_in, packaged, uninstall_in, unlist};
use crate::{AppInfo, paths};

pub fn install(app: &AppInfo, launcher: &Launcher) -> Result<bool, String> {
  // Both resolved: the running exe is, and the home may be a link (/home to /var/home).
  let real = |p: std::path::PathBuf| std::fs::canonicalize(&p).unwrap_or(p);
  let exe = real(super::autostart::exe()?);
  let home = std::env::var_os("HOME").map(|h| real(h.into()));
  let data = paths::data_dir("");
  // An entry of its own from an earlier run (the AppImage) would hide the package's. An AppImage
  // is never a package, wherever it is.
  if std::env::var_os("APPIMAGE").is_none() && packaged(&exe, home.as_deref()) {
    return unlist(&data, app).map(|()| false);
  }

  let wrote = install_in(&data, app, launcher, &exe.to_string_lossy())?;
  if wrote {
    update(&data);
  }

  Ok(wrote)
}

pub fn uninstall(app: &AppInfo) -> Result<(), String> {
  let data = paths::data_dir("");
  uninstall_in(&data, app)?;
  update(&data);
  Ok(())
}

/// The shared MIME database (from the types' globs) and the launchers' cache of the types they
/// open, under the data folder `data`, as a package's install updates them, before the app goes
/// on (a launch it starts finds them): up to a second, only when an entry changed. Each tool is
/// the desktop's own (shared-mime-info, desktop-file-utils); one missing is skipped, as GLib then
/// reads the entries themselves.
fn update(data: &Path) {
  let run = |tool: &str, dir: &Path| {
    _ = Command::new(tool).arg(dir).stdout(Stdio::null()).stderr(Stdio::null()).status();
  };
  let mime = data.join("mime");
  if mime.join("packages").is_dir() {
    run("update-mime-database", &mime);
  }

  run("update-desktop-database", &data.join("applications"));
}
