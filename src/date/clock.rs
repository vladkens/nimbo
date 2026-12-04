// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The time of day as a region writes it ([Clock]): a pattern of Unicode's date field symbols
//! (`h:mm a`, `HH:mm`, `a h:mm`) with and without the seconds, the names of AM and PM, and the
//! text between a date and its time; read from the OS's patterns (Windows' `tt` for AM and PM,
//! Linux's `strftime` turned into Unicode's), and written for a [DateTime]
//! ([Date Field Symbol Table](https://www.unicode.org/reports/tr35/tr35-dates.html#Date_Field_Symbol_Table)).

use super::DateTime;
use crate::platform::OsClock;

/// The hours a clock counts, as SwiftUI's `Locale.HourCycle` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HourCycle {
  /// `0:05 AM` to `11:55 PM`: Japan's 12-hour clock.
  ZeroToEleven,
  /// `12:05 AM` to `11:55 PM`: the 12-hour clock of the United States.
  OneToTwelve,
  /// `00:05` to `23:55`: the 24-hour clock.
  ZeroToTwentyThree,
  /// `24:05` to `23:55`: a 24-hour clock with midnight as 24.
  OneToTwentyFour,
}

/// How much of a time of day is written, as SwiftUI's `Date.FormatStyle.TimeStyle` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TimeStyle {
  /// Hours and minutes: `9:41 AM`, `09:41`.
  Shortened,
  /// With the seconds: `9:41:05 AM`, `09:41:05`.
  Standard,
}

/// The time of day of a [DateFormat](super::DateFormat): its patterns without and with the
/// seconds, the names of AM and PM, and the text between a date and its time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Clock {
  short: &'static str,
  standard: &'static str,
  am: &'static str,
  pm: &'static str,
  between: &'static str,
}

impl Clock {
  /// English's clock of `cycle`: `h:mm a` with AM and PM, or `HH:mm`; a space after the date.
  pub const fn of(cycle: HourCycle) -> Self {
    let (short, standard) = match cycle {
      HourCycle::ZeroToEleven => ("K:mm a", "K:mm:ss a"),
      HourCycle::OneToTwelve => ("h:mm a", "h:mm:ss a"),
      HourCycle::ZeroToTwentyThree => ("HH:mm", "HH:mm:ss"),
      HourCycle::OneToTwentyFour => ("kk:mm", "kk:mm:ss"),
    };

    Self { short, standard, am: "AM", pm: "PM", between: " " }
  }

  /// The OS's clock as Unicode's patterns, in its cycle, the short one the standard without the
  /// seconds where it has none; kept as long as the program (it is read once); English's AM and
  /// PM where the region names none (a 24-hour one made 12-hour).
  pub fn from_os(c: OsClock) -> Self {
    let unicode = |p: &str| match c.twelve_hour {
      Some(true) => with_cycle(p, HourCycle::OneToTwelve),
      Some(false) => with_cycle(p, HourCycle::ZeroToTwentyThree),
      None => pattern(&pieces(p)),
    };

    let standard = unicode(&c.standard);
    let short = c.short.map_or_else(|| without_seconds(&standard), |p| unicode(&p));
    let or = |s: String, english: &'static str| if s.is_empty() { english } else { s.leak() };
    let (am, pm) = (or(c.am, "AM"), or(c.pm, "PM"));
    Self { short: short.leak(), standard: standard.leak(), am, pm, between: c.between.leak() }
  }

  /// The cycle of its hours: of the first hour field, the 24-hour clock without one.
  pub fn cycle(self) -> HourCycle {
    let hour = pieces(self.standard).into_iter().find_map(|p| match p {
      Piece::Field(c @ ('h' | 'H' | 'k' | 'K'), _) => Some(c),
      _ => None,
    });

    match hour {
      Some('K') => HourCycle::ZeroToEleven,
      Some('h') => HourCycle::OneToTwelve,
      Some('k') => HourCycle::OneToTwentyFour,
      _ => HourCycle::ZeroToTwentyThree,
    }
  }

  /// `t`'s time of day in `style`: `9:41 AM`.
  pub fn format(self, t: DateTime, style: TimeStyle) -> String {
    let pattern = match style {
      TimeStyle::Shortened => self.short,
      TimeStyle::Standard => self.standard,
    };

    let h = t.hour();
    let period = if h < 12 { self.am } else { self.pm };
    let mut out = String::new();
    for p in pieces(pattern) {
      let (c, n) = match p {
        Piece::Text(s) => {
          out += &s;
          continue;
        }
        Piece::Field(c, n) => (c, n),
      };

      let number = match c {
        'H' => h,
        'h' => (h + 11) % 12 + 1,
        'K' => h % 12,
        'k' if h == 0 => 24,
        'k' => h,
        'm' => t.minute(),
        's' => t.second(),
        't' if n == 1 => {
          out.extend(period.chars().next());
          continue;
        }
        'a' | 'b' | 'B' | 't' => {
          out += period;
          continue;
        }
        // A field a time of day has no use for: a zone, an era.
        _ => continue,
      };

      out += &format!("{number:0w$}", w = n.min(2));
    }

    out
  }

