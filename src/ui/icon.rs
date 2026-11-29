// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Icons from SVG path data: the path flattened to polylines and drawn as round-capped lines,
//! or filled ([Icon::filled]), so an icon is crisp at any size and scale and takes any colour
//! (the theme's text, muted or accent). The paths are in a 24 × 24 view box, as Lucide's
//! (<https://lucide.dev>).
//!
//! ```ignore
//! ui.with_id(id).canvas(s, move |f, r| Icon::RESET.stroke(1.5).draw(f, r, color));
//! ```
//!
//! The path syntax is SVG's whole (`M L H V C S Q T A Z`, absolute and relative, implicit
//! repeats). A filled icon fills its subpaths by the non-zero rule, SVG's default, its edges
//! smoothed by a hairline of its outline. Draw icons in an opaque colour: the round joints of a
//! translucent one overlap darker. The built-in set is drawn for nimbo, thinner than Lucide's:
//! stroke them 1.6 units wide ([Icon::stroke]). A label shows one in its text's colour
//! ([super::Content]); the theme's image (`ui.icon`) and buttons (`ui.icon_button`) draw them in
//! the widgets' look.

use crate::locale::Localized;
use crate::scene::{Color, Frame, Point, Rect};
use crate::svg::{flatten, spans};
use crate::t;

/// SVG path data in a 24 × 24 view box, drawn as a stroke or filled ([Icon::draw]), and what it
/// stands for to assistive technology ([Icon::label]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Icon {
  /// The path data.
  pub(crate) d: &'static str,
  /// How it is drawn: stroked, or filled (a play triangle).
  pub(crate) paint: IconPaint,
  /// What it stands for, read when it labels a control alone ([Icon::label]).
  label: Option<Localized>,
}

/// How an [Icon] is drawn, as SF Symbols' rendering: a stroke, of the width the app gave it in
/// view box units ([Icon::stroke]) or, with none given, of the widget's that draws it (a
/// button's 1.6, the theme's image's Lucide's 2: [Icon::default_stroke]); or a fill.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum IconPaint {
  Stroke(Option<f32>),
  Fill,
}

impl Icon {
  /// A stroked icon from path data `d`.
  pub const fn new(d: &'static str) -> Self {
    Self { d, paint: IconPaint::Stroke(None), label: None }
  }

  /// A filled one.
  pub const fn filled(d: &'static str) -> Self {
    Self { d, paint: IconPaint::Fill, label: None }
  }

  /// What it stands for, as SwiftUI's `Image(_:label:)`: the name assistive technology reads for
  /// a button or a toggle showing it alone ([Icon::name]), so an app's own icon names its
  /// buttons where it is declared: `const FETCH: Icon = Icon::new("…").label(t!("Fetch"))`.
  pub const fn label(self, label: Localized) -> Self {
    Self { label: Some(label), ..self }
  }

  /// Stroked `width` view box units wide, as SwiftUI's `fontWeight` on a symbol: 1.6 for the
  /// built-in ones beside text. A filled icon stays filled.
  pub const fn stroke(self, width: f32) -> Self {
    match self.paint {
      IconPaint::Fill => self,
      IconPaint::Stroke(_) => Self { paint: IconPaint::Stroke(Some(width)), ..self },
    }
  }

  /// Stroked `width` wide if the app gave it no width: a widget's own width for its icons.
  pub const fn default_stroke(self, width: f32) -> Self {
    match self.paint {
      IconPaint::Stroke(None) => self.stroke(width),
      _ => self,
    }
  }

