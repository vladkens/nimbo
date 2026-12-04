// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A window's frame kept between launches ([Config::frame_autosave_name]) and where a window opens
//! with none ([Config::default_position]): the frame read from the app's settings and held to the
//! displays there are now as the window opens ([open]), then written as the OS tells it changed
//! ([told]). A frame kept is its display's name and corner (of two of one name, the nearer is
//! it), its top-left from that corner, its content size and whether it was zoomed, the frame
//! under a zoom kept as AppKit keeps it.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use crate::defaults::{UserDefaults, Value};
use crate::geom::{Point, Rect, Size};
use crate::system::{self, Display};
use crate::ui::UnitPoint;
use crate::window::{Config, WindowState};

/// The title bar's room over the content (the frame's place is the window's, its size the
/// content's), and how much of the window stays on the visible frame across.
const TITLE: f32 = 28.0;
const GRIP: f32 = 40.0;
/// How long a frame holds before it is the one under a zoom: AppKit animates a zoom, telling
/// each frame on the way, none held this long.
const SETTLE: Duration = Duration::from_millis(250);
/// How long the displays read for a frame serve the next: a move or a resize tells each step.
const FRESH: Duration = Duration::from_millis(500);

/// Where a window opens: its frame's top-left as [WindowState::position] has it, its content
/// size, zoomed, and the scale of the display it is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Place {
  pub at: Point,
  pub size: Size,
  pub zoomed: bool,
  pub scale: f32,
}

/// A frame as kept: on display `display` with its corner at `corner`, `at` from it.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
  display: String,
  corner: Point,
  at: Point,
  size: Size,
  zoomed: bool,
}

impl Kept {
  /// A list of the display's name and corner, the place, the size and the zoom.
  fn to_value(&self) -> Value {
    let n = |v: f32| Value::Float(v.into());
    let (corner, at, size) = (self.corner, self.at, self.size);
    let place = [n(corner.x), n(corner.y), n(at.x), n(at.y), n(size.w), n(size.h)];
    let head = [Value::String(self.display.clone())];
    Value::List(head.into_iter().chain(place).chain([Value::Bool(self.zoomed)]).collect())
  }

  fn from_value(v: &Value) -> Option<Self> {
    let Value::List(l) = v else { return None };
    let n = |i: usize| match l.get(i) {
      Some(Value::Float(v)) => Some(*v as f32),
      Some(Value::Int(v)) => Some(*v as f32),
      _ => None,
    };
    let (Some(Value::String(display)), Some(Value::Bool(zoomed))) = (l.first(), l.get(7)) else {
      return None;
    };

    let (corner, at) = (Point::new(n(1)?, n(2)?), Point::new(n(3)?, n(4)?));
    let size = Size::new(n(5)?, n(6)?);
    Some(Self { display: display.clone(), corner, at, size, zoomed: *zoomed })
  }
}

/// An open window that keeps its frame under `name`: the frame kept last and since when, and
/// the last one that held, to keep under a zoom.
struct Open {
  id: u64,
  name: &'static str,
  kept: Option<Kept>,
  since: Instant,
  under: Option<Kept>,
}

impl Open {
  /// State `s` told at `now`, with the window's scale: the frame to write, when it changed.
  fn told(&mut self, s: Told, now: Instant, displays: &[Display]) -> Option<Kept> {
    if let Some(k) = self.kept.as_ref().filter(|k| !k.zoomed && now - self.since >= SETTLE) {
      self.under = Some(k.clone());
    }

    let next = keep(self.kept.as_ref(), self.under.as_ref(), s, displays)?;
    (self.kept, self.since) = (Some(next.clone()), now);
    Some(next)
  }

  /// State `s` told before the window kept its frame: with none kept, the frame a first zoom
  /// comes back to, written only with it.
  fn began(&mut self, s: Told, displays: &[Display]) {
    let (st, _) = s;
    let normal = !(st.minimized || st.full_screen || st.zoomed) && st.size.w > 0.0;
    if self.under.is_none() && normal {
      self.under = keep(None, None, s, displays);
    }
  }
}

/// A window's state as told ([WindowState]), and its scale.
type Told = (WindowState, f32);

thread_local! {
  /// The open windows that keep their frame.
  static OPEN: RefCell<Vec<Open>> = const { RefCell::new(Vec::new()) };
  /// The displays read last, and when.
  static DISPLAYS: RefCell<Option<(Instant, Vec<Display>)>> = const { RefCell::new(None) };
}

fn key(name: &str) -> String {
  format!("window.{name}")
}

