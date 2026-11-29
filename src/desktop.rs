// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app's entry in the desktop's launcher on Linux, as a package writes it at install: what
//! the dock, the window's icon on Wayland and the portals' dialogs find the app by; and on
//! Windows and Linux what it opens ([Launcher::document_types], [Launcher::url_schemes]), which
//! the OS starts it with ([crate::Main::on_open]). An app that ships without a package (an
//! AppImage, a bare binary) calls [install] at start.
//!
//! | | what [install] writes |
//! |---|---|
//! | macOS | nothing: the app bundle carries its name and icon, and its `Info.plist` what it opens (below) |
//! | Windows | what it opens, under `HKCU\Software\Classes`: the ProgID `<id>` that runs `"<exe>" --open "%1"`, named in each extension's `OpenWithProgids` ("Open With"), and each scheme's key (`URL Protocol`) that runs the same; nothing more, the exe carries its name and icon |
//! | Linux | `$XDG_DATA_HOME/applications/<id>.desktop` (`~/.local/share` without it) and its icon, `$XDG_DATA_HOME/icons/hicolor/<side>x<side>/apps/<id>.png`; with what it opens, `MimeType=` (the types, `x-scheme-handler/<scheme>`), `Exec=<exe> --open %U`, and the types' extensions in `$XDG_DATA_HOME/mime/packages/<id>.xml` |
//!
//! A document type or a scheme no other app claims opens the app on a double click or a link;
//! one the OS has a default for (a `.txt`) shows it in "Open With", and the user makes it the
//! default there. On macOS the bundle's `Info.plist` declares them, which the packager writes:
//! `CFBundleDocumentTypes`, an entry per type with `CFBundleTypeName`, `CFBundleTypeRole`
//! (`Viewer` or `Editor`), `LSItemContentTypes` (its UTIs, `public.plain-text`) or
//! `CFBundleTypeExtensions`, and a type of the app's own in `UTExportedTypeDeclarations`;
//! `CFBundleURLTypes`, an entry with `CFBundleURLName` (the app's id) and `CFBundleURLSchemes`.
//! LaunchServices reads it when the app lands in a folder or first runs.
//!
//! The tray's icons go in `$XDG_DATA_HOME/icons` ([crate::tray]); [uninstall] removes them too.
//!
//! The entry runs `$APPIMAGE` when set, else the executable running now, and names the window's
//! class ([crate::AppInfo::id]) so the desktop matches the app's windows to it. Inside Flatpak
//! the package has its own: not for there.

#[cfg(any(all(test, unix), target_os = "linux"))]
use std::path::{Path, PathBuf};

use crate::platform::desktop as imp;
use crate::{AppInfo, Error, Png};
#[cfg(any(all(test, unix), target_os = "linux"))]
use crate::{autostart, platform, png};

/// A kind of file the app opens, as an Info.plist's `CFBundleDocumentTypes` entry on macOS: its
/// MIME type (Linux) and file name extensions, without the dot (Windows; Linux for a type of the
/// app's own): `DocumentType::new("text/markdown", &["md", "markdown"])`.
#[derive(Clone, Copy, Debug)]
pub struct DocumentType<'a> {
  pub(crate) mime_type: &'a str,
  pub(crate) extensions: &'a [&'a str],
}

impl<'a> DocumentType<'a> {
  pub const fn new(mime_type: &'a str, extensions: &'a [&'a str]) -> Self {
    Self { mime_type, extensions }
  }

  pub const fn mime_type(&self) -> &'a str {
    self.mime_type
  }

  pub const fn extensions(&self) -> &'a [&'a str] {
    self.extensions
  }
}

/// What the launcher shows besides the app's name, and what the app opens:
/// `Launcher::new(Png::icon(ICON)).comment("…").categories(&["Utility"])`.
#[derive(Clone, Copy)]
pub struct Launcher<'a> {
  /// A tooltip's line: what the app does.
  pub(crate) comment: &'a str,
  /// The menu's categories by the Desktop Menu spec: `Utility`, `AudioVideo`, `Development`.
  pub(crate) categories: &'a [&'a str],
  /// The app's icon, square, its side one of the icon theme's sizes (16, 22, 24, 32, 48, 64, 96,
  /// 128, 256 or 512), 256 for every size the desktop shows:
  /// `Png::icon(include_bytes!("icon.png"))`. Decoded only when [install] writes it, not on a
  /// launch that finds the entry current.
  pub(crate) icon: Png,
  /// The kinds of files it opens ([crate::Main::on_open]).
  pub(crate) document_types: &'a [DocumentType<'a>],
  /// The URL schemes whose links it opens: `myapp` for `myapp://chat/7`.
  pub(crate) url_schemes: &'a [&'a str],
}

