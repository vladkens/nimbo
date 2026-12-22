// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Paints a laid-out chart: the y axis's gridlines and labels, the x axis's ticks and labels,
//! the marks in the order added, then their annotations; an axis label under a reading on its
//! axis gives way.

use super::{AnnotationPosition, ChartMark, Kind, Plot};
use crate::geom::Point;
use crate::scene::{Color, Frame, Quad, Rect};
use crate::text::{Font, Metrics};
use crate::ui::Theme;

/// Between the y axis's labels and the plot, in points.
pub(super) const GAP: f32 = 8.0;
/// The length of a tick under the plot, and of a gridline past its edge.
pub(super) const TICK: f32 = 4.0;

/// A chart's colours and fonts, taken from the theme while it is built.
#[derive(Clone, Copy)]
pub(super) struct Ink {
  accent: Color,
  text: Color,
  secondary: Color,
  line: Color,
  bg: Color,
  shadow: Color,
  /// A callout's fill and edge, a menu's: raised off the ground in the dark too.
  menu: Color,
  menu_line: Color,
  small: Font,
  bold: Font,
  /// The small font's metrics.
  m: Metrics,
}

impl Ink {
  pub(super) fn of(t: &Theme, m: Metrics) -> Self {
    let (small, bold) = (t.small(), t.bold());
    let (accent, text, secondary, line) = (t.accent(), t.text(), t.secondary(), t.line());
    let (bg, shadow, menu, menu_line) = (t.bg(), t.shadow(), t.menu(), t.menu_line());
    Self { accent, text, secondary, line, bg, shadow, menu, menu_line, small, bold, m }
  }
}

/// `v` on the middle of a pixel at `k` pixels a point, so a line 1 point wide stays sharp.
fn snap(v: f32, k: f32) -> f32 {
  ((v * k).floor() + 0.5) / k
}

/// `c` with its opacity times `k`.
fn fade(c: Color, k: f32) -> Color {
  [c[0], c[1], c[2], c[3] * k]
}