  /// The text between a date and its time: `, ` in English on macOS, a space elsewhere.
  pub fn between(self) -> &'static str {
    self.between
  }
}

// MARK: Patterns

/// A pattern's part: a field, its letter that many times (`hh`), or text as it is shown.
#[derive(Clone, Debug, PartialEq)]
enum Piece {
  Field(char, usize),
  Text(String),
}

/// `pattern`'s fields and texts: a run of one ASCII letter is a field; text between `'` is
/// shown as it is, `''` as a `'`; the rest is text. A pattern with a `%` is `strftime`'s.
fn pieces(pattern: &str) -> Vec<Piece> {
  if pattern.contains('%') {
    return strftime(pattern);
  }

  let mut out = Vec::new();
  let (mut it, mut quoted) = (pattern.chars().peekable(), false);
  while let Some(c) = it.next() {
    if c == '\'' {
      if it.next_if_eq(&'\'').is_some() {
        text(&mut out, '\'');
      } else {
        quoted = !quoted;
      }

      continue;
    }

    if quoted || !c.is_ascii_alphabetic() {
      text(&mut out, c);
      continue;
    }

    let mut n = 1;
    while it.next_if_eq(&c).is_some() {
      n += 1;
    }

    out.push(Piece::Field(c, n));
  }

  out
}

/// `strftime`'s time of day (Linux's `T_FMT`: `%H:%M:%S`, `%I:%M:%S %p`) as Unicode's fields:
/// `%H` is `HH`, `%l` `h`, `%p` `a`; `-` before one drops its padding (`%-I`); the fields a time
/// has no use for are left out, `%r` too (the caller puts `T_FMT_AMPM` in its place).
fn strftime(p: &str) -> Vec<Piece> {
  let mut out = Vec::new();
  let mut it = p.chars().peekable();
  while let Some(c) = it.next() {
    if c != '%' {
      text(&mut out, c);
      continue;
    }

    let bare = it.next_if(|c| "-_0^#".contains(*c)) == Some('-');
    let Some(c) = it.next() else { break };
    let field = |c, wide| Piece::Field(c, if wide && !bare { 2 } else { 1 });
    match c {
      'H' => out.push(field('H', true)),
      'k' => out.push(field('H', false)),
      'I' => out.push(field('h', true)),
      'l' => out.push(field('h', false)),
      'M' => out.push(field('m', true)),
      'S' => out.push(field('s', true)),
      'p' | 'P' => out.push(field('a', false)),
      'T' => out.extend(pieces("HH:mm:ss")),
      'R' => out.extend(pieces("HH:mm")),
      'n' | 't' => text(&mut out, ' '),
      '%' => text(&mut out, '%'),
      _ => {}
    }
  }

  out
}

/// `c` onto the text `out` ends with, or a text of its own.
fn text(out: &mut Vec<Piece>, c: char) {
  match out.last_mut() {
    Some(Piece::Text(s)) => s.push(c),
    _ => out.push(Piece::Text(c.into())),
  }
}

/// `pieces` as a Unicode pattern, its texts quoted where they have letters or a `'`.
fn pattern(pieces: &[Piece]) -> String {
  let mut out = String::new();
  for p in pieces {
    match p {
      Piece::Field(c, n) => out.extend(std::iter::repeat_n(c, *n)),
      Piece::Text(s) if s.chars().any(|c| c.is_ascii_alphabetic() || c == '\'') => {
        out += &format!("'{}'", s.replace('\'', "''"));
      }
      Piece::Text(s) => out += s,
    }
  }

  out
}

/// `p` without its seconds, as Linux has no short time: the seconds' field and the text that
/// marks them (`秒` after `%S` in Japanese), or else the separator before them (`:` in
/// `h:mm:ss a`); the space left at its end trimmed.
fn without_seconds(p: &str) -> String {
  let mut ps = pieces(p);
  let Some(i) = ps.iter().position(|p| matches!(p, Piece::Field('s', _))) else {
    return p.into();
  };

  let marked = matches!(ps.get(i + 1), Some(Piece::Text(s)) if s.chars().any(char::is_alphabetic));
  let after_text = i > 0 && matches!(ps[i - 1], Piece::Text(_));
  match (marked, after_text) {
    (true, _) => _ = ps.drain(i..i + 2),
    (false, true) => _ = ps.drain(i - 1..=i),
    (false, false) => _ = ps.remove(i),
  }

  pattern(&ps).trim_end().into()
}

