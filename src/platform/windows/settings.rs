// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Light or dark and the accent colour: Settings › Personalization › Colors' app mode, the
//! registry's `AppsUseLightTheme` (HKCU, 0 dark; missing before Windows 10 1809: light), and the
//! accent, `AccentColorMenu` (0xAABBGGRR): the Settings colour, where `DwmGetColorizationColor`
//! is the title bar's blend (0x006FC4 for the default 0x0078D4, measured on Windows 11 24H2).
//! Both change with `WM_SETTINGCHANGE` "ImmersiveColorSet" (the accent also with
//! `WM_DWMCOLORIZATIONCOLORCHANGED`); the window re-reads them then, and reduce motion on
//! `WM_SETTINGCHANGE` for `SPI_SETCLIENTAREAANIMATION`. The
//! title bar is drawn dark by DWM on request (`DWMWA_USE_IMMERSIVE_DARK_MODE`), as a Win32 app
//! gets a light one otherwise:
//! [Support Dark and Light themes in Win32 apps](https://learn.microsoft.com/en-us/windows/apps/desktop/modernize/ui/apply-windows-themes),
//! [DWMWINDOWATTRIBUTE](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute)
//! (as of 2026-10). The user's languages come from `GetUserPreferredUILanguages`, the short date's
//! and time's patterns from `GetLocaleInfoEx`, the UTC offset from the time zone's rules.
//!
//! The app's own light or dark ([set_color_scheme]) takes the app mode's place. Win32 popup menus
//! (context menus, the tray's) are light unless uxtheme's undocumented dark mode is asked for
//! ([DarkMode], from Windows 10 1809): the app's mode then makes them dark or light always, or
//! follow the system's in the windows that allow it ([allow_dark]), every nimbo window and the
//! shell's. The file dialog and the message box keep the system's look.

