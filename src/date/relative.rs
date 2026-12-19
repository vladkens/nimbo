// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A moment said from another ([DateTime::relative]): "5 minutes ago", "yesterday", "in 2
//! hours", in the largest unit of the time between them, as macOS's `RelativeDateTimeFormatter`
//! says it, in the language of nimbo's translations on every OS.

use super::{Date, DateTime};
use crate::{t, tn};

/// How a relative date names its unit, as SwiftUI's `Date.RelativeFormatStyle.Presentation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelativePresentation {
  /// In numbers: "1 day ago", "in 1 week".
  Numeric,
  /// A name where the language has one: "yesterday", "next week", "last year".
  Named,
}

/// The time from a reference to a moment in its largest unit, truncated: negative before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
  /// Within a second.
  Now,
  Seconds(i64),
  Minutes(i64),
  Hours(i64),
  /// Days, weeks, months and years count on the calendar, from the dates of the two moments.
  Days(i64),
  Weeks(i64),
  Months(i64),
  Years(i64),
}

impl Span {
  /// `t` from `reference`: in seconds, minutes or hours within a day of it, else in the days
  /// between their dates while under a week, in weeks while under a month, in months while under
  /// a year, then years (a month is from a day to the same day of the next).
  fn between(t: DateTime, reference: DateTime) -> Self {
    let secs = t.secs() - reference.secs();
    let days = t.date().days() - reference.date().days();
    let months = months(t.date(), reference.date());
    match secs.unsigned_abs() {
      0 => Self::Now,
      1..60 => Self::Seconds(secs),
      60..3600 => Self::Minutes(secs / 60),
      _ if secs.abs() < 86_400 || days == 0 => Self::Hours(secs / 3600),
      _ if days.abs() < 7 => Self::Days(days),
      _ if months == 0 => Self::Weeks(days / 7),
      _ if months.abs() < 12 => Self::Months(months),
      _ => Self::Years(months / 12),
    }
  }
}

/// The whole months from `b` to `a`, negative when `a` is before: from a day to the same day of
/// another month.
fn months(a: Date, b: Date) -> i64 {
  let n = |d: Date| i64::from(d.year()) * 12 + i64::from(d.month());
  let whole = n(a) - n(b);
  match whole.signum() {
    1 if a.day() < b.day() => whole - 1,
    -1 if a.day() > b.day() => whole + 1,
    _ => whole,
  }
}

