// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A window as an app asks for it ([Config]): its title, size, icon, level ([WindowLevel]), an
//! overlay's place ([Anchor]), the content under the title bar, and that title bar as the platform
//! reports it ([TitleBar]); and the window as the app controls it from inside ([WindowControl])
//! and the OS tells it ([WindowState]).

use std::cell::Cell;
use std::time::Duration;

use crate::geom::{Point, Rect, Size};
use crate::locale::Localizations;
use crate::png::Png;
use crate::ui::UnitPoint;
#[cfg(doc)]
use crate::{AppInfo, Cx, Event, Main, Ui, Window, locale};

/// Where an overlay ([Config::overlay]) shows: centred across the work area (the screen
/// less the menu bar, the Dock or the taskbar) of the screen with the pointer, a margin in points
/// from its top or bottom edge, or in its middle; or at a tray icon ([Anchor::Icon]).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum Anchor {
  Top(f32),
  Center,
  Bottom(f32),
  /// At a tray icon's frame ([Tray::frame](crate::tray::Tray::frame)) as a tray window
  /// ([Config::tray_window]), wherever the pointer is; at the top edge where no app may place
  /// itself (Wayland with no XWayland). For a tray with no frame, the app picks an edge.
  Icon(Rect),
}

/// Points between a tray icon and the tray window at it, and between a window and the work area's
/// edges. An overlay at an icon touches it: clear around what it draws (a shadow, an arrow), its
/// drawing keeps the distance.
const GAP: f32 = 4.0;

impl Anchor {
  /// The top-left corner of a window of `size` in a work area of `area`, from the area's top
  /// left (y down), in whole points; an icon's frame from the same corner.
  pub fn offset(self, area: Size, size: Size) -> Point {
    self.at(Rect::new(0.0, 0.0, area.w, area.h), size)
  }

  /// The top-left corner of a window of `size` in work area `area`, both in screen points (y
  /// down) as an icon's frame, in whole points.
  pub(crate) fn at(self, area: Rect, size: Size) -> Point {
    let y = match self {
      Self::Top(margin) => margin,
      Self::Center => (area.h - size.h) / 2.0,
      Self::Bottom(margin) => area.h - size.h - margin,
      Self::Icon(icon) => return at_icon(icon, size, area, GAP),
    };

    Point::new(area.x + ((area.w - size.w) / 2.0).round(), area.y + y.round())
  }

  /// [Anchor::at] for an overlay: at an icon, right at its edge.
  pub(crate) fn flush(self, area: Rect, size: Size) -> Point {
    match self {
      Self::Icon(icon) => at_icon(icon, size, area, 0.0),
      _ => self.at(area, size),
    }
  }
}

/// The top-left corner of a window of `size` `gap` off icon `icon` in work area `area`: centred
/// under or over it (a menu bar, a taskbar), the icon's even pushed in from an edge; beside one
/// at a side; from a point inside, towards the middle.
fn at_icon(icon: Rect, size: Size, area: Rect, gap: f32) -> Point {
  let (right, bottom) = (area.x + area.w, area.y + area.h);
  let x = icon.x + (icon.w - size.w) / 2.0;
  let under = Point::new(x, icon.y + icon.h + gap);
  let above = Point::new(x, icon.y - size.h - gap);
  let (at, side) = match () {
    _ if icon.y + icon.h <= area.y + 1.0 => (under, false),
    _ if icon.y >= bottom - 1.0 => (above, false),
    _ if icon.x + icon.w <= area.x + 1.0 => (Point::new(icon.x + icon.w + gap, icon.y), true),
    _ if icon.x >= right - 1.0 => (Point::new(icon.x - size.w - gap, icon.y), true),
    _ if icon.y + icon.h / 2.0 < area.y + area.h / 2.0 => (under, false),
    _ => (above, false),
  };

  // Inside the area, its top-left corner first where the window is larger; `gap` off the edge
  // the icon is on.
  let (gx, gy) = if side { (gap, GAP) } else { (GAP, gap) };
  let fit = |v: f32, lo: f32, hi: f32| v.min(hi).max(lo);
  let x = fit(at.x, area.x + gx, right - size.w - gx);
  let y = fit(at.y, area.y + gy, bottom - size.h - gy);
  Point::new(x.round(), y.round())
}

