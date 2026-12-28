// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Widgets drawn from the theme ([Ui::theme]): label, link, button styles (an [Icon] too), ⓘ and
//! "?" buttons, text field, search field, token field and selectable text, check box, switch,
//! slider style, segmented and radio group picker styles, date picker styles, progress bar and
//! spinner, badge, tooltip, charts ([Ui::chart]), the hotkey recorder, and images from pixels; each
//! at the control size ([Ui::control_size]). Each control is its behaviour (`*_behavior`, as
//! [super::behavior] lists) plus drawing from the theme: an app that wants its own look draws over
//! the same behaviour.
//!
//! ```ignore
//! if ui.button("Refresh").clicked { self.refresh() }
//! if ui.button_style(&BorderedProminentButtonStyle).button("Save").clicked { self.save() }
//! ui.disabled(!self.dirty).button("Revert");
//! ui.toggle_style(&CheckboxToggleStyle).toggle(&mut self.wrap, "Wrap lines");
//! Slider::new(&mut self.level, 10.0..=90.0).step(10.0).show(ui);
//! ui.slider_style(&MySliderStyle).slider(&mut self.zoom, 0.0..=200.0);
//! ui.picker_style(&SegmentedPickerStyle).picker(&mut self.size, &SIZES);
//! ui.help("Back to the default").icon_button(Icon::RESET);
//! ui.control_size(ControlSize::Small).row(Style::new(), |ui| ui.button("Small"));
//! ```
//!
//! Each widget takes the id set by [Ui::id] or [Ui::key], else one by its position, and returns
//! a [Response](super::Response) with `clicked`, and `changed` when it changed the value it
//! edits (written back at once, so the view reads the new value further down). Hover fades in
//! and out ([super::Theme::fade]) where the theme hovers that control
//! ([super::Theme::hover_all]), and every control shows the pointing hand; [Ui::disabled] dims a
//! widget and ignores its input (no hover, no hand). Disabled, a control keeps the accent where
//! it fills the part that is on (a selected segment, a switch's track, a button toggle, a
//! prominent button, a progress bar), dimmed with the rest, and loses it where it only marks a
//! value (a check box's box, a slider's fill), which goes grey, as AppKit's controls do on macOS
//! 27; a look of the app's own follows the same rule. Controls take focus by Tab only, as
//! AppKit's do; a focused one is ringed ([super::Theme::focus_ring]), Space activates it (a push
//! button Enter too on Windows and Linux), and
//! the arrows step a segmented control or a slider (by its step, else a twentieth; Page Up and
//! Page Down a tenth, Home and End to its ends).

mod badge;
mod button;
mod chart;
mod checkbox;
mod date_picker;
mod divider;
mod field;
pub(crate) mod hotkey_recorder;
mod label;
mod link;
mod progress;
mod radio;
mod segmented;
mod slider;
mod toggle;
mod token_field;
mod tooltip;

pub use button::{BorderedButtonStyle, BorderedProminentButtonStyle, BorderlessButtonStyle};
pub(crate) use button::{ButtonLook, Face, MarkShift, OnPopup, Variant, draw, look};
pub use chart::{AnnotationPosition, AxisMarkPosition, AxisMarks, ChartContent, ChartMark};
pub use checkbox::CheckboxToggleStyle;
pub(crate) use checkbox::check;
pub use date_picker::{
  FieldDatePickerStyle, GraphicalDatePickerStyle, StepperFieldDatePickerStyle,
};
pub use field::RoundedBorderTextFieldStyle;
pub use radio::RadioGroupPickerStyle;
pub use segmented::SegmentedPickerStyle;
pub(crate) use segmented::{segmented_frame, segments};
pub use slider::LinearSliderStyle;
pub use toggle::{ButtonToggleStyle, SwitchToggleStyle};
pub use token_field::TokenField;
pub use tooltip::TooltipHelpStyle;

use super::{Id, Style, Ui};
use crate::scene::{Color, alpha, mix};

impl Ui<'_> {
  /// A hover fade for `id`, 0 to 1, on the theme's transition: `on` while hovered. Its state
  /// is `id.key("hot")`.
  pub fn hot(&mut self, id: Id, on: bool) -> f32 {
    let fade = self.theme().fade;
    self.animate(id.key("hot"), on as u8 as f32, fade)
  }

  /// [Ui::hot] for a control macOS draws no hover on (a push button, a switch): the fade while
  /// hovered when the theme hovers every control ([super::Theme::hover_all]), else 0.
  pub fn ctl_hot(&mut self, id: Id, on: bool) -> f32 {
    let all = self.theme().hover_all;
    self.hot(id, on && all)
  }

  /// `c` dimmed as opacity dims an element when `off`, for what opacity doesn't reach
  /// (canvases): an opaque colour mixed toward the ground, so strokes stay opaque where they
  /// overlap; a translucent one fainter.
  pub(crate) fn dim(&self, c: Color, off: bool) -> Color {
    let t = self.theme();
    match (off, c[3] < 1.0) {
      (false, _) => c,
      (true, true) => alpha(c, c[3] * t.disabled),
      (true, false) => mix(t.bg, c, t.disabled),
    }
  }

  /// A control's box, dimmed when `off`: what a disabled control looks like, its root built
  /// with [Ui::control].
  pub(crate) fn dim_style(&self, s: Style, off: bool) -> Style {
    if off { s.opacity(self.theme().disabled) } else { s }
  }
}

