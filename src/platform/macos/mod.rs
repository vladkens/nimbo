// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The macOS platform: NSApplication and its windows ([shell]), its menu bar ([bar]), each window's
//! content our NSView ([view]: input, cursors, timers, occlusion, present through [surface]; its
//! display link in [link]) and its nodes for assistive clients ([a11y]), the keyboard layout
//! ([keyboard]), overlay panels ([overlay]), alerts ([alert]), tray windows ([panel]), the
//! clipboard on NSPasteboard ([clipboard]), the CoreText text backend ([text]), SIGTERM as a quit
//! ([term]), the performance cores, the OS's version, the preferred languages, the short date's
//! and the time's patterns and the UTC offset; the tray, global hotkeys and launch at login in
//! [app]. macOS 11 or later, with the newer APIs behind run-time checks.

mod view;

mod a11y;
mod alert;
mod app;
mod bar;
mod clipboard;
mod files;
pub mod image;
mod input;
mod keyboard;
mod link;
mod overlay;
mod panel;
mod queue;
pub mod shell;
mod surface;
mod term;
pub mod text;
mod titlebar;

use std::cell::Cell;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::ptr::null_mut;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use block2::StackBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, class, msg_send};
use objc2_app_kit::{
  NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSApplicationActivationOptions,
  NSColor, NSColorSpace, NSRunningApplication, NSWorkspace,
};
use objc2_foundation::{
  NSArray, NSDateFormatter, NSLocale, NSProcessInfo, NSString, NSUserDefaults, ns_string,
};

pub use self::app::{
  activity, autostart, desktop, focus, hardware, hotkey, input_method, input_source, keychain,
  notification, open, paste, permissions, post, spell, tray, uninstall,
};
use self::clipboard::Pasteboard;
pub use self::clipboard::clipboard;
use super::OsVersion;
use crate::app::{Appearance, ColorScheme};
use crate::platform::OsClock;

/// How long a read of the pasteboard may hold the main thread: an app that promised its data and
/// doesn't answer (a remote desktop's shared clipboard) holds a read up to NSPasteboard's 60 s.
pub(crate) const READ_WAIT: Duration = Duration::from_secs(1);

/// `f`'s result if it ends within `wait`, run on a thread of its own, which is left to end by
/// itself after.
pub(crate) fn within<T: Send + 'static>(
  wait: Duration,
  f: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
  let (tx, rx) = mpsc::channel();
  thread::spawn(move || _ = tx.send(f()));
  rx.recv_timeout(wait).ok()
}

/// The main thread's marker: AppKit, the app's windows and its tray are main thread only.
fn mtm() -> MainThreadMarker {
  MainThreadMarker::new().expect("nimbo: AppKit is main thread only")
}

/// Brings the app to the front: `activate` on macOS 14+, `activateIgnoringOtherApps:` below it.
/// 14+ refuses an app a terminal's background process started (Rex's server), so it also takes
/// the front from the app there, as that app would hand it over.
fn activate(mtm: MainThreadMarker) {
  let app = NSApplication::sharedApplication(mtm);
  if objc2::available!(macos = 14.0) {
    app.activate();
    if let Some(front) = NSWorkspace::sharedWorkspace().frontmostApplication() {
      let me = NSRunningApplication::currentApplication();
      me.activateFromApplication_options(&front, NSApplicationActivationOptions::empty());
    }
  } else {
    #[expect(deprecated, reason = "its replacement, activate, is macOS 14+")]
    app.activateIgnoringOtherApps(true);
  }
}