impl<'a> Launcher<'a> {
  /// With the app's `icon`, no comment, no categories, opening nothing.
  pub const fn new(icon: Png) -> Self {
    Self { comment: "", categories: &[], icon, document_types: &[], url_schemes: &[] }
  }

  pub const fn document_types(self, document_types: &'a [DocumentType<'a>]) -> Self {
    Self { document_types, ..self }
  }

  pub const fn url_schemes(self, url_schemes: &'a [&'a str]) -> Self {
    Self { url_schemes, ..self }
  }

  pub const fn get_document_types(&self) -> &'a [DocumentType<'a>] {
    self.document_types
  }

  pub const fn get_url_schemes(&self) -> &'a [&'a str] {
    self.url_schemes
  }

  pub const fn comment(self, comment: &'a str) -> Self {
    Self { comment, ..self }
  }

  pub const fn categories(self, categories: &'a [&'a str]) -> Self {
    Self { categories, ..self }
  }

  pub const fn get_comment(&self) -> &'a str {
    self.comment
  }

  pub const fn get_categories(&self) -> &'a [&'a str] {
    self.categories
  }

  pub const fn icon(&self) -> Png {
    self.icon
  }
}

/// Writes the app's launcher entry and icon, and what it opens, where they differ from what is
/// there (first run, the AppImage moved): `true` when it wrote. Nothing for an executable outside
/// the home folder (/usr, /opt, /snap): its package brings its own entry, which one here would
/// outlive. Quiet: an error is returned, never shown.
pub fn install(app: &AppInfo, launcher: &Launcher) -> Result<bool, Error> {
  imp::install(app, launcher).map_err(Error::System)
}

/// Removes the entry, its icons and what it opens; what is missing already is fine.
pub fn uninstall(app: &AppInfo) -> Result<(), Error> {
  imp::uninstall(app).map_err(Error::System)
}

/// The executable `exe` is a package's: outside the home folder `home`, or with no home to tell.
#[cfg(any(all(test, unix), target_os = "linux"))]
pub(crate) fn packaged(exe: &Path, home: Option<&Path>) -> bool {
  !home.is_some_and(|h| h.is_absolute() && h.parent().is_some() && exe.starts_with(h))
}

/// Removes the launcher entry under the data folder `data`, if there is one; the icons stay, as
/// a running tray may use its own.
#[cfg(any(all(test, unix), target_os = "linux"))]
pub(crate) fn unlist(data: &Path, app: &AppInfo) -> Result<(), String> {
  let path = entry(data, app);
  match std::fs::remove_file(&path) {
    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", path.display())),
    _ => Ok(()),
  }
}

/// The launcher entry under the data folder `data`.
#[cfg(any(all(test, unix), target_os = "linux"))]
fn entry(data: &Path, app: &AppInfo) -> PathBuf {
  data.join(format!("applications/{}.desktop", app.id))
}

/// Dates the icon theme's folder `hicolor` now, as an icon in it changed: a cache older than it
/// is read no more (the Icon Theme spec's implementation notes), and a size folder that was
/// there keeps the theme's date.
#[cfg(any(all(test, unix), target_os = "linux"))]
fn date(hicolor: &Path) -> std::io::Result<()> {
  std::fs::File::open(hicolor)?.set_modified(std::time::SystemTime::now())
}

