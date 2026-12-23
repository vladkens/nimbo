// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The date picker's looks from the theme, as SwiftUI's date picker styles on the Mac
//! ([DatePickerStyle]): [FieldDatePickerStyle], the date in a text field's box, its selected
//! segment in the accent while focused; [StepperFieldDatePickerStyle], the same with a stepper
//! beside it, as AppKit's `NSDatePicker` (`.textFieldAndStepper`) in System Settings › General ›
//! Date & Time; [GraphicalDatePickerStyle], a month to pick a day from, as SwiftUI's `.graphical`
//! in the look of macOS Calendar's month in its sidebar.

use super::button::{Variant, look};
use super::field::field_frame;
use crate::date::DateFormat;
use crate::scene::{Frame, Point, Rect, alpha};
use crate::t;
use crate::text::Weight;
use crate::ui::{
  Align, ControlSize, DatePickerConfiguration, DatePickerStyle, Dim, GridDay, Role, Style,
  TextStyle, Ui, grow, px,
};

/// The theme's date field, as SwiftUI's `.field`: day, month and year in a text field's box
/// ([crate::RoundedBorderTextFieldStyle]'s) as AppKit's, the separators tight, the digits
/// monospaced ([crate::Font::monospaced_digit]); the selected one on the accent while focused.
#[derive(Clone, Copy, Debug, Default)]
pub struct FieldDatePickerStyle;

/// The theme's date field with a stepper after it, as SwiftUI's `.stepperField` and System
/// Settings' date: [FieldDatePickerStyle] and, 4 points on, arrows a push button's ground
/// ([crate::BorderedButtonStyle]) as high as the field, the upper one stepping the selected
/// segment up, the lower one down. The shell's default.
#[derive(Clone, Copy, Debug, Default)]
pub struct StepperFieldDatePickerStyle;

impl DatePickerStyle for FieldDatePickerStyle {
  fn make_body(&self, ui: &mut Ui<'_>, c: DatePickerConfiguration) {
    field(ui, &c);
  }
}

impl DatePickerStyle for StepperFieldDatePickerStyle {
  fn make_body(&self, ui: &mut Ui<'_>, c: DatePickerConfiguration) {
    ui.row(Style::new().gap(4.0).align(Align::Start, Align::Center), |ui| {
      field(ui, &c);
      stepper(ui, &c);
    });
  }
}

/// The theme's month, as SwiftUI's `.graphical` in the look of macOS Calendar's month in its
/// sidebar: the month and year, then the arrows to the months before and after with today
/// between them; the week's days from the format's first ([crate::DateFormat::first_weekday]);
/// six weeks of days, those of the months around faint, today on a red circle,
/// the date picked on a grey one. A click picks a day in the range; with focus the arrows move it
/// a day and a week, Page Up and Page Down a month.
#[derive(Clone, Copy, Debug, Default)]
pub struct GraphicalDatePickerStyle;

/// A day's cell: its circle, 24 across, in the middle.
const CELL_W: f32 = 32.0;
const CELL_H: f32 = 28.0;
const DOT: f32 = 24.0;

impl DatePickerStyle for GraphicalDatePickerStyle {
  fn make_body(&self, ui: &mut Ui<'_>, c: DatePickerConfiguration) {
    let t = ui.theme();
    let a = if c.is_enabled() { 1.0 } else { t.disabled() };
    // Padded, so the focus ring keeps clear of the days.
    let root = Style::new().w(Dim::Fit).pad(4.0).gap(4.0).opacity(a);
    c.root(ui).col(root, |ui| {
      header(ui, &c);
      weekdays(ui, &c);
      ui.col(Style::new().w(grow()), |ui| {
        for week in c.month().days.chunks(7) {
          ui.row(Style::new().w(grow()), |ui| week.iter().for_each(|d| day(ui, &c, d)));
        }
      });
    });
  }

  fn shows_month(&self) -> bool {
    true
  }
}

