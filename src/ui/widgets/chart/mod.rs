// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Charts, as SwiftUI's `Chart`: bars, lines, points, rectangles and rules over two axes with
//! round ticks, drawn from the theme; a mark's annotation (a callout, a reading on an axis, a
//! label inside it); and the x under the pointer, which charts sharing it all mark.
//!
//! ```ignore
//! ui.chart(Style::new().w(grow()).h(px(160.0)), |c| {
//!   let hour = c.x_selection(&mut self.hover).map(|x| x as usize);
//!   for (i, m) in self.minutes.iter().enumerate() {
//!     let bar = c.bar_mark(i as f32..i as f32 + 1.0, *m);
//!     if hour == Some(i) {
//!       bar.annotation(AnnotationPosition::Top, format!("{i:02}:00\n{m:.0} min"));
//!     }
//!   }
//! });
//! ```

mod draw;
mod scale;

use std::ops::{Bound, Range, RangeBounds};
use std::rc::Rc;

use crate::scene::{Color, Rect};
use crate::ui::{Response, Style, TextStyle, Ui};

/// What [Ui::chart]'s closure builds: the marks, then the scales and axes they stand on, and the
/// pointer's x ([ChartContent::x_selection]).
pub struct ChartContent {
  marks: Vec<ChartMark>,
  x: Axis,
  y: Axis,
  /// The pointer's x over the plot, as the last frame laid it out.
  pointer: Option<f32>,
  /// The content reads the selection, so every move over the chart counts.
  selects: bool,
  /// This chart wrote the selection last frame, so it clears it once the pointer leaves.
  owner: bool,
  changed: bool,
}

#[derive(Default)]
struct Axis {
  domain: Option<(f32, f32)>,
  marks: Option<AxisMarks>,
}

impl ChartContent {
  /// A bar over `x`, from zero to `y`, as `BarMark(xStart:xEnd:y:)`: a column's span on the x
  /// scale (`i..i + 1` for the `i`th of a row of columns), inset so neighbours stand apart.
  /// Corners of 2; the accent.
  pub fn bar_mark(&mut self, x: Range<f32>, y: f32) -> &mut ChartMark {
    self.mark(Kind::Bar { x: (x.start, x.end), y }, 2.0)
  }

  /// A point of a line, as `LineMark(x:y:)`: the points of one [ChartMark::series] join in the
  /// order they are added, 2 points wide, in the accent.
  pub fn line_mark(&mut self, x: f32, y: f32) -> &mut ChartMark {
    self.mark(Kind::Line { x, y }, 0.0)
  }

  /// A dot, as `PointMark(x:y:)`: 6 points across ([ChartMark::symbol_size]), in the accent.
  pub fn point_mark(&mut self, x: f32, y: f32) -> &mut ChartMark {
    self.mark(Kind::Point { x, y }, 0.0)
  }

  /// A rectangle over `x` and `y` on the scales, as `RectangleMark(xStart:xEnd:yStart:yEnd:)`;
  /// an open end reaches the plot's edge, so `rectangle_mark(4.0..7.0, ..)` is a band its full
  /// height. Faint, as a band behind the data.
  pub fn rectangle_mark(
    &mut self,
    x: impl RangeBounds<f32>,
    y: impl RangeBounds<f32>,
  ) -> &mut ChartMark {
    self.mark(Kind::Rect { x: ends(&x), y: ends(&y) }, 0.0)
  }

  /// A line across the plot's height at `x`, as `RuleMark(x:)`: 1 point wide, faintly secondary.
  pub fn rule_mark_x(&mut self, x: f32) -> &mut ChartMark {
    self.mark(Kind::RuleX(x), 0.0)
  }

  /// A line across the plot's width at `y`, as `RuleMark(y:)`.
  pub fn rule_mark_y(&mut self, y: f32) -> &mut ChartMark {
    self.mark(Kind::RuleY(y), 0.0)
  }

  /// The x scale's domain, as `chartXScale(domain:)`, in place of the marks' extent.
  pub fn x_scale(&mut self, domain: Range<f32>) -> &mut Self {
    self.x.domain = Some((domain.start, domain.end));
    self
  }