impl DateTime {
  /// This moment said from `reference` (most often [DateTime::now]) in the language of the app's
  /// strings ([t!](crate::t)), as SwiftUI's `.relative(presentation:)`: "5 minutes ago", "in 2
  /// hours", "3 days ago"; [RelativePresentation::Named] says "yesterday", "next week" for one
  /// day, week, month or year. Under a day it counts hours (23:00 is "2 hours ago" at 01:00),
  /// then the calendar's days. Within a second, "now".
  pub fn relative(self, reference: DateTime, presentation: RelativePresentation) -> String {
    let named = presentation == RelativePresentation::Named;
    match Span::between(self, reference) {
      // Translators: a moment said from now, as macOS's RelativeDateTimeFormatter says it.
      Span::Now => t!("now").to_string(),
      Span::Days(-1) if named => t!("yesterday").to_string(),
      Span::Days(1) if named => t!("tomorrow").to_string(),
      Span::Weeks(-1) if named => t!("last week").to_string(),
      Span::Weeks(1) if named => t!("next week").to_string(),
      Span::Months(-1) if named => t!("last month").to_string(),
      Span::Months(1) if named => t!("next month").to_string(),
      Span::Years(-1) if named => t!("last year").to_string(),
      Span::Years(1) if named => t!("next year").to_string(),
      Span::Seconds(n) if n < 0 => tn!("{n} second ago", "{n} seconds ago", n.unsigned_abs()),
      Span::Seconds(n) => tn!("in {n} second", "in {n} seconds", n),
      Span::Minutes(n) if n < 0 => tn!("{n} minute ago", "{n} minutes ago", n.unsigned_abs()),
      Span::Minutes(n) => tn!("in {n} minute", "in {n} minutes", n),
      Span::Hours(n) if n < 0 => tn!("{n} hour ago", "{n} hours ago", n.unsigned_abs()),
      Span::Hours(n) => tn!("in {n} hour", "in {n} hours", n),
      Span::Days(n) if n < 0 => tn!("{n} day ago", "{n} days ago", n.unsigned_abs()),
      Span::Days(n) => tn!("in {n} day", "in {n} days", n),
      Span::Weeks(n) if n < 0 => tn!("{n} week ago", "{n} weeks ago", n.unsigned_abs()),
      Span::Weeks(n) => tn!("in {n} week", "in {n} weeks", n),
      Span::Months(n) if n < 0 => tn!("{n} month ago", "{n} months ago", n.unsigned_abs()),
      Span::Months(n) => tn!("in {n} month", "in {n} months", n),
      Span::Years(n) if n < 0 => tn!("{n} year ago", "{n} years ago", n.unsigned_abs()),
      Span::Years(n) => tn!("in {n} year", "in {n} years", n),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Locale;
  use crate::locale::{OWN, languages, set_thread};

  const H: i64 = 3600;
  const DAY: i64 = 86_400;

  /// 2026-11-27 09:41:05 UTC, an hour east of it.
  fn now() -> DateTime {
    DateTime::at(1_795_772_465 - H, 3600)
  }

  fn from_now(secs: i64) -> DateTime {
    DateTime::at(now().secs() + secs, 3600)
  }

  #[test]
  fn spans_take_the_largest_unit() {
    use Span::*;
    let cases = [
      (0, Now),
      (-1, Seconds(-1)),
      (59, Seconds(59)),
      (-60, Minutes(-1)),
      (-5 * 60 - 59, Minutes(-5)),
      (2 * H + 59 * 60, Hours(2)),
      (-23 * H, Hours(-23)),
      (-DAY, Days(-1)),
      (14 * H + 20 * 60, Hours(14)),
      (15 * H, Hours(15)),
      (DAY + H, Days(1)),
      (-6 * DAY, Days(-6)),
      (-7 * DAY, Weeks(-1)),
      (-29 * DAY, Weeks(-4)),
      (-31 * DAY, Months(-1)),
      (40 * DAY, Months(1)),
      (-364 * DAY, Months(-11)),
      (-400 * DAY, Years(-1)),
      (3 * 365 * DAY, Years(2)),
    ];

    for (secs, span) in cases {
      assert_eq!(Span::between(from_now(secs), now()), span, "{secs}");
    }
  }

  /// The offset counts: two hours apart on the clock across a change to summer time are one.
  #[test]
  fn spans_count_time_not_the_clock() {
    let before = DateTime::at(now().secs(), 3600);
    let after = DateTime::at(now().secs() + H, 7200);
    assert_eq!(after.hour() - before.hour(), 2);
    assert_eq!(Span::between(after, before), Span::Hours(1));
  }

  #[test]
  fn months_end_on_the_same_day() {
    let d = |y, m, day| Date::new(y, m, day).unwrap();
    assert_eq!(months(d(2026, 12, 27), d(2026, 11, 27)), 1);
    assert_eq!(months(d(2026, 12, 26), d(2026, 11, 27)), 0);
    assert_eq!(months(d(2026, 10, 28), d(2026, 11, 27)), 0);
    assert_eq!(months(d(2025, 11, 27), d(2026, 11, 27)), -12);
  }

  #[test]
  fn relative_dates_in_english_and_russian() {
    use RelativePresentation::*;
    set_thread(Locale::Tag("en"), "");
    let say = |secs, p| from_now(secs).relative(now(), p);
    assert_eq!(say(0, Named), "now");
    assert_eq!(say(-5 * 60, Numeric), "5 minutes ago");
    assert_eq!(say(-60, Numeric), "1 minute ago");

    assert_eq!(say(2 * H, Named), "in 2 hours");
    assert_eq!(say(-DAY, Named), "yesterday");
    assert_eq!(say(-DAY, Numeric), "1 day ago");
    assert_eq!(say(DAY, Named), "tomorrow");
    assert_eq!(say(-10 * DAY, Named), "last week");
    assert_eq!(say(-400 * DAY, Named), "last year");
    assert_eq!(say(-800 * DAY, Named), "2 years ago");

    set_thread(Locale::Tag("ru"), OWN);
    assert_eq!(say(-5 * 60, Numeric), "5 минут назад");
    assert_eq!(say(-21 * 60, Numeric), "21 минуту назад");
    assert_eq!(say(2 * H, Named), "через 2 часа");
    assert_eq!(say(-DAY, Named), "вчера");
    assert_eq!(say(-3 * DAY, Named), "3 дня назад");
  }

  /// Each of nimbo's languages says every unit, each form of it, ahead and before.
  #[test]
  fn every_language_says_them() {
    let secs = [-1, -2, -5 * 60, -21 * H, -2 * DAY, -14 * DAY, -60 * DAY, -1000 * DAY];
    let all = || {
      let at = secs.iter().flat_map(|s| [from_now(*s), from_now(-*s)]);
      let numeric = at.map(|t| t.relative(now(), RelativePresentation::Numeric));
      let named = [-DAY, DAY, -7 * DAY, 7 * DAY, -31 * DAY, 31 * DAY, -366 * DAY, 366 * DAY, 0];
      let named = named.map(|s| from_now(s).relative(now(), RelativePresentation::Named));
      numeric.chain(named).collect::<Vec<_>>()
    };

    set_thread(Locale::Tag("en"), "");
    let english = all();
    for tag in languages(OWN) {
      set_thread(Locale::Tag(tag), OWN);
      for (s, en) in all().iter().zip(&english) {
        assert_ne!(s, en, "{tag}");
      }
    }
  }
}