/// The month and year, then the arrows with today's dot between them.
fn header(ui: &mut Ui, c: &DatePickerConfiguration) {
  let t = ui.theme();
  let row = Style::new().w(px(7.0 * CELL_W)).h(px(24.0)).pads([0.0, 0.0, 0.0, 8.0]);
  ui.row(row.align(Align::Start, Align::Center), |ui| {
    let head = TextStyle::new(t.font().weight(Weight::Semibold), t.text()).nowrap();
    ui.text(c.month().first.month_and_year(), head);
    ui.spacer();
    [Arrow::Back, Arrow::Today, Arrow::Next].into_iter().for_each(|a| arrow(ui, c, a));
  });
}

/// The week's days over the columns.
fn weekdays(ui: &mut Ui, c: &DatePickerConfiguration) {
  let t = ui.theme();
  let small = TextStyle::new(t.small(), t.secondary()).nowrap();
  ui.row(Style::new().w(grow()).h(px(16.0)), |ui| {
    for d in c.month().weekdays {
      let cell = Style::new().w(px(CELL_W)).h(grow()).center();
      ui.row(cell, |ui| ui.text(d.short_name(), small));
    }
  });
}

#[derive(Clone, Copy, PartialEq)]
enum Arrow {
  Back,
  Today,
  Next,
}

/// One of the header's parts: a chevron to the month before or after, or today's dot, on a
/// circle of the hover while the pointer is on it.
fn arrow(ui: &mut Ui, c: &DatePickerConfiguration, which: Arrow) {
  let t = ui.theme();
  let (id, on, name) = match which {
    Arrow::Back => (c.id().key("previous month"), c.month().has_previous, t!("Previous Month")),
    Arrow::Today => (c.id().key("today"), c.month().has_today, t!("Today")),
    Arrow::Next => (c.id().key("next month"), c.month().has_next, t!("Next Month")),
  };

  ui.a11y(id, Role::Button).name(&name);

  // The root's opacity doesn't reach a canvas: dimmed here with the picker.
  let on = on && c.is_enabled();
  let hot = on && ui.hovered(id);
  let ground = if hot { alpha(t.text(), 0.1) } else { [0.0; 4] };
  let dim = if c.is_enabled() { 1.0 } else { t.disabled() };
  let ink = alpha(t.secondary(), dim * if on || !c.is_enabled() { 1.0 } else { 0.4 });
  let style = Style::new().w(px(24.0)).h(px(24.0));
  let part = match which {
    Arrow::Back => c.previous_month(ui),
    Arrow::Today => c.today(ui),
    Arrow::Next => c.next_month(ui),
  };

  part.canvas(style, move |f: &mut Frame, r: Rect| {
    f.rect(r, ground, r.w / 2.0);
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    match which {
      Arrow::Today => f.rect(Rect::new(cx - 3.0, cy - 3.0, 6.0, 6.0), ink, 3.0),
      _ => {
        let dx = if which == Arrow::Back { 2.0 } else { -2.0 };
        let pts =
          [Point::new(cx + dx, cy - 4.0), Point::new(cx - dx, cy), Point::new(cx + dx, cy + 4.0)];
        f.polyline(&pts, 1.5, ink);
      }
    }
  });
}

/// A day's cell, as macOS Calendar's: today on a red circle, the date picked on a grey one, the
/// days off the month or the range faint, the weekend paler; the hover's circle under the pointer.
fn day(ui: &mut Ui, c: &DatePickerConfiguration, d: &GridDay) {
  let cell = Style::new().w(px(CELL_W)).h(px(CELL_H)).center();
  if !d.real {
    ui.el(cell);
    return;
  }

  let t = ui.theme();
  let weekend = d.date.weekday().is_weekend();
  let hot = c.is_enabled() && d.enabled && !d.selected && !d.today && ui.hovered(d.id);
  let ink = match () {
    _ if d.today => t.on_accent(),
    _ if !d.enabled => alpha(t.tertiary(), 0.5),
    _ if !d.in_month => t.tertiary(),
    _ if weekend => t.secondary(),
    _ => t.text(),
  };

  let (ground, bold) = match () {
    _ if d.today => (t.danger(), true),
    _ if d.selected => {
      (alpha(t.text(), if ui.color_scheme().is_dark() { 0.2 } else { 0.15 }), true)
    }
    _ if hot => (alpha(t.text(), 0.1), false),
    _ => ([0.0; 4], false),
  };

  let font = if bold { t.font().weight(Weight::Semibold) } else { t.font() };
  let text = TextStyle::new(font, ink).nowrap();
  let circle = Style::new().w(px(DOT)).h(px(DOT)).radius(DOT / 2.0).bg(ground).center();
  let name = ui.environment_value::<DateFormat>().format(d.date);
  ui.a11y(d.id, Role::Button).name(&name);
  ui.row(cell, |ui| {
    c.day(ui, d).row(circle, |ui| ui.text(d.date.day().to_string(), text));
  });
}