/// `p` on the clock of `cycle`, as GNOME's 12- or 24-hour setting has it over the region's
/// pattern: its hours in that cycle's letter, 12-hour ones unpadded (`3:58 AM`, as GNOME writes
/// them) with AM or PM after them where it had none, 24-hour ones padded without them.
fn with_cycle(p: &str, cycle: HourCycle) -> String {
  let (letter, twelve) = match cycle {
    HourCycle::ZeroToEleven => ('K', true),
    HourCycle::OneToTwelve => ('h', true),
    HourCycle::ZeroToTwentyThree => ('H', false),
    HourCycle::OneToTwentyFour => ('k', false),
  };

  let is_period = |p: &Piece| matches!(p, Piece::Field('a' | 'b' | 'B' | 't', _));
  let mut ps = pieces(p);
  let had = ps.iter().any(is_period);
  for p in &mut ps {
    if let Piece::Field(c @ ('h' | 'H' | 'k' | 'K'), n) = p {
      (*c, *n) = (letter, if twelve { 1 } else { 2 });
    }
  }

  if twelve && !had {
    ps.extend([Piece::Text(" ".into()), Piece::Field('a', 1)]);
  }

  if !twelve {
    while let Some(i) = ps.iter().position(is_period) {
      ps.remove(i);
      let blank = |p: Option<&Piece>| matches!(p, Some(Piece::Text(s)) if s.trim().is_empty());
      match (i.checked_sub(1), blank(i.checked_sub(1).and_then(|j| ps.get(j)))) {
        (Some(j), true) => _ = ps.remove(j),
        _ if blank(ps.get(i)) => _ = ps.remove(i),
        _ => {}
      }
    }
  }

  pattern(&ps)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Date;

  /// A clock of `short` and `standard`, AM and PM named `am` and `pm`.
  fn clock(
    short: &'static str,
    standard: &'static str,
    am: &'static str,
    pm: &'static str,
  ) -> Clock {
    Clock { short, standard, am, pm, between: " " }
  }

  fn at(h: u32, m: u32, s: u32) -> DateTime {
    let days = Date::new(2026, 11, 27).unwrap().days();
    DateTime::at(days * 86_400 + i64::from(h * 3600 + m * 60 + s), 0)
  }

  /// The patterns macOS and Windows give for these regions, written at 00:05, 09:41:05 and
  /// 18:30 in each style.
  #[test]
  fn regions_write_their_times() {
    let cases = [
      ("en-US", clock("h:mm a", "h:mm:ss a", "AM", "PM"), ["12:05 AM", "9:41 AM", "6:30 PM"]),
      ("de", clock("HH:mm", "HH:mm:ss", "AM", "PM"), ["00:05", "09:41", "18:30"]),
      ("fi", clock("H.mm", "H.mm.ss", "ap.", "ip."), ["0.05", "9.41", "18.30"]),
      ("ja", clock("H:mm", "H:mm:ss", "午前", "午後"), ["0:05", "9:41", "18:30"]),
      ("ja 12h", clock("aK:mm", "aK:mm:ss", "午前", "午後"), ["午前0:05", "午前9:41", "午後6:30"]),
      (
        "ko",
        clock("a h:mm", "a h:mm:ss", "오전", "오후"),
        ["오전 12:05", "오전 9:41", "오후 6:30"],
      ),
      (
        "fr-CA",
        clock("HH 'h' mm", "HH 'h' mm 'min' ss 's'", "a.m.", "p.m."),
        ["00 h 05", "09 h 41", "18 h 30"],
      ),
      (
        "Windows en-US",
        clock("h:mm tt", "h:mm:ss tt", "AM", "PM"),
        ["12:05 AM", "9:41 AM", "6:30 PM"],
      ),
      ("Windows, t", clock("h:mm t", "h:mm:ss t", "AM", "PM"), ["12:05 A", "9:41 A", "6:30 P"]),
      ("24 at midnight", clock("kk:mm", "kk:mm:ss", "AM", "PM"), ["24:05", "09:41", "18:30"]),
      ("quoted", clock("HH'''h'''mm", "HH:mm:ss", "AM", "PM"), ["00'h'05", "09'h'41", "18'h'30"]),
    ];

    for (region, c, want) in cases {
      let got =
        [at(0, 5, 0), at(9, 41, 5), at(18, 30, 0)].map(|t| c.format(t, TimeStyle::Shortened));
      assert_eq!(got, want, "{region}");
    }

    let us = clock("h:mm a", "h:mm:ss a", "AM", "PM");
    assert_eq!(us.format(at(9, 41, 5), TimeStyle::Standard), "9:41:05 AM");
    let fr = cases[6].1;
    assert_eq!(fr.format(at(9, 41, 5), TimeStyle::Standard), "09 h 41 min 05 s");
    assert_eq!(
      Clock::of(HourCycle::OneToTwelve).format(at(12, 0, 0), TimeStyle::Shortened),
      "12:00 PM"
    );
    assert_eq!(
      Clock::of(HourCycle::ZeroToEleven).format(at(12, 0, 0), TimeStyle::Shortened),
      "0:00 PM"
    );
    assert_eq!(
      Clock::of(HourCycle::ZeroToTwentyThree).format(at(7, 3, 9), TimeStyle::Standard),
      "07:03:09"
    );
  }

  #[test]
  fn a_clock_knows_its_cycle() {
    let cycles = [
      HourCycle::ZeroToEleven,
      HourCycle::OneToTwelve,
      HourCycle::ZeroToTwentyThree,
      HourCycle::OneToTwentyFour,
    ];

    for cycle in cycles {
      assert_eq!(Clock::of(cycle).cycle(), cycle);
    }

    assert_eq!(clock("a h:mm", "a h:mm:ss", "", "").cycle(), HourCycle::OneToTwelve);
    assert_eq!(clock("'h' mm", "'h' mm", "", "").cycle(), HourCycle::ZeroToTwentyThree, "quoted");
  }

  /// Linux's `T_FMT` (and `T_FMT_AMPM` for `%r`) of glibc's locales.
  #[test]
  fn strftime_becomes_unicode() {
    let cases = [
      ("%H:%M:%S", "HH:mm:ss"),
      ("%T", "HH:mm:ss"),
      ("%I:%M:%S %p", "hh:mm:ss a"),
      ("%l:%M %p", "h:mm a"),
      ("%-I:%M %P", "h:mm a"),
      ("%k.%M", "H.mm"),
      ("%H時%M分%S秒", "HH時mm分ss秒"),
      ("%p %I시 %M분 %S초", "a hh시 mm분 ss초"),
      ("%Hh%M", "HH'h'mm"),
      ("%H:%M:%S %Z", "HH:mm:ss "),
      ("100%% %R", "100% HH:mm"),
    ];

    for (strftime, unicode) in cases {
      assert_eq!(pattern(&pieces(strftime)), unicode, "{strftime}");
    }
  }

  /// What each OS gives, read into the clock: Linux's without a short time and in GNOME's cycle.
  #[test]
  fn the_oss_clock_reads_into_unicode() {
    let os = |short: Option<&str>, standard: &str, twelve_hour| OsClock {
      short: short.map(Into::into),
      standard: standard.into(),
      twelve_hour,
      am: String::new(),
      pm: "PM".into(),
      between: ", ".into(),
    };

    let mac = Clock::from_os(os(Some("h:mm a"), "h:mm:ss a", None));
    assert_eq!((mac.short, mac.standard, mac.am, mac.between), ("h:mm a", "h:mm:ss a", "AM", ", "));
    let linux = Clock::from_os(os(None, "%I:%M:%S %p", Some(false)));
    assert_eq!((linux.short, linux.standard), ("HH:mm", "HH:mm:ss"));
    let gnome_12 = Clock::from_os(os(None, "%T", Some(true)));
    assert_eq!((gnome_12.short, gnome_12.standard), ("h:mm a", "h:mm:ss a"));
    let windows = Clock::from_os(os(Some("tt h:mm"), "tt h:mm:ss", None));
    assert_eq!(windows.format(at(21, 5, 0), TimeStyle::Shortened), "PM 9:05");
  }

  #[test]
  fn seconds_go_with_their_mark() {
    let cases = [
      ("HH:mm:ss", "HH:mm"),
      ("hh:mm:ss a", "hh:mm a"),
      ("HH時mm分ss秒", "HH時mm分"),
      ("a hh시 mm분 ss초", "a hh시 mm분"),
      ("HH.mm.ss", "HH.mm"),
      ("HH:mm", "HH:mm"),
      ("ss", ""),
    ];

    for (p, want) in cases {
      assert_eq!(without_seconds(p), want, "{p}");
    }
  }

  #[test]
  fn a_cycle_turns_a_pattern() {
    let cases = [
      ("HH:mm:ss", HourCycle::OneToTwelve, "h:mm:ss a"),
      ("hh:mm:ss a", HourCycle::ZeroToTwentyThree, "HH:mm:ss"),
      ("hh:mm:ss a", HourCycle::OneToTwelve, "h:mm:ss a"),
      ("a h:mm", HourCycle::ZeroToTwentyThree, "HH:mm"),
      ("HH時mm分", HourCycle::OneToTwelve, "h時mm分 a"),
      ("H.mm", HourCycle::ZeroToTwentyThree, "HH.mm"),
    ];

    for (p, cycle, want) in cases {
      assert_eq!(with_cycle(p, cycle), want, "{p} {cycle:?}");
    }
  }
}