use std::cell::Cell;
use std::mem::{transmute, zeroed};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{FILETIME, HWND, LPARAM, SYSTEMTIME, WPARAM};
use windows_sys::Win32::Globalization::{
  GetLocaleInfoEx, GetUserPreferredUILanguages, LOCALE_IFIRSTDAYOFWEEK, LOCALE_S1159, LOCALE_S2359,
  LOCALE_SSHORTDATE, LOCALE_SSHORTTIME, LOCALE_STIMEFORMAT, MUI_LANGUAGE_NAME,
};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::System::LibraryLoader::{
  GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows_sys::Win32::System::Time::{
  DYNAMIC_TIME_ZONE_INFORMATION, FileTimeToSystemTime, GetDynamicTimeZoneInformation,
  SystemTimeToFileTime, SystemTimeToTzSpecificLocalTimeEx, TIME_ZONE_ID_INVALID,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
  SPI_GETCLIENTAREAANIMATION, SPI_GETMOUSEVANISH, SPI_SETCLIENTAREAANIMATION,
  SystemParametersInfoW, WM_DWMCOLORIZATIONCOLORCHANGED, WM_SETTINGCHANGE,
};
use windows_sys::core::{BOOL, PCSTR};

use super::wide;
use crate::app::{Appearance, ColorScheme};
use crate::platform::OsClock;
use crate::scene::rgb;

const PERSONALIZE: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const ACCENT: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";

/// The dark title bar's attribute before Windows 10 20H1 (build 19041): undocumented, as 20 is
/// documented from Windows 11 only, though Windows 10 takes it from 20H1 on.
const DARK_MODE_BEFORE_20H1: u32 = 19;

thread_local! {
  /// The app's light or dark ([set_color_scheme]); `None` follows the app mode.
  static SCHEME: Cell<Option<ColorScheme>> = const { Cell::new(None) };
}

/// The OS's light or dark app mode, the app's in its place once it chose one, the accent colour
/// and reduce motion now.
pub fn appearance() -> Appearance {
  let os = read(dword(PERSONALIZE, "AppsUseLightTheme"), dword(ACCENT, "AccentColorMenu"));
  Appearance { scheme: SCHEME.get().unwrap_or(os.scheme), reduce_motion: !animates(), ..os }
}

/// The app's light or dark from now on ([crate::Main::set_color_scheme]): the menus' mode, then
/// every window's title bar and appearance ([super::restyle_all]).
pub fn set_color_scheme(scheme: Option<ColorScheme>) {
  SCHEME.set(scheme);
  menus_follow();
  super::restyle_all();
}

/// uxtheme's dark mode, undocumented and exported by ordinal only, as Notepad++, Chromium and
/// Windows Terminal call it ([win32-darkmode](https://github.com/ysc3839/win32-darkmode), as of
/// 2026-11): from Windows 10 1809 (build 17763) on, before which the ordinals are other functions.
struct DarkMode {
  /// 135, `SetPreferredAppMode` ([app_mode]); 1809's `AllowDarkModeForApp` takes a BOOL there.
  set_mode: SetMode,
  /// 133, `AllowDarkModeForWindow(hwnd, allow)`.
  allow: Allow,
  /// 104, `RefreshImmersiveColorPolicyState`: the mode set, and the system's, take effect.
  refresh: Call,
  /// 136, `FlushMenuThemes`: menus themed already draw in the mode now.
  flush: Call,
}

/// What `GetProcAddress` finds, and [DarkMode]'s functions.
type Proc = unsafe extern "system" fn() -> isize;
type SetMode = unsafe extern "system" fn(i32) -> i32;
type Allow = unsafe extern "system" fn(HWND, BOOL) -> BOOL;
type Call = unsafe extern "system" fn();

/// uxtheme's dark mode when this Windows has it, loaded once.
fn dark_mode() -> Option<&'static DarkMode> {
  static DARK: OnceLock<Option<DarkMode>> = OnceLock::new();
  let load = || {
    if build() < 17763 {
      return None;
    }

    let name = wide("uxtheme.dll");
    let lib = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if lib.is_null() {
      return None;
    }

    // An ordinal in place of a name, as MAKEINTRESOURCEA makes it.
    let at = |n: usize| unsafe { GetProcAddress(lib, n as PCSTR) };
    // SAFETY: the ordinals' signatures from 1809 on (see [DarkMode]).
    unsafe {
      Some(DarkMode {
        set_mode: transmute::<Proc, SetMode>(at(135)?),
        allow: transmute::<Proc, Allow>(at(133)?),
        refresh: transmute::<Proc, Call>(at(104)?),
        flush: transmute::<Proc, Call>(at(136)?),
      })
    }
  };
  DARK.get_or_init(load).as_ref()
}

/// Windows' build number (`RtlGetVersion`, which no manifest bends as `GetVersionEx`); 0 when
/// unknown.
fn build() -> u32 {
  type GetVersion = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;
  let ntdll = wide("ntdll.dll");
  // SAFETY: ntdll is in every process; `RtlGetVersion` fills the struct its size names.
  unsafe {
    let Some(f) =
      GetProcAddress(GetModuleHandleW(ntdll.as_ptr()), c"RtlGetVersion".as_ptr().cast())
    else {
      return 0;
    };

    let f = transmute::<Proc, GetVersion>(f);
    let mut v: OSVERSIONINFOW = zeroed();
    v.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
    if f(&mut v) == 0 { v.dwBuildNumber } else { 0 }
  }
}

/// `SetPreferredAppMode`'s mode for the app's light or dark: 1 dark while the system's mode is
/// (in the windows that allow it), 2 dark always, 0 the default, light (not 3, light always:
/// 1809 reads its BOOL as yes).
fn app_mode(scheme: Option<ColorScheme>) -> i32 {
  match scheme {
    None => 1,
    Some(ColorScheme::Dark) => 2,
    Some(ColorScheme::Light) => 0,
  }
}

/// The popup menus in the app's light or dark, else the system's: the app's mode set, then in
/// effect. As the app starts, chooses or the system's mode changes, and again as each menu opens:
/// a change alone didn't always reach the next menu (Windows 11 24H2).
pub(super) fn menus_follow() {
  let Some(d) = dark_mode() else { return };
  // SAFETY: uxtheme's functions as [DarkMode] names them.
  unsafe {
    (d.set_mode)(app_mode(SCHEME.get()));
    (d.refresh)();
    (d.flush)();
  }
}

