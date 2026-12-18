// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app as the OS knows it: its id, name and version, what its About window thanks, and where
//! it shows besides its windows; what the services (files, launch at login, the launcher entry)
//! name it by.

use crate::locale::Localized;

/// The app as the OS knows it:
/// `AppInfo::new("com.example.app", "App").version(env!("CARGO_PKG_VERSION"))`.
#[derive(Clone, Copy, Debug)]
pub struct AppInfo {
  pub(crate) id: &'static str,
  pub(crate) name: &'static str,
  pub(crate) version: Option<&'static str>,
  pub(crate) credits: &'static [Credit],
  pub(crate) presence: Presence,
}

impl AppInfo {
  /// A [Presence::Regular] app with no version and no credits.
  pub const fn new(id: &'static str, name: &'static str) -> Self {
    Self { id, name, version: None, credits: &[], presence: Presence::Regular }
  }

  /// Its version as the user reads it (`1.4.2`), for an About pane or a bug report: its crate's,
  /// `env!("CARGO_PKG_VERSION")`. Given by the app, not read from a macOS bundle's
  /// `CFBundleShortVersionString`, it is the same on every OS, in `cargo run` and in tests.
  pub const fn version(self, version: &'static str) -> Self {
    Self { version: Some(version), ..self }
  }

  /// What the About window (the app menu's About, Help's on Windows and Linux,
  /// [crate::Main::show_about]) thanks under the version: a few short paragraphs, as polished Mac
  /// apps credit what they are made with.
  pub const fn credits(self, credits: &'static [Credit]) -> Self {
    Self { credits, ..self }
  }

  pub const fn presence(self, presence: Presence) -> Self {
    Self { presence, ..self }
  }

  /// Reverse DNS, such as `com.example.app`: its files ([crate::paths]), its launch at login
  /// ([crate::autostart]), its tray item on Linux.
  pub const fn id(&self) -> &'static str {
    self.id
  }

  /// What the user reads: the app menu's "Quit {name}", the login item.
  pub const fn name(&self) -> &'static str {
    self.name
  }

  /// The version [AppInfo::version] gave, `None` without one.
  pub const fn get_version(&self) -> Option<&'static str> {
    self.version
  }

  /// The credits [AppInfo::credits] gave, none without them.
  pub const fn get_credits(&self) -> &'static [Credit] {
    self.credits
  }

  pub const fn get_presence(&self) -> Presence {
    self.presence
  }
}

/// A paragraph of About's credits ([AppInfo::credits]), translated as About opens, its names
/// linking to their pages on macOS wherever the translation puts them (Windows and Linux show the
/// text alone): `Credit::new(t!("Drawn with nimbo."), &[("nimbo", "https://…")])`.
#[derive(Clone, Copy, Debug)]
pub struct Credit {
  pub text: Localized,
  /// A name as the text has it in every language, and its page.
  pub links: &'static [(&'static str, &'static str)],
}

impl Credit {
  pub const fn new(text: Localized, links: &'static [(&'static str, &'static str)]) -> Self {
    Self { text, links }
  }
}

/// Where the app shows besides its windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Presence {
  /// In the Dock and in ⌘Tab, as most apps.
  #[default]
  Regular,
  /// A menu-bar or tray app: no Dock icon, except while one of its windows is shown (macOS: the
  /// accessory activation policy, regular while a window is open). Windows and Linux have no
  /// Dock: the taskbar shows the windows only, so both are the same there.
  Accessory,
}