/// The app's effective appearance (light or dark Aqua, as System Settings sets it unless the
/// app overrides it) and the accent colour, `None` for Multicolor: `AppleAccentColor` is then
/// unset and controls use the app's own. The accent is `controlAccentColor` resolved in that
/// appearance, in sRGB. On the main thread only; light elsewhere.
pub fn appearance() -> Appearance {
  let Some(mtm) = MainThreadMarker::new() else { return Appearance::LIGHT };
  let look = NSApplication::sharedApplication(mtm).effectiveAppearance();
  let (aqua, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
  let best = look.bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[aqua, dark]));
  let dark = best.is_some_and(|n| &*n == dark);

  let picked = NSUserDefaults::standardUserDefaults().objectForKey(ns_string!("AppleAccentColor"));
  let accent = Cell::new(None);
  if picked.is_some() {
    let resolve = StackBlock::new(|| {
      let c = NSColor::controlAccentColor().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace());
      let rgba =
        |c: &NSColor| [c.redComponent(), c.greenComponent(), c.blueComponent(), c.alphaComponent()];
      accent.set(c.map(|c| rgba(&c).map(|v| v as f32)));
    });
    look.performAsCurrentDrawingAppearance(&resolve);
  }

  let reduce_motion = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
  Appearance { scheme: ColorScheme::of(dark), accent: accent.get(), reduce_motion }
}

/// The emoji picker ([crate::character_palette]): `orderFrontCharacterPalette:`, in AppKit since
/// 10.3, opened by the view ([view]).
pub fn character_palette() -> Result<(), String> {
  Ok(())
}

/// The user's preferred languages, the most preferred first, as tags (`ru-RU`):
/// `NSLocale.preferredLanguages`, the app's own language from System Settings (its
/// `AppleLanguages` default) first.
pub fn languages() -> Vec<String> {
  NSLocale::preferredLanguages().iter().map(|s| s.to_string()).collect()
}

/// The user's short date as a pattern of Unicode's date symbols (`d.M.y`, `M/d/y`): the format
/// `NSDateFormatter` makes of the template `yMd` for the current locale (macOS 10.6), which follows
/// the region and the date format of System Settings › General › Language & Region.
pub fn date_pattern() -> Option<String> {
  let locale = NSLocale::currentLocale();
  let f =
    NSDateFormatter::dateFormatFromTemplate_options_locale(ns_string!("yMd"), 0, Some(&locale));
  f.map(|s| s.to_string())
}

/// The first day of the user's week, 0 for Sunday: the current calendar's `firstWeekday`, which
/// System Settings › General › Language & Region sets.
pub fn first_weekday() -> Option<usize> {
  // SAFETY: Foundation's class method, returning its shared calendar; then an integer of it.
  let n: usize = unsafe {
    let calendar: Option<Retained<AnyObject>> = msg_send![class!(NSCalendar), currentCalendar];
    msg_send![&*calendar?, firstWeekday]
  };
  // 1 for Sunday.
  (1..=7).contains(&n).then(|| n - 1)
}

/// The user's clock: the formats `NSDateFormatter` makes of the templates `jmm` and `jmmss` for
/// the current locale (`j`, the hour in the region's cycle, follows System Settings › General ›
/// Date & Time's 24-hour time too), its AM and PM symbols, and what `yMdjmm` puts between the
/// short date and the time (`, ` in English, a space in Japanese).
pub fn clock() -> Option<OsClock> {
  let locale = NSLocale::currentLocale();
  let pattern = |t: &NSString| {
    let f = NSDateFormatter::dateFormatFromTemplate_options_locale(t, 0, Some(&locale));
    f.map(|s| s.to_string())
  };

  let (short, standard) = (pattern(ns_string!("jmm"))?, pattern(ns_string!("jmmss"))?);
  let f = NSDateFormatter::new();
  f.setLocale(Some(&locale));
  let (am, pm) = (f.AMSymbol().to_string(), f.PMSymbol().to_string());
  let (date, both) = (pattern(ns_string!("yMd")), pattern(ns_string!("yMdjmm")));
  let between = date
    .zip(both)
    .and_then(|(d, b)| Some(b.strip_prefix(&d)?.strip_suffix(&short)?.replace('\'', "")));
  let between =
    between.filter(|s| !s.chars().any(char::is_alphanumeric)).unwrap_or_else(|| " ".into());
  Some(OsClock { short: Some(short), standard, twelve_hour: None, am, pm, between })
}