/// Whether the popup menus draw dark: the app's light or dark, else the system's, is dark and
/// this Windows themes menus so ([menus_follow]).
pub(super) fn menus_dark() -> bool {
  dark_mode().is_some() && appearance().scheme.is_dark()
}

/// Lets the menus `hwnd` owns (its context menus; the tray's, owned by the shell's window) be dark
/// while the system's mode is, when the app follows it ([menus_follow]).
pub(super) fn allow_dark(hwnd: HWND) {
  if let Some(d) = dark_mode() {
    // SAFETY: a window of ours.
    unsafe { (d.allow)(hwnd, 1) };
  }
}

/// The user's preferred display languages, the most preferred first, as tags (`ru-RU`):
/// `GetUserPreferredUILanguages`, a list of names each ended by a null, then a null.
pub fn languages() -> Vec<String> {
  // The units the list takes, written into `buf` when it has room; an empty one asks for them.
  let list = |buf: &mut [u16]| {
    let (mut count, mut len) = (0, buf.len() as u32);
    let p = if buf.is_empty() { null_mut() } else { buf.as_mut_ptr() };
    // SAFETY: `p` is null with a length of 0, or `buf`, `len` units long.
    let ok = unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, p, &mut len) };
    (ok != 0).then_some(len as usize)
  };
  let Some(len) = list(&mut []) else { return Vec::new() };
  let mut buf = vec![0; len];
  if list(&mut buf).is_none() {
    return Vec::new();
  }

  buf.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

/// The user's short date as a pattern (`dd.MM.yyyy`, `M/d/yyyy`): the user's locale's
/// `LOCALE_SSHORTDATE`, which Settings › Time & language › Region › Regional format sets.
pub fn date_pattern() -> Option<String> {
  locale_info(LOCALE_SSHORTDATE)
}

/// The first day of the user's week, 0 for Sunday: the regional format's
/// `LOCALE_IFIRSTDAYOFWEEK`, 0 for Monday.
pub fn first_weekday() -> Option<usize> {
  let n: usize = locale_info(LOCALE_IFIRSTDAYOFWEEK)?.parse().ok()?;
  (n < 7).then(|| (n + 1) % 7)
}

/// The user's clock: the regional format's short and long time (`LOCALE_SSHORTTIME`, `h:mm tt`;
/// `LOCALE_STIMEFORMAT`, `h:mm:ss tt`) and its AM and PM (`LOCALE_S1159`, `LOCALE_S2359`), which
/// Settings › Time & language › Language & region › Regional format sets; a space after a date,
/// as Explorer and the taskbar write them.
pub fn clock() -> Option<OsClock> {
  let (short, standard) = (locale_info(LOCALE_SSHORTTIME)?, locale_info(LOCALE_STIMEFORMAT)?);
  let (am, pm) = (locale_info(LOCALE_S1159), locale_info(LOCALE_S2359));
  let (am, pm, between) = (am.unwrap_or_default(), pm.unwrap_or_default(), " ".into());
  Some(OsClock { short: Some(short), standard, twelve_hour: None, am, pm, between })
}