pub(super) fn paint(f: &mut Frame, r: Rect, p: &Plot) {
  let plot = p.insets.plot(r);
  if plot.w <= 0.0 || plot.h <= 0.0 {
    return;
  }

  let (ink, k) = (p.ink, f.scale());
  let sx = |x: f32| plot.x + (x - p.x.0) / (p.x.1 - p.x.0) * plot.w;
  let sy = |y: f32| plot.y + plot.h - (y - p.y.0) / (p.y.1 - p.y.0) * plot.h;
  let shapes: Vec<Rect> = p.marks.iter().map(|m| shape(m.kind, plot, p.y, k, sx, sy)).collect();

  // Readings on the axes, first, so the labels under them give way.
  let mut badges = vec![];
  for (m, s) in p.marks.iter().zip(&shapes) {
    if let Some((at, text)) = &m.note {
      let w = f.measure(text, ink.small) + 12.0;
      let h = (ink.m.ascent + ink.m.descent + 4.0).ceil();
      let rect = match at {
        AnnotationPosition::Bottom => {
          let x = (s.x + s.w / 2.0 - w / 2.0).clamp(plot.x, (plot.x + plot.w - w).max(plot.x));
          Rect::new(x, label_baseline(plot, ink) - ink.m.ascent - 1.0, w, h)
        }
        AnnotationPosition::Leading => {
          // Its text's end on the labels'; inside the chart, over the plot's edge only where
          // the labels' column is narrower.
          Rect::new((plot.x - GAP + 6.0 - w).max(r.x), s.y - h / 2.0, w, h)
        }
        AnnotationPosition::Trailing => {
          let x = (plot.x + plot.w + GAP - 6.0).min(r.x + r.w - w);
          Rect::new(x, s.y - h / 2.0, w, h)
        }
        _ => continue,
      };

      badges.push((*at, rect, text.as_str()));
    }
  }

  let covered = |at: AnnotationPosition, a: f32, b: f32| {
    badges.iter().any(|(p, r, _)| match p {
      AnnotationPosition::Bottom => at == *p && a < r.x + r.w + 2.0 && b > r.x - 2.0,
      _ => at == *p && a < r.y + r.h + 2.0 && b > r.y - 2.0,
    })
  };

  // The y axis: a gridline at each value, the lowest full and the rest faint, and its label.
  let side = if p.leading { AnnotationPosition::Leading } else { AnnotationPosition::Trailing };
  let (gx0, gx1) = match p.leading {
    true => (plot.x - TICK, plot.x + plot.w),
    false => (plot.x, plot.x + plot.w + TICK),
  };

  for (i, (v, s)) in p.y_ticks.iter().enumerate() {
    let y = snap(sy(*v), k);
    let color = if i == 0 { ink.line } else { fade(ink.line, 0.5) };
    f.line(Point::new(gx0, y), Point::new(gx1, y), 1.0, color);
    let base = y + ink.m.cap_height / 2.0;
    if !covered(side, base - ink.m.ascent, base + ink.m.descent) {
      let (x, anchor) = if p.leading { (plot.x - GAP, 1.0) } else { (plot.x + plot.w + GAP, 0.0) };
      f.text_at(x, base, s, ink.small, ink.secondary, anchor);
    }
  }

  // The x axis: a tick under each value and its label, kept inside the chart.
  let base = label_baseline(plot, ink);
  for (v, s) in &p.x_ticks {
    let x = snap(sx(*v), k);
    let bottom = plot.y + plot.h;
    f.line(Point::new(x, bottom), Point::new(x, bottom + TICK), 1.0, ink.line);
    let w = f.measure(s, ink.small);
    let left = (x - w / 2.0).clamp(r.x, (r.x + r.w - w).max(r.x));
    if !covered(AnnotationPosition::Bottom, left, left + w) {
      f.text_at(left, base, s, ink.small, ink.secondary, 0.0);
    }
  }

  // The marks, each line drawn whole where its series first appears; inside the plot, with room
  // for a dot on its edge, so data off a given scale stays off the axes and the window.
  let room = Rect::new(plot.x - 5.0, plot.y - 5.0, plot.w + 10.0, plot.h + 10.0).intersect(r);
  f.push_clip(room);
  let mut drawn: Vec<u32> = vec![];
  for (m, s) in p.marks.iter().zip(&shapes) {
    match m.kind {
      Kind::Line { .. } if !drawn.contains(&m.series) => {
        drawn.push(m.series);
        let points = p.marks.iter().zip(&shapes).filter(|(n, _)| n.series == m.series);
        let points = points.filter(|(n, _)| matches!(n.kind, Kind::Line { .. }));
        let points: Vec<Point> = points.map(|(_, s)| Point::new(s.x, s.y)).collect();
        let w = if m.width > 0.0 { m.width } else { 2.0 };
        f.polyline(&points, w, m.ink(ink.accent));
      }
      Kind::Line { .. } => {}
      _ => mark(f, m, *s, ink, k),
    }
  }

  f.pop_clip();

  // Labels inside their marks, where they fit.
  for (m, s) in p.marks.iter().zip(&shapes) {
    if let Some((AnnotationPosition::Overlay, text)) = &m.note {
      let lh = (ink.m.ascent + ink.m.descent + 1.0).ceil();
      let lines: Vec<&str> = text.lines().collect();
      let widest = lines.iter().map(|l| f.measure(l, ink.small)).fold(0.0, f32::max);
      let h = lh * lines.len() as f32;
      if widest + 16.0 > s.w || h + 4.0 > s.h {
        continue;
      }

      let (cx, mut y) = (s.x + s.w / 2.0, s.y + (s.h - h) / 2.0);
      for l in lines {
        f.text_at(cx, y + ink.m.ascent, l, ink.small, ink.secondary, 0.5);
        y += lh;
      }
    }
  }

  for (at, rect, text) in &badges {
    f.quad(Quad::new(*rect, ink.bg).radius(4.0).border(1.0, ink.line));
    // On the x axis, on its labels' baseline; beside the y axis, on the value's line.
    let base = match at {
      AnnotationPosition::Bottom => label_baseline(plot, ink),
      _ => rect.y + rect.h / 2.0 + ink.m.cap_height / 2.0,
    };

    f.text_at(rect.x + 6.0, base, text, ink.small, ink.text, 0.0);
  }

  for (m, s) in p.marks.iter().zip(&shapes) {
    if let Some((AnnotationPosition::Top, text)) = &m.note {
      callout(f, r, *s, text, ink);
    }
  }
}

/// A mark other than a line in its box `s`.
fn mark(f: &mut Frame, m: &ChartMark, s: Rect, ink: Ink, k: f32) {
  match m.kind {
    Kind::Bar { .. } => {
      let radius = m.radius.min(s.w / 2.0).min(s.h / 2.0);
      f.quad(Quad::new(s, m.ink(ink.accent)).radius(radius));
    }
    Kind::Rect { .. } => f.rect(s, m.ink(fade(ink.text, 0.06)), m.radius),
    Kind::Point { .. } => {
      let d = if m.width > 0.0 { m.width } else { 6.0 };
      f.rect(Rect::new(s.x - d / 2.0, s.y - d / 2.0, d, d), m.ink(ink.accent), d / 2.0);
    }
    Kind::RuleX(_) | Kind::RuleY(_) | Kind::Line { .. } => {
      let w = if m.width > 0.0 { m.width } else { 1.0 };
      let (x, y) = if s.w == 0.0 { (snap(s.x, k), s.y) } else { (s.x, snap(s.y, k)) };
      let end = Point::new(x + s.w, y + s.h);
      f.line(Point::new(x, y), end, w, m.ink(fade(ink.secondary, 0.35)));
    }
  }
}

impl ChartMark {
  /// Its colour, else `default`, at its opacity.
  fn ink(&self, default: Color) -> Color {
    fade(self.color.unwrap_or(default), self.opacity)
  }
}

/// Where the x axis's labels stand: their baseline.
fn label_baseline(plot: Rect, ink: Ink) -> f32 {
  plot.y + plot.h + TICK + 3.0 + ink.m.ascent
}