/// The title bar a unified window's content runs under ([Config::unified]), as the platform
/// reports it ([Ui::titlebar]), in points from the content's top-left corner.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub struct TitleBar {
  pub height: f32,
  /// The window's title ([Config::title], or the last [WindowControl::set_title]).
  pub title: String,
  /// The window's own buttons over the content, macOS's traffic lights, all three; `None` while
  /// they don't show over it (in full screen they come down with the menu bar).
  pub buttons: Option<Rect>,
}

impl TitleBar {
  /// A title bar `height` high over a window titled `title`, the window's buttons at `buttons`:
  /// one a platform reports, or a test plays ([harness::mac_titlebar](crate::harness::mac_titlebar)
  /// plays macOS's).
  pub fn new(height: f32, title: impl Into<String>, buttons: Option<Rect>) -> Self {
    Self { height, title: title.into(), buttons }
  }
}

/// How the title bar of a window whose content runs under it ([Config::unified]) shows a
/// toolbar, as SwiftUI's `.windowToolbarStyle` ([Ui::window_toolbar_style]); in any other window
/// it changes nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum WindowToolbarStyle {
  /// The window's own: a toolbar's height while the view builds a toolbar at the window's top
  /// (nimbo's `ui.toolbar`), the title bar's alone otherwise.
  #[default]
  Automatic,
  /// A toolbar's height, the window's buttons centred in it, as AppKit's unified toolbar (macOS
  /// an empty `NSToolbar`): for a band of the view's own drawn at the window's top.
  Unified,
}

/// Where a window sits among the windows on screen, as SwiftUI's `WindowLevel`
/// ([Config::window_level], [WindowControl::set_level]). SwiftUI's `.desktop`, under every
/// window, has no counterpart on Windows and is left out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum WindowLevel {
  /// The window's own: a window's is [WindowLevel::Normal]; an overlay ([Config::overlay]) and a
  /// tray window ([Config::tray_window]) keep theirs, over every window, whatever the level.
  #[default]
  Automatic,
  /// Among the other apps' windows, the one in front on top.
  Normal,
  /// Above every app's normal windows, as a note or a timer kept in view, active or not. Not on
  /// Wayland ([WindowLevel::available]).
  Floating,
}

/// A window's title and initial content size in points; the harness renders at this size.
pub struct Config {
  pub(crate) title: &'static str,
  pub(crate) size: Size,
  /// The least content size the window resizes to, in points ([Config::min]).
  pub(crate) min_size: Size,
  /// The largest, if any ([Config::max]).
  pub(crate) max_size: Option<Size>,
  /// The window can be resized (the default).
  pub(crate) resizable: bool,
  /// Opened without showing ([Config::hidden]) until [Window::front].
  pub(crate) hidden: bool,
  /// An overlay and where it shows ([Config::overlay]); `None` for a window.
  pub(crate) overlay: Option<Anchor>,
  /// The overlay takes the pointer ([Config::allows_hit_testing]).
  pub(crate) hit_testing: bool,
  /// The content runs under the title bar ([Config::unified]).
  pub(crate) unified: bool,
  /// The window's icon off macOS ([Config::icon], [Config::png_icon]).
  pub(crate) icon: Option<WindowIcon>,
  /// The app's translations ([Config::localizations]).
  pub(crate) localizations: Localizations,
  /// A tray window and its icon's frame ([Config::tray_window]); `None` for any other.
  pub(crate) tray: Option<Rect>,
  /// The name its frame is kept under ([Config::frame_autosave_name]).
  pub(crate) autosave: Option<&'static str>,
  /// Where it opens with no frame kept ([Config::default_position]); `None` centres it.
  pub(crate) position: Option<UnitPoint>,
  /// Its level among the windows ([Config::window_level]).
  pub(crate) level: WindowLevel,
}