/// The seconds east of UTC of the user's time zone at `secs` after 1970 UTC, by its rules of
/// that year (`GetDynamicTimeZoneInformation`, `SystemTimeToTzSpecificLocalTimeEx`); 0 where
/// Windows can't tell, before 1601.
pub fn utc_offset(secs: i64) -> i32 {
  /// Seconds from 1601, FILETIME's start, to 1970.
  const FROM_1601: i64 = 11_644_473_600;
  let Some(since) = secs.checked_add(FROM_1601).filter(|s| *s >= 0) else { return 0 };
  let ticks = since as u64 * 10_000_000;
  let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
  // SAFETY: plain structs to fill, each call's result checked.
  unsafe {
    let (mut utc, mut local, mut tz): (SYSTEMTIME, SYSTEMTIME, DYNAMIC_TIME_ZONE_INFORMATION) =
      (zeroed(), zeroed(), zeroed());
    let mut back: FILETIME = zeroed();
    let ok = FileTimeToSystemTime(&ft, &mut utc) != 0
      && GetDynamicTimeZoneInformation(&mut tz) != TIME_ZONE_ID_INVALID
      && SystemTimeToTzSpecificLocalTimeEx(&tz, &utc, &mut local) != 0
      && SystemTimeToFileTime(&local, &mut back) != 0;
    if !ok {
      return 0;
    }

    let back = u64::from(back.dwHighDateTime) << 32 | u64::from(back.dwLowDateTime);
    ((back as i64 - ticks as i64) / 10_000_000) as i32
  }
}

/// A string of the user's locale (`LOCALE_SSHORTDATE`, `LOCALE_STIMEFORMAT`); `None` where it
/// has none.
fn locale_info(kind: u32) -> Option<String> {
  let mut buf = [0u16; 80];
  // SAFETY: the user's default locale (a null name), into `buf`, its length in units.
  let n = unsafe { GetLocaleInfoEx(null(), kind, buf.as_mut_ptr(), buf.len() as i32) };
  // The length counts the null at the end.
  (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}

/// The appearance from `AppsUseLightTheme` (0 dark, else light; none, as before 1809, light) and
/// `AccentColorMenu` (0xAABBGGRR; none: no accent).
fn read(apps_light: Option<u32>, accent: Option<u32>) -> Appearance {
  let accent = accent.map(|c| rgb((c & 0xff) << 16 | (c & 0xff00) | (c >> 16 & 0xff)));
  Appearance { scheme: ColorScheme::of(apps_light == Some(0)), accent, ..Appearance::LIGHT }
}

/// A DWORD value under HKCU; `None` when it or its key is missing.
pub(super) fn dword(key: &str, name: &str) -> Option<u32> {
  let (key, name) = (wide(key), wide(name));
  let (mut v, mut size) = (0u32, size_of::<u32>() as u32);
  let p = (&raw mut v).cast();
  let err = unsafe {
    RegGetValueW(
      HKEY_CURRENT_USER,
      key.as_ptr(),
      name.as_ptr(),
      RRF_RT_REG_DWORD,
      null_mut(),
      p,
      &mut size,
    )
  };

  (err == 0).then_some(v)
}

/// Whether a message says the app mode, accent or animations may have changed:
/// `WM_SETTINGCHANGE` whose `lParam` names "ImmersiveColorSet" or whose `wParam` is
/// `SPI_SETCLIENTAREAANIMATION`, or `WM_DWMCOLORIZATIONCOLORCHANGED`.
pub(super) fn changed(msg: u32, wp: WPARAM, lp: LPARAM) -> bool {
  match msg {
    WM_DWMCOLORIZATIONCOLORCHANGED => true,
    WM_SETTINGCHANGE if wp == SPI_SETCLIENTAREAANIMATION as WPARAM => true,
    WM_SETTINGCHANGE if lp != 0 => {
      let p = lp as *const u16;
      // SAFETY: lParam is a NUL-terminated string, read up to the first unit that differs, so
      // never past its NUL.
      wide("ImmersiveColorSet").into_iter().enumerate().all(|(i, c)| unsafe { *p.add(i) } == c)
    }
    _ => false,
  }
}

/// Whether typing hides the pointer: "Hide pointer while typing" in the mouse's pointer options
/// (`SPI_GETMOUSEVANISH`); on when it can't be read, as it is by default.
pub(super) fn mouse_vanish() -> bool {
  let mut on: BOOL = 1;
  unsafe { SystemParametersInfoW(SPI_GETMOUSEVANISH, 0, (&raw mut on).cast(), 0) };
  on != 0
}

/// Whether windows animate: Settings › Accessibility › Visual effects' "Animation effects"
/// (`SPI_GETCLIENTAREAANIMATION`, off for reduce motion); on when it can't be read, as by default.
fn animates() -> bool {
  let mut on: BOOL = 1;
  unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut on).cast(), 0) };
  on != 0
}

