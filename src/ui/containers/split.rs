// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The split: two panes with a divider to drag between them, or a sidebar and its detail
//! ([Split::navigation]), the divider drawn by the environment's [SplitStyle]
//! ([Ui::split_style]): the theme's hairline, [ThinSplitStyle], unless the app put its own.
//!
//! ```ignore
//! Split::new(Axis::Horizontal).ratio(&mut self.side).min(160.0, 320.0).show(ui.id("split"), |ui, pane| match pane {
//!   0 => self.sidebar(ui),
//!   _ => self.main(ui),
//! });
//! ```
//!
//! The split keeps its ratio in the app or in its own state; dragging the divider honours both
//! panes' minimum and maximum sizes. The behaviour is [Ui::split_behavior].

use super::toolbar::Sidebar;
use crate::ui::{
  Axis, EnvironmentValue, Float, Response, SplitConfiguration, SplitStyle, Style, Ui, UnitPoint,
  grow, pct, px,
};

/// The theme's divider, as AppKit's `NSSplitView.DividerStyle.thin`: a hairline in the theme's
/// line colour, the same under the pointer and while dragged (only the resize pointer says it
/// moves), its grip 7 points wide; dimmed when disabled. The default.
#[derive(Clone, Copy, Debug, Default)]
pub struct ThinSplitStyle;

impl SplitStyle for ThinSplitStyle {
  fn make_body(&self, ui: &mut Ui<'_>, c: SplitConfiguration) {
    let t = ui.theme();
    let line = ui.dim(t.line, !c.is_enabled());
    let grip = match c.axis() {
      Axis::Horizontal => Style::new().size(px(7.0), grow()),
      Axis::Vertical => Style::new().size(grow(), px(7.0)),
    };

    ui.row(Style::new().size(grow(), grow()).bg(line), |ui| {
      let at = Float::parent().attach(UnitPoint::CENTER).anchor(UnitPoint::CENTER).clip();
      c.grip(ui).float(at).el(grip);
    });
  }
}

/// [ThinSplitStyle] where neither a container nor the window put one.
impl EnvironmentValue for &'static dyn SplitStyle {
  fn default_value(_: &Ui) -> Self {
    &ThinSplitStyle
  }
}

/// Two panes side by side or stacked ([Split::new]) with a divider to drag
/// (`id.key("handle")`), as SwiftUI's `HSplitView` and `VSplitView`; or a sidebar beside its
/// detail ([Split::navigation]), as `NavigationSplitView`.
pub struct Split<'s> {
  axis: Axis,
  ratio: Option<&'s mut f32>,
  init: f32,
  min: [f32; 2],
  max: [f32; 2],
  /// The first pane is a sidebar column ([Split::navigation]).
  sidebar: bool,
}

impl<'s> Split<'s> {
  /// Panes along `axis`: [Axis::Horizontal] left and right of a vertical divider, Vertical
  /// above and below a horizontal one.
  pub fn new(axis: Axis) -> Self {
    let max = [f32::INFINITY; 2];
    Self { axis, ratio: None, init: 0.5, min: [0.0; 2], max, sidebar: false }
  }

  /// A sidebar column left of its detail, as SwiftUI's `NavigationSplitView`: a toolbar built
  /// in the sidebar ([Ui::toolbar]) is its part of the window's title bar, its items at its
  /// trailing edge by the divider (the sidebar toggle, as macOS 26 puts it); one in the detail is
  /// the rest of the bar.
  pub fn navigation() -> Self {
    Self { sidebar: true, ..Self::new(Axis::Horizontal) }
  }

  /// The first pane's share of the split, kept by the app; without it the split keeps its
  /// own, from [Split::initial].
  pub fn ratio(self, ratio: &'s mut f32) -> Self {
    Self { ratio: Some(ratio), ..self }
  }

  pub fn initial(self, ratio: f32) -> Self {
    Self { init: ratio, ..self }
  }

  /// The least size of each pane along the split, in points.
  pub fn min(self, first: f32, second: f32) -> Self {
    Self { min: [first, second], ..self }
  }

  /// The most size of each pane along the split, in points, `f32::INFINITY` for none (the
  /// default), as SwiftUI's `navigationSplitViewColumnWidth(min:ideal:max:)` bounds a sidebar.
  pub fn max(self, first: f32, second: f32) -> Self {
    Self { max: [first, second], ..self }
  }