#[cfg(test)]
mod tests {
  use crate::Harness;
  use crate::app::{App, Appearance, Event};
  use crate::scene::{Color, Size};
  use crate::ui::{
    CheckboxToggleStyle, Id, SegmentedPickerStyle, Style, Tag, Theme, Ui, UiState, grow, px,
  };

  /// The controls that show the accent, on, at full and selected, disabled with the window.
  struct Controls {
    off: bool,
  }

  impl App for Controls {
    fn view(&mut self, ui: &mut Ui) {
      let ground = Style::new().w(grow()).h(grow()).pad(10.0).gap(10.0).bg(ui.theme().bg);
      ui.disabled(self.off).col(ground, |ui| {
        let views = [Tag::new(0, "List"), Tag::new(1, "Grid")];
        ui.picker_style(&SegmentedPickerStyle).id("seg").picker(&mut 1, &views);
        ui.id("switch").toggle(&mut true, "Live");
        ui.toggle_style(&CheckboxToggleStyle).id("check").toggle(&mut true, "Wrap");
        ui.frame(px(200.0), None).id("slider").slider(&mut 1.0, 0.0..=1.0);
      });
    }
  }

  /// One rule, AppKit's: disabled, the accent that fills what is on (a selected segment, a
  /// switch's track) stays, dimmed; the one that marks a value (a check box's box, a slider's
  /// fill) goes grey. In light and dark.
  #[test]
  fn disabled_fills_keep_the_accent_and_marks_go_grey() {
    for appearance in [Appearance::LIGHT, Appearance::DARK] {
      let mut h = Harness::new(Controls { off: false }, Size::new(300.0, 300.0), 2.0);
      h.event(Event::Appearance(appearance));
      let check = Theme::system(appearance).sizes.check;

      for off in [false, true] {
        h.app_mut().off = off;
        h.redraw();
        h.wait(std::time::Duration::from_millis(400));

        let img = h.render();
        let at = |name: Id, dx: f32, dy: f32| {
          let r = h.rect(name).unwrap();
          img.pixel(r.x + dx, r.y + r.h / 2.0 + dy)
        };
        let blue = |c: [u8; 4]| i32::from(c[2]) - i32::from(c[0]) > 50;
        let grey = |c: [u8; 4]| c[..3].iter().max().unwrap() - c[..3].iter().min().unwrap() < 12;

        let fills =
          [at(Id::of("seg").key(("item", 1usize)), 5.0, 0.0), at(Id::of("switch"), 6.0, 0.0)];
        for c in fills {
          assert!(blue(c), "{appearance:?} off {off}: a fill in the accent, {c:?}");
        }

        // The box's lower left, clear of the check; the slider's left end, under its fill.
        let (x, y) = (4.0 * check / 14.0, check / 2.0 - 4.0 * check / 14.0);
        let marks = [at(Id::of("check"), x, y), at(Id::of("slider"), 4.0, 0.0)];
        for c in marks {
          assert_eq!(blue(c), !off, "{appearance:?} off {off}: a mark, {c:?}");
          assert_eq!(grey(c), off, "{appearance:?} off {off}: a mark, {c:?}");
        }
      }
    }
  }

  #[test]
  fn dimmed_colours_fade_toward_the_ground() {
    let mut ui = Ui::new(UiState::default(), Size::new(10.0, 10.0), None, Default::default());
    for t in [Theme::PLATES_LIGHT, Theme::PLATES_DARK] {
      ui.set_theme(t);
      // Composited over the ground, a dimmed colour is nearer the ground than the colour.
      let over = |c: Color| -> f32 { t.bg[0] * (1.0 - c[3]) + c[0] * c[3] };
      for c in [t.track, t.accent, t.raised, t.secondary] {
        let d = ui.dim(c, true);
        assert!((over(d) - t.bg[0]).abs() < (over(c) - t.bg[0]).abs(), "{c:?} dims to {d:?}");
      }

      assert_eq!(ui.dim(t.track, false), t.track);
    }
  }

  /// A field, a search field and a disabled slider framed, the slider under its least width; the
  /// same unframed after them; a row framed high around a field.
  #[derive(Default)]
  struct Framed {
    text: String,
    level: f32,
  }