  /// The y scale's domain, as `chartYScale(domain:)`, in place of the marks' extent from zero
  /// (bars stand on it) widened to round ticks.
  pub fn y_scale(&mut self, domain: Range<f32>) -> &mut Self {
    self.y.domain = Some((domain.start, domain.end));
    self
  }

  /// The x axis's ticks and labels, as `chartXAxis { AxisMarks(…) }`, under the plot.
  pub fn x_axis(&mut self, marks: AxisMarks) -> &mut Self {
    self.x.marks = Some(marks);
    self
  }

  /// The y axis's gridlines and labels, as `chartYAxis { AxisMarks(…) }`.
  pub fn y_axis(&mut self, marks: AxisMarks) -> &mut Self {
    self.y.marks = Some(marks);
    self
  }

  /// The x under the pointer, as `chartXSelection(value:)`, written to `value` (cleared as the
  /// pointer leaves) and returned for the marks after it. Charts given one value all show it;
  /// those built before the one under the pointer, a frame later.
  pub fn x_selection(&mut self, value: &mut Option<f32>) -> Option<f32> {
    if (self.pointer.is_some() || self.owner) && *value != self.pointer {
      *value = self.pointer;
      self.changed = true;
    }

    self.owner = self.pointer.is_some();
    self.selects = true;
    *value
  }

  fn mark(&mut self, kind: Kind, radius: f32) -> &mut ChartMark {
    let mark =
      ChartMark { kind, color: None, opacity: 1.0, radius, width: 0.0, series: 0, note: None };
    self.marks.push(mark);
    self.marks.last_mut().expect("just pushed")
  }
}

/// `r`'s ends, `None` where it is open.
fn ends(r: &impl RangeBounds<f32>) -> (Option<f32>, Option<f32>) {
  let end = |b: Bound<&f32>| match b {
    Bound::Included(v) | Bound::Excluded(v) => Some(*v),
    Bound::Unbounded => None,
  };

  (end(r.start_bound()), end(r.end_bound()))
}

/// A mark ([ChartContent]) and its modifiers.
pub struct ChartMark {
  kind: Kind,
  color: Option<Color>,
  opacity: f32,
  radius: f32,
  /// A line's width or a point's diameter; 0 for the default.
  width: f32,
  series: u32,
  note: Option<(AnnotationPosition, String)>,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
  Bar { x: (f32, f32), y: f32 },
  Line { x: f32, y: f32 },
  Point { x: f32, y: f32 },
  Rect { x: (Option<f32>, Option<f32>), y: (Option<f32>, Option<f32>) },
  RuleX(f32),
  RuleY(f32),
}

impl ChartMark {
  /// Its colour in place of the default, as `.foregroundStyle`.
  pub fn foreground_style(&mut self, color: Color) -> &mut Self {
    self.color = Some(color);
    self
  }

  /// Its colour's opacity times `k`, as `.opacity`: the bars not under the pointer dimmed.
  pub fn opacity(&mut self, k: f32) -> &mut Self {
    self.opacity = k;
    self
  }

  /// The radius of its corners, all four, as `.cornerRadius`; a bar's 2 by default.
  pub fn corner_radius(&mut self, r: f32) -> &mut Self {
    self.radius = r;
    self
  }

  /// A line's or a rule's width in points, as `.lineStyle(StrokeStyle(lineWidth:))`.
  pub fn line_width(&mut self, w: f32) -> &mut Self {
    self.width = w;
    self
  }

  /// A point's diameter in points (SwiftUI's `.symbolSize` takes the area).
  pub fn symbol_size(&mut self, d: f32) -> &mut Self {
    self.width = d;
    self
  }

  /// The line a line mark belongs to, as `LineMark(series:)`: points of different series never
  /// join, so a new series is also a break in one line. The first point of a series gives the
  /// line its colour and width.
  pub fn series(&mut self, n: u32) -> &mut Self {
    self.series = n;
    self
  }

  /// Text about the mark, placed at `position` ([AnnotationPosition]); `\n` breaks it into lines.
  pub fn annotation(&mut self, position: AnnotationPosition, text: impl Into<String>) -> &mut Self {
    self.note = Some((position, text.into()));
    self
  }
}