  /// Builds the panes with `pane(ui, 0)` and `pane(ui, 1)` and the divider between them in the
  /// environment's [SplitStyle]; `changed` when a drag moved the divider.
  pub fn show<'a>(self, ui: &mut Ui<'a>, mut pane: impl FnMut(&mut Ui<'a>, usize)) -> Response {
    /// The ratio, when the app doesn't hold it.
    #[derive(Default)]
    struct Own(Option<f32>);

    let style = ui.environment_value::<&dyn SplitStyle>();
    let (id, ax) = (ui.take_id(), self.axis.index());
    let handle = id.key("handle");
    let own = ui.state::<Own>(id).0;
    let mut r = self.ratio.as_deref().copied().unwrap_or(own.unwrap_or(self.init));
    let b = ui.split_behavior(id, handle, self.axis, &mut r, [self.min, self.max]);
    let min = b.min;
    match self.ratio {
      Some(x) => *x = r,
      None => ui.state::<Own>(id).0 = Some(r),
    }

    // Shown within the minimums; the ratio kept is the one asked, for when there is room again.
    // The split clips, so a window narrower than both minimums shrinks it, and them next frame.
    let p = pct(b.shown * 100.0);
    let (first, second, place) = match ax {
      0 => (
        Style::new().w(p).min_w(min[0]).h(grow()),
        Style::new().size(grow(), grow()).min_w(min[1]),
        Style::new().size(px(1.0), grow()),
      ),
      _ => (
        Style::new().h(p).min_h(min[0]).w(grow()),
        Style::new().size(grow(), grow()).min_h(min[1]),
        Style::new().size(grow(), px(1.0)),
      ),
    };

    let (sidebar, config) = (self.sidebar, SplitConfiguration { b: b.handle, axis: self.axis });
    let panes = |ui: &mut Ui<'a>| {
      // A navigation split's leading pane is the sidebar column, the other the detail: a
      // toolbar in each is that column's ([Ui::toolbar]).
      let mut column = |ui: &mut Ui<'a>, i: usize, style: Style| {
        let was = sidebar.then(|| ui.set_slot((i == 0).then_some(Sidebar)));
        ui.col(style.clip(), |ui| pane(ui, i));
        if let Some(was) = was {
          ui.set_slot(was);
        }
      };

