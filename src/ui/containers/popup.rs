// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The picker's menu look, [MenuPickerStyle]: macOS's pop-up button, its options a menu over it;
//! bordered as AppKit's, borderless in a form's row as System Settings'; its input is the
//! pop-up's ([PickerConfiguration::pop_up]).
//!
//! ```ignore
//! ui.id("launch").picker(&mut self.launch, &[Tag::new(Launch::Window, "Show the window"), ..]);
//! Picker::new(&mut self.lang).option(0, "System Default").divider().options(&LANGS).show(ui);
//! ```

use crate::scene::{Color, Frame, Point, Rect, alpha, mix};
use crate::ui::widgets::{Variant, look};
use crate::ui::{
  Align, Behavior, ControlSize, EnvironmentValue, MenuStyle, PickerConfiguration, PickerStyle,
  Style, TextStyle, Theme, Ui, grow, px, rigid,
};

/// macOS's pop-up button, as SwiftUI's `.menu`, the shell's default: AppKit's `NSPopUpButton`, a
/// push button ([crate::BorderedButtonStyle]) with up and down chevrons after the label; in a
/// form's row ([crate::Ui::form_row]) System Settings' borderless one, a chevron capsule after
/// the label. As wide as the label, or its frame ([Ui::frame] and its limits) filled by the label;
/// its menu at least [crate::Sizes::menu_w] in the environment's [MenuStyle], the option checked.
#[derive(Clone, Copy, Debug, Default)]
pub struct MenuPickerStyle;

/// Whether the controls built in it sit in a form's row ([crate::Ui::form_row], which puts it):
/// a pop-up button is borderless there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InFormRow(pub(crate) bool);

impl EnvironmentValue for InFormRow {
  fn default_value(_: &Ui) -> Self {
    Self(false)
  }
}

impl PickerStyle for MenuPickerStyle {
  fn make_body(&self, ui: &mut Ui<'_>, mut c: PickerConfiguration<'_>) {
    let t = ui.theme();
    let id = c.id();
    let b = c.pop_up(ui);
    match ui.environment_value::<InFormRow>().0 {
      true => borderless(ui, &t, &c, b),
      false => bordered(ui, &t, &c, b),
    }

    // At least as wide as the button, or wider; in the environment's menu style.
    let style = ui.environment_value::<&dyn MenuStyle>();
    let pop_w = ui.rect(id).map_or(0.0, |r| r.w).max(t.sizes.menu_w);
    c.menu(ui, style.panel(ui).min_w(pop_w), |ui, c| {
      for i in 0..c.len() {
        c.menu_item(ui, i);
        if c.divider_after(i) {
          style.make_divider(ui, true);
        }
      }
    });
  }
}

/// The selected option's label in `text`, growing over the button: as wide as it is while the
/// button hugs it ([rigid]: text beside it wraps instead), else all the app's frame leaves it
/// ([Ui::frame] and its limits), cut with "…" in less.
fn label(ui: &mut Ui, c: &PickerConfiguration, text: TextStyle) {
  let label = c.selection().map_or("", |i| c.label(i));
  ui.frame(grow(), None).text(label, text);
}

/// AppKit's bordered pop-up button over `b`, as measured: a push button's frame, the label 12 in,
/// the chevrons 7.5 by 10.5 at 13 points ending 10 from the end, 19 after the label; held or
/// open, the pushed fill.
fn bordered(ui: &mut Ui, t: &Theme, c: &PickerConfiguration, b: Behavior) {
  let size = ui.environment_value::<ControlSize>();
  let s = look(t, Variant::Bordered, None, size);
  let k = s.text.get_font().size / 13.0;
  let hot = ui.ctl_hot(b.id, b.hovered);
  let down = ui.hot(b.id.key("open"), b.pressed || ui.menu_open(b.id));
  let fade = |c: Color| if b.disabled { alpha(c, c[3] * t.disabled) } else { c };
  let (bg, ink) = (fade(mix(mix(s.bg, s.hover, hot), s.pressed, down)), fade(s.text.get_color()));

  let frame = s.frame.bg(bg).border(t.control_border.width(), fade(t.line));
  let pads = [0.0, (10.0 * k).round(), 0.0, t.button_padding(size)];
  let frame = frame.pads(pads).gap((18.0 * k).round());
  ui.row(frame.w(rigid()).align(Align::Start, Align::Center), |ui| {
    label(ui, c, s.text.color(ink));
    let cap = Style::new().w(px((8.0 * k).round())).h(px((12.0 * k).round()));
    ui.canvas(cap, move |f, r| chevrons(f, r, k, ink));
  });
}

