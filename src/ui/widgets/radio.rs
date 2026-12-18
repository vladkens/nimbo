// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The picker's radio group look, [RadioGroupPickerStyle]: macOS's radio buttons, a column of
//! them or a row ([Ui::horizontal_radio_group_layout]), over the segments' input
//! ([PickerConfiguration::segments]).
//!
//! ```ignore
//! ui.picker_style(&RadioGroupPickerStyle).picker(&mut self.scheme, &SCHEMES);
//! ui.picker_style(&RadioGroupPickerStyle).horizontal_radio_group_layout().picker(&mut v, &SIZES);
//! ```

use super::checkbox::check_fill;
use crate::scene::{Color, Frame, Quad, Rect};
use crate::ui::{
  Align, Axis, Behavior, EnvironmentValue, PickerConfiguration, PickerStyle, Style, Theme, Ui, px,
  rigid,
};

/// The options as radio buttons, as SwiftUI's `.radioGroup` on the Mac: a circle before each
/// label, the selected one in the accent round a white dot, the others in the check box's grey;
/// a column, 6 apart, or a row, 16 apart ([Ui::horizontal_radio_group_layout]). A click picks
/// one, the arrows step while the group has focus (its ring round the selected circle), as
/// AppKit's. Disabled, the circle as when off and the dot in the dimmed label colour.
#[derive(Clone, Copy, Debug, Default)]
pub struct RadioGroupPickerStyle;

/// How [RadioGroupPickerStyle] lays its buttons out: a column unless
/// [Ui::horizontal_radio_group_layout] put a row.
#[derive(Clone, Copy, Debug)]
struct RadioGroupLayout(Axis);

impl EnvironmentValue for RadioGroupLayout {
  fn default_value(_: &Ui) -> Self {
    Self(Axis::Vertical)
  }
}

impl PickerStyle for RadioGroupPickerStyle {
  fn make_body(&self, ui: &mut Ui<'_>, mut c: PickerConfiguration<'_>) {
    let t = ui.controls_theme();
    let b = c.segments(ui);
    let row = ui.environment_value::<RadioGroupLayout>().0 == Axis::Horizontal;
    // The group takes the focus; its ring goes round the selected circle, as AppKit's.
    let group = Style::new().w(rigid()).gap(if row { 16.0 } else { 6.0 });
    let group = group.align(Align::Start, Align::Start).tab_focusable_quiet();
    let group = ui.dim_style(group, b.disabled);
    let ringed = b.focused.then(|| c.selection().unwrap_or(0));
    let items = |ui: &mut Ui| {
      (0..c.len()).for_each(|i| button(ui, &t, &b, &c, i, ringed == Some(i)));
    };

    match row {
      true => _ = ui.row(group, items),
      false => _ = ui.col(group, items),
    }
  }
}

/// Option `i` of `c` as a radio button of the group `b` in theme `t`, ringed when `ring`.
fn button(ui: &mut Ui, t: &Theme, b: &Behavior, c: &PickerConfiguration, i: usize, ring: bool) {
  let (item, on, off, d) = (c.item_id(i), c.selection() == Some(i), b.disabled, t.sizes.check);
  let hot = ui.ctl_hot(item, !off && ui.hovered(item));
  let hot = if !off && ui.pressed(item) { 1.0 } else { hot };
  // Disabled, the accent goes: the circle as when off, the dot in the label's colour, dimmed on
  // its own as a canvas draws past the group's opacity.
  let (fill, edge) = check_fill(t, on && !off, hot);
  let dot = on.then(|| if off { ui.dim(t.text, true) } else { t.on_accent });
  let ring = ring.then_some(t.focus);

  let circle = Style::new().size(px(d), px(d)).radius(d / 2.0).bg(fill).border(edge.0, edge.1);
  let s = b.pointer(Style::new().gap((d * 0.4).round()).align(Align::Start, Align::Center));
  ui.with_id(item).row(s, |ui| {
    ui.canvas(circle, move |f, r| radio(f, r, dot, ring));
    ui.text(c.label(i), t.label());
  });
}

/// A radio button's marks over its circle `r`: the dot of the selected one, 5 across at 16, and
/// the focus ring, 3 wide around it.
fn radio(f: &mut Frame, r: Rect, dot: Option<Color>, ring: Option<Color>) {
  if let Some(c) = dot {
    let k = r.w * 5.0 / 16.0;
    let at = Rect::new(r.x + (r.w - k) / 2.0, r.y + (r.h - k) / 2.0, k, k);
    f.quad(Quad::new(at, c).radius(k / 2.0));
  }

  if let Some(c) = ring {
    let w = 3.0;
    let o = Rect::new(r.x - w, r.y - w, r.w + 2.0 * w, r.h + 2.0 * w);
    f.quad(Quad::new(o, [0.0; 4]).radius(r.w / 2.0 + w).border(w, c));
  }
}

impl Ui<'_> {
  /// Lays the radio buttons of the next picker, or of every picker built in the next container,
  /// out in a row ([RadioGroupPickerStyle]), as SwiftUI's `.horizontalRadioGroupLayout()`.
  pub fn horizontal_radio_group_layout(&mut self) -> &mut Self {
    self.environment(RadioGroupLayout(Axis::Horizontal))
  }
}