      column(ui, 0, first);
      // The divider's place, as thick as the panes' bounds leave it, whatever the style builds.
      ui.row(place, |ui| style.make_body(ui, config));
      column(ui, 1, second);
    };
    let (ui, fill) = (ui.with_id(id), Style::new().size(grow(), grow()).clip());
    let mut resp = if ax == 0 { ui.row(fill, panes) } else { ui.col(fill, panes) }.response;
    resp.changed = b.handle.changed;
    resp
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Harness;
  use crate::app::App;
  use crate::scene::{Color, Rect, Size};
  use crate::ui::{Cursor, Id, Theme};

  const REST: Color = [1.0, 0.0, 0.0, 1.0];
  const OVER: Color = [0.0, 1.0, 0.0, 1.0];
  const HELD: Color = [0.0, 0.0, 1.0, 1.0];
  const OFF: Color = [0.5, 0.5, 0.5, 1.0];

  /// A divider of the app's: red, green under the pointer, blue while dragged, grey when
  /// disabled; its grip 21 wide, wider than the theme's.
  struct Bar;

  impl SplitStyle for Bar {
    fn make_body(&self, ui: &mut Ui<'_>, c: SplitConfiguration) {
      let fill = match (c.is_enabled(), c.is_held(), c.is_hovered()) {
        (false, ..) => OFF,
        (_, true, _) => HELD,
        (_, _, true) => OVER,
        _ => REST,
      };

      // Wider than its place: the panes keep theirs.
      ui.row(Style::new().size(px(5.0), grow()).bg(fill), |ui| {
        let at = Float::parent().attach(UnitPoint::CENTER).anchor(UnitPoint::CENTER);
        c.grip(ui).float(at).el(Style::new().size(px(21.0), grow()));
      });
    }
  }

  /// Splits on a white ground: one in [Bar] when `.1`, then one stacked in the theme's look; the
  /// first's share in `.0`, disabled when `.2`.
  struct Styled(f32, bool, bool);

  impl App for Styled {
    fn view(&mut self, ui: &mut Ui) {
      let white = |ui: &mut Ui, _| _ = ui.el(Style::new().size(grow(), grow()).bg([1.0; 4]));
      let s = Style::new().size(grow(), px(100.0));
      let ui = ui.disabled(self.2);
      let ui = if self.1 { ui.split_style(&Bar) } else { ui };
      ui.col(s, |ui| Split::new(Axis::Horizontal).ratio(&mut self.0).show(ui.id("a"), white));
      ui.col(s, |ui| Split::new(Axis::Vertical).show(ui.id("b"), white));
    }
  }

  #[test]
  fn a_style_draws_over_the_behaviour() {
    let mut h = Harness::new(Styled(0.5, true, false), Size::new(200.0, 200.0), 1.0);
    let rgb = |c: Color| c.map(|v| (v * 255.0).round() as u8);
    let px = |h: &mut Harness<Styled>| h.render().pixel(100.0, 50.0);
    assert_eq!(px(&mut h), rgb(REST));
    // Its bar wider than its place: the panes keep their sizes, 1 apart.
    let t = &h.rt.ui.last;
    let a = t.find(Id::of("a")).unwrap();
    let kids: Vec<f32> = t.nodes.iter().filter(|n| n.parent == a).map(|n| n.rect.w).collect();
    assert_eq!(kids[..3], [100.0, 1.0, 99.0]);

    // Its grip under the resize pointer 10 out, past the theme's 3.5; hovered, then held.
    h.move_to(110.0, 50.0);
    h.frame();
    assert_eq!((h.cursor(), px(&mut h)), (Cursor::ResizeX, rgb(OVER)));
    h.press(110.0, 50.0);
    h.move_to(130.0, 50.0);
    h.frame();
    assert_eq!(px(&mut h), [255; 4], "the line moved on");
    assert_eq!(h.render().pixel(120.0, 50.0), rgb(HELD));
    h.release(130.0, 50.0);
    h.frame();
    assert!((h.app().0 - 0.6).abs() < 0.01, "{}", h.app().0);

    // Disabled: grey, no resize pointer, no drag.
    h.app_mut().2 = true;
    h.redraw();
    h.move_to(125.0, 50.0);
    h.frame();
    assert_eq!((h.cursor(), h.render().pixel(120.0, 50.0)), (Cursor::Arrow, rgb(OFF)));
    h.press(125.0, 50.0);
    h.move_to(60.0, 50.0);
    h.frame();
    h.release(60.0, 50.0);
    assert!((h.app().0 - 0.6).abs() < 0.01, "{}", h.app().0);
  }

  /// The style reaches the splits built in the container it was put on; the theme's hairline
  /// elsewhere, the same under the pointer, its grip 7 wide, the pointer across the split.
  #[test]
  fn a_containers_style_reaches_its_splits_only() {
    for styled in [true, false] {
      let mut h = Harness::new(Styled(0.5, styled, false), Size::new(200.0, 200.0), 1.0);
      let line = Theme::system(h.rt.ui.appearance()).line;
      let theirs = h.render().pixel(100.0, 50.0);
      let ours = [REST, line].map(|c| c.map(|v| (v * 255.0).round() as u8));
      assert!(theirs[..3] == ours[usize::from(!styled)][..3], "{styled}: {theirs:?}");

      // The theme's stays a hairline under the pointer, as AppKit's thin divider.
      h.move_to(100.0, 50.0);
      h.frame();
      let over = h.render().pixel(100.0, 50.0);
      assert!(styled || (h.cursor(), over) == (Cursor::ResizeX, theirs), "{over:?}");
      let b = h.rect(Id::of("b").key("handle")).unwrap();
      assert_eq!(b.h, 7.0);
      h.move_to(100.0, b.y + 3.0);
      assert_eq!(h.cursor(), Cursor::ResizeY);
      h.move_to(100.0, b.y + b.h + 1.0);
      assert_eq!(h.cursor(), Cursor::Arrow);
    }
  }

  /// A split with minimums wider than the window.
  struct Narrow;

  impl App for Narrow {
    fn view(&mut self, ui: &mut Ui) {
      Split::new(Axis::Horizontal).min(100.0, 100.0).show(ui.id("split"), |ui, _| {
        ui.el(Style::new().size(grow(), grow()));
      });
    }
  }

  #[test]
  fn a_split_narrower_than_its_minimums_shrinks_both_panes() {
    let mut h = Harness::new(Narrow, Size::new(150.0, 200.0), 1.0);
    // The first frame fits it, its view run again on its layout.
    h.frame();
    let split = h.rect(Id::of("split")).unwrap();
    let kids: Vec<Rect> =
      h.rt.ui.last.nodes.iter().filter(|n| n.parent != 0).map(|n| n.rect).collect();
    assert!(split.w <= 150.0, "{split:?}");
    assert!(kids.iter().all(|r| r.x + r.w <= split.x + split.w + 0.5), "{kids:?}");
  }

  /// A split asked for 10% with a first pane of 200 at least.
  struct Held(f32);

  impl App for Held {
    fn view(&mut self, ui: &mut Ui) {
      Split::new(Axis::Horizontal).ratio(&mut self.0).min(200.0, 100.0).show(
        ui.id("split"),
        |ui, _| {
          ui.el(Style::new().size(grow(), grow()));
        },
      );
    }
  }

  #[test]
  fn a_drag_starts_from_the_divider_where_it_shows() {
    let mut h = Harness::new(Held(0.1), Size::new(500.0, 200.0), 1.0);
    h.frame();
    let handle = h.rect(Id::of("split").key("handle")).unwrap();
    let (x, y) = (handle.x + handle.w / 2.0, handle.y + 20.0);
    assert!((x - 200.5).abs() < 1.0, "{handle:?}");

    // 10 points right moves it 10 points: no dead zone from the ratio asked.
    h.move_to(x, y);
    h.press(x, y);
    h.move_to(x + 10.0, y);
    h.frame();
    h.release(x + 10.0, y);
    assert!((h.app().0 - 0.42).abs() < 0.005, "{}", h.app().0);

    // A drag no frame saw held: pressed, moved and released between frames.
    h.frame();
    let x = x + 10.0;
    h.press(x, y);
    h.move_to(x + 20.0, y);
    h.release(x + 20.0, y);
    // The pointer moves on before the frame: the drag ends where it was released.
    h.move_to(x + 120.0, y);
    h.frame();
    assert!((h.app().0 - 0.46).abs() < 0.005, "{}", h.app().0);
  }

  /// A split of a first pane 100 to 200 wide and a second one 150 wide at least.
  struct Bounded(f32);

  impl App for Bounded {
    fn view(&mut self, ui: &mut Ui) {
      let split =
        Split::navigation().ratio(&mut self.0).min(100.0, 150.0).max(200.0, f32::INFINITY);
      split.show(ui.id("split"), |ui, _| _ = ui.el(Style::new().size(grow(), grow())));
    }
  }

  /// Dragged past its maximum or its minimum, the first pane stops there; the second pane's
  /// minimum wins over the first's maximum where the window has no room for both.
  #[test]
  fn a_drag_stops_at_the_panes_bounds() {
    let mut h = Harness::new(Bounded(0.3), Size::new(500.0, 200.0), 1.0);
    let first = |h: &Harness<Bounded>| h.rect(Id::of("split").key("handle")).unwrap().x + 3.0;
    assert_eq!(first(&h), 150.0);

    let drag = |h: &mut Harness<Bounded>, by: f32| {
      let x = first(h) + 0.5;
      h.move_to(x, 100.0);
      h.press(x, 100.0);
      h.move_to(x + by, 100.0);
      h.frame();
      h.release(x + by, 100.0);
      h.frame();
    };
    drag(&mut h, 300.0);
    assert_eq!(first(&h), 200.0, "at its maximum");
    drag(&mut h, -300.0);
    assert_eq!(first(&h), 100.0, "at its minimum");

    h.app_mut().0 = 0.6;
    h.resize(Size::new(300.0, 200.0), 1.0);
    h.frame();
    h.frame();
    assert_eq!(first(&h), 149.0, "the second pane keeps its 150");
  }

  /// A split asked for 10% with a first pane of 200 at least, in a box the app sizes.
  struct Boxed(f32);

  impl App for Boxed {
    fn view(&mut self, ui: &mut Ui) {
      ui.col(Style::new().size(px(self.0), px(200.0)), |ui| {
        Split::new(Axis::Horizontal).initial(0.1).min(200.0, 100.0).show(
          ui.id("split"),
          |ui, _| {
            ui.el(Style::new().size(grow(), grow()));
          },
        );
      });
    }
  }

  #[test]
  fn a_split_refits_in_the_frame_its_box_grows() {
    let mut h = Harness::new(Boxed(500.0), Size::new(1000.0, 200.0), 1.0);
    let at = |h: &Harness<Boxed>| h.rect(Id::of("split").key("handle")).unwrap().x + 3.5;
    assert!((at(&h) - 200.5).abs() < 1.0, "{}", at(&h));
    // Twice as wide: the first pane keeps its 200, not 40% of the new width.
    h.app_mut().0 = 1000.0;
    h.frame();
    assert!((at(&h) - 200.5).abs() < 1.0, "{}", at(&h));
  }
}