/// Where a window of `cfg` opens, and whether it keeps its frame: under its name when no open
/// window has it (claimed until the window that [opened] closes, [closed]), its kept frame held
/// to the displays now, else its default position; `None` where the platform centres it. Neither
/// for an overlay or a tray window.
pub(crate) fn open(cfg: &Config) -> (Option<Place>, Option<&'static str>) {
  if cfg.overlay.is_some() || cfg.tray.is_some() {
    return (None, None);
  }

  let taken = |name: &str| OPEN.with_borrow(|o| o.iter().any(|w| w.name == name));
  let name = cfg.autosave_name().filter(|n| !taken(n));
  let value = name.and_then(|n| UserDefaults::standard().value(&key(n)));
  let kept = value.as_ref().and_then(Kept::from_value);
  if let Some(name) = name {
    let (since, under) = (Instant::now(), kept.clone());
    OPEN.with_borrow_mut(|o| o.push(Open { id: 0, name, kept: kept.clone(), since, under }));
  }

  let displays = system::displays();
  let place = match &kept {
    Some(k) => restore(k, &displays, cfg),
    None => cfg.position.and_then(|p| default(p, &displays, cfg)),
  };

  (place, name)
}

/// The window that claimed `name` opened as `id`.
pub(crate) fn opened(name: &str, id: u64) {
  OPEN.with_borrow_mut(|o| o.iter_mut().filter(|w| w.name == name).for_each(|w| w.id = id));
}

/// Window `id` closed: its name is free again.
pub(crate) fn closed(id: u64) {
  OPEN.with_borrow_mut(|o| o.retain(|w| w.id != id));
}

/// The OS told the window kept under `name`, at `scale`, its state `s` ([crate::Event::Window]):
/// its frame written when it changed; nothing while minimized or in full screen.
pub(crate) fn told(name: &str, s: WindowState, scale: f32) {
  if s.minimized || s.full_screen {
    return;
  }

  let now = Instant::now();
  let displays = displays(now);
  let next = OPEN.with_borrow_mut(|o| {
    o.iter_mut().find(|w| w.name == name).and_then(|w| w.told((s, scale), now, &displays))
  });
  if let Some(next) = next {
    UserDefaults::standard().keep(&key(name), next.to_value());
  }
}

/// The window kept under `name` begins to keep it in state `s` at `scale`, as the OS told it
/// before ([Open::began]).
pub(crate) fn began(name: &str, s: WindowState, scale: f32) {
  let displays = displays(Instant::now());
  OPEN.with_borrow_mut(|o| {
    o.iter_mut().filter(|w| w.name == name).for_each(|w| w.began((s, scale), &displays));
  });
}

/// The displays at `now`: those read less than [FRESH] before, else read again.
fn displays(now: Instant) -> Vec<Display> {
  let fresh =
    DISPLAYS.with_borrow(|d| d.as_ref().filter(|d| now - d.0 < FRESH).map(|d| d.1.clone()));
  fresh.unwrap_or_else(|| {
    let list = system::displays();
    DISPLAYS.set(Some((now, list.clone())));
    list
  })
}

/// The frame to keep after `last` for state `s` of a window at its scale on `displays`, when it
/// changed: zoomed, the one `under` the zoom (else the last); else its place on the display it
/// is on (its title bar's middle's, of the window's scale where displays' points overlap; the
/// main one's on Wayland, which tells no place).
fn keep(last: Option<&Kept>, under: Option<&Kept>, s: Told, displays: &[Display]) -> Option<Kept> {
  let (s, scale) = s;
  if s.minimized || s.full_screen {
    return None;
  }

  let next = match under.or(last).filter(|_| s.zoomed) {
    Some(k) => Kept { zoomed: true, ..k.clone() },
    None => {
      let at = s.position.unwrap_or(Point::new(0.0, 0.0));
      let mid = Point::new(at.x + s.size.w / 2.0, at.y + TITLE / 2.0);
      let hit = |d: &&Display| d.frame.contains(mid);
      let on = displays.iter().find(|d| hit(d) && d.scale == scale);
      let on = on.or_else(|| displays.iter().find(hit)).or(displays.first());
      let (display, corner) = on.map_or((String::new(), Point::new(0.0, 0.0)), |d| {
        (d.name.clone(), Point::new(d.frame.x, d.frame.y))
      });
      let at = Point::new(at.x - corner.x, at.y - corner.y);
      Kept { display, corner, at, size: s.size, zoomed: s.zoomed }
    }
  };

  (last != Some(&next)).then_some(next)
}

