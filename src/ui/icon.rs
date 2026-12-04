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
//! the widgets' look. The icon itself, its path and the built-in set, is the base's
//! ([crate::icon]).

pub use crate::icon::{Icon, IconPaint};
use crate::scene::{Color, Frame, Point, Rect};
use crate::svg::{flatten, spans};

impl Icon {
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