  impl App for Framed {
    fn view(&mut self, ui: &mut Ui) {
      ui.col(Style::new().w(px(300.0)).gap(10.0), |ui| {
        ui.frame(px(90.0), None).id("field").text_field(&mut self.text, "");
        ui.frame(px(120.0), None).id("search").search_field(&mut self.text, "");
        let slider = ui.disabled(true).frame(px(90.0), px(30.0)).id("slider");
        slider.slider(&mut self.level, 0.0..=1.0);

        ui.id("after").text_field(&mut self.text, "");
        ui.id("after_slider").slider(&mut self.level, 0.0..=1.0);
        ui.frame(None, px(40.0)).id("row").row(Style::new(), |ui| {
          ui.id("inside").text_field(&mut self.text, "");
        });
      });
    }
  }

  #[test]
  fn a_text_field_and_a_slider_take_the_frame() {
    let mut h = Harness::new(Framed::default(), Size::new(400.0, 400.0), 1.0);
    h.frame();
    let rect = |id: &str| h.rect(Id::of(id)).unwrap();
    let (field, after) = (rect("field"), rect("after"));
    assert_eq!((field.w, field.h), (90.0, after.h), "the width, its own height");
    assert_eq!(rect("search").w, 120.0);
    let slider = rect("slider");
    assert_eq!((slider.w, slider.h), (90.0, 30.0), "under its least width, disabled");
  }

  #[test]
  fn a_frame_is_used_once() {
    let mut h = Harness::new(Framed::default(), Size::new(400.0, 400.0), 1.0);
    h.frame();
    let rect = |id: &str| h.rect(Id::of(id)).unwrap();
    let (after, slider) = (rect("after"), rect("after_slider"));
    assert_eq!((after.w, slider.w), (300.0, 300.0), "the elements after keep their own");
    assert!(slider.h < 30.0, "{slider:?}");
    let (row, inside) = (rect("row"), rect("inside"));
    assert_eq!((row.h, inside.h), (40.0, after.h), "the row's, not its child's");
  }

  const LONG: &str = "A label far longer than its most width";

  /// A button and a field given their least sizes, a field and a label their most, a field
  /// framed past its most, a disabled button at its least; the same unlimited after them; a row
  /// given its least height around a button.
  #[derive(Default)]
  struct Limited {
    text: String,
  }

  impl App for Limited {
    fn view(&mut self, ui: &mut Ui) {
      ui.col(Style::new().w(px(300.0)).gap(10.0), |ui| {
        ui.min_frame(120.0, None).id("button").button("OK");
        ui.min_frame(None, 40.0).id("tall").text_field(&mut self.text, "");
        ui.max_frame(150.0, None).id("field").text_field(&mut self.text, "");
        ui.max_frame(60.0, None).id("label").label(LONG);
        let both = ui.max_frame(100.0, None).frame(px(150.0), None).id("both");
        both.text_field(&mut self.text, "");
        ui.disabled(true).min_frame(120.0, None).id("off").button("OK");

        ui.id("after_button").button("OK");
        ui.id("after_field").text_field(&mut self.text, "");
        ui.id("after_label").label(LONG);
        ui.min_frame(None, 60.0).id("row").row(Style::new(), |ui| {
          ui.id("inside").button("OK");
        });
      });
    }
  }

  #[test]
  fn each_limit_takes_effect() {
    let mut h = Harness::new(Limited::default(), Size::new(400.0, 600.0), 1.0);
    h.frame();
    let rect = |id: &str| h.rect(Id::of(id)).unwrap();
    let (button, plain) = (rect("button"), rect("after_button"));
    assert!(plain.w < 120.0, "{plain:?}");
    assert_eq!((button.w, button.h), (120.0, plain.h), "the least width, its own height");
    assert_eq!(rect("tall").h, 40.0, "the least height");

    assert_eq!(rect("field").w, 150.0, "a growing field up to its most");
    let (label, plain) = (rect("label"), rect("after_label"));
    assert!(plain.w > 60.0, "{plain:?}");
    assert_eq!((label.w, label.h), (60.0, plain.h), "a label cut at its most");
    assert_eq!(rect("both").w, 100.0, "the most over the frame set after it");
    assert_eq!(rect("off").w, 120.0, "disabled");
  }

  #[test]
  fn limits_are_used_once() {
    let mut h = Harness::new(Limited::default(), Size::new(400.0, 600.0), 1.0);
    h.frame();
    let rect = |id: &str| h.rect(Id::of(id)).unwrap();
    let (button, field) = (rect("after_button"), rect("after_field"));
    assert!(button.w < 120.0, "{button:?}");
    assert_eq!((field.w, field.h), (300.0, rect("field").h), "the elements after keep their own");
    let (row, inside) = (rect("row"), rect("inside"));
    assert_eq!((row.h, inside.h), (60.0, button.h), "the row's, not its child's");
  }
}