/// The segments in the field's box, the root.
fn field(ui: &mut Ui, c: &DatePickerConfiguration) {
  let t = ui.theme();
  let style = t.field();
  let frame = field_frame(ui, &style, c.is_focused(), c.is_enabled());
  let frame = frame.w(Dim::Fit).h(px(t.sizes().control_h())).pad_xy(4.0, 0.0);
  // The digits one width, a segment as wide as its most: it keeps its width as its number
  // changes. The widest, for a font whose digits stay proportional; never cut.
  let text = t.label();
  let digits = text.font(text.get_font().monospaced_digit()).nowrap();
  // Each digit `n` times over, measured whole as the layout measures the text.
  let room = |ui: &mut Ui, n: usize| {
    (0..10).map(|d| ui.measure(&d.to_string().repeat(n), digits)).fold(0.0, f32::max)
  };
  c.root(ui).row(frame, |ui| {
    for (i, s) in c.segments().iter().enumerate() {
      if i > 0 {
        ui.text(c.separator(), text);
      }

      let (ground, ink) = match s.selected {
        true => (t.accent(), t.on_accent()),
        false => ([0.0; 4], text.get_color()),
      };

      let w = room(ui, s.digits);
      let seg = Style::new().w(px(w)).align(Align::Center, Align::Center);
      ui.with_id(s.id).row(seg.bg(ground).radius(3.0), |ui| ui.text(&s.text, digits.color(ink)));
    }
  });
}

/// The stepper: an upper and a lower arrow in a push button's ground, as high as the field.
fn stepper(ui: &mut Ui, c: &DatePickerConfiguration) {
  const W: f32 = 15.0;
  let t = ui.theme();
  let b = look(&t, Variant::Bordered, None, ui.environment_value::<ControlSize>());
  let h = t.sizes().control_h();
  let a = if c.is_enabled() { 1.0 } else { t.disabled };
  let frame = Style { bg: alpha(b.bg, b.bg[3] * a), ..b.frame };
  let frame = frame.w(px(W)).h(px(h)).min_w(W).min_h(h).pad(0.0).gap(0.0);

  // Each half's arrow, its ground the button's pressed one while held.
  let ink = alpha(t.text(), a * 0.85);
  let half = Style::new().w(px(W)).h(px(h / 2.0));
  let arrow = move |up: bool, held: bool| {
    let fill = if held { alpha(b.pressed, b.pressed[3] * a) } else { [0.0; 4] };
    move |f: &mut Frame, r: Rect| {
      f.rect(r, fill, 0.0);
      // A chevron 6 wide and 3 high, its middle the half's, nudged toward the other half.
      let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0 + if up { 1.0 } else { -1.0 });
      let dy = if up { 1.5 } else { -1.5 };
      let pts =
        [Point::new(cx - 3.0, cy + dy), Point::new(cx, cy - dy), Point::new(cx + 3.0, cy + dy)];
      f.polyline(&pts, 1.2, ink);
    }
  };

  let (up, down) = (c.is_incrementing(), c.is_decrementing());
  ui.col(frame.clip(), |ui| {
    c.increment(ui).canvas(half, arrow(true, up));
    c.decrement(ui).canvas(half, arrow(false, down));
  });
}

#[cfg(test)]
mod tests {
  use super::GraphicalDatePickerStyle;
  use crate::app::App;
  use crate::scene::Size;
  use crate::ui::{DatePicker, Id, Role, Ui};
  use crate::{Date, DateFormat, Harness, Modifiers, NamedKey, Theme, Weekday};