/// The box a mark takes on the plot, `dom` the y domain, at `k` pixels a point: a point's is
/// empty, at the point; a rule's a line.
fn shape(
  kind: Kind,
  plot: Rect,
  dom: (f32, f32),
  k: f32,
  sx: impl Fn(f32) -> f32,
  sy: impl Fn(f32) -> f32,
) -> Rect {
  let span = |a: f32, b: f32| (a.min(b), (a - b).abs());
  match kind {
    Kind::Bar { x, y } => {
      // Bars stand on zero, or on the plot's edge nearest it: on the gridline there, snapped as
      // it is, and clear of its half width, so it stays whole under them.
      let zero = snap(sy(0f32.clamp(dom.0.min(dom.1), dom.0.max(dom.1))), k);
      let ((left, w), top) = (span(sx(x.0), sx(x.1)), sy(y));
      let base = match () {
        _ if y == 0.0 => zero,
        _ if top <= zero => zero - 0.5,
        _ => zero + 0.5,
      };

      // A bar of any value shows, a point high at least.
      let top = match () {
        _ if y == 0.0 => base,
        _ if top <= base => top.min(base - 1.0),
        _ => top.max(base + 1.0),
      };

      let (y0, h) = span(top, base);
      Rect::new(left + w * 0.15, y0, w * 0.7, h)
    }
    Kind::Line { x, y } | Kind::Point { x, y } => Rect::new(sx(x), sy(y), 0.0, 0.0),
    Kind::Rect { x, y } => {
      let (x0, x1) = (x.0.map_or(plot.x, &sx), x.1.map_or(plot.x + plot.w, &sx));
      let (y0, y1) = (y.0.map_or(plot.y + plot.h, &sy), y.1.map_or(plot.y, &sy));
      let ((left, w), (top, h)) = (span(x0, x1), span(y0, y1));
      Rect::new(left, top, w, h)
    }
    Kind::RuleX(x) => Rect::new(sx(x), plot.y, 0.0, plot.h),
    Kind::RuleY(y) => Rect::new(plot.x, sy(y), plot.w, 0.0),
  }
}

/// A callout over `mark`, or beside its top when the chart `r` has no room above: the text's
/// lines small and secondary, the last in the bold font.
fn callout(f: &mut Frame, r: Rect, mark: Rect, text: &str, ink: Ink) {
  let lines: Vec<&str> = text.lines().collect();
  let Some((last, rest)) = lines.split_last() else { return };
  let big = f.metrics(ink.bold);
  let (small_h, big_h) = (ink.m.ascent + ink.m.descent, big.ascent + big.descent);
  let widest = {
    let last = f.measure(last, ink.bold);
    rest.iter().map(|l| f.measure(l, ink.small)).fold(last, f32::max)
  };
  let (w, h) = ((widest + 20.0).ceil(), (14.0 + small_h * rest.len() as f32 + big_h).ceil());

  let rect = place(r, mark, w, h);
  let (x, y) = (rect.x, rect.y);
  f.shadow(rect, 6.0, 8.0, ink.shadow);
  f.quad(Quad::new(rect, ink.menu).radius(6.0).border(1.0, ink.menu_line));
  let mut at = y + 8.0;
  for l in rest {
    f.text_at(x + 10.0, at + ink.m.ascent, l, ink.small, ink.secondary, 0.0);
    at += small_h;
  }

  f.text_at(x + 10.0, at + big.ascent, last, ink.bold, ink.text, 0.0);
}

/// Where a callout `w` by `h` goes in the chart `r`: centred over `mark` and kept inside, or
/// beside its top, right where it fits, when there is no room above.
fn place(r: Rect, mark: Rect, w: f32, h: f32) -> Rect {
  let (x, y) = if mark.y - 6.0 - h >= r.y {
    ((mark.x + mark.w / 2.0 - w / 2.0).clamp(r.x, (r.x + r.w - w).max(r.x)), mark.y - 6.0 - h)
  } else {
    let right = mark.x + mark.w + 6.0;
    let x = if right + w <= r.x + r.w { right } else { (mark.x - 6.0 - w).max(r.x) };
    (x, mark.y.clamp(r.y, (r.y + r.h - h).max(r.y)))
  };

  Rect::new(x, y, w, h)
}

#[cfg(test)]
mod tests {
  use super::place;
  use crate::scene::Rect;

  #[test]
  fn a_callout_goes_over_its_mark_else_beside_it_inside_the_chart() {
    let chart = Rect::new(0.0, 0.0, 300.0, 150.0);
    let short = Rect::new(100.0, 100.0, 20.0, 50.0);
    assert_eq!(place(chart, short, 80.0, 40.0), Rect::new(70.0, 54.0, 80.0, 40.0));
    let edge = Rect::new(290.0, 100.0, 10.0, 50.0);
    assert_eq!(place(chart, edge, 80.0, 40.0).x, 220.0);
    let tall = Rect::new(100.0, 10.0, 20.0, 140.0);
    assert_eq!(place(chart, tall, 80.0, 40.0), Rect::new(126.0, 10.0, 80.0, 40.0));
    let tall_right = Rect::new(250.0, 10.0, 20.0, 140.0);
    assert_eq!(place(chart, tall_right, 80.0, 40.0).x, 164.0);
  }
}