/// A window's icon off macOS: the side and straight RGBA pixels of a square ([Config::icon]), or a
/// PNG ([Config::png_icon]).
#[derive(Clone, Copy)]
#[cfg_attr(target_os = "macos", expect(dead_code, reason = "a macOS window has no icon"))]
pub(crate) enum WindowIcon {
  Pixels(u32, &'static [u8]),
  Png(Png),
}

/// A window's id and the icon it shows, the app's or its own ([Main::set_icon]).
pub(crate) type ShownIcon = (u64, Option<WindowIcon>);

#[cfg_attr(target_os = "macos", expect(dead_code, reason = "a macOS window has no icon"))]
impl WindowIcon {
  /// Its side and pixels, a PNG's decoded now.
  pub(crate) fn rgba(self) -> (u32, &'static [u8]) {
    match self {
      Self::Pixels(side, px) => (side, px),
      Self::Png(png) => png.square(),
    }
  }
}

impl Config {
  /// The least content size by default: room for a small form.
  pub const MIN_SIZE: Size = Size::new(320.0, 240.0);

  pub const fn new(title: &'static str, w: f32, h: f32) -> Self {
    let (size, min_size) = (Size::new(w, h), Self::MIN_SIZE);
    let (resizable, hidden, overlay, unified, icon) = (true, false, None, false, None);
    Self {
      title,
      size,
      min_size,
      max_size: None,
      resizable,
      hidden,
      overlay,
      hit_testing: false,
      unified,
      icon,
      localizations: "",
      tray: None,
      autosave: None,
      position: None,
      level: WindowLevel::Automatic,
    }
  }

  /// The app's translations ([crate::t!]): `include_str!("../locales.toml")`, every language in
  /// one file (the crate's doc has it), read for the language in use as a string first shows. The
  /// last window opened with any gives every window them, or [Main::set_localizations].
  pub const fn localizations(self, file: Localizations) -> Self {
    Self { localizations: file, ..self }
  }

  pub const fn title(&self) -> &'static str {
    self.title
  }

  /// The initial content size in points: the harness's (`Harness::new(app, CONFIG.size(), 2.0)`).
  pub const fn size(&self) -> Size {
    self.size
  }

  pub const fn is_resizable(&self) -> bool {
    self.resizable
  }

  pub const fn is_hidden(&self) -> bool {
    self.hidden
  }

  /// Where the overlay shows ([Config::overlay]); `None` for a window.
  pub const fn get_overlay(&self) -> Option<Anchor> {
    self.overlay
  }

  /// The overlay takes the pointer ([Config::allows_hit_testing]).
  pub const fn is_hit_testable(&self) -> bool {
    self.hit_testing
  }

  /// The content runs under the title bar ([Config::unified]).
  pub const fn is_unified(&self) -> bool {
    self.unified
  }

  /// The app's translations ([Config::localizations]).
  pub const fn get_localizations(&self) -> Localizations {
    self.localizations
  }

  /// Keeps the window's frame in the app's settings ([crate::defaults]) under `name`, as AppKit's
  /// `setFrameAutosaveName(_:)`: saved as it moves, resizes or zooms, restored as it opens and
  /// held to the displays there are then. Its display (by name), its place on it, its size and
  /// whether it is zoomed; not full screen nor minimized, nor its place on Wayland, where the
  /// compositor places windows. A display gone, it opens on the main one, centred. One window per
  /// name: another opened while one is open opens at its default place and keeps nothing.
  /// Overlays and tray windows keep none.
  pub const fn frame_autosave_name(self, name: &'static str) -> Self {
    Self { autosave: Some(name), ..self }
  }

