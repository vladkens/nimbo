// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The disclosure group's look from the theme ([AutomaticDisclosureGroupStyle]): a chevron that
//! turns down as it opens before the label, the content indented under the label; the shell's
//! default.

use crate::ui::form::chevron;
use crate::ui::{
  Align, DisclosureGroupConfiguration, DisclosureGroupStyle, Style, Transition, Ui, grow, px, rigid,
};

/// The chevron's box, and the gap after it: the content is indented by both, under the label.
const CHEVRON: f32 = 14.0;
const GAP: f32 = 4.0;

/// The theme's disclosure group, as SwiftUI's `.automatic` on the Mac outside a form: a chevron
/// in the secondary colour turning down ([crate::Theme::fade]) before the label, one control
/// high; the content indented to the label; dimmed when disabled. The shell's default.
#[derive(Clone, Copy, Debug, Default)]
pub struct AutomaticDisclosureGroupStyle;

impl DisclosureGroupStyle for AutomaticDisclosureGroupStyle {
  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: DisclosureGroupConfiguration<'_, 'a>) {
    let t = ui.theme();
    let (id, off) = (c.id(), !c.is_enabled());
    let tr = if ui.accessibility_reduce_motion() { Transition::linear(0.0) } else { t.fade };
    let turn = ui.animate(id.key("turn"), if c.is_expanded() { 1.0 } else { 0.0 }, tr);
    let ink = ui.dim(if c.is_pressed() { t.text } else { t.secondary }, off);
    let head = Style::new().w(rigid()).min_h(t.sizes.control_h).gap(GAP);
    ui.row(head.align(Align::Start, Align::Center), |ui| {
      let s = Style::new().size(px(CHEVRON), px(CHEVRON));
      ui.canvas(s, move |f, r| chevron(f, r, turn, ink));
      let label = t.label();
      c.label(ui, label.color(ui.dim(label.color, off)));
    });

    if c.is_expanded() {
      let shown = Style::new().w(grow()).pads([0.0, 0.0, 0.0, CHEVRON + GAP]);
      ui.col(shown, |ui| c.content(ui));
    }
  }
}