/// Where a mark's annotation goes ([ChartMark::annotation]), as SwiftUI's `AnnotationPosition`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AnnotationPosition {
  /// A callout over the mark, or beside its top where the chart has no room above: each line
  /// small and secondary, the last, its figure, in the bold font.
  Top,
  /// A reading on the x axis under the mark's middle, over the axis labels it covers.
  Bottom,
  /// A reading on the y axis at the mark's top, left of the plot.
  Leading,
  /// The same right of the plot.
  Trailing,
  /// Inside the mark, centred, small and secondary; left out where it doesn't fit.
  Overlay,
}

/// An axis's ticks and labels, as SwiftUI's `AxisMarks`: automatic round values, or the given
/// ones; each label the value with as many decimals as the ticks need, or as `format` writes it.
#[derive(Clone, Default)]
pub struct AxisMarks {
  values: Option<Vec<f32>>,
  format: Option<Rc<dyn Fn(f32) -> String>>,
  position: AxisMarkPosition,
}

impl AxisMarks {
  /// Round values over the domain, about four on the y axis and six on the x.
  pub fn automatic() -> Self {
    Self::default()
  }

  /// Ticks at `values`, as `AxisMarks(values:)`; an automatic domain reaches them all. None
  /// hides the axis.
  pub fn values(values: impl IntoIterator<Item = f32>) -> Self {
    Self { values: Some(values.into_iter().collect()), ..Self::default() }
  }

  /// How a value reads, as `AxisValueLabel(format:)`: minutes as hours, an index as a day.
  pub fn format(self, f: impl Fn(f32) -> String + 'static) -> Self {
    Self { format: Some(Rc::new(f)), ..self }
  }

  /// The y axis's side, as `AxisMarks(position:)`; the x axis's stays under the plot.
  pub fn position(self, position: AxisMarkPosition) -> Self {
    Self { position, ..self }
  }
}

/// The side of the plot a y axis's labels take ([AxisMarks::position]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum AxisMarkPosition {
  Leading,
  /// SwiftUI's default on macOS.
  #[default]
  Trailing,
}

/// What a chart keeps between frames: where its plot was in its box and its x domain, to read
/// the pointer's x before the marks are added; whether it wrote the selection.
#[derive(Clone, Copy, Default)]
struct Kept {
  insets: Insets,
  x: (f32, f32),
  owner: bool,
}

/// Room around the plot for the axes' labels, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Insets {
  left: f32,
  top: f32,
  right: f32,
  bottom: f32,
}

impl Insets {
  fn plot(self, r: Rect) -> Rect {
    let (w, h) = (r.w - self.left - self.right, r.h - self.top - self.bottom);
    Rect::new(r.x + self.left, r.y + self.top, w.max(0.0), h.max(0.0))
  }
}

/// A chart laid out for painting: marks, domains, the ticks with their labels and the room
/// around the plot.
struct Plot {
  marks: Vec<ChartMark>,
  x: (f32, f32),
  y: (f32, f32),
  x_ticks: Vec<(f32, String)>,
  y_ticks: Vec<(f32, String)>,
  insets: Insets,
  leading: bool,
  ink: draw::Ink,
}

