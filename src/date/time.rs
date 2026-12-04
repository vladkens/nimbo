// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A moment on the user's clock ([DateTime]): a date and a time of day to the second, with the
//! UTC offset the user's time zone had then, made from a [SystemTime] with the offset the OS
//! gives for that moment; and the days of the Gregorian calendar counted from 1970.

use std::fmt;
use std::ops::{Add, Sub};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use super::Date;
use crate::platform;

/// The seconds of a day.
const DAY: i64 = 86_400;

/// A moment as the user's clock shows it: its date and time of day to the second in the user's
/// time zone, with the zone's UTC offset then, so that two moments differ by the time between
/// them across a change of the clocks. Made from a [SystemTime] (a file's, a message's) or now
/// ([DateTime::now]); [DateFormat](crate::DateFormat) writes it the user's way and
/// [DateTime::relative] as "5 minutes ago". Ordered as moments are; shown as ISO 8601
/// (`2026-11-27T09:41:05+01:00`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateTime {
  /// Seconds since 1970-01-01 00:00 UTC.
  secs: i64,
  /// Seconds east of UTC.
  offset: i32,
}

impl DateTime {
  /// Now, by the system's clock.
  pub fn now() -> Self {
    SystemTime::now().into()
  }

  /// `date` at `hour` (0 to 23), `minute` and `second` (0 to 59) on the user's clock; `None` past
  /// those. A time the clocks skip as they change (02:30 when they go from 02:00 to 03:00) moves
  /// on by the change.
  pub fn new(date: Date, hour: u32, minute: u32, second: u32) -> Option<Self> {
    if hour > 23 || minute > 59 || second > 59 {
      return None;
    }

    let local = date.days() * DAY + i64::from(hour * 3600 + minute * 60 + second);
    // The offset of the moment `local` would be in UTC, then of the moment it gives: right
    // unless the clocks change within those hours.
    let guess = local - i64::from(platform::utc_offset(local));
    let secs = local - i64::from(platform::utc_offset(guess));
    Some(Self::at(secs, platform::utc_offset(secs)))
  }

  /// The moment `secs` after 1970 UTC at `offset` seconds east of it, held to the dates of
  /// [Date]: the first or the last second of them.
  pub(crate) fn at(secs: i64, offset: i32) -> Self {
    let lo = Date::MIN.days() * DAY;
    let hi = (Date::MAX.days() + 1) * DAY - 1;
    let local = (secs + i64::from(offset)).clamp(lo, hi);
    Self { secs: local - i64::from(offset), offset }
  }

  /// The moment `secs` after 1970 UTC in the user's time zone; within the dates of [Date] and a
  /// day, so the OS is asked of a year it can read.
  fn local_at(secs: i64) -> Self {
    let secs = secs.clamp((Date::MIN.days() - 1) * DAY, (Date::MAX.days() + 2) * DAY);
    Self::at(secs, platform::utc_offset(secs))
  }

  /// Its date on the user's clock.
  pub fn date(self) -> Date {
    Date::of_days(self.local().div_euclid(DAY))
  }

  /// 0 to 23.
  pub fn hour(self) -> u32 {
    (self.local().rem_euclid(DAY) / 3600) as u32
  }

  pub fn minute(self) -> u32 {
    (self.local().rem_euclid(3600) / 60) as u32
  }

  pub fn second(self) -> u32 {
    self.local().rem_euclid(60) as u32
  }

  /// Seconds since 1970-01-01 00:00 UTC.
  pub(crate) fn secs(self) -> i64 {
    self.secs
  }

  /// Seconds since 1970-01-01 00:00 on its clock.
  fn local(self) -> i64 {
    self.secs + i64::from(self.offset)
  }
}

/// The moment in the user's time zone, to the second before it.
impl From<SystemTime> for DateTime {
  fn from(t: SystemTime) -> Self {
    let secs = match t.duration_since(UNIX_EPOCH) {
      Ok(d) => i64::try_from(d.as_secs()).unwrap_or(i64::MAX),
      Err(e) => {
        let d = e.duration();
        let whole = i64::try_from(d.as_secs()).unwrap_or(i64::MAX);
        -whole - i64::from(d.subsec_nanos() > 0)
      }
    };

    Self::local_at(secs)
  }
}

/// The moment `d` later (to the second before it), at the offset the user's time zone has then.
impl Add<Duration> for DateTime {
  type Output = Self;

  fn add(self, d: Duration) -> Self {
    let secs = self.secs.saturating_add(i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    Self::local_at(secs)
  }
}

/// The moment `d` earlier (to the second after it), at the offset the user's time zone has then.
impl Sub<Duration> for DateTime {
  type Output = Self;

