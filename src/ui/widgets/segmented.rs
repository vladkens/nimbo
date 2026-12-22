// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The picker's segmented look, [SegmentedPickerStyle]: segments side by side, one selected, over
//! the segments' input ([PickerConfiguration::segments]).

use crate::scene::alpha;
use crate::ui::{
  Align, Behavior, Id, PickerConfiguration, PickerStyle, Style, TextStyle, Theme, Ui, grow, px,
  rigid,
};

/// Segments side by side, the selected one in the accent, as SwiftUI's `.segmented`: view modes,
/// filters with a count after the label ([crate::Tag::count]). Flat ([crate::Theme::flat]), one
/// raised capsule with dividers between unselected segments, as System Settings; else a bordered
/// box of inset segments. As wide as its labels.
#[derive(Clone, Copy, Debug, Default)]
pub struct SegmentedPickerStyle;

impl PickerStyle for SegmentedPickerStyle {
  fn make_body(&self, ui: &mut Ui<'_>, mut c: PickerConfiguration<'_>) {
    let t = ui.controls_theme();
    let b = c.segments(ui);
    // Its labels' width: text beside it wraps instead.
    let frame = ui.dim_style(segmented_frame(&t).w(rigid()), b.disabled);
    let (n, sel) = (c.len(), c.selection());
    ui.row(frame, |ui| {
      segments(
        ui,
        &t,
        &b,
        n,
        sel,
        |i| c.item_id(i),
        |ui, i, text| {
          ui.text(c.label(i), text);
          if let Some(n) = c.count(i) {
            ui.text(n, text.color(alpha(text.color, 0.65)).nowrap());
          }
        },
      );
    });
  }
}

/// The segmented control's box in theme `t`: flat ([Theme::flat]), one raised capsule, as System
/// Settings; else a bordered box the segments sit inset in. The segments go in it ([segments]).
pub(crate) fn segmented_frame(t: &Theme) -> Style {
  let h = t.sizes.control_h;
  match t.flat() {
    true => Style::new().h(px(h)).bg(t.raised).radius(t.radius),
    false => Style::new()
      .h(px(h))
      .pad(2.0)
      .gap(2.0)
      .radius(t.radius)
      .border(t.control_border.width(), t.line),
  }
}