  /// The name the window's frame is kept under ([Config::frame_autosave_name]).
  pub const fn autosave_name(&self) -> Option<&'static str> {
    self.autosave
  }

  /// Where the window opens with no frame kept, as SwiftUI's `defaultPosition(_:)`: its own
  /// point `p` on the same point of the main display's visible frame (the screen less the menu
  /// bar, the Dock, the taskbar), [UnitPoint::TOP] at the top edge's middle. Centred by default
  /// (macOS a little above the middle, as AppKit's `center()`). Not on Wayland.
  pub const fn default_position(self, p: UnitPoint) -> Self {
    Self { position: Some(p), ..self }
  }

  /// The least content size the user can resize the window to, [Config::MIN_SIZE] unless set.
  pub const fn min_size(self, w: f32, h: f32) -> Self {
    Self { min_size: Size::new(w, h), ..self }
  }

  /// The least content size as the platform applies it: never more than the initial size.
  pub const fn min(&self) -> Size {
    Size::new(self.min_size.w.min(self.size.w), self.min_size.h.min(self.size.h))
  }

  /// The largest content size the user can resize the window to, as AppKit's `contentMaxSize`;
  /// none by default. A zoom keeps to it (Windows and GNOME in the screen's top-left corner;
  /// Xfce zooms no window that can't fill the screen), full screen on macOS and GNOME too.
  pub const fn max_size(self, w: f32, h: f32) -> Self {
    Self { max_size: Some(Size::new(w, h)), ..self }
  }

  /// The largest content size as the platform applies it: never less than the initial size.
  pub const fn max(&self) -> Option<Size> {
    match self.max_size {
      Some(m) => Some(Size::new(m.w.max(self.size.w), m.h.max(self.size.h))),
      None => None,
    }
  }

  /// A window of a fixed size: a calculator, a dialog.
  pub const fn fixed(self) -> Self {
    Self { resizable: false, ..self }
  }

  /// The window's level as it opens, as SwiftUI's `.windowLevel(_:)`; [WindowControl::set_level]
  /// changes it later. None for an overlay or a tray window, above all already. macOS
  /// `NSWindow.level`, Windows topmost, GTK keep-above, none on Wayland ([WindowLevel::available]).
  pub const fn window_level(self, level: WindowLevel) -> Self {
    Self { level, ..self }
  }

  /// The icon in the window's title bar and taskbar entry on Windows and X11: `side` × `side`
  /// pixels of straight RGBA, rows top-down (256 serves every size the system shows). macOS
  /// shows the bundle's icon; Wayland the one of the app's `.desktop` entry, found by the app id
  /// ([AppInfo::id]). The app's icon goes over it while one is set ([Main::set_icon]).
  pub const fn icon(self, side: u32, px: &'static [u8]) -> Self {
    assert!(px.len() == side as usize * side as usize * 4, "an icon is side² RGBA pixels");
    Self { icon: Some(WindowIcon::Pixels(side, px)), ..self }
  }

  /// [Config::icon] from a square PNG the app ships, decoded as the first window opens (not on
  /// macOS): `Png::icon(include_bytes!("icon.png"))` for the app's icon, its margin cut.
  pub const fn png_icon(self, png: Png) -> Self {
    Self { icon: Some(WindowIcon::Png(png)), ..self }
  }

  /// A window [Main::open] makes without showing it, until [Window::front].
  pub const fn hidden(self) -> Self {
    Self { hidden: true, ..self }
  }

  /// The title bar is part of the content, as in a macOS preferences window: the content runs
  /// under it and its size is the window's, the app draws the title in the band at the top
  /// ([Ui::titlebar]) and moves the window from its empty parts
  /// ([Ui::drags_window]); `Ui::toolbar_tabs` does both. A `Ui::toolbar` gives the title bar a
  /// toolbar's height, its items beside the window's buttons, as
  /// [WindowToolbarStyle::Unified] ([Ui::window_toolbar_style]) does for a band of the view's own:
  /// this window's content under its title bar is what that style shapes.
  ///
  /// Per OS: macOS a full-size content view under a transparent title bar, its title hidden (the
  /// Window menu and Mission Control still show it), the traffic lights over the content; with a
  /// toolbar, an empty unified `NSToolbar` that makes the bar 52 high with the lights centred in
  /// it, as Finder's and Notes', hidden in full screen. Windows and Linux keep their title bar:
  /// [Ui::titlebar] is `None` there.
  pub const fn unified(self) -> Self {
    Self { unified: true, ..self }
  }

  /// An overlay, a HUD over everything: no frame, transparent where the app draws nothing
  /// (so is its shot: [Harness::set_transparent](crate::Harness::set_transparent)), of a fixed
  /// size; it never activates the app or takes the keys, the mouse goes through it (unless
  /// [Config::allows_hit_testing], and then still where it draws nothing), it shows on every
  /// Space and over full-screen apps.
  /// [Window::front] shows it at `anchor` (again at each call), [Window::hide] hides it. Size it to
  /// the widest the app draws, as it draws its own shape and shadow inside. A window is an overlay
  /// or a tray window ([Config::tray_window]), not both: the later call wins.
  ///
  /// Per OS: macOS a borderless non-activating `NSPanel` at the status bar level. Windows a
  /// layered, click-through, topmost tool window with no activation, shown on the current
  /// virtual desktop. Linux on X11 an override-redirect popup (above all, on every workspace);
  /// on Wayland, where an app can't place itself, a layer-shell surface (`libgtk-layer-shell`,
  /// if installed: wlroots compositors, KDE) on the overlay layer at the anchor, on the output
  /// the compositor picks, but at an icon XWayland's popup, as a tray window; without it (GNOME)
  /// a borderless toplevel that the compositor places and may focus and stack as any window.
  pub const fn overlay(self, anchor: Anchor) -> Self {
    Self { overlay: Some(anchor), tray: None, resizable: false, ..self }
  }

  /// Whether an overlay ([Config::overlay]) takes the pointer, as SwiftUI's `.allowsHitTesting`:
  /// `true` gives it clicks, hover, scrolling and the pointer's shape (the pointing hand over a
  /// button while another app is active too), yet it never activates the app or takes the keys
  /// from the app in front. It takes the pointer where it draws, a pixel of alpha above 0 (its
  /// shadow too), and lets it through to what is below where it draws nothing, as each frame
  /// draws, on every OS. `false`, the default, lets the mouse through; for a window or a tray
  /// window it means nothing.
  ///
  /// Per OS: macOS a panel that doesn't ignore the mouse, with an event shape of what it draws
  /// (WindowServer's private `CGSSetWindowEventShape`, as it takes the pointer over all of a
  /// layer-backed window), the app let set the cursor from the background (its private
  /// `SetsCursorInBackground`; only overlays set it then). Windows not click-through, its clicks
  /// activating nothing; a layered window lets the pointer through its clear pixels. Linux an
  /// input shape of what it draws: the popup on X11 and XWayland and the layer surface take no
  /// focus; GNOME's toplevel with no XWayland takes it ([Main::overlay_takes_focus]).
  pub const fn allows_hit_testing(self, yes: bool) -> Self {
    Self { hit_testing: yes, ..self }
  }

  /// A window at a tray icon, as SwiftUI's `MenuBarExtra` with `.window` style: at `icon`, the
  /// frame [Tray::on_click](crate::tray::Tray::on_click) gives, centred under a menu bar's icon
  /// (not at its left) or above a taskbar's; no title bar, fixed, over the other windows, out of
  /// the Dock and the taskbar. It takes the keys as it shows and closes as it loses them, as a
  /// menu does, the app keeping what it shows. Wayland places no window: it opens on XWayland,
  /// else where the compositor puts it. It replaces an overlay asked before: the later call wins.
  pub const fn tray_window(self, icon: Rect) -> Self {
    Self { tray: Some(icon), overlay: None, resizable: false, ..self }
  }
}

