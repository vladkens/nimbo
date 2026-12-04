// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The OS the app runs on, its name and version, as an About pane or a bug report shows them
//! (SwiftUI's `ProcessInfo.operatingSystemVersion`, Tauri's os plugin), read once, from any
//! thread:
//!
//! | | [name] | [version] | [pretty_name] |
//! |---|---|---|---|
//! | macOS | `macOS` | `NSProcessInfo`'s, as `sw_vers` writes it: `27.0`, `27.0.1` | `macOS 27.0 (25A354)`, the build from `kern.osversion` |
//! | Windows | `Windows` | `RtlGetVersion`'s: `10.0.26100` | `Windows 11 24H2 (26100.2033)`, as `winver` names it, from the registry |
//! | Linux | `os-release`'s `NAME`: `Ubuntu` | `VERSION_ID`: `26.04`, none on a rolling one | `PRETTY_NAME`: `Ubuntu 26.04 LTS` |
//!
//! ```no_run
//! let os = format!("{} on {}", nimbo::os::pretty_name(), std::env::consts::ARCH);
//! ```

use std::sync::OnceLock;

use crate::platform::{self, OsVersion};

/// What the platform said, once.
fn read() -> &'static OsVersion {
  static OS: OnceLock<OsVersion> = OnceLock::new();
  OS.get_or_init(platform::os_version)
}

/// The OS's name: `macOS`, `Windows`, the distribution's on Linux (`Ubuntu`, `Fedora Linux`).
pub fn name() -> &'static str {
  &read().name
}

/// Its version as the OS writes it: `27.0.1`, `10.0.26100`, `26.04`; `None` where it has none (a
/// rolling distribution, Arch).
pub fn version() -> Option<&'static str> {
  read().version.as_deref()
}

/// Its name and version as the user reads them, with the build where the OS shows one:
/// `macOS 27.0 (25A354)`, `Windows 11 24H2 (26100.2033)`, `Ubuntu 26.04 LTS`.
pub fn pretty_name() -> &'static str {
  &read().pretty
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Read once: the same strings every time, a name and a pretty name to show.
  #[test]
  fn named_once() {
    assert!(!name().is_empty() && !pretty_name().is_empty());
    assert!(std::ptr::eq(name(), name()));
    assert!(version().is_none_or(|v| !v.is_empty()));
  }
}
