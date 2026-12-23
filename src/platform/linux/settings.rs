// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Light or dark and the accent colour: the XDG settings portal's `org.freedesktop.appearance`
//! (`color-scheme`: 1 dark, 2 light, 0 no preference; `accent-color`, sRGB in 0..1, out of
//! range when unset) read over GIO's D-Bus, its changes by the portal's `SettingChanged`
//! ([Settings portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html),
//! as of 2026-10). Without a portal or a preference, GtkSettings: its dark preference (Plasma
//! sets it with its dark colours, its theme staying `Breeze`) or a dark theme's name
//! (`Adwaita-dark`, `Breeze-Dark`, from XSETTINGS or GSettings), followed as they change. The
//! user's languages are gettext's variables; the short date's and the time's patterns and the UTC
//! offset are the C library's, of the environment's `LC_TIME`, the time in GNOME's 12- or 24-hour
//! setting.
//!
//! The text scale ([zoom]) and reduce motion (`gtk-enable-animations` off, which GNOME's
//! Settings › Accessibility › Reduce Animation sets) are GtkSettings' too, followed the same way.
//!
//! The app's own light or dark ([set_color_scheme]) takes the OS's place, and GTK draws what it
//! draws for the app in it, else in the portal's ([theme_gtk]: its menus, dialogs, the title bar
//! it draws on Wayland; GTK 3 reads no portal itself). The tray's menu and the file panel are
//! other processes', in the desktop's look.

use std::cell::Cell;
use std::ffi::{CStr, CString, c_char, c_int, c_long, c_uint, c_void};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use super::dbus::{self, Gv, V};
use super::dl::fns;
use super::{Fp, P, S, connect, each, lib};
use crate::app::{Appearance, ColorScheme, Event};
use crate::platform::OsClock;

thread_local! {
  /// [zoom], read when GTK opened its display and as it changes.
  static ZOOM: Cell<f32> = const { Cell::new(1.0) };
  /// The app's light or dark ([set_color_scheme]); `None` follows the OS's.
  static SCHEME: Cell<Option<ColorScheme>> = const { Cell::new(None) };
}

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";
/// How long the first read waits for the portal (started on demand by the bus).
const TIMEOUT_MS: c_int = 250;

fns!(Gtk {
  fn g_free(p: P);
  fn g_timeout_add(ms: c_uint, f: Fp, data: P) -> c_uint;
  fn gtk_settings_get_default() -> P;
});

/// GTK's settings, and `g_object_get` and `g_object_set` (property names and where each value
/// goes or the value, then null), which `fns!` can't declare; `gtk_settings_reset_property`,
/// GTK 3.20's.
struct Api {
  f: Gtk,
  g_object_get: unsafe extern "C" fn(P, S, ...),
  g_object_set: unsafe extern "C" fn(P, S, ...),
  reset: Option<unsafe extern "C" fn(P, S)>,
}

fn api() -> Option<&'static Api> {
  static API: OnceLock<Option<Api>> = OnceLock::new();
  API
    .get_or_init(|| {
      let lib = lib()?;
      // SAFETY: gobject.h's declaration.
      let g_object_get = unsafe { lib.sym("g_object_get\0") }?;
      let g_object_set = unsafe { lib.sym("g_object_set\0") }?;
      // SAFETY: gtksettings.h's declaration.
      let reset = unsafe { lib.sym("gtk_settings_reset_property\0") };
      Some(Api { f: Gtk::load(&lib)?, g_object_get, g_object_set, reset })
    })
    .as_ref()
}

/// The OS's light or dark setting, the app's in its place once it chose one, and the accent now.
pub fn appearance() -> Appearance {
  let os = system();
  Appearance { scheme: SCHEME.get().unwrap_or(os.scheme), ..os }
}