/// A window as the OS last told it ([WindowControl::state], [Window::state]); [Event::Window]
/// each time it changes: moved, resized, minimized, zoomed, in or out of full screen.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct WindowState {
  /// The window frame's top-left corner in points from the main screen's, y down, as
  /// [WindowControl::set_position] takes it; kept while minimized, `None` on Wayland. Windows
  /// counts the invisible resize borders in, a few points left of the frame drawn.
  pub position: Option<Point>,
  /// The content size in points, as [Cx::size].
  pub size: Size,
  /// In the Dock or the taskbar ([WindowControl::minimize]); Wayland never tells.
  pub minimized: bool,
  /// Zoomed, maximized to the screen ([WindowControl::zoom]); never while in full screen.
  pub zoomed: bool,
  /// In full screen ([WindowControl::toggle_full_screen]).
  pub full_screen: bool,
}

/// What an app asks of its window ([WindowControl]), for the platform to do after the event or
/// frame that asked, outside the app.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Control {
  Title(String),
  Center,
  Position(Point),
  /// A place on a display of this scale ([Control::Frame]): Windows, whose displays' points may
  /// overlap ([crate::system::displays]), takes it at that scale.
  Place(Point, f32),
  Minimize,
  Zoom,
  FullScreen,
  Level(WindowLevel),
  Close,
  /// The frame a window opens with ([Config::frame_autosave_name]): its top-left, content size,
  /// zoom and its display's scale, asked as the app would ask them; then its frame kept under the
  /// name, if any.
  Frame(Point, Size, bool, f32),
  Autosave(&'static str),
  /// The press-twice hint ([crate::Main::set_warn_before_quitting]) over the window for so
  /// long: the runtime draws it, the platform never sees it.
  Hint(String, Duration),
}