  struct One(Date);

  impl App for One {
    fn view(&mut self, ui: &mut Ui) {
      ui.id("day").date_picker(&mut self.0);
    }
  }

  /// Under the shell a field and a stepper, whose arrows step the selected segment, the year
  /// first as the field has no focus; the field's width kept as the numbers change.
  #[test]
  fn the_shells_stepper_steps_the_selected_segment() {
    let mut h = Harness::new(One(Date::new(2026, 11, 27).unwrap()), Size::new(300.0, 100.0), 1.0);
    let (id, w) = (Id::of("day"), h.rect(Id::of("day")).unwrap().w);
    assert!(h.click_id(id.key("increment")));
    assert_eq!((h.app().0, h.focus_id()), (Date::new(2027, 11, 27).unwrap(), Some(id)));
    h.click_id(id.key(("segment", 1)));
    h.click_id(id.key("decrement"));

    h.click_id(id.key("decrement"));
    assert_eq!(h.app().0, Date::new(2027, 9, 27).unwrap());
    h.frame();
    assert_eq!(h.rect(id).unwrap().w, w);
  }

  /// As AppKit's: the separators tight between the segments, the digits monospaced, so `11`
  /// takes the room `27` does (within the pixel the layout rounds to).
  #[test]
  fn the_separators_sit_tight_and_the_digits_tabular() {
    let mut h = Harness::new(One(Date::new(2026, 11, 27).unwrap()), Size::new(300.0, 100.0), 1.0);
    let seg = |h: &Harness<One>, i: usize| h.rect(Id::of("day").key(("segment", i))).unwrap();
    let (year, month, day) = (seg(&h, 0), seg(&h, 1), seg(&h, 2));
    let font = Theme::PLATES_LIGHT.font();
    let sep = h.measure("-", font);
    let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
    assert!(near(month.x - year.x - year.w, sep), "{year:?} {month:?} {sep}");
    assert!(near(day.x - month.x - month.w, sep), "{month:?} {day:?} {sep}");

    let (digits, same) = (font.monospaced_digit(), |a: f32, b: f32| (a - b).abs() < 0.01);
    assert!(same(h.measure("11", digits), h.measure("27", digits)));
    // Measured whole, as the layout does: a digit's width rounds up to a pixel once a segment.
    let (two, four) = (h.measure("00", digits), h.measure("0000", digits));
    assert!(near(month.w, two) && near(day.w, two) && near(year.w, four));
  }

  fn d(y: u32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
  }

  /// A month to pick from, in a format, within a range.
  struct Month {
    date: Date,
    format: DateFormat,
    range: (Date, Date),
  }

  impl App for Month {
    fn view(&mut self, ui: &mut Ui) {
      let ui = ui.date_picker_style(&GraphicalDatePickerStyle).environment(self.format);
      DatePicker::new(&mut self.date).range(self.range.0..=self.range.1).show(ui.id("cal"));
    }
  }

  fn month(date: Date) -> Harness<Month> {
    let app = Month { date, format: DateFormat::ISO, range: (Date::MIN, Date::MAX) };
    Harness::new(app, Size::new(400.0, 400.0), 1.0)
  }

  /// The day of the grid at `i`, 0 the first cell.
  fn cell(i: usize) -> Id {
    Id::of("cal").key(("day", i))
  }

  /// Weeks from Monday in ISO: November 2026 starts on a Sunday, so the grid opens on Monday 26
  /// October and the 1st is the seventh cell; a click on the 18th picks it, focusing nothing.
  #[test]
  fn a_click_picks_a_day_of_the_month() {
    let mut h = month(d(2026, 11, 27));
    let first = h.find(Role::Button, "2026-10-26").unwrap();
    assert_eq!(first.id, cell(0));
    assert_eq!(h.find(Role::Button, "2026-11-01").unwrap().id, cell(6));
    assert!(h.click_id(cell(23)));
    assert_eq!(h.app().date, d(2026, 11, 18));
    // Focus by Tab only, as a button's.
    assert_eq!(h.focus_id(), None);
  }