impl Ui<'_> {
  /// A chart filling `style`'s box, as SwiftUI's `Chart`: the marks `content` adds, painted in
  /// that order under their annotations, over axes of round values. `changed` in its response:
  /// the selection changed ([ChartContent::x_selection]).
  pub fn chart(&mut self, style: Style, content: impl FnOnce(&mut ChartContent)) -> Response {
    let id = self.take_id();
    let kept = *self.state::<Kept>(id);
    let pointer =
      self.rect(id).zip(self.mouse()).filter(|_| self.hovered(id)).and_then(|(r, m)| {
        let plot = kept.insets.plot(r);
        let over =
          m.x >= plot.x && m.x <= plot.x + plot.w && m.y <= plot.y + plot.h && plot.w > 0.0;
        over.then(|| kept.x.0 + (m.x - plot.x) / plot.w * (kept.x.1 - kept.x.0))
      });

    let (x, y) = (Axis::default(), Axis::default());
    let owner = kept.owner;
    let mut c =
      ChartContent { marks: vec![], x, y, pointer, selects: false, owner, changed: false };
    content(&mut c);
    if c.selects && self.hovered(id) {
      // A move within the chart changes no hover, yet the x under it.
      self.track_moves();
    }

    let t = self.theme();
    let label = TextStyle::new(t.small(), t.secondary());
    let plot = self.lay_out(c.marks, c.x, c.y, label);
    if c.changed {
      // Linked charts built before this one show it next frame.
      self.request_frame();
    }

    *self.state::<Kept>(id) = Kept { insets: plot.insets, x: plot.x, owner: c.owner };
    let mut r = self.with_id(id).canvas(style, move |f, r| draw::paint(f, r, &plot));
    r.changed = c.changed;
    r
  }

  /// Domains, ticks and their labels, and the room the labels take, measured in `label`.
  fn lay_out(&mut self, marks: Vec<ChartMark>, x: Axis, y: Axis, label: TextStyle) -> Plot {
    let xs = marks.iter().flat_map(|m| m.kind.xs());
    let ys = marks.iter().flat_map(|m| m.kind.ys());
    let x_marks = x.marks.unwrap_or_default();
    let y_marks = y.marks.unwrap_or_default();
    let x_dom = domain(x.domain, xs, &x_marks, false);
    let bars = marks.iter().any(|m| matches!(m.kind, Kind::Bar { .. }));
    let y_dom = domain(y.domain, ys.chain(bars.then_some(0.0)), &y_marks, true);
    let x_ticks = labels(&x_marks, x_dom, 6.0);
    let y_ticks = labels(&y_marks, y_dom, 3.0);

    let m = self.metrics(label.font);
    let widest = y_ticks.iter().map(|(_, s)| self.measure(s, label)).fold(0.0, f32::max);
    let side = if y_ticks.is_empty() { 0.0 } else { (widest + draw::GAP).ceil() };
    let leading = y_marks.position == AxisMarkPosition::Leading;
    let bottom =
      if x_ticks.is_empty() { 0.0 } else { (draw::TICK + 3.0 + m.ascent + m.descent).ceil() };
    // Room for half an x label on a tick at the domain's end, so it stays centred on it.
    let mut half = |end: f32, tick: Option<&(f32, String)>| match tick {
      Some((v, s)) if (v - end).abs() <= (x_dom.1 - x_dom.0).abs() * 1e-3 => {
        (self.measure(s, label) / 2.0).ceil()
      }
      _ => 0.0,
    };

    let (first, last) = (half(x_dom.0, x_ticks.first()), half(x_dom.1, x_ticks.last()));
    let insets = Insets {
      left: if leading { side.max(first) } else { first },
      top: (m.cap_height / 2.0 + 2.0).ceil(),
      right: if leading { last } else { side.max(last) },
      bottom,
    };

    let ink = draw::Ink::of(&self.theme(), m);
    Plot { marks, x: x_dom, y: y_dom, x_ticks, y_ticks, insets, leading, ink }
  }
}

impl Kind {
  /// The x values it reaches, for an automatic domain.
  fn xs(self) -> impl Iterator<Item = f32> {
    let (a, b) = match self {
      Kind::Bar { x, .. } => (Some(x.0), Some(x.1)),
      Kind::Line { x, .. } | Kind::Point { x, .. } | Kind::RuleX(x) => (Some(x), None),
      Kind::Rect { x, .. } => x,
      Kind::RuleY(_) => (None, None),
    };

    a.into_iter().chain(b)
  }

  /// The y values it reaches.
  fn ys(self) -> impl Iterator<Item = f32> {
    let (a, b) = match self {
      Kind::Bar { y, .. } | Kind::Line { y, .. } | Kind::Point { y, .. } | Kind::RuleY(y) => {
        (Some(y), None)
      }
      Kind::Rect { y, .. } => y,
      Kind::RuleX(_) => (None, None),
    };

    a.into_iter().chain(b)
  }
}

/// A scale's domain: the one given, else what the values and the axis's own values reach,
/// widened to round ticks where the axis picks them (`round`).
fn domain(
  given: Option<(f32, f32)>,
  values: impl Iterator<Item = f32>,
  axis: &AxisMarks,
  round: bool,
) -> (f32, f32) {
  if let Some(d) = given {
    return scale::widened(d.0, d.1);
  }

  let own = axis.values.iter().flatten().copied();
  let (lo, hi) = values
    .chain(own)
    .filter(|v| v.is_finite())
    .fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(v), b.max(v)));

  match () {
    _ if lo > hi => (0.0, 1.0),
    _ if round && axis.values.is_none() => scale::nice(lo, hi, 3.0),
    _ => scale::widened(lo, hi),
  }
}