/// The window the app runs in, from inside it ([Ui::window], [Cx::window]), as AppKit's
/// `NSWindow` has it: the OS does what the app asks after the event or the frame, and tells the
/// outcome as [Event::Window]; [Window] asks the same from outside. An overlay
/// ([Config::overlay]) keeps to its anchor: only its title changes.
#[derive(Debug, Default)]
pub struct WindowControl {
  pub(crate) asked: Vec<Control>,
  /// The title asked last: asking it again is nothing new, so a view may ask every frame.
  title: Option<String>,
  /// The level asked last, the same.
  level: Option<WindowLevel>,
  pub(crate) state: WindowState,
  /// The view read the state since the last frame: a change redraws it.
  pub(crate) read: Cell<bool>,
}

impl WindowControl {
  /// The window as the OS last told ([WindowState]); a view that reads it is drawn again when it
  /// changes.
  pub fn state(&self) -> WindowState {
    self.read.set(true);
    self.state
  }

  /// The window's title from now on, as SwiftUI's `.navigationTitle`; a unified window's
  /// [TitleBar] follows. Asking the title asked last is nothing new, so a view may ask every
  /// frame.
  pub fn set_title(&mut self, title: impl Into<String>) {
    let title = title.into();
    if self.title.as_ref() != Some(&title) {
      self.title = Some(title.clone());
      self.asked.push(Control::Title(title));
    }
  }

  /// Centres the window on its screen, as AppKit's `center()` (a little above the middle there,
  /// the middle of the work area elsewhere). Nothing while minimized, zoomed or in full screen,
  /// nor on Wayland, where the compositor places windows.
  pub fn center(&mut self) {
    self.asked.push(Control::Center);
  }

  /// Moves the window's top-left corner to `at` ([WindowState::position]), as AppKit's
  /// `setFrameTopLeftPoint`. Nothing while minimized, zoomed or in full screen, nor on Wayland.
  pub fn set_position(&mut self, at: Point) {
    self.asked.push(Control::Position(at));
  }

  /// Minimizes the window into the Dock or the taskbar, as AppKit's `miniaturize`;
  /// [Window::front] brings it back.
  pub fn minimize(&mut self) {
    self.asked.push(Control::Minimize);
  }

  /// Zooms the window to fill the screen (maximizes it), or back to its size before, as AppKit's
  /// `zoom`, the window's green button. Nothing for a fixed window ([Config::fixed]).
  pub fn zoom(&mut self) {
    self.asked.push(Control::Zoom);
  }

  /// Takes the window into full screen, or out of it, as AppKit's `toggleFullScreen` (macOS a
  /// Space of its own; Windows the whole monitor, no frame or taskbar; Linux the window
  /// manager's). Nothing for a fixed window ([Config::fixed]).
  pub fn toggle_full_screen(&mut self) {
    self.asked.push(Control::FullScreen);
  }

  /// The window's level from now on ([Config::window_level]), as AppKit's `NSWindow.level`.
  /// Asking the level asked last is nothing new, so a view may ask every frame.
  pub fn set_level(&mut self, level: WindowLevel) {
    if self.level != Some(level) {
      self.level = Some(level);
      self.asked.push(Control::Level(level));
    }
  }

  /// Closes the window once this event or frame is done, without asking, as AppKit's `close()`:
  /// its app drops and its close callback runs ([Window::on_close]). The answer to a close the
  /// app held ([Event::CloseRequest]).
  pub fn close(&mut self) {
    self.asked.push(Control::Close);
  }

  /// Asks `c` for an app outside the window ([Window]), as the app itself would.
  pub(crate) fn ask(&mut self, c: Control) {
    match c {
      Control::Title(t) => self.set_title(t),
      Control::Level(l) => self.set_level(l),
      c => self.asked.push(c),
    }
  }