/// [install] under the data folder `data`, for the executable `exe`. The entry names the icon
/// file's hash: an entry the same, with an icon there, finds the icon current undecoded.
#[cfg(any(all(test, unix), target_os = "linux"))]
pub(crate) fn install_in(
  data: &Path,
  app: &AppInfo,
  l: &Launcher,
  exe: &str,
) -> Result<bool, String> {
  /// The document types' extensions as the shared MIME database's globs (its spec's package
  /// format), so a file of a type of the app's own has it; `None` with none.
  fn globs_xml(l: &Launcher) -> Option<Vec<u8>> {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('"', "&quot;");
    let types = l.get_document_types().iter().filter(|t| !t.extensions().is_empty());
    let types: String = types
      .map(|t| {
        let globs =
          t.extensions().iter().map(|e| format!("    <glob pattern=\"*.{}\"/>\n", esc(e)));
        format!(
          "  <mime-type type=\"{}\">\n{}  </mime-type>\n",
          esc(t.mime_type()),
          globs.collect::<String>()
        )
      })
      .collect();
    let ns = "http://www.freedesktop.org/standards/shared-mime-info";
    let xml = format!(
      "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<mime-info xmlns=\"{ns}\">\n{types}</mime-info>\n"
    );
    (!types.is_empty()).then(|| xml.into_bytes())
  }

  use std::hash::{Hash, Hasher};
  let mut hash = std::hash::DefaultHasher::new();
  l.icon().hash(&mut hash);
  let (stamp, id) = (format!("{:016x}", hash.finish()), app.id);
  let categories: String = l.get_categories().iter().map(|c| format!("{c};")).collect();
  let types = l.get_document_types().iter().map(|t| t.mime_type());
  let schemes = l.get_url_schemes().iter().map(|s| format!("x-scheme-handler/{s}"));
  let mime: String = types.map(String::from).chain(schemes).map(|m| format!("{m};")).collect();
  // What it opens comes after `--open`, as URIs: a scheme's links and files alike.
  let args = if mime.is_empty() { "" } else { "--open %U" };
  // Startup notification: GLib hands a launch its activation token, which a second launch sends
  // to the instance ([crate::instance]) for its window to come to the front.
  let mut keys = vec![
    ("Comment", l.get_comment()),
    ("Categories", &categories),
    ("StartupWMClass", id),
    ("StartupNotify", "true"),
    ("X-Nimbo-Icon", &stamp),
  ];
  if !mime.is_empty() {
    keys.push(("MimeType", &mime));
  }

  let entry_text = autostart::desktop_entry(app, exe, args, &keys).into_bytes();
  let (globs_path, globs) = (data.join(format!("mime/packages/{id}.xml")), globs_xml(l));
  let hicolor = data.join("icons/hicolor");
  let icon_in = |d: std::fs::DirEntry| d.path().join(format!("apps/{id}.png")).exists();
  if std::fs::read(entry(data, app)).is_ok_and(|b| b == entry_text)
    && std::fs::read_dir(&hicolor).into_iter().flatten().flatten().any(icon_in)
    && std::fs::read(&globs_path).ok() == globs
  {
    return Ok(false);
  }

  // The icon sides the hicolor theme looks under.
  const SIDES: [u32; 10] = [16, 22, 24, 32, 48, 64, 96, 128, 256, 512];
  let (side, h, px) = l.icon().rgba();
  if side != h || !SIDES.contains(&side) {
    return Err(format!("a {side} × {h} icon: square, its side one of {SIDES:?}"));
  }

  let icon = hicolor.join(format!("{side}x{side}/apps/{id}.png"));
  let png = png::encode_rgba(side as usize, side as usize, px);
  // The types' globs, gone with the types.
  let mut wrote = globs.is_none() && std::fs::remove_file(&globs_path).is_ok();
  let globs = globs.map(|g| (globs_path, g));
  // The icon first: the entry, once there, finds it.
  for (path, bytes) in
    [(icon, png)].into_iter().chain(globs).chain([(entry(data, app), entry_text)])
  {
    if std::fs::read(&path).is_ok_and(|b| b == bytes) {
      continue;
    }

    platform::write::file(&path, &bytes)?;
    if path.starts_with(&hicolor) {
      date(&hicolor).map_err(|e| format!("{}: {e}", hicolor.display()))?;
    }

    wrote = true;
  }

  Ok(wrote)
}