/// The OS's own light or dark setting, accent and reduce motion now, whatever the app chose (the
/// panel's, for the tray's icon): the portal's, else GtkSettings' (light before GTK opened a
/// display).
pub(super) fn system() -> Appearance {
  let Some(a) = api() else { return Appearance::LIGHT };
  let (dark, accent) = portal();
  let scheme = ColorScheme::of(dark.unwrap_or_else(|| gtk_dark(a)));
  Appearance { scheme, accent, reduce_motion: !animates(a) }
}

/// The app's light or dark from now on ([crate::Main::set_color_scheme]): GTK's look
/// ([theme_gtk]), then every window's appearance.
pub fn set_color_scheme(scheme: Option<ColorScheme>) {
  SCHEME.set(scheme);
  theme_gtk();
  unsafe { deliver(null_mut()) };
}

/// GTK's own widgets in the app's light or dark, else the portal's: GtkSettings' dark preference,
/// and for light a dark theme's light one if installed (Ubuntu's dark style sets `Yaru-dark`);
/// with neither, the session's settings again.
fn theme_gtk() {
  let Some(a) = api() else { return };
  let settings = unsafe { (a.f.gtk_settings_get_default)() };
  if settings.is_null() {
    return;
  }

  let (d, t) = (c"gtk-application-prefer-dark-theme", c"gtk-theme-name");
  // SAFETY: GtkSettings' properties by name: a gboolean, a string, each then the null that ends
  // the list.
  unsafe {
    if let Some(reset) = a.reset {
      reset(settings, d.as_ptr());
      reset(settings, t.as_ptr());
    }

    let Some(dark) = prefer_dark(SCHEME.get(), portal().0) else { return };
    (a.g_object_set)(settings, d.as_ptr(), c_int::from(dark), null::<c_char>());
    let light = light_theme(&gtk_theme(a)).filter(|n| installed(n)).map(CString::new);
    if !dark && let Some(Ok(light)) = light {
      (a.g_object_set)(settings, t.as_ptr(), light.as_ptr(), null::<c_char>());
    }
  }
}

/// Whether GTK draws dark: as the app chose, else as the portal prefers; `None` for the
/// session's settings.
fn prefer_dark(app: Option<ColorScheme>, portal: Option<bool>) -> Option<bool> {
  app.map(ColorScheme::is_dark).or(portal)
}

/// A dark theme's light one by its name: `Yaru-dark`'s `Yaru`, `Breeze-Dark`'s `Breeze`.
fn light_theme(name: &str) -> Option<&str> {
  let cut = name.len().checked_sub("-dark".len())?;
  let dark = name.is_char_boundary(cut) && name[cut..].eq_ignore_ascii_case("-dark");
  (dark && cut > 0).then(|| &name[..cut])
}

/// Whether GTK 3 finds the theme `name`: built in (Adwaita, HighContrast), else a `gtk-3.0` of
/// its in the user's or the system's themes, where GTK looks.
fn installed(name: &str) -> bool {
  if matches!(name, "Adwaita" | "HighContrast") {
    return true;
  }

  let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
  let home = var("HOME").unwrap_or_default();
  let data = var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
  let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|v| !v.is_empty());
  let dirs = dirs.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
  let shared = dirs.split(':').map(|d| PathBuf::from(d).join("themes")).collect::<Vec<_>>();
  let mut all = [data.join("themes"), home.join(".themes")].into_iter().chain(shared);
  all.any(|d| d.join(name).join("gtk-3.0/gtk.css").is_file())
}

/// The user's preferred languages, the most preferred first, as tags, as gettext picks them:
/// `LANGUAGE` (a list by `:`), else the first of `LC_ALL`, `LC_MESSAGES` and `LANG` that is set;
/// none in the `C` locale, which turns translations off, `LANGUAGE` too.
pub fn languages() -> Vec<String> {
  let var = |k| std::env::var(k).ok().filter(|v: &String| !v.is_empty());
  let locale = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().find_map(var);
  tags(&var("LANGUAGE").unwrap_or_default(), locale.as_deref())
}