  /// A gear of eight teeth.
  pub const GEAR: Self = Self::new(concat!(
    "M18.86 10.16L21.28 10.53L21.28 13.47L18.86 13.84L18.15 15.55L19.60 17.53L17.53 19.60",
    "L15.55 18.15L13.84 18.86L13.47 21.28L10.53 21.28L10.16 18.86L8.45 18.15L6.47 19.60",
    "L4.40 17.53L5.85 15.55L5.14 13.84L2.72 13.47L2.72 10.53L5.14 10.16L5.85 8.45L4.40 6.47",
    "L6.47 4.40L8.45 5.85L10.16 5.14L10.53 2.72L13.47 2.72L13.84 5.14L15.55 5.85L17.53 4.40",
    "L19.60 6.47L18.15 8.45Z",
    "M9 12a3 3 0 1 0 6 0a3 3 0 1 0-6 0"
  ));
  /// A circle halved: light and dark.
  pub const CONTRAST: Self = Self::new("M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0-17 0M12 3.5v17");
  /// Two sliders.
  pub const SLIDERS: Self = Self::new("M4 7h9M17 7h3M15 4.8v4.4M4 17h3M11 17h9M9 14.8v4.4");
  /// A circled i.
  pub const INFO: Self =
    Self::new("M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0-17 0M12 11v5.5M12 7.7v.1");
  /// A turning arrow: back to the default.
  pub const RESET: Self = Self::new("M5 12a7 7 0 1 0 2.1-5M5 4.5V8.5h4");
  /// A bin.
  pub const TRASH: Self = Self::new("M4.5 7h15M9.5 7V4.5h5V7M6.5 7l.9 12.5h9.2L17.5 7");
  /// A folder.
  pub const FOLDER: Self = Self::new(
    "M3.5 7.5a2 2 0 0 1 2-2h3.6l2 2h7.4a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z",
  );
  /// A page of text.
  pub const DOC: Self =
    Self::new("M7 3.5h7l4 4v13H7zM14 3.5v4h4M9.5 12.5h6M9.5 15.5h6M9.5 18.5h3.5");
  /// An arrow up and right: opens elsewhere.
  pub const EXTERNAL: Self = Self::new("M6.5 17.5 17.5 6.5M8.5 6.5h9v9");
  /// A check mark.
  pub const CHECK: Self = Self::new("m5.5 12.5 4 4 9-9.5");
  /// A magnifier: search.
  pub const SEARCH: Self = Self::new("M4.5 10.5a6 6 0 1 0 12 0a6 6 0 1 0-12 0M15 15l4.5 4.5");
  /// A disc with a cross cut out of it, the ground showing through: clears a value (⊗).
  pub const CLEAR: Self = Self::filled(concat!(
    "M2.5 12a9.5 9.5 0 1 0 19 0a9.5 9.5 0 1 0-19 0Z",
    "M16.70 9.28L13.98 12L16.70 14.72L14.72 16.70L12 13.98L9.28 16.70L7.30 14.72L10.02 12",
    "L7.30 9.28L9.28 7.30L12 10.02L14.72 7.30Z"
  ));
  /// A filled triangle with round corners and a "!" cut out of it, the ground showing through:
  /// a warning, as SF Symbols' `exclamationmark.triangle.fill`. Wider than the ⓘ and its apex
  /// higher, its base level with the ⓘ's bottom, so the two read one size.
  pub const WARNING: Self = Self::filled(concat!(
    "M9.92 2.8A2.4 2.4 0 0 1 14.08 2.8L22.51 17.4A2.4 2.4 0 0 1 20.43 21H3.57",
    "A2.4 2.4 0 0 1 1.49 17.4Z",
    "M10.5 8.6 10.85 13.8a1.15 1.15 0 0 0 2.3 0l.35-5.2a1.5 1.5 0 0 0-3 0Z",
    "M10.5 17.7a1.5 1.5 0 1 0 3 0a1.5 1.5 0 1 0-3 0Z"
  ));
  /// A filled triangle with round corners: play.
  pub const PLAY: Self =
    Self::filled("M8 5.8v12.4a.8.8 0 0 0 1.2.7l10-6.2a.8.8 0 0 0 0-1.4l-10-6.2A.8.8 0 0 0 8 5.8z");