/// System Settings' borderless pop-up button over `b`, in a form's row: the label 13 in and a
/// chevron capsule after it; hovered or open, the frame fills with the capsule's colour.
/// Disabled, [crate::Theme::tertiary] ink and the capsule at half, as System Settings dims one.
fn borderless(ui: &mut Ui, t: &Theme, c: &PickerConfiguration, b: Behavior) {
  let open = ui.menu_open(b.id);
  // macOS's own hover, whatever hover_all says: the frame fills, the capsule merges into it.
  let hot = ui.hot(b.id, b.hovered || open);
  let down = ui.hot(b.id.key("open"), open);
  let h = t.sizes.control_h;
  let fill = mix(t.raised, t.pressed, down);
  let frame = Style::new()
    .h(px(h))
    .pads([0.0, 4.0, 0.0, 12.0])
    .gap(12.0)
    .align(Align::Start, Align::Center)
    .radius(t.radius)
    .bg(alpha(fill, fill[3] * hot));
  let (text, ink) = match b.disabled {
    true => (t.label().color(t.tertiary), t.tertiary),
    false => (t.label(), t.text),
  };

  let cap = alpha(t.raised, t.raised[3] * if b.disabled { 0.5 } else { 1.0 - hot });
  ui.row(frame.w(rigid()), |ui| {
    label(ui, c, text);
    let d = h - 4.0;
    let cap = Style::new().w(px(d)).h(px(d)).radius(d / 2.0).bg(cap);
    ui.canvas(cap, move |f, r| chevrons(f, r, 1.0, ink));
  });
}

/// Up and down chevrons centred in `r`, their ink 7.5 by 10.5 points at scale `k` 1, stroked
/// 1.5.
fn chevrons(f: &mut Frame, r: Rect, k: f32, c: Color) {
  let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
  let p = |x: f32, y: f32| Point::new(cx + x * k, cy + y * k);
  f.polyline(&[p(-3.0, -1.75), p(0.0, -4.5), p(3.0, -1.75)], 1.5, c);
  f.polyline(&[p(-3.0, 1.75), p(0.0, 4.5), p(3.0, 1.75)], 1.5, c);
}

#[cfg(test)]
mod tests {
  use std::ops::Range;

  use super::*;
  use crate::app::{App, Event};
  use crate::keys::Key;
  use crate::scene::Size;
  use crate::ui::{FormRow, FormStyle, Id, Picker, Tag, Theme};
  use crate::{Harness, Modifiers, NamedKey};

  /// A pop-up the app can disable.
  #[derive(Default)]
  struct Pick {
    cur: usize,
    off: bool,
  }

  impl App for Pick {
    fn view(&mut self, ui: &mut Ui) {
      let options = [Tag::new(0, "Red"), Tag::new(1, "Green"), Tag::new(2, "Blue")];
      ui.disabled(self.off).id("pick").picker(&mut self.cur, &options);
    }
  }

  /// A form row with a pop-up showing `value`, at most `max` wide if given.
  struct Long {
    value: &'static str,
    max: Option<f32>,
  }

  impl App for Long {
    fn view(&mut self, ui: &mut Ui) {
      let fs = FormStyle::plates(&ui.theme());
      let mut cur = 0;
      ui.id("row").form_row(&fs, FormRow::new("Microphone"), |ui| {
        let pop = Picker::new(&mut cur).option(0, self.value);
        pop.show(ui.max_frame(self.max, None).id("pick"));
      });
    }
  }

  #[derive(Clone, Copy, Debug, PartialEq)]
  enum Lang {
    Auto,
    En,
    De,
  }

  /// A picker of values with a divider after the first.
  struct Langs(Lang);

  impl App for Langs {
    fn view(&mut self, ui: &mut Ui) {
      let p = Picker::new(&mut self.0).option(Lang::Auto, "System Default").divider();
      p.option(Lang::En, "English").option(Lang::De, "Deutsch").show(ui.id("lang"));
    }
  }