/// An axis's ticks in `dom` with their labels.
fn labels(axis: &AxisMarks, dom: (f32, f32), n: f32) -> Vec<(f32, String)> {
  let (lo, hi) = (dom.0.min(dom.1), dom.0.max(dom.1));
  let (values, step) = match &axis.values {
    Some(v) => {
      let inside: Vec<f32> =
        v.iter().copied().filter(|v| *v >= lo - 1e-4 && *v <= hi + 1e-4).collect();
      let step = inside.windows(2).map(|w| (w[1] - w[0]).abs()).fold(f32::MAX, f32::min);
      (inside, if step == f32::MAX { 1.0 } else { step })
    }
    None => scale::ticks(lo, hi, n),
  };

  // Enough decimals for the step and for each value: 0.5, 1.5 and 2.5 a whole apart.
  let d = values.iter().map(|v| scale::decimals(*v)).fold(scale::decimals(step), usize::max);
  let text = |v: f32| axis.format.as_ref().map_or_else(|| format!("{v:.d$}"), |f| f(v));
  values.into_iter().map(|v| (v, text(v))).collect()
}

#[cfg(test)]
mod tests {
  use super::{AxisMarks, domain, labels};
  use crate::Harness;
  use crate::app::App;
  use crate::scene::Size;
  use crate::ui::{Id, Style, Theme, Ui, grow, px};

  /// No axes, so the plot is the chart's box under the room for a top label.
  fn bare(c: &mut super::ChartContent) {
    c.x_axis(AxisMarks::values([])).y_axis(AxisMarks::values([]));
  }

  struct Bars;

  impl App for Bars {
    fn view(&mut self, ui: &mut Ui) {
      ui.id("chart").chart(Style::new().w(px(200.0)).h(px(120.0)), |c| {
        bare(c);
        c.bar_mark(0.0..1.0, 30.0);
        c.bar_mark(1.0..2.0, 60.0);
      });
    }
  }

  #[test]
  fn bars_stand_on_zero_in_their_columns_apart() {
    let mut h = Harness::new(Bars, Size::new(200.0, 120.0), 1.0);
    let img = h.render();
    let accent = Theme::system(h.rt.ui.appearance()).accent.map(|c| (c * 255.0).round() as u8);
    let top = h.rect(Id::of("chart")).unwrap().y;
    let plot = 120.0 - top;
    // Half the height, then all of it, each in the middle 70% of its column.
    assert_eq!(img.pixel(50.0, 118.0), accent);
    assert_eq!(img.pixel(50.0, 120.0 - plot * 0.5 + 6.0), accent);
    assert_ne!(img.pixel(50.0, 120.0 - plot * 0.5 - 6.0), accent);
    assert_eq!(img.pixel(150.0, top + 14.0), accent);
    assert_ne!(img.pixel(100.0, 110.0), accent);
    assert_ne!(img.pixel(12.0, 110.0), accent);
  }

  /// A bar past its given scale, under room for something else.
  struct Over;

  impl App for Over {
    fn view(&mut self, ui: &mut Ui) {
      ui.col(Style::new().w(grow()).pad(40.0), |ui| {
        ui.chart(Style::new().w(grow()).h(px(60.0)), |c| {
          bare(c);
          c.y_scale(0.0..1.0).bar_mark(0.0..1.0, 5.0);
        })
      });
    }
  }

  #[test]
  fn data_off_a_given_scale_stays_in_the_plot() {
    let mut h = Harness::new(Over, Size::new(200.0, 140.0), 1.0);
    let img = h.render();
    let accent = Theme::system(h.rt.ui.appearance()).accent.map(|c| (c * 255.0).round() as u8);
    assert_eq!(img.pixel(100.0, 80.0), accent);
    assert_ne!(img.pixel(100.0, 20.0), accent);
  }

  struct Lines;