/// The user's short date as a `strftime` pattern (`%d.%m.%Y`, `%m/%d/%y`): `D_FMT` ([langinfo]);
/// `None` in the `C` locale (`%m/%d/%y`, which is no one's).
pub fn date_pattern() -> Option<String> {
  let [d] = langinfo([D_FMT]);
  d.filter(|s| s != "%m/%d/%y")
}

/// The first day of the user's week, 0 for Sunday: `LC_TIME`'s `first_weekday`, counted from 1
/// at its `week` day (`19971130`, a Sunday, in most locales; `19971201`, a Monday, in some).
pub fn first_weekday() -> Option<usize> {
  // <langinfo.h>'s `_NL_TIME_WEEK_1STDAY`, an integer in the pointer, and
  // `_NL_TIME_FIRST_WEEKDAY`, a pointer to a byte.
  const WEEK_1STDAY: c_int = 0x20066;
  const FIRST_WEEKDAY: c_int = 0x20068;
  const LC_TIME_MASK: c_int = 1 << 2;
  unsafe extern "C" {
    fn newlocale(mask: c_int, locale: *const c_char, base: *mut c_void) -> *mut c_void;
    fn nl_langinfo_l(item: c_int, locale: *mut c_void) -> *const c_char;
    fn freelocale(locale: *mut c_void);
  }

  // SAFETY: a locale from the environment, freed here; the byte read while it lives.
  let (week, n) = unsafe {
    let loc = newlocale(LC_TIME_MASK, c"".as_ptr(), null_mut());
    if loc.is_null() {
      return None;
    }

    // A 32-bit word in the pointer's union: the rest may be anything.
    let week = nl_langinfo_l(WEEK_1STDAY, loc) as usize as u32;
    let p = nl_langinfo_l(FIRST_WEEKDAY, loc);
    let n = if p.is_null() { 0 } else { *p as u8 as usize };
    freelocale(loc);
    (week, n)
  };

  let start = match week {
    19971130 => 0,
    19971201 => 1,
    _ => return None,
  };

  (1..=7).contains(&n).then(|| (start + n - 1) % 7)
}

/// The user's clock: `T_FMT` (`%T`; `%r` is `T_FMT_AMPM`), with no short time (the C library
/// has none), in GNOME's 12- or 24-hour setting where there is one (`clock-format` of
/// `org.gnome.desktop.interface`, from the settings portal, which GNOME's own apps take over the
/// region's); `AM_STR` and `PM_STR`; a space after a date.
pub fn clock() -> Option<OsClock> {
  let [t, ampm, am, pm] = langinfo([T_FMT, T_FMT_AMPM, AM_STR, PM_STR]);
  let standard = t?.replace("%r", &ampm.unwrap_or_default());
  let (am, pm, twelve_hour) = (am.unwrap_or_default(), pm.unwrap_or_default(), gnome_12_hour());
  Some(OsClock { short: None, standard, twelve_hour, am, pm, between: " ".into() })
}

// glibc's and musl's items of `LC_TIME`, <langinfo.h>.
const AM_STR: c_int = 0x20026;
const PM_STR: c_int = 0x20027;
const D_FMT: c_int = 0x20029;
const T_FMT: c_int = 0x2002A;
const T_FMT_AMPM: c_int = 0x2002B;