  /// Two sheets: copy.
  pub const COPY: Self = Self::new(concat!(
    "M10.5 8.5h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2z",
    "M15.5 8.5V6A1.5 1.5 0 0 0 14 4.5H6A1.5 1.5 0 0 0 4.5 6v8A1.5 1.5 0 0 0 6 15.5h2.5"
  ));
  /// An arrow down into a tray: a download.
  pub const DOWNLOAD: Self = Self::new(
    "M12 4v10M7.5 9.5 12 14l4.5-4.5M4 14v4.5A1.5 1.5 0 0 0 5.5 20h13a1.5 1.5 0 0 0 1.5-1.5V14",
  );
  /// A clock with a turning arrow: what happened before.
  pub const HISTORY: Self = Self::new("M4 12a8 8 0 1 0 2.4-5.7M4 4.5v4h4M12 7.5V12l3 2");
  /// A rounded square: stop.
  pub const STOP: Self =
    Self::new("M6 4h12a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z");
  /// A microphone.
  pub const MIC: Self = Self::new(
    "M12 3.5a3 3 0 0 1 3 3V11a3 3 0 0 1-6 0V6.5a3 3 0 0 1 3-3zM6 11a6 6 0 0 0 12 0M12 17v3.5",
  );
  /// A window with a sidebar at its left: shows and hides the sidebar, as SF Symbols'
  /// `sidebar.left`.
  pub const SIDEBAR: Self = Self::new(
    "M5.5 5h13a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM9.5 5v14",
  );
  /// A cross: cancel, close.
  pub const X: Self = Self::new("M7 7l10 10M17 7 7 17");
  /// A person in a circle: accessibility.
  pub const ACCESSIBILITY: Self = Self::new(concat!(
    "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0-17 0",
    "M11.4 7.6a.6 .6 0 1 0 1.2 0a.6 .6 0 1 0-1.2 0",
    "M7.8 10.2 12 11l4.2-.8M12 11v3.2l-2.3 3.6M12 14.2l2.3 3.6"
  ));

  /// A smiling face: emoji ([crate::Ui::character_palette]).
  pub const SMILE: Self = Self::new(
    "M3.5 12a8.5 8.5 0 1 0 17 0a8.5 8.5 0 1 0-17 0M8.5 14.5a4.2 4.2 0 0 0 7 0M9 9.5v.5M15 9.5v.5",
  );

  /// Every built-in icon, for the tests, with what a button showing it alone does ([Icon::name]).
  pub(crate) const ALL: &[(&'static str, Self, Localized)] = &[
    ("gear", Self::GEAR, t!("Settings")),
    ("contrast", Self::CONTRAST, t!("Appearance")),
    ("sliders", Self::SLIDERS, t!("Options")),
    ("info", Self::INFO, t!("Info")),
    ("warning", Self::WARNING, t!("Warning")),
    ("reset", Self::RESET, t!("Reset")),
    ("trash", Self::TRASH, t!("Delete")),
    ("folder", Self::FOLDER, t!("Folder")),
    ("doc", Self::DOC, t!("Document")),
    ("external", Self::EXTERNAL, t!("Open")),
    ("check", Self::CHECK, t!("Done")),
    ("search", Self::SEARCH, t!("Search")),
    ("play", Self::PLAY, t!("Play")),
    ("clear", Self::CLEAR, t!("Clear")),
    ("copy", Self::COPY, t!("Copy")),
    ("download", Self::DOWNLOAD, t!("Download")),
    ("history", Self::HISTORY, t!("History")),
    ("stop", Self::STOP, t!("Stop")),
    ("mic", Self::MIC, t!("Dictate")),
    ("sidebar", Self::SIDEBAR, t!("Sidebar")),
    ("x", Self::X, t!("Close")),
    ("accessibility", Self::ACCESSIBILITY, t!("Accessibility")),
    ("smile", Self::SMILE, t!("Emoji & Symbols")),
  ];

  /// What a button showing the icon alone does, read when nothing names it: its
  /// [label](Icon::label), else a built-in one's, stroked any width ("Copy" for [Icon::COPY]);
  /// `None` for an app's own with no label.
  pub fn name(self) -> Option<&'static str> {
    let built_in = || Self::ALL.iter().find(|a| a.1.d == self.d).map(|a| a.2);
    self.label.or_else(built_in).map(Localized::as_str)
  }

  /// Draws the icon into `r` (its view box stretched over it) in `color`, on a canvas
  /// ([crate::Ui::canvas]): stroked as [Icon::stroke] says, or filled. Data that doesn't parse
  /// draws as far as it parsed.
  pub fn draw(self, f: &mut Frame, r: Rect, color: Color) {
    let (kx, ky) = (r.w / VIEW, r.h / VIEW);
    let mut lines = Vec::new();
    _ = flatten(self.d, kx.max(ky) * f.scale, &mut lines);
    for p in lines.iter_mut().flatten() {
      *p = Point::new(r.x + p.x * kx, r.y + p.y * ky);
    }

    // A filled icon's outline a pixel wide, over the fill's edges.
    let stroke = match self.paint {
      IconPaint::Fill => {
        fill(f, &lines, color);
        1.0 / f.scale
      }
      // Drawn with no width given: Lucide's.
      IconPaint::Stroke(w) => w.unwrap_or(2.0) * kx.min(ky),
    };

    for l in &lines {
      f.polyline(l, stroke, color);
    }
  }
}