/// Asks DWM for a dark or a light title bar; it redraws the frame itself.
pub(super) fn title_bar(hwnd: HWND, dark: bool) {
  let on = BOOL::from(dark);
  let set = |attr: u32| unsafe {
    DwmSetWindowAttribute(hwnd, attr, (&raw const on).cast(), size_of::<BOOL>() as u32)
  };

  if set(DWMWA_USE_IMMERSIVE_DARK_MODE as u32) < 0 {
    set(DARK_MODE_BEFORE_20H1);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn apps_use_light_theme_maps_to_dark() {
    assert!(read(Some(0), None).scheme.is_dark(), "0 is dark");
    assert!(!read(Some(1), None).scheme.is_dark(), "1 is light");
    assert!(!read(None, None).scheme.is_dark(), "missing (before 1809) is light");
    assert_eq!(read(Some(1), None), Appearance::LIGHT);
  }

  /// The app's light or dark takes the app mode's place, the accent kept; none, the mode's again.
  #[test]
  fn the_apps_scheme_takes_the_modes_place() {
    let os = appearance();
    for s in [ColorScheme::Light, ColorScheme::Dark] {
      SCHEME.set(Some(s));
      assert_eq!(appearance(), Appearance { scheme: s, ..os });
    }

    SCHEME.set(None);
    assert_eq!(appearance(), os);

    let modes = [None, Some(ColorScheme::Dark), Some(ColorScheme::Light)].map(app_mode);
    assert_eq!(modes, [1, 2, 0], "the system's, dark always, the default");
  }

  /// uxtheme's dark mode is there from Windows 10 1809 on, never before.
  #[test]
  fn the_dark_mode_loads_from_1809_on() {
    assert!(build() > 0);
    assert_eq!(dark_mode().is_some(), build() >= 17763, "build {}", build());
  }

  #[test]
  fn the_accent_reads_as_rgb() {
    let a = read(Some(0), Some(0xff_d4_78_00));
    assert_eq!(a, Appearance { accent: Some(rgb(0x0078d4)), ..Appearance::DARK });
  }

  #[test]
  fn only_a_look_change_counts() {
    let set = wide("ImmersiveColorSet");
    let other = wide("ImmersiveColorSetX");
    let short = wide("Immersive");
    assert!(changed(WM_SETTINGCHANGE, 0, set.as_ptr() as LPARAM));
    assert!(!changed(WM_SETTINGCHANGE, 0, other.as_ptr() as LPARAM));
    assert!(!changed(WM_SETTINGCHANGE, 0, short.as_ptr() as LPARAM));
    assert!(!changed(WM_SETTINGCHANGE, 0, 0));
    assert!(changed(WM_DWMCOLORIZATIONCOLORCHANGED, 0, 0));
    assert!(changed(WM_SETTINGCHANGE, SPI_SETCLIENTAREAANIMATION as WPARAM, 0), "animations");
  }

  /// A DWORD reads back from a key of the test's own, deleted after; a missing value or key
  /// reads as none. The system's own values may be missing on a valid profile.
  #[test]
  fn the_registry_is_read() {
    use windows_sys::Win32::System::Registry::{REG_DWORD, RegDeleteKeyW, RegSetKeyValueW};

    let key = format!(r"Software\nimbo-test-{}", std::process::id());
    let (k, name, v) = (wide(&key), wide("Value"), 7u32);
    let p = (&raw const v).cast();
    let set =
      unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, k.as_ptr(), name.as_ptr(), REG_DWORD, p, 4) };
    let (value, missing) = (dword(&key, "Value"), dword(&key, "Missing"));
    unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, k.as_ptr()) };

    assert_eq!(set, 0);
    assert_eq!((value, missing), (Some(7), None));
    assert_eq!(dword(&key, "Value"), None, "the key is gone");
  }
}