  /// The value picked is written back; a divider draws a line between the options it stands
  /// between, the items counting options only.
  #[test]
  fn a_picker_writes_back_values_with_a_line_at_its_divider() {
    let mut h = Harness::new(Langs(Lang::Auto), Size::new(300.0, 240.0), 1.0);
    let lang = Id::of("lang");
    h.frame();
    h.click_id(lang);
    h.frame();
    let (a, b) = (h.rect(lang.key(("item", 0usize))).unwrap(), h.rect(lang.key(("item", 1usize))));
    let b = b.unwrap();
    assert!(b.y - (a.y + a.h) >= 10.0, "a line between: {a:?} {b:?}");
    let c = h.rect(lang.key(("item", 2usize))).unwrap();
    assert_eq!(c.y, b.y + b.h, "none after");
    h.click_id(lang.key(("item", 2usize)));
    assert_eq!(h.app().0, Lang::De);
  }

  #[test]
  fn a_pop_up_picks_by_letters_and_closes_when_disabled() {
    let mut h = Harness::new(Pick::default(), Size::new(300.0, 200.0), 1.0);
    let pick = Id::of("pick");
    h.frame();
    h.rt.ui.set_focus(Some(pick));
    h.key(Key::Char('b'), Modifiers::empty());
    assert_eq!(h.app().cur, 2);

    // Down opens it on the current option, checked.
    h.key(NamedKey::ArrowDown, Modifiers::empty());
    h.frame();
    h.frame();
    assert!(h.rect(pick.key("menu")).is_some() && h.rect(pick.key(("item", 2usize))).is_some());

    // Disabled while open: it closes and its options can't be picked.
    h.app_mut().off = true;
    h.frame();
    h.frame();
    assert!(h.rect(pick.key("menu")).is_none());
    h.key(NamedKey::Enter, Modifiers::empty());
    assert_eq!(h.app().cur, 2);
  }

  /// The window losing the focus closes an open list, nothing picked, as macOS closes its menus.
  #[test]
  fn a_pop_up_closes_when_the_window_loses_the_focus() {
    let mut h = Harness::new(Pick::default(), Size::new(300.0, 200.0), 1.0);
    let pick = Id::of("pick");
    h.frame();
    h.rt.ui.set_focus(Some(pick));
    h.key(NamedKey::ArrowDown, Modifiers::empty());
    h.frame();
    h.frame();
    assert!(h.rect(pick.key("menu")).is_some());
    h.event(Event::Focus(false));
    h.frame();
    assert!(h.rect(pick.key("menu")).is_none());
    assert_eq!(h.app().cur, 0);
  }

  /// At most 220 wide, a long value ends in "…" there: the row's label keeps its line.
  #[test]
  fn a_long_value_stops_at_its_most() {
    let value = "A microphone with a very long name, as USB devices report theirs";
    let h = Harness::new(Long { value, max: Some(220.0) }, Size::new(500.0, 200.0), 1.0);
    assert_eq!(h.rect(Id::of("pick")).map(|r| r.w), Some(220.0));
    assert!(h.rect(Id::of("row")).unwrap().h < 60.0, "the label on one line");
  }

  /// A value that fits its row is shown whole, wider than the list's least width.
  #[test]
  fn a_value_that_fits_stays_whole() {
    let value = "System Default (MacBook Pro Microphone)";
    let h = Harness::new(Long { value, max: None }, Size::new(560.0, 200.0), 1.0);
    let w = h.rect(Id::of("pick")).unwrap().w;
    assert!(w > Theme::system(h.rt.ui.appearance()).sizes.menu_w, "{w}");
    assert!(h.rect(Id::of("row")).unwrap().h < 60.0, "the label on one line");
  }

  /// A pop-up as wide as its label, then framed 200 wide, at least 200 wide, and wider than its
  /// most, on the light theme's ground.
  struct Framed;