/// The side of an icon's view box.
const VIEW: f32 = 24.0;

/// Fills the closed polylines `polys` (in points) non-zero: a rect a pixel high for each span
/// of each pixel row.
fn fill(f: &mut Frame, polys: &[Vec<Point>], color: Color) {
  let pts = polys.iter().flatten();
  let (top, bottom) = pts.fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
  let row = 1.0 / f.scale;
  let mut y = (top * f.scale).floor() * row;
  let mut xs = Vec::new();
  while y < bottom {
    let r = |x0: f32, x1: f32| Rect::new(x0, y, x1 - x0, row);
    spans(polys, y + row / 2.0, false, &mut xs, |x0, x1| f.rect(r(x0, x1), color, 0.0));
    y += row;
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Harness;
  use crate::app::App;
  use crate::scene::Size;
  use crate::ui::{Style, Ui, grow, px};

  /// `icon` `size` points square in black, as Lucide draws it.
  fn black(ui: &mut Ui, icon: Icon, size: f32) {
    let s = Style::new().w(px(size)).h(px(size));
    ui.canvas(s, move |f, r| icon.draw(f, r, [0.0, 0.0, 0.0, 1.0]));
  }

  #[test]
  fn every_built_in_icon_parses_whole() {
    for (name, icon, _) in Icon::ALL {
      let mut out = Vec::new();
      flatten(icon.d, 2.0, &mut out).unwrap_or_else(|e| panic!("{name}: {e}"));
      assert!(!out.is_empty(), "{name}");
      for p in out.iter().flatten() {
        assert!((-0.5..=24.5).contains(&p.x) && (-0.5..=24.5).contains(&p.y), "{name}: {p:?}");
      }
    }
  }

  /// Play, filled, and the same path stroked.
  struct Icons;

  impl App for Icons {
    fn view(&mut self, ui: &mut Ui) {
      let row = Style::new().w(grow()).h(grow()).bg([1.0; 4]);
      ui.row(row, |ui| {
        black(ui, Icon::PLAY, 48.0);
        black(ui, Icon::new(Icon::PLAY.d), 48.0);
      });
    }
  }

  #[test]
  fn a_filled_icon_fills_inside_its_outline() {
    let mut h = Harness::new(Icons, Size::new(96.0, 48.0), 2.0);
    h.frame();
    let img = h.render();
    // The triangle's middle (12.5, 12 in its view box), its tip, and outside it.
    let at = |x: f32, y: f32| img.pixel(x * 2.0, y * 2.0);
    assert_eq!(at(12.5, 12.0), [0, 0, 0, 255], "filled");
    assert_eq!(at(18.5, 12.0), [0, 0, 0, 255], "to its tip");
    assert_eq!(at(5.0, 12.0), [255; 4], "outside");
    assert_eq!(at(24.0 + 12.5, 12.0), [255; 4], "stroked, hollow");
    assert_eq!(at(24.0 + 8.0, 12.0), [0, 0, 0, 255], "stroked, its edge");
  }

  /// A square in a square drawn the same way, its inner edges between pixels, and two squares
  /// touching between pixels.
  struct Nested;

  impl App for Nested {
    fn view(&mut self, ui: &mut Ui) {
      let row = Style::new().w(grow()).h(grow()).bg([1.0; 4]);
      let icon = Icon::filled("M2 2H22V22H2ZM6.3 6.3H17.7V17.7H6.3Z");
      let touching = Icon::filled("M2 2H8.25V22H2ZM8.25 2H22V22H8.25Z");
      ui.row(row, |ui| {
        black(ui, icon, 24.0);
        black(ui, touching, 24.0);
      });
    }
  }

  #[test]
  fn a_compound_fill_has_no_seams_inside() {
    let mut h = Harness::new(Nested, Size::new(48.0, 24.0), 1.0);
    h.frame();
    let img = h.render();
    for x in (3..21).chain(27..45) {
      assert_eq!(img.pixel(x as f32 + 0.5, 12.5), [0, 0, 0, 255], "at {x}");
    }
  }
}