  impl App for Lines {
    fn view(&mut self, ui: &mut Ui) {
      ui.chart(Style::new().w(px(300.0)).h(px(100.0)), |c| {
        bare(c);
        c.x_scale(0.0..3.0).y_scale(0.0..2.0);
        c.line_mark(0.0, 1.0).foreground_style([1.0, 0.0, 0.0, 1.0]).line_width(4.0);
        c.line_mark(1.0, 1.0);
        c.line_mark(2.0, 1.0).series(1);
        c.line_mark(3.0, 1.0).series(1);
      });
    }
  }

  #[test]
  fn a_line_breaks_where_a_new_series_starts() {
    let mut h = Harness::new(Lines, Size::new(300.0, 100.0), 1.0);
    let img = h.render();
    let (ground, mid) = (img.pixel(50.0, 20.0), 6.0 + 94.0 / 2.0);
    // The first point's colour and width are its series'.
    assert_eq!(img.pixel(50.0, mid + 1.0), [255, 0, 0, 255]);
    assert_eq!(img.pixel(150.0, mid), ground);
    assert_ne!(img.pixel(250.0, mid), ground);
  }

  /// Two charts sharing the x under the pointer; what each read of it.
  #[derive(Default)]
  struct Linked {
    hover: Option<f32>,
    seen: [Option<f32>; 2],
  }

  impl App for Linked {
    fn view(&mut self, ui: &mut Ui) {
      ui.col(Style::new().w(grow()), |ui| {
        for i in 0..2 {
          let Self { hover, seen } = self;
          ui.id(("chart", i)).chart(Style::new().w(grow()).h(px(50.0)), |c| {
            bare(c);
            seen[i] = c.x_selection(hover);
            c.x_scale(0.0..10.0);
            c.line_mark(0.0, 1.0);
            c.line_mark(10.0, 2.0);
          });
        }
      });
    }
  }

  #[test]
  fn the_pointer_selects_an_x_that_a_linked_chart_shows_too() {
    let mut h = Harness::new(Linked::default(), Size::new(200.0, 100.0), 1.0);
    h.move_to(150.0, 80.0);
    while h.frame() {}
    let near_at = |v: Option<f32>, x: f32| v.is_some_and(|v| (v - x).abs() < 0.01);
    let near = |v: Option<f32>| near_at(v, 7.5);
    assert!(near(h.app().hover), "{:?}", h.app().hover);
    assert!(h.app().seen.iter().all(|s| near(*s)), "{:?}", h.app().seen);

    // Along the same chart, which no hover change tells.
    h.move_to(100.0, 80.0);
    while h.frame() {}
    assert!(near_at(h.app().hover, 5.0), "{:?}", h.app().hover);

    // Over the other chart, then off both: the one that wrote it clears it.
    h.move_to(50.0, 20.0);
    while h.frame() {}
    assert!(h.app().hover.is_some_and(|v| (v - 2.5).abs() < 0.01));
    h.move_to(50.0, 120.0);
    while h.frame() {}
    assert_eq!(h.app().seen, [None, None]);
  }

  #[test]
  fn an_automatic_y_domain_stands_on_zero_and_rounds_out() {
    let auto = AxisMarks::automatic();
    let d = domain(None, [12.0, 42.0, 0.0].into_iter(), &auto, true);
    assert_eq!(d, (0.0, 60.0));
    let read: Vec<String> = labels(&auto, d, 3.0).into_iter().map(|l| l.1).collect();
    assert_eq!(read, ["0", "20", "40", "60"]);

    // Given values: the domain reaches them, no further; labels as the format writes them.
    let hours = AxisMarks::values([0.0, 60.0, 120.0]).format(|v| format!("{}h", v / 60.0));
    let d = domain(None, [0.0, 95.0].into_iter(), &hours, true);
    assert_eq!(d, (0.0, 120.0));
    let read: Vec<String> = labels(&hours, d, 3.0).into_iter().map(|l| l.1).collect();
    assert_eq!(read, ["0h", "1h", "2h"]);

    // Decimals as the values need them, though a whole apart.
    let halves = AxisMarks::values([0.5, 1.5, 2.5]);
    let read: Vec<String> = labels(&halves, (0.0, 3.0), 3.0).into_iter().map(|l| l.1).collect();
    assert_eq!(read, ["0.5", "1.5", "2.5"]);

    // A given domain is the scale's, whatever the marks reach.
    assert_eq!(domain(Some((20.0, 24.0)), [30.0].into_iter(), &auto, true), (20.0, 24.0));
  }
}