/// Frame `k` held to `displays`: on its display, found by name (of two, the one whose corner is
/// nearer its kept one), moved with it, its title bar on the visible frame; a display gone, the
/// main one's middle; its size within the window's limits and the visible frame.
fn restore(k: &Kept, displays: &[Display], cfg: &Config) -> Option<Place> {
  let off = |d: &&Display| (d.frame.x - k.corner.x).abs() + (d.frame.y - k.corner.y).abs();
  let named = displays.iter().filter(|d| d.name == k.display);
  let on = named.min_by(|a, b| off(a).total_cmp(&off(b)));
  let shown = on.or(displays.first())?;
  let area = shown.visible_frame;
  let size = fit(k.size, area, cfg);
  let at = match on {
    Some(d) => Point::new(d.frame.x + k.at.x, d.frame.y + k.at.y),
    None => Point::new(area.x + (area.w - size.w) / 2.0, area.y + (area.h - size.h - TITLE) / 2.0),
  };

  let x = at.x.min(area.x + area.w - GRIP).max(area.x + GRIP - size.w);
  let y = at.y.min(area.y + area.h - TITLE).max(area.y);
  Some(Place { at: Point::new(x, y), size, zoomed: k.zoomed, scale: shown.scale })
}

/// No frame kept: the window's point `p` on the same point of the main display's visible frame.
fn default(p: UnitPoint, displays: &[Display], cfg: &Config) -> Option<Place> {
  let main = displays.first()?;
  let area = main.visible_frame;
  let size = fit(cfg.size, area, cfg);
  let (w, h) = (area.w - size.w, area.h - size.h - TITLE);
  let at = Point::new(area.x + w.max(0.0) * p.x, area.y + h.max(0.0) * p.y);
  Some(Place { at, size, zoomed: false, scale: main.scale })
}

/// `size` within the window's least and largest and the visible frame `area`; a fixed window's
/// own.
fn fit(size: Size, area: Rect, cfg: &Config) -> Size {
  if !cfg.resizable {
    return cfg.size;
  }

  let (min, max) = (cfg.min(), cfg.max().unwrap_or(Size::new(f32::MAX, f32::MAX)));
  let w = size.w.min(max.w).min(area.w).max(min.w);
  let h = size.h.min(max.h).min(area.h - TITLE).max(min.h);
  Size::new(w, h)
}

#[cfg(test)]
mod tests {
  use super::*;

  /// A laptop with a monitor to its right, both under a menu bar of 30.
  fn displays() -> Vec<Display> {
    vec![display("Built-in", 0.0, 1440.0, 900.0, 1.0), display("DELL", 1440.0, 2560.0, 1440.0, 1.0)]
  }

  /// Display `name` at `x` of `w` by `h` points under a menu bar of 30, at `scale`.
  fn display(name: &str, x: f32, w: f32, h: f32, scale: f32) -> Display {
    let mut d = Display::default();
    (d.name, d.frame, d.visible_frame) =
      (name.into(), Rect::new(x, 0.0, w, h), Rect::new(x, 30.0, w, h - 30.0));
    d.scale = scale;
    d
  }

  fn kept(display: &str, x: f32, y: f32, w: f32, h: f32) -> Kept {
    let corner = Point::new(if display == "DELL" { 1440.0 } else { 0.0 }, 0.0);
    let (at, size) = (Point::new(x, y), Size::new(w, h));
    Kept { display: display.into(), corner, at, size, zoomed: false }
  }

  const CFG: Config = Config::new("", 600.0, 400.0);

  fn place(x: f32, y: f32, w: f32, h: f32) -> Option<Place> {
    Some(Place { at: Point::new(x, y), size: Size::new(w, h), zoomed: false, scale: 1.0 })
  }

  /// A frame comes back as it was kept, through the settings' value too.
  #[test]
  fn a_frame_comes_back_on_its_display() {
    let k = kept("DELL", 100.0, 200.0, 800.0, 600.0);
    assert_eq!(Kept::from_value(&k.to_value()), Some(k.clone()));
    assert_eq!(restore(&k, &displays(), &CFG), place(1540.0, 200.0, 800.0, 600.0));
    assert_eq!(Kept::from_value(&Value::List(vec![Value::Bool(true)])), None);
  }

  /// Its display gone, it opens in the middle of the main one; there, too big, it shrinks to the
  /// visible frame and its title bar stays on it; no display, nothing.
  #[test]
  fn a_frame_is_held_to_the_displays_now() {
    let k = kept("Gone", 100.0, 200.0, 800.0, 600.0);
    assert_eq!(restore(&k, &displays(), &CFG), place(320.0, 151.0, 800.0, 600.0));
    let big = kept("Built-in", -900.0, 5000.0, 3000.0, 2000.0);
    assert_eq!(restore(&big, &displays(), &CFG), place(-900.0, 872.0, 1440.0, 842.0));
    assert_eq!(restore(&k, &[], &CFG), None);
    let fixed = CFG.fixed();
    assert_eq!(restore(&big, &displays(), &fixed).map(|p| p.size), Some(Size::new(600.0, 400.0)));
  }