/// The seconds east of UTC of the user's time zone at `secs` after 1970 UTC: libSystem's
/// `localtime_r`, its `tm_gmtoff`.
pub fn utc_offset(secs: i64) -> i32 {
  use std::ffi::c_long;

  /// <time.h>'s `struct tm`.
  #[repr(C)]
  struct Tm {
    sec_to_isdst: [c_int; 9],
    gmtoff: c_long,
    zone: *const c_char,
  }

  unsafe extern "C" {
    fn localtime_r(t: *const i64, tm: *mut Tm) -> *mut Tm;
  }

  let mut tm = Tm { sec_to_isdst: [0; 9], gmtoff: 0, zone: std::ptr::null() };
  // SAFETY: a time and a `struct tm` to fill; null when it can't, the offset left 0.
  let ok = !unsafe { localtime_r(&secs, &mut tm) }.is_null();
  if ok { tm.gmtoff as i32 } else { 0 }
}

// libSystem, <sys/sysctl.h>.
unsafe extern "C" {
  fn sysctlbyname(
    name: *const c_char,
    old: *mut c_void,
    old_len: *mut usize,
    new: *mut c_void,
    new_len: usize,
  ) -> c_int;
}

/// The performance cores of an Apple Silicon Mac (`hw.perflevel0.physicalcpu`); `None` on macOS
/// 11, which has no such sysctl (it came in 12), so the renderer counts the cores itself.
pub fn perf_cores() -> Option<usize> {
  let (mut n, mut len) = (0i32, size_of::<i32>());
  // SAFETY: a NUL-terminated name and an int-sized output buffer with its length.
  let rc = unsafe {
    sysctlbyname(
      c"hw.perflevel0.physicalcpu".as_ptr(),
      (&raw mut n).cast(),
      &mut len,
      null_mut(),
      0,
    )
  };
  (rc == 0 && n > 0).then_some(n as usize)
}

/// The OS's name, version and the two as the user reads them ([crate::os]): macOS,
/// `NSProcessInfo.operatingSystemVersion` as `sw_vers` writes it (`27.0`, `27.0.1`), and its
/// build from `kern.osversion` (`macOS 27.0 (25A354)`).
pub fn os_version() -> OsVersion {
  let v = NSProcessInfo::processInfo().operatingSystemVersion();
  let version = match v.patchVersion {
    0 => format!("{}.{}", v.majorVersion, v.minorVersion),
    p => format!("{}.{}.{p}", v.majorVersion, v.minorVersion),
  };

  let (mut buf, mut len) = ([0u8; 32], 32);
  // SAFETY: a NUL-terminated name and a buffer with its length, which the call sets to the
  // string's, its NUL included.
  let rc = unsafe {
    sysctlbyname(c"kern.osversion".as_ptr(), buf.as_mut_ptr().cast(), &mut len, null_mut(), 0)
  };
  let build = (rc == 0).then(|| CStr::from_bytes_until_nul(&buf).ok()).flatten();
  let build = build.and_then(|b| b.to_str().ok()).filter(|b| !b.is_empty());
  let pretty = match build {
    Some(b) => format!("macOS {version} ({b})"),
    None => format!("macOS {version}"),
  };

  OsVersion { name: "macOS".into(), version: Some(version), pretty }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn perf_cores_are_found() {
    assert!(perf_cores().is_some_and(|n| n >= 1));
  }

  /// The version as `sw_vers` writes it, the build after it.
  #[test]
  fn the_os_is_macos() {
    let OsVersion { name, version, pretty } = os_version();
    let version = version.unwrap();
    assert_eq!(name, "macOS");
    assert!(version.split('.').all(|n| n.parse::<u32>().is_ok()), "{version}");
    assert!(pretty.starts_with(&format!("macOS {version} (")) && pretty.ends_with(')'), "{pretty}");
  }

  /// A read that doesn't answer leaves the caller within the wait.
  #[test]
  fn a_read_that_hangs_gives_up() {
    let took = std::time::Instant::now();
    assert_eq!(within(Duration::from_millis(50), || thread::sleep(Duration::from_secs(5))), None);
    assert!(took.elapsed() < Duration::from_secs(1));
    assert_eq!(within(Duration::from_secs(1), || 7), Some(7));
  }
}