/// [uninstall] under the data folder `data`: the entry, the icon in every size and the tray's,
/// and the types' globs.
#[cfg(any(all(test, unix), target_os = "linux"))]
pub(crate) fn uninstall_in(data: &Path, app: &AppInfo) -> Result<(), String> {
  let hicolor = data.join("icons/hicolor");
  let err = |e: std::io::Error| format!("{}: {e}", hicolor.display());
  let dirs: Vec<std::fs::DirEntry> = match std::fs::read_dir(&hicolor) {
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
    dirs => dirs.map_err(err)?.collect::<Result<_, _>>().map_err(err)?,
  };
  // The size folders; the theme's cache and index are files beside them.
  let sizes = dirs.iter().map(|d| d.path()).filter(|p| p.is_dir());
  let icons = sizes.map(|p| p.join(format!("apps/{}.png", app.id)));
  let tray = std::fs::read_dir(data.join("icons")).into_iter().flatten().flatten();
  let tray = tray.map(|e| e.path()).filter(|p| {
    p.file_name().is_some_and(|n| platform::write::is_tray_icon(&n.to_string_lossy(), app.id))
  });
  let globs = data.join(format!("mime/packages/{}.xml", app.id));
  for path in icons.chain(tray).chain([globs, entry(data, app)]) {
    match std::fs::remove_file(&path) {
      Ok(()) if path.starts_with(&hicolor) => date(&hicolor).map_err(err)?,
      Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
        return Err(format!("{}: {e}", path.display()));
      }
      _ => {}
    }
  }

  Ok(())
}

#[cfg(test)]
mod tests {
  /// A package's executable gets no entry of the app's own: anywhere outside the home folder.
  #[cfg(unix)]
  #[test]
  fn none_for_a_package() {
    use super::*;
    let home = Some(Path::new("/home/me"));
    for exe in ["/usr/bin/app", "/opt/App/app", "/snap/app/1/app", "/home/meg/app"] {
      assert!(packaged(Path::new(exe), home), "{exe}");
    }

    assert!(!packaged(Path::new("/home/me/Apps/App.AppImage"), home));
    assert!(packaged(Path::new("/home/me/app"), None));
    assert!(packaged(Path::new("/app"), Some(Path::new("/"))));

    // What an earlier run wrote goes; once gone, that's no error.
    let data = std::env::temp_dir().join(format!("nimbo-unlist-{}", std::process::id()));
    let app = AppInfo::new("com.example.unlist", "Unlist");
    std::fs::create_dir_all(data.join("applications")).unwrap();
    std::fs::write(entry(&data, &app), "").unwrap();
    assert_eq!(unlist(&data, &app), Ok(()));
    assert!(!entry(&data, &app).exists());
    assert_eq!(unlist(&data, &app), Ok(()));
    _ = std::fs::remove_dir_all(&data);
  }