  /// With none kept, the default position's point of the window on the same point of the main
  /// display's visible frame.
  #[test]
  fn the_default_position_is_on_the_main_display() {
    let top = default(UnitPoint::TOP, &displays(), &CFG);
    assert_eq!(top, place(420.0, 30.0, 600.0, 400.0));
    let corner = default(UnitPoint::BOTTOM_TRAILING, &displays(), &CFG);
    assert_eq!(corner, place(840.0, 472.0, 600.0, 400.0));
  }

  /// The frame is kept from its display's corner and only as it changes; zoomed, the one under
  /// the zoom stays; minimized or in full screen, nothing.
  #[test]
  fn the_frame_kept_follows_the_window() {
    let s = |x: f32, zoomed: bool| WindowState {
      position: Some(Point::new(x, 100.0)),
      size: Size::new(600.0, 400.0),
      zoomed,
      ..WindowState::default()
    };
    let (d, s) = (displays(), |x, zoomed| (s(x, zoomed), 1.0));
    let on_dell = keep(None, None, s(1500.0, false), &d);
    assert_eq!(on_dell, Some(kept("DELL", 60.0, 100.0, 600.0, 400.0)));
    assert_eq!(keep(on_dell.as_ref(), None, s(1500.0, false), &d), None, "the same");
    let zoomed = keep(on_dell.as_ref(), None, s(1440.0, true), &d);
    assert_eq!(zoomed, Some(Kept { zoomed: true, ..kept("DELL", 60.0, 100.0, 600.0, 400.0) }));
    let full = (WindowState { full_screen: true, ..s(0.0, false).0 }, 1.0);
    assert_eq!(keep(on_dell.as_ref(), None, full, &d), None);
  }

  /// Of two displays of one name, the frame comes back on the one it was kept on; where points
  /// overlap (Windows' monitors of two scales), it is kept on the one of the window's scale.
  #[test]
  fn twin_displays_keep_their_windows() {
    let d = [display("LG", 0.0, 1920.0, 1080.0, 1.0), display("LG", 960.0, 1280.0, 720.0, 2.0)];
    let s = WindowState {
      position: Some(Point::new(1000.0, 100.0)),
      size: Size::new(400.0, 300.0),
      ..WindowState::default()
    };
    let k = keep(None, None, (s, 2.0), &d).expect("a frame");
    assert_eq!((k.corner, k.at), (Point::new(960.0, 0.0), Point::new(40.0, 100.0)));
    let back = restore(&k, &d, &CFG).expect("a place");
    assert_eq!((back.at, back.scale), (Point::new(1000.0, 100.0), 2.0));
  }

  /// A zoom told frame by frame on the way (AppKit's animation) keeps the frame that held before
  /// it, not one on the way.
  #[test]
  fn a_zoom_keeps_the_frame_that_held() {
    let s = |x: f32, w: f32, zoomed: bool| WindowState {
      position: Some(Point::new(x, 100.0)),
      size: Size::new(w, 400.0),
      zoomed,
      ..WindowState::default()
    };
    let (d, t) = (displays(), Instant::now());
    let resting = kept("Built-in", 100.0, 100.0, 600.0, 400.0);
    let mut w = Open { id: 1, name: "main", kept: Some(resting.clone()), since: t, under: None };
    let ms = |n: u64| t + Duration::from_secs(1) + Duration::from_millis(n);
    let s = |x, w, zoomed| (s(x, w, zoomed), 1.0);
    assert!(w.told(s(90.0, 700.0, false), ms(0), &d).is_some(), "a frame on the way");
    w.told(s(50.0, 1000.0, false), ms(16), &d);
    let zoomed = w.told(s(0.0, 1440.0, true), ms(32), &d);
    assert_eq!(zoomed, Some(Kept { zoomed: true, ..resting.clone() }));

    // None kept yet: a zoom first keeps the frame told before it kept any.
    let mut w = Open { id: 2, name: "new", kept: None, since: t, under: None };
    w.began(s(100.0, 600.0, false), &d);
    let zoomed = w.told(s(0.0, 1440.0, true), ms(0), &d);
    assert_eq!(zoomed, Some(Kept { zoomed: true, ..resting }));
  }

  /// A name is one window's: another opened meanwhile keeps nothing, and the name is free once
  /// the first closed.
  #[test]
  fn a_name_keeps_one_window() {
    let cfg = Config::new("", 600.0, 400.0).frame_autosave_name("main");
    assert_eq!(open(&cfg).1, Some("main"));
    opened("main", 1);
    assert_eq!(open(&cfg).1, None);
    closed(1);
    assert_eq!(open(&cfg).1, Some("main"));
    assert_eq!(open(&cfg.overlay(crate::Anchor::Center)), (None, None));
    opened("main", 3);
    closed(3);
    assert!(OPEN.with_borrow(Vec::is_empty));
  }
}