  impl App for Framed {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(Theme::PLATES_LIGHT);
      let options = [Tag::new(0, "Warnings"), Tag::new(1, "Errors and their long reasons")];
      ui.col(Style::new().w(grow()).h(grow()).pad(10.0).gap(10.0).bg(ui.theme().bg), |ui| {
        ui.id("plain").picker(&mut 0, &options);
        ui.frame(px(200.0), None).id("fixed").picker(&mut 0, &options);
        ui.min_frame(200.0, None).id("least").picker(&mut 0, &options);
        ui.max_frame(100.0, None).id("most").picker(&mut 1, &options);
      });
    }
  }

  /// Framed, held to a least width or to a most, the label fills the button: it starts 12 in,
  /// the chevrons end 10 from its end with nothing between; unframed, it hugs the label.
  #[test]
  fn a_framed_pop_up_fills_its_frame_with_its_label() {
    let mut h = Harness::new(Framed, Size::new(400.0, 200.0), 2.0);
    h.frame();
    let rect = |id: &str| h.rect(Id::of(id)).unwrap();
    let (plain, fixed, least, most) = (rect("plain"), rect("fixed"), rect("least"), rect("most"));
    assert!(plain.w < 150.0, "it hugs the label: {plain:?}");
    assert_eq!((fixed.w, least.w, most.w), (200.0, 200.0, 100.0));

    let img = h.render();
    // Dark ink in column `x` of `r`, over rows `ys`: its label's middle, 8 to 16, or all.
    let ink = |r: Rect, x: f32, ys: Range<i32>| {
      ys.into_iter().any(|y| img.pixel(r.x + x, r.y + y as f32)[0] < 150)
    };
    for r in [plain, fixed, least, most] {
      let mid = |x: f32| ink(r, x, 8..16);
      assert!(!mid(11.0) && (12..16).any(|x| mid(x as f32)), "the label 12 in: {r:?}");
      assert!(mid(r.w - 10.5) && !mid(r.w - 9.0), "the chevrons 10 from the end: {r:?}");
    }

    for r in [fixed, least] {
      let between = (plain.w as i32..170).any(|x| ink(r, x as f32, 8..16));
      assert!(!between, "nothing between the label and the chevrons: {r:?}");
    }

    // A long label cut with "…" short of the gap before the chevrons, which start at 82.5.
    let last = (0..80).rfind(|&x| ink(most, x as f32, 0..most.h as i32));
    assert!(last.is_some_and(|x| (50..65).contains(&x)), "the label cut: {last:?}");
  }

  /// The same pop-up alone, small, and in a form's row, on the light theme's ground.
  struct Places;

  impl App for Places {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(Theme::PLATES_LIGHT);
      let fs = FormStyle::plates(&ui.theme());
      let options = [Tag::new(0, "Warnings"), Tag::new(1, "Errors")];
      ui.col(Style::new().w(grow()).h(grow()).pad(10.0).gap(10.0).bg(ui.theme().bg), |ui| {
        ui.id("alone").picker(&mut 0, &options);
        ui.control_size(ControlSize::Small).id("small").picker(&mut 0, &options);
        ui.form_row(&fs, FormRow::new("Logging"), |ui| ui.id("row").picker(&mut 0, &options));
      });
    }
  }

  /// Alone, AppKit's bordered pop-up button: a push button's fill and height at the control
  /// size, the label 12 in, the chevrons' ink 10 from its end; in a form's row, borderless, its
  /// frame clear at rest.
  #[test]
  fn a_pop_up_is_bordered_but_in_a_forms_row() {
    let mut h = Harness::new(Places, Size::new(500.0, 200.0), 2.0);
    h.frame();
    let t = Theme::PLATES_LIGHT;
    let (alone, small, row) =
      (h.rect(Id::of("alone")), h.rect(Id::of("small")), h.rect(Id::of("row")));
    let (alone, small, row) = (alone.unwrap(), small.unwrap(), row.unwrap());
    assert_eq!((alone.h, small.h), (t.sizes.control_h, t.sizes.small_h));

    let img = h.render();
    let at = |r: Rect, x: f32| img.pixel(r.x + x, r.y + r.h / 2.0);
    let raised = mix(t.bg, [t.raised[0], t.raised[1], t.raised[2], 1.0], t.raised[3]);
    let fill = raised.map(|v| (v * 255.0).round() as u8);
    let near = |a: [u8; 4], b: [u8; 4]| (0..3).all(|i| a[i].abs_diff(b[i]) <= 2);
    assert!(near(at(alone, 4.0), fill), "{:?}, not {fill:?}", at(alone, 4.0));
    assert!(near(at(small, 4.0), fill), "{:?}", at(small, 4.0));
    // The label's first ink 12 in, none before; the chevrons' last ink 10 from the end.
    let ink = |x: f32| (0..8).any(|dy| img.pixel(alone.x + x, alone.y + 8.0 + dy as f32)[0] < 150);
    assert!(!ink(11.0) && (12..16).any(|x| ink(x as f32)), "the label 12 in");
    assert!(ink(alone.w - 10.5) && !ink(alone.w - 9.0), "the chevrons 10 from the end");

    let plate = img.pixel(row.x - 2.0, row.y + row.h / 2.0);
    assert_eq!(at(row, 4.0), plate, "no fill in a form's row");
  }
}