/// `n` segments of a pick `b` ([Ui::pick_behavior]) in a [segmented_frame], segment `i` the
/// element `item(i)` with what `label(ui, i, style)` builds: the `sel` one in the accent, the
/// others hovered and pressed as macOS's, dividers between unselected ones when flat. Theme `t` is
/// the controls' ([Ui::controls_theme]).
pub(crate) fn segments(
  ui: &mut Ui<'_>,
  t: &Theme,
  b: &Behavior,
  n: usize,
  sel: Option<usize>,
  item: impl Fn(usize) -> Id,
  label: impl Fn(&mut Ui<'_>, usize, TextStyle),
) {
  let (off, flat, h) = (b.disabled, t.flat(), t.sizes.control_h);
  // macOS's divider, 1 × 14: #bdbdbd on the light capsule, #6d6d6d on the dark one.
  let ink = if t.scheme.is_dark() { [1.0; 4] } else { [0.0, 0.0, 0.0, 1.0] };
  let divider = alpha(ink, if t.scheme.is_dark() { 0.26 } else { 0.18 });
  for i in 0..n {
    let seg = item(i);
    let on = sel == Some(i);
    let down = !off && !on && ui.pressed(seg);
    let hot = ui.ctl_hot(seg, !off && !on && ui.hovered(seg));
    let (bg, text) = match (on, flat) {
      (true, _) => (t.accent, t.label().color(t.on_accent)),
      // Over the raised capsule: pressed reads macOS's #c6c6c6 / #606060.
      (false, true) if down => (t.pressed, t.label()),
      (false, true) => (alpha(t.text, 0.04 * hot), t.label()),
      (false, false) => (alpha(t.text, 0.08 * hot), t.muted()),
    };

    // At least two heights wide, so a short label ("7D", "All") isn't a sliver beside long ones.
    let pad = (h * 0.375).round();
    let s = Style::new().h(grow()).min_w(2.0 * h).pad_xy(pad, 0.0).gap(4.0).center();
    let radius = if flat { t.radius } else { t.radius - 2.0 };
    ui.with_id(seg).row(b.pointer(s.radius(radius).bg(bg)), |ui| label(ui, i, text));

    if flat && i + 1 < n {
      let shown = !on && sel != Some(i + 1);
      let line = Style::new().w(px(1.0)).h(px(16.0)).bg(if shown { divider } else { [0.0; 4] });
      ui.col(Style::new().h(grow()).align(Align::Start, Align::Center), |ui| ui.el(line));
    }
  }
}

#[cfg(test)]
mod tests {
  use super::SegmentedPickerStyle;
  use crate::app::App;
  use crate::scene::Size;
  use crate::ui::{Id, Style, Tag, Ui, px};
  use crate::{Harness, Modifiers, NamedKey};

  struct Seg(u8);

  impl App for Seg {
    fn view(&mut self, ui: &mut Ui) {
      ui.picker_style(&SegmentedPickerStyle).id("v").picker(
        &mut self.0,
        &[
          Tag::new(1, "List").count(12),
          Tag::new(2, "Grid").count(3),
          Tag::new(3, "Columns").count(0),
        ],
      );
    }
  }

  /// Segments after a note in a row `.0` wide.
  struct Beside(f32);

  impl App for Beside {
    fn view(&mut self, ui: &mut Ui) {
      ui.row(Style::new().w(px(self.0)), |ui| {
        ui.label("A note beside the control that wraps");
        ui.picker_style(&SegmentedPickerStyle)
          .id("v")
          .picker(&mut 1, &[Tag::new(1, "List"), Tag::new(2, "Grid")]);
      });
    }
  }

  #[test]
  fn segments_keep_their_width_beside_a_note() {
    let width = |row: f32| {
      let h = Harness::new(Beside(row), Size::new(400.0, 100.0), 1.0);
      h.rect(Id::of("v")).unwrap().w
    };
    let (narrow, wide) = (width(140.0), width(400.0));
    assert!((narrow - wide).abs() <= 1.0, "{narrow} beside a long note, {wide} alone");
  }

  /// Periods as a stock chart's buttons: a short label is no sliver beside a long one.
  struct Periods;

  impl App for Periods {
    fn view(&mut self, ui: &mut Ui) {
      let tags = [Tag::new(1, "Day"), Tag::new(2, "7D"), Tag::new(3, "All"), Tag::new(4, "Month")];
      ui.picker_style(&SegmentedPickerStyle).id("v").picker(&mut 1, &tags);
    }
  }

  #[test]
  fn short_segments_are_two_heights_wide() {
    let h = Harness::new(Periods, Size::new(400.0, 100.0), 1.0);
    let seg = |i: usize| h.rect(Id::of("v").key(("item", i))).unwrap();
    let tall = seg(0).h;
    for i in 0..3 {
      assert!(seg(i).w >= 2.0 * tall - 0.5, "segment {i}: {} wide, {tall} high", seg(i).w);
    }

    assert!(seg(3).w > seg(0).w, "Month is wider than Day");
  }

  #[test]
  fn segments_pick_by_click_and_arrows() {
    let mut h = Harness::new(Seg(1), Size::new(400.0, 100.0), 1.0);
    assert!(h.click_id(Id::of("v").key(("item", 2usize))));
    assert_eq!(h.app().0, 3);
    h.key(NamedKey::Tab, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(Id::of("v")));
    h.key(NamedKey::ArrowLeft, Modifiers::empty());
    assert_eq!(h.app().0, 2);
  }
}