  /// The OS tells the window's state: whether it is new.
  pub(crate) fn told(&mut self, s: WindowState) -> bool {
    std::mem::replace(&mut self.state, s) != s
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A HUD 200x40 in a 1000x600 work area: centred across, 20 points off the edge.
  #[test]
  fn anchors_place_in_the_work_area() {
    let (area, size) = (Size::new(1000.0, 600.0), Size::new(200.0, 40.5));
    assert_eq!(Anchor::Top(20.0).offset(area, size), Point::new(400.0, 20.0));
    assert_eq!(Anchor::Bottom(20.0).offset(area, size), Point::new(400.0, 540.0));
    assert_eq!(Anchor::Center.offset(area, size), Point::new(400.0, 280.0));
  }

  /// On a screen whose work area starts off the origin (a second screen, a menu bar above), the
  /// edges count from the area's corner; an icon's frame is in the same screen points.
  #[test]
  fn anchors_place_in_screen_points() {
    let (area, size) = (Rect::new(1440.0, 24.0, 1000.0, 600.0), Size::new(200.0, 40.0));
    assert_eq!(Anchor::Top(8.0).at(area, size), Point::new(1840.0, 32.0));
    assert_eq!(Anchor::Bottom(44.0).at(area, size), Point::new(1840.0, 540.0));
    let icon = Rect::new(2200.0, 0.0, 30.0, 24.0);
    assert_eq!(Anchor::Icon(icon).at(area, size), Point::new(2115.0, 28.0));
    // From the area's own corner, as an offset.
    let icon = Rect::new(760.0, -24.0, 30.0, 24.0);
    assert_eq!(Anchor::Icon(icon).offset(Size::new(1000.0, 600.0), size), Point::new(675.0, 4.0));
  }

  /// The menu bar's icon at 1000, 0 (24 high), the work area under it.
  const MAC: Rect = Rect::new(0.0, 24.0, 1440.0, 876.0);

  #[test]
  fn under_a_menu_bar_centred() {
    let icon = Rect::new(1000.0, 0.0, 30.0, 24.0);
    assert_eq!(Anchor::Icon(icon).at(MAC, Size::new(300.0, 200.0)), Point::new(865.0, 28.0));
    // Near the screen's right edge it moves left, inside.
    let icon = Rect::new(1400.0, 0.0, 30.0, 24.0);
    assert_eq!(Anchor::Icon(icon).at(MAC, Size::new(300.0, 200.0)), Point::new(1136.0, 28.0));
  }

  /// A wide window at an icon near the right end of a 1920-wide menu bar, where one at the icon's
  /// left wouldn't fit: its middle stays at the icon's, not where the screen's edge pushes it.
  #[test]
  fn wide_near_the_right_end_stays_on_its_icon() {
    let area = Rect::new(0.0, 24.0, 1920.0, 1056.0);
    let icon = Rect::new(1495.0, 0.0, 22.0, 24.0);
    let at = Anchor::Icon(icon).at(area, Size::new(440.0, 160.0));
    assert!((at.x + 220.0 - (icon.x + icon.w / 2.0)).abs() <= 2.0, "{at:?}");
    assert_eq!(at.y, 28.0);
  }

  /// An overlay touches its icon, under a menu bar or above a taskbar; the edges keep their gap.
  #[test]
  fn an_overlay_touches_its_icon() {
    let icon = Rect::new(1000.0, 0.0, 30.0, 24.0);
    assert_eq!(Anchor::Icon(icon).flush(MAC, Size::new(300.0, 200.0)), Point::new(865.0, 24.0));
    let area = Rect::new(0.0, 0.0, 1920.0, 1032.0);
    let icon = Rect::new(1700.0, 1040.0, 24.0, 32.0);
    assert_eq!(Anchor::Icon(icon).flush(area, Size::new(320.0, 240.0)), Point::new(1552.0, 792.0));
    let at_the_corner = Rect::new(1900.0, 1040.0, 24.0, 32.0);
    assert_eq!(Anchor::Icon(at_the_corner).flush(area, Size::new(320.0, 240.0)).x, 1596.0);
    assert_eq!(Anchor::Top(8.0).flush(MAC, Size::new(300.0, 200.0)), Point::new(570.0, 32.0));
  }

  /// Windows: the taskbar at the bottom (the area ends at 1032 of 1080), on the left, on the right.
  #[test]
  fn above_a_taskbar_centred() {
    let area = Rect::new(0.0, 0.0, 1920.0, 1032.0);
    let icon = Rect::new(1700.0, 1040.0, 24.0, 32.0);
    assert_eq!(Anchor::Icon(icon).at(area, Size::new(320.0, 240.0)), Point::new(1552.0, 788.0));
    let at_the_corner = Rect::new(1900.0, 1040.0, 24.0, 32.0);
    assert_eq!(Anchor::Icon(at_the_corner).at(area, Size::new(320.0, 240.0)).x, 1596.0);

    let left = Rect::new(48.0, 0.0, 1872.0, 1080.0);
    let icon = Rect::new(8.0, 900.0, 32.0, 24.0);
    assert_eq!(Anchor::Icon(icon).at(left, Size::new(320.0, 240.0)), Point::new(52.0, 836.0));
    let right = Rect::new(0.0, 0.0, 1872.0, 1080.0);
    let icon = Rect::new(1880.0, 100.0, 32.0, 24.0);
    assert_eq!(Anchor::Icon(icon).at(right, Size::new(320.0, 240.0)), Point::new(1548.0, 100.0));
  }

  /// A point inside the area (a Linux panel's click, the overflow's icon): towards the middle.
  #[test]
  fn from_a_point_inside_towards_the_middle() {
    let area = Rect::new(0.0, 32.0, 1920.0, 1048.0);
    let top = Rect::new(900.0, 40.0, 0.0, 0.0);
    assert_eq!(Anchor::Icon(top).at(area, Size::new(200.0, 100.0)), Point::new(800.0, 44.0));
    let bottom = Rect::new(900.0, 1000.0, 0.0, 0.0);
    assert_eq!(Anchor::Icon(bottom).at(area, Size::new(200.0, 100.0)), Point::new(800.0, 896.0));
  }

  /// A window larger than the area keeps its top-left corner in it.
  #[test]
  fn too_large_keeps_its_corner_in() {
    let icon = Rect::new(1000.0, 0.0, 30.0, 24.0);
    assert_eq!(Anchor::Icon(icon).at(MAC, Size::new(2000.0, 2000.0)), Point::new(4.0, 28.0));
  }

  /// The most is never under the initial size, as the least is never over it.
  #[test]
  fn the_max_size_holds_the_initial_one() {
    let cfg = Config::new("", 400.0, 300.0);
    assert_eq!(cfg.max(), None);
    assert_eq!(cfg.max_size(800.0, 200.0).max(), Some(Size::new(800.0, 300.0)));
  }

  /// A window is an overlay or a tray window, the later call winning, the same on every OS.
  #[test]
  fn an_overlay_and_a_tray_window_exclude_each_other() {
    let (cfg, icon) = (|| Config::new("", 200.0, 100.0), Rect::new(10.0, 0.0, 24.0, 24.0));
    let tray = cfg().overlay(Anchor::Center).tray_window(icon);
    assert_eq!((tray.overlay, tray.tray), (None, Some(icon)));
    let overlay = cfg().tray_window(icon).overlay(Anchor::Center);
    assert_eq!((overlay.overlay, overlay.tray), (Some(Anchor::Center), None));
  }

  /// A title asked again, from the view or from outside, is nothing new; the rest always are.
  #[test]
  fn a_title_asked_again_is_nothing_new() {
    let mut w = WindowControl::default();
    w.set_title("A");
    w.ask(Control::Title("A".into()));
    w.zoom();
    w.ask(Control::Zoom);
    w.set_title("B");
    let t = |s: &str| Control::Title(s.into());
    assert_eq!(w.asked, [t("A"), Control::Zoom, Control::Zoom, t("B")]);
    assert!(!w.read.get());
    w.state();
    assert!(w.read.get());
  }

  /// A level asked again, from the view or from outside, is nothing new.
  #[test]
  fn a_level_asked_again_is_nothing_new() {
    let mut w = WindowControl::default();
    w.set_level(WindowLevel::Floating);
    w.ask(Control::Level(WindowLevel::Floating));
    w.set_level(WindowLevel::Automatic);
    w.ask(Control::Level(WindowLevel::Floating));
    let l = Control::Level;
    let want = [l(WindowLevel::Floating), l(WindowLevel::Automatic), l(WindowLevel::Floating)];
    assert_eq!(w.asked, want);
    let cfg = Config::new("", 200.0, 100.0);
    assert_eq!(cfg.level, WindowLevel::Automatic);
    assert_eq!(cfg.window_level(WindowLevel::Floating).level, WindowLevel::Floating);
  }
}