  /// The arrows show the month before and after without changing the date; a day of a month
  /// around picks it and shows its month.
  #[test]
  fn the_arrows_show_the_months_around() {
    let mut h = month(d(2026, 11, 27));
    assert!(h.click_id(Id::of("cal").key("next month")));
    h.frame();
    assert_eq!(h.app().date, d(2026, 11, 27));
    // December 2026 starts on a Tuesday: the grid opens on Monday 30 November.
    assert_eq!(h.find(Role::Button, "2026-11-30").unwrap().id, cell(0));
    assert!(h.click_id(cell(0)));
    h.frame();
    assert_eq!(h.app().date, d(2026, 11, 30));
    assert_eq!(h.find(Role::Button, "2026-10-26").unwrap().id, cell(0));
  }

  /// With focus the arrows move the date a day and a week, Page Down a month, and the month
  /// shown follows it.
  #[test]
  fn the_keys_move_the_date() {
    let none = Modifiers::empty();
    let mut h = month(d(2026, 11, 27));
    h.key(NamedKey::Tab, none);
    assert_eq!(h.focus_id(), Some(Id::of("cal")));

    h.key(NamedKey::ArrowRight, none);
    assert_eq!(h.app().date, d(2026, 11, 28));
    h.key(NamedKey::ArrowDown, none);
    assert_eq!(h.app().date, d(2026, 12, 5));
    h.key(NamedKey::ArrowUp, none);
    h.key(NamedKey::ArrowLeft, none);
    assert_eq!(h.app().date, d(2026, 11, 27));

    h.key(NamedKey::PageDown, none);
    h.frame();
    assert_eq!(h.app().date, d(2026, 12, 27));
    assert_eq!(h.find(Role::Button, "2026-11-30").unwrap().id, cell(0));
  }

  /// Days out of the range can't be picked, and no arrow goes to a month wholly out of it.
  #[test]
  fn the_range_bounds_the_days_and_the_months() {
    let mut h = month(d(2026, 11, 27));
    h.app_mut().range = (d(2026, 11, 10), d(2026, 11, 30));
    h.frame();
    assert!(!h.click_id(cell(7)) || h.app().date == d(2026, 11, 27));
    assert_eq!(h.app().date, d(2026, 11, 27));
    for arrow in ["previous month", "next month"] {
      h.click_id(Id::of("cal").key(arrow));
      h.frame();
      assert_eq!(h.find(Role::Button, "2026-10-26").map(|e| e.id), Some(cell(0)), "{arrow}");
    }
  }

  /// Weeks from Sunday where the format says so: the grid opens on Sunday 1 November.
  #[test]
  fn the_formats_first_weekday_leads_the_weeks() {
    let mut h = month(d(2026, 11, 27));
    h.app_mut().format.first_weekday = Weekday::Sunday;
    h.frame();
    let first = h.find_all(Role::Button).into_iter().find(|e| e.id == cell(0)).unwrap();
    assert_eq!(first.name, "2026-11-01");
  }

  /// At the calendar's ends the days past it are blank, the rest under their weekdays: 1 January
  /// of the year 1, a Monday, in the second column of a week from Sunday.
  #[test]
  fn the_calendars_ends_leave_blank_days() {
    let mut h = month(Date::MIN);
    h.app_mut().format.first_weekday = Weekday::Sunday;
    h.frame();
    assert_eq!(h.find(Role::Button, "0001-01-01").map(|e| e.id), Some(cell(1)));
    assert!(h.find_all(Role::Button).iter().all(|e| e.id != cell(0)));

    h.app_mut().date = Date::MAX;
    h.frame();
    let shown = h.find_all(Role::Button).into_iter().filter(|e| e.name == "9999-12-31").count();
    assert_eq!(shown, 1);
  }

  /// Today's dot picks today, and shows its month.
  #[test]
  fn today_picks_today() {
    let mut h = month(d(2001, 2, 3));
    assert!(h.click_id(Id::of("cal").key("today")));
    assert_eq!(h.app().date, Date::today());
  }
}
