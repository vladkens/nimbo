// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The theme's menus, [DefaultMenuStyle]: macOS 26's, the shell's look for [crate::Ui::menu], the
//! picker's menu ([super::MenuPickerStyle]) and the context menus drawn where the platform shows
//! none (the harness), over the menus' behaviour ([crate::ui::behavior]).

use crate::menu::ButtonRole;
use crate::scene::alpha;
use crate::ui::widgets::check;
use crate::ui::{Align, MenuItemConfiguration, MenuStyle, Style, TextStyle, Ui, grow, px};

/// The theme's menu, macOS 26's: [crate::Theme::popup]'s box, the highlighted item in the accent
/// 4 in from its sides, its corners concentric with the box's; a column of check marks and one of
/// icons when the menu has them, the shortcut at the right in secondary text, a destructive item's
/// label red, a disabled item dimmed. The shell's.
#[derive(Clone, Copy, Debug, Default)]
pub struct DefaultMenuStyle;

impl MenuStyle for DefaultMenuStyle {
  fn panel(&self, ui: &Ui<'_>) -> Style {
    ui.theme().popup()
  }

  /// The theme's hairline, 11 high, from the labels when `checks`.
  fn make_divider(&self, ui: &mut Ui<'_>, checks: bool) {
    let t = ui.theme();
    let pads = [0.0, 12.0, 0.0, if checks { 28.0 } else { 12.0 }];
    let s = Style::new().w(grow()).h(px(12.0)).pads(pads).align(Align::Start, Align::Center);
    ui.row(s, |ui| {
      ui.el(Style::new().w(grow()).h(px(1.0)).bg(t.line));
    });
  }

  /// [crate::Theme::section]'s small semibold secondary text.
  fn make_header(&self, ui: &mut Ui<'_>, title: &str, checks: bool) {
    let t = ui.theme();
    let s = Style::new().w(grow()).h(px(t.sizes.item_h));
    let s = s.pads([0.0, 12.0, 0.0, if checks { 28.0 } else { 12.0 }]);
    ui.row(s.align(Align::Start, Align::Center), |ui| ui.text(title, t.section()));
  }

  fn make_item(&self, ui: &mut Ui<'_>, c: MenuItemConfiguration<'_>) {
    let t = ui.theme();
    let red = c.role() == Some(ButtonRole::Destructive);
    let (bg, ink) = match c.is_highlighted() {
      true => (t.accent, t.on_accent),
      false => (alpha(t.accent, 0.0), if red { t.danger } else { t.text }),
    };

    // The check column 8 in, as a pop-up button's menu; without one, the text 12 in.
    let pads = if c.has_check_column() { [0.0, 12.0, 0.0, 8.0] } else { [0.0, 12.0, 0.0, 12.0] };

    // A second line makes it taller, 4 above and below its lines.
    let sub = c.subtitle();
    let s = Style::new().w(grow());
    let s = if sub.is_empty() { s.h(px(t.sizes.item_h)) } else { s.min_h(t.sizes.item_h) };
    let [_, right, _, left] = pads;
    let pads = if sub.is_empty() { pads } else { [4.0, right, 4.0, left] };
    let s = s
      .pads(pads)
      .gap(4.0)
      .align(Align::Start, Align::Center)
      .radius((t.sizes.menu_radius - 4.0).max(t.radius))
      .bg(bg)
      .opacity(if c.is_enabled() { 1.0 } else { t.disabled });
    let (checked, key, icon) = (c.is_checked(), c.shortcut(), c.icon());
    ui.row(s, |ui| {
      if c.has_check_column() {
        ui.canvas(Style::new().w(px(16.0)).h(px(16.0)), move |f, r| {
          if checked {
            check(f, r, 1.6, ink);
          }
        });
      }

      if c.has_icon_column() {
        ui.canvas(Style::new().w(px(16.0)).h(px(16.0)), move |f, r| {
          if let Some(icon) = icon {
            icon.default_stroke(1.6).draw(f, r, ink);
          }
        });
      }

      match sub {
        "" => ui.text(c.label(), t.label().color(ink)),
        sub => {
          let faint = if c.is_highlighted() { ink } else { t.secondary };
          ui.col(Style::new().w(grow()), |ui| {
            ui.text(c.label(), t.label().color(ink));
            ui.text(sub, TextStyle::new(t.small, faint).line_limit(1));
          });
        }
      }

      if !key.is_empty() {
        ui.el(Style::new().w(grow()).min_w(20.0));
        let ink = if c.is_highlighted() { ink } else { t.secondary };
        ui.text(key, t.label().color(ink).nowrap());
      }
    });
  }
}