  fn sub(self, d: Duration) -> Self {
    let secs = self.secs.saturating_sub(i64::try_from(d.as_secs()).unwrap_or(i64::MAX));
    Self::local_at(secs)
  }
}

/// ISO 8601, `2026-11-27T09:41:05+01:00`.
impl fmt::Display for DateTime {
  fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
    let (h, m, s) = (self.hour(), self.minute(), self.second());
    let sign = if self.offset < 0 { '-' } else { '+' };
    let off = self.offset.unsigned_abs() / 60;
    write!(f, "{}T{h:02}:{m:02}:{s:02}{sign}{:02}:{:02}", self.date(), off / 60, off % 60)
  }
}

/// The days from 1970-01-01 to `year`-`month`-`day` of the Gregorian calendar, before it
/// negative ([days_from_civil](https://howardhinnant.github.io/date_algorithms.html)).
pub(crate) fn days_from_civil(year: u32, month: u32, day: u32) -> i64 {
  let y = i64::from(year) - i64::from(month <= 2);
  let era = y.div_euclid(400);
  let yoe = y - era * 400;
  let doy = (153 * i64::from((month + 9) % 12) + 2) / 5 + i64::from(day) - 1;
  let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
  era * 146_097 + doe - 719_468
}

/// The year, month and day `days` after 1970-01-01, [days_from_civil] undone.
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
  let z = days + 719_468;
  let era = z.div_euclid(146_097);
  let doe = z - era * 146_097;
  let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
  let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
  let mp = (5 * doy + 2) / 153;
  let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
  let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
  (yoe + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn d(y: u32, m: u32, day: u32) -> Date {
    Date::new(y, m, day).unwrap()
  }

  #[test]
  fn days_count_from_1970() {
    assert_eq!(days_from_civil(1970, 1, 1), 0);
    assert_eq!(days_from_civil(2000, 3, 1), 11_017);
    assert_eq!(days_from_civil(1969, 12, 31), -1);
    for days in [-719_162, -1, 0, 59, 10_956, 20_784, 2_932_896] {
      let (y, m, day) = civil_from_days(days);
      assert_eq!(days_from_civil(y as u32, m, day), days, "{y}-{m}-{day}");
    }

    assert_eq!(civil_from_days(-719_162), (1, 1, 1));
    assert_eq!(civil_from_days(2_932_896), (9999, 12, 31));
  }

  #[test]
  fn a_moment_shows_its_clock() {
    // 2026-11-27 08:41:05 UTC, an hour east of it.
    let t = DateTime::at(1_795_768_865, 3600);
    assert_eq!((t.date(), t.hour(), t.minute(), t.second()), (d(2026, 11, 27), 9, 41, 5));
    assert_eq!(t.to_string(), "2026-11-27T09:41:05+01:00");
    let west = DateTime::at(1_795_768_865, -(3 * 3600 + 1800));
    assert_eq!(west.to_string(), "2026-11-27T05:11:05-03:30");
    assert!(west == DateTime::at(west.secs(), -12_600) && t.secs() == west.secs());
    assert_eq!(DateTime::at(i64::MIN / 2, 0).date(), Date::MIN);
    assert_eq!(DateTime::at(i64::MAX / 2, 0).to_string(), "9999-12-31T23:59:59+00:00");
  }

  /// What the OS's time zone gives: a round trip of the clock's fields, before 1970 too.
  #[test]
  fn the_users_clock_takes_its_fields_back() {
    for (date, h, m, s) in [(d(2026, 11, 27), 9, 41, 5), (d(1960, 7, 1), 23, 59, 59)] {
      let t = DateTime::new(date, h, m, s).unwrap();
      assert_eq!((t.date(), t.hour(), t.minute(), t.second()), (date, h, m, s));
    }

    assert!(DateTime::new(Date::MIN, 24, 0, 0).is_none());
    let (now, summer) = (DateTime::now(), DateTime::new(d(2026, 7, 1), 12, 0, 0).unwrap());
    println!("now: {now}, summer: {summer}");
    assert_eq!(DateTime::from(UNIX_EPOCH).secs(), 0);
    assert_eq!(DateTime::from(UNIX_EPOCH - Duration::from_millis(1)).secs(), -1);
    let t = DateTime::from(UNIX_EPOCH);
    assert_eq!(
      ((t + Duration::from_millis(90_500)).secs(), (t - Duration::from_secs(60)).secs()),
      (90, -60)
    );
  }
}