/// The C library's `nl_langinfo_l` of `items` for the environment's `LC_TIME`, its own locale,
/// so whether GTK set the process's yet doesn't matter; `None` each where it has none.
fn langinfo<const N: usize>(items: [c_int; N]) -> [Option<String>; N] {
  // <locale.h>'s.
  const LC_TIME_MASK: c_int = 1 << 2;
  unsafe extern "C" {
    fn newlocale(mask: c_int, locale: *const c_char, base: *mut c_void) -> *mut c_void;
    fn nl_langinfo_l(item: c_int, locale: *mut c_void) -> *const c_char;
    fn freelocale(locale: *mut c_void);
  }

  // SAFETY: a locale from the environment (`""`), read and freed here; the strings it keeps are
  // copied before it goes.
  unsafe {
    let loc = newlocale(LC_TIME_MASK, c"".as_ptr(), null_mut());
    if loc.is_null() {
      return [const { None }; N];
    }

    let out = items.map(|item| {
      let p = nl_langinfo_l(item, loc);
      (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
    });
    freelocale(loc);
    out.map(|s| s.filter(|s| !s.is_empty()))
  }
}

/// Whether GNOME's `clock-format` is `12h` (or `24h`), through the settings portal; `None`
/// without one.
fn gnome_12_hour() -> Option<bool> {
  const NS: &str = "org.gnome.desktop.interface";
  let args = V::Tuple(vec![V::Array("s", vec![V::s(NS)])]);
  let read = |bus| dbus::call(bus, PORTAL, PATH, SETTINGS, "ReadAll", args, TIMEOUT_MS);
  let ns = dbus::session().and_then(read).ok()?.child(0).get(NS)?;
  match ns.get("clock-format")?.str().as_str() {
    "12h" => Some(true),
    "24h" => Some(false),
    _ => None,
  }
}

/// The seconds east of UTC of the user's time zone at `secs` after 1970 UTC: the C library's
/// `localtime_r`, its `tm_gmtoff`.
pub fn utc_offset(secs: i64) -> i32 {
  /// <time.h>'s `struct tm`.
  #[repr(C)]
  struct Tm {
    sec_to_isdst: [c_int; 9],
    gmtoff: c_long,
    zone: *const c_char,
  }

  /// `time_t`: a `long` on glibc and musl, but 64 bits on x32.
  #[cfg(not(all(target_arch = "x86_64", target_pointer_width = "32")))]
  type TimeT = c_long;
  #[cfg(all(target_arch = "x86_64", target_pointer_width = "32"))]
  type TimeT = i64;

  unsafe extern "C" {
    fn localtime_r(t: *const TimeT, tm: *mut Tm) -> *mut Tm;
  }

  let mut tm = Tm { sec_to_isdst: [0; 9], gmtoff: 0, zone: null() };
  // Past a 32-bit `time_t`'s years only where `long` is 32 bits, which nimbo doesn't build for.
  let t = secs as TimeT;
  // SAFETY: a time and a `struct tm` to fill; null when it can't, the offset left 0.
  let ok = !unsafe { localtime_r(&t, &mut tm) }.is_null();
  if ok { tm.gmtoff as i32 } else { 0 }
}

/// The tags of a `LANGUAGE` list, or of the locale's name without one; none when the locale is
/// `C` or `POSIX`, or unset. `C` in the list is English, the untranslated text.
fn tags(list: &str, locale: Option<&str>) -> Vec<String> {
  let Some(locale) = locale.map(tag).filter(|l| !matches!(l.as_str(), "" | "C" | "POSIX")) else {
    return Vec::new();
  };

  let english = |t: String| if matches!(t.as_str(), "C" | "POSIX") { "en".into() } else { t };
  let list: Vec<_> = list.split(':').map(tag).filter(|t| !t.is_empty()).map(english).collect();
  if list.is_empty() { vec![locale] } else { list }
}

/// A locale name's tag: `ru_RU.UTF-8` is `ru-RU`, `sr_RS@latin` `sr-Latn-RS` (gettext's script
/// modifiers); other modifiers (`@euro`) are dropped.
fn tag(name: &str) -> String {
  let (name, modifier) = name.split_once('@').unwrap_or((name, ""));
  let name = name.split('.').next().unwrap_or_default();
  let script = match modifier {
    "latin" => "Latn",
    "cyrillic" => "Cyrl",
    _ => "",
  };

  let (lang, region) = name.split_once('_').unwrap_or((name, ""));
  let parts = [lang, script, region].into_iter().filter(|p| !p.is_empty());
  parts.collect::<Vec<_>>().join("-")
}

/// Follows the portal's and GtkSettings' changes, each sent as [Event::Appearance] (the
/// runtime drops repeats).
pub fn watch() {
  let Some(a) = api() else { return };
  ZOOM.set(xft_zoom(a));
  super::app::displays::zoomed(ZOOM.get());
  // SAFETY: GTK's calls; the callbacks have the signals' signatures.
  unsafe {
    let settings = (a.f.gtk_settings_get_default)();
    if !settings.is_null() {
      theme_gtk();
      connect(settings, c"notify::gtk-theme-name", on_changed as Fp, 0);
      connect(settings, c"notify::gtk-application-prefer-dark-theme", on_changed as Fp, 0);
      connect(settings, c"notify::gtk-enable-animations", on_changed as Fp, 0);
      connect(settings, c"notify::gtk-xft-dpi", on_dpi as Fp, 0);
    }
  }

  if let Ok(bus) = dbus::session() {
    let cb = on_portal as Fp;
    dbus::subscribe(bus, PORTAL, SETTINGS, "SettingChanged", Some(PATH), cb, (null_mut(), null()));
  }
}

unsafe extern "C" fn on_changed(_: P, _: P, _: P) {
  super::app::tray::repaint();
  unsafe { deliver(null_mut()) };
}

unsafe extern "C" fn on_dpi(_: P, _: P, _: P) {
  let z = api().map_or(1.0, xft_zoom);
  if ZOOM.replace(z) != z {
    super::app::displays::zoomed(z);
    unsafe { refit(null_mut()) };
  }
}

/// Fits every window to the zoom now ([super::Win::fit]); while one is busy, again in a moment
/// (till then it keeps its own).
unsafe extern "C" fn refit(_: P) -> c_int {
  if each(|w| w.fit()) {
    let f = &api().expect("loaded before its callbacks").f;
    unsafe { (f.g_timeout_add)(100, refit as Fp, null_mut()) };
  }

  0
}

/// `SettingChanged(namespace, key, value)`: one in the appearance namespace.
unsafe extern "C" fn on_portal(_: P, _: S, _: S, _: S, _: S, args: P, _: P) {
  if Gv::borrowed(args).child(0).str() == NAMESPACE {
    theme_gtk();
    super::app::tray::repaint();
    unsafe { deliver(null_mut()) };
  }
}

/// Sends the appearance to every window now; while one is busy (a paste waits), again in a
/// moment.
unsafe extern "C" fn deliver(_: P) -> c_int {
  let look = appearance();
  let missed = each(|w| {
    w.send(Event::Appearance(look));
  });

  if missed {
    let f = &api().expect("loaded before its callbacks").f;
    unsafe { (f.g_timeout_add)(100, deliver as Fp, null_mut()) };
  }

  0
}

/// The portal's dark (`None` for no preference) and accent, by `ReadAll` of the appearance
/// namespace (`(a{sa{sv}})`: the namespaces, each a dictionary of its keys); nothing without a
/// portal.
fn portal() -> (Option<bool>, Option<[f32; 4]>) {
  let args = V::Tuple(vec![V::Array("s", vec![V::s(NAMESPACE)])]);
  let read = |bus| dbus::call(bus, PORTAL, PATH, SETTINGS, "ReadAll", args, TIMEOUT_MS);
  let Some(ns) = dbus::session().and_then(read).ok().and_then(|r| r.child(0).get(NAMESPACE)) else {
    return (None, None);
  };

  let scheme = ns.get("color-scheme").and_then(|v| dark_scheme(v.u32()));
  let accent = ns.get("accent-color").filter(|v| v.ty() == "(ddd)");
  (scheme, accent.and_then(|v| accent_rgb([0, 1, 2].map(|i| v.child(i).f64()))))
}

/// 1 is dark, 2 light, the rest no preference.
fn dark_scheme(n: u32) -> Option<bool> {
  match n {
    1 => Some(true),
    2 => Some(false),
    _ => None,
  }
}

/// An accent's channels in 0..1, as opaque sRGB; out of range is no accent.
fn accent_rgb(c: [f64; 3]) -> Option<[f32; 4]> {
  let ok = c.iter().all(|v| (0.0..=1.0).contains(v));
  ok.then(|| [c[0] as f32, c[1] as f32, c[2] as f32, 1.0])
}

/// GtkSettings' dark preference, or a dark theme's name.
fn gtk_dark(a: &Api) -> bool {
  let settings = unsafe { (a.f.gtk_settings_get_default)() };
  if settings.is_null() {
    return false;
  }

  let mut dark: c_int = 0;
  let d = c"gtk-application-prefer-dark-theme";
  // SAFETY: an int property, then the null that ends the list.
  unsafe { (a.g_object_get)(settings, d.as_ptr(), &mut dark, null::<c_char>()) };
  dark != 0 || dark_theme(&gtk_theme(a))
}

/// GtkSettings' `gtk-enable-animations` (XSETTINGS' `Gtk/EnableAnimations`, GSettings'
/// `enable-animations` on Wayland); on before GTK opened a display, as by default.
fn animates(a: &Api) -> bool {
  let settings = unsafe { (a.f.gtk_settings_get_default)() };
  if settings.is_null() {
    return true;
  }

  let mut on: c_int = 1;
  let p = c"gtk-enable-animations";
  // SAFETY: a gboolean property, then the null that ends the list.
  unsafe { (a.g_object_get)(settings, p.as_ptr(), &mut on, null::<c_char>()) };
  on != 0
}

/// GtkSettings' theme name; empty before GTK opened a display.
fn gtk_theme(a: &Api) -> String {
  let settings = unsafe { (a.f.gtk_settings_get_default)() };
  if settings.is_null() {
    return String::new();
  }

  let mut theme: *mut c_char = null_mut();
  // SAFETY: a string property, then the null that ends the list; the string is ours.
  unsafe {
    (a.g_object_get)(settings, c"gtk-theme-name".as_ptr(), &mut theme, null::<c_char>());
    let name = match theme.is_null() {
      true => String::new(),
      false => CStr::from_ptr(theme).to_string_lossy().into_owned(),
    };

    (a.f.g_free)(theme.cast::<c_void>());
    name
  }
}

fn dark_theme(name: &str) -> bool {
  name.to_lowercase().contains("dark")
}

/// How much bigger than its points everything is drawn: the desktop's text scale (GNOME's and
/// Cinnamon's text scaling factor, the DPI Xfce and Plasma on X11 set), as Chromium and Firefox
/// take it, over GDK's whole scale. 1 when the desktop sets none.
pub fn zoom() -> f32 {
  ZOOM.get()
}

/// GtkSettings' `gtk-xft-dpi` as a zoom ([dpi_zoom]).
fn xft_zoom(a: &Api) -> f32 {
  let settings = unsafe { (a.f.gtk_settings_get_default)() };
  if settings.is_null() {
    return 1.0;
  }

  let mut dpi: c_int = -1;
  // SAFETY: an int property, then the null that ends the list.
  unsafe { (a.g_object_get)(settings, c"gtk-xft-dpi".as_ptr(), &mut dpi, null::<c_char>()) };
  let scale = std::env::var("GDK_DPI_SCALE").ok().and_then(|s| s.trim().parse().ok());
  dpi_zoom(dpi, scale.unwrap_or(1.0))
}

/// `gtk-xft-dpi` (1024 × the DPI, GDK's whole scale left out; -1 unset) times `GDK_DPI_SCALE`,
/// as GTK takes its fonts' resolution (`settings_update_resolution`, gtk-3-24), over 96 DPI; to
/// the hundredth within GNOME's 0.5–3 (Xft rounds 1.2 × 96 down to 115.199).
fn dpi_zoom(dpi: c_int, scale: f32) -> f32 {
  let scale = if scale > 0.0 { scale } else { 1.0 };
  match dpi {
    ..=0 => 1.0,
    _ => ((dpi as f32 * scale / (96.0 * 1024.0)).clamp(0.5, 3.0) * 100.0).round() / 100.0,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn languages_from_the_variables() {
    let tags = |list, locale| tags(list, locale).join(" ");
    assert_eq!(tags("ru_RU:de", Some("en_US.UTF-8")), "ru-RU de");
    assert_eq!(tags("C.UTF-8:ru", Some("ru_RU.UTF-8")), "en ru");
    assert_eq!(tags("", Some("sr_RS@latin")), "sr-Latn-RS");
    assert_eq!(tags("sr@latin", Some("de_DE@euro")), "sr-Latn");
    assert_eq!(tags("", Some("uz_UZ.UTF-8@cyrillic")), "uz-Cyrl-UZ");
    assert_eq!(tags("", Some("C.UTF-8")), "");
    assert_eq!(tags("POSIX", None), "");
    assert_eq!(tags("ru", Some("C")), "");
    assert_eq!(tags("ru", None), "");
  }

  #[test]
  fn the_portal_and_themes_say_dark() {
    assert_eq!(dark_scheme(1), Some(true));
    assert_eq!(dark_scheme(2), Some(false));
    assert_eq!(dark_scheme(0), None);
    assert!(dark_theme("Adwaita-dark") && dark_theme("Breeze-Dark"));
    assert!(!dark_theme("Breeze") && !dark_theme("Yaru"));
  }

  /// The app's light or dark takes the OS's place, the accent kept, and GTK draws in it, else in
  /// the portal's; a dark theme's light one by its name.
  #[test]
  fn the_apps_scheme_takes_the_oss_place() {
    let os = system();
    for s in [ColorScheme::Light, ColorScheme::Dark] {
      SCHEME.set(Some(s));
      assert_eq!(appearance(), Appearance { scheme: s, ..os });
    }

    SCHEME.set(None);
    assert_eq!(appearance(), os);

    assert_eq!(prefer_dark(Some(ColorScheme::Light), Some(true)), Some(false), "the app's");
    assert_eq!(prefer_dark(Some(ColorScheme::Dark), None), Some(true));
    assert_eq!(prefer_dark(None, Some(true)), Some(true), "the portal's");
    assert_eq!(prefer_dark(None, None), None, "the session's");

    assert_eq!(light_theme("Yaru-dark"), Some("Yaru"));
    assert_eq!(light_theme("Breeze-Dark"), Some("Breeze"));
    assert_eq!(light_theme("Yaru-blue-dark"), Some("Yaru-blue"));
    assert_eq!(light_theme("Adwaita"), None);
    assert_eq!(light_theme("-dark"), None);
    assert_eq!(light_theme("Тёмная-dark"), Some("Тёмная"));
    assert!(installed("Adwaita"), "GTK's own");
    assert!(!installed("nimbo-no-such-theme"));
  }

  #[test]
  fn accents_in_range_only() {
    assert_eq!(accent_rgb([0.2, 0.4, 1.0]), Some([0.2, 0.4, 1.0, 1.0]));
    assert_eq!(accent_rgb([-1.0, -1.0, -1.0]), None, "unset");
    assert_eq!(accent_rgb([0.5, 2.0, 0.0]), None);
  }

  #[test]
  fn the_text_scale_zooms() {
    assert_eq!(dpi_zoom(-1, 1.0), 1.0, "unset");
    assert_eq!(dpi_zoom(96 * 1024, 1.0), 1.0);
    assert_eq!(dpi_zoom(144 * 1024, 1.0), 1.5);
    assert_eq!(dpi_zoom(117964, 1.0), 1.2, "Cinnamon's 1.2");
    assert_eq!(dpi_zoom(1000 * 1024, 1.0), 3.0);
    assert_eq!(dpi_zoom(192 * 1024, 0.5), 1.0, "GDK_DPI_SCALE");
    assert_eq!(dpi_zoom(96 * 1024, 0.0), 1.0, "GTK ignores 0");
  }
}