  /// Unix: Windows opens no folder as a file, to date it.
  #[cfg(unix)]
  #[test]
  fn installs_once_and_again_when_moved() {
    use super::*;
    const APP: AppInfo = AppInfo::new("com.example.app", "Example");
    // A folder of its own under the system's temp one, emptied first.
    let data = std::env::temp_dir().join(format!("nimbo-desktop-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&data);
    let px: Vec<u8> = (0..16 * 16 * 4).map(|i| (i * 7) as u8).collect();
    let png = |w, h, px: &[u8]| Png::new(png::encode_rgba(w, h, px).leak());
    let l = Launcher::new(png(16, 16, &px))
      .comment("Counts\nC:\\things")
      .categories(&["Utility", "Office"]);

    assert_eq!(install_in(&data, &APP, &l, "/opt/Ex ample/app"), Ok(true));
    let text = std::fs::read_to_string(data.join("applications/com.example.app.desktop")).unwrap();
    let want = "[Desktop Entry]\nType=Application\nName=Example\nExec=\"/opt/Ex ample/app\"\n\
      Icon=com.example.app\nTerminal=false\nComment=Counts C:\\\\things\nCategories=Utility;Office;\n\
      StartupWMClass=com.example.app\nStartupNotify=true\nX-Nimbo-Icon=";
    let stamp = text.strip_prefix(want).and_then(|t| t.strip_suffix('\n')).unwrap_or_default();
    assert!(stamp.len() == 16 && stamp.bytes().all(|b| b.is_ascii_hexdigit()), "{text}");
    let icon = data.join("icons/hicolor/16x16/apps/com.example.app.png");
    assert_eq!(png::decode(&std::fs::read(&icon).unwrap()), (16, 16, px.clone()));

    assert_eq!(install_in(&data, &APP, &l, "/opt/Ex ample/app"), Ok(false), "the same: kept");
    std::fs::remove_file(&icon).unwrap();
    assert_eq!(install_in(&data, &APP, &l, "/opt/Ex ample/app"), Ok(true), "the icon gone");
    assert!(icon.exists());
    // A new icon dates the theme's folder, which a cache is checked against.
    let hicolor = data.join("icons/hicolor");
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
    std::fs::File::open(&hicolor).unwrap().set_modified(old).unwrap();
    let px2 = vec![9; px.len()];
    assert_eq!(
      install_in(&data, &APP, &Launcher { icon: png(16, 16, &px2), ..l }, "/opt/Ex ample/app"),
      Ok(true)
    );
    assert!(std::fs::metadata(&hicolor).unwrap().modified().unwrap() > old);

    assert_eq!(install_in(&data, &APP, &l, "/home/me/app"), Ok(true), "moved");
    let text = std::fs::read_to_string(data.join("applications/com.example.app.desktop")).unwrap();
    assert!(text.contains("Exec=\"/home/me/app\"\n"), "{text}");

    for icon in [png(15, 15, &px[..900]), png(16, 8, &px[..512])] {
      assert!(install_in(&data, &APP, &Launcher { icon, ..l }, "/a").is_err());
    }

    std::fs::write(hicolor.join("icon-theme.cache"), b"").unwrap();
    let tray = data.join(format!(
      "icons/{}.svg",
      platform::write::tray_icon(&data, APP.id, "<svg/>", false).unwrap()
    ));
    std::fs::File::open(&hicolor).unwrap().set_modified(old).unwrap();
    uninstall_in(&data, &APP).unwrap();
    assert!(std::fs::metadata(&hicolor).unwrap().modified().unwrap() > old, "dated");
    assert!(!data.join("applications/com.example.app.desktop").exists());
    assert!(!data.join("icons/hicolor/16x16/apps/com.example.app.png").exists());
    assert!(!tray.exists());
    uninstall_in(&data, &APP).unwrap();
    _ = std::fs::remove_dir_all(&data);
  }

  /// What it opens: the types and schemes in `MimeType`, the URIs after `--open`, the types'
  /// globs in the MIME database's package; gone again with them.
  #[cfg(unix)]
  #[test]
  fn installs_what_it_opens() {
    use super::*;
    const APP: AppInfo = AppInfo::new("com.example.opens", "Opens");
    let data = std::env::temp_dir().join(format!("nimbo-opens-{}", std::process::id()));
    _ = std::fs::remove_dir_all(&data);
    let px = vec![7; 16 * 16 * 4];
    let icon = Png::new(png::encode_rgba(16, 16, &px).leak());
    let types =
      [DocumentType::new("text/x-opens", &["opn", "op&n"]), DocumentType::new("text/plain", &[])];
    let l = Launcher::new(icon).document_types(&types).url_schemes(&["opens"]);

    assert_eq!(install_in(&data, &APP, &l, "/opt/opens"), Ok(true));
    let text =
      std::fs::read_to_string(data.join("applications/com.example.opens.desktop")).unwrap();
    assert!(text.contains("Exec=\"/opt/opens\" --open %U\n"), "{text}");
    assert!(text.contains("MimeType=text/x-opens;text/plain;x-scheme-handler/opens;\n"), "{text}");

    let globs = data.join("mime/packages/com.example.opens.xml");
    let xml = std::fs::read_to_string(&globs).unwrap();
    let want = "  <mime-type type=\"text/x-opens\">\n    <glob pattern=\"*.opn\"/>\n    \
      <glob pattern=\"*.op&amp;n\"/>\n  </mime-type>\n</mime-info>\n";
    assert!(xml.starts_with("<?xml") && xml.ends_with(want), "{xml}");
    assert_eq!(install_in(&data, &APP, &l, "/opt/opens"), Ok(false), "the same: kept");

    // Opening nothing more: the globs go, the entry runs the app alone.
    let plain = Launcher::new(icon);
    assert_eq!(install_in(&data, &APP, &plain, "/opt/opens"), Ok(true));
    assert!(!globs.exists());
    let text =
      std::fs::read_to_string(data.join("applications/com.example.opens.desktop")).unwrap();
    assert!(text.contains("Exec=\"/opt/opens\"\n") && !text.contains("MimeType"), "{text}");
    assert_eq!(install_in(&data, &APP, &l, "/opt/opens"), Ok(true));
    uninstall_in(&data, &APP).unwrap();
    assert!(!globs.exists());
    _ = std::fs::remove_dir_all(&data);
  }
}
