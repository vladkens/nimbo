// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo
// Made by scripts/plurals.py from CLDR 49's plural rules, Unicode License v3:
// https://www.unicode.org/license.txt

//! Each language's plural rules, by CLDR's for whole numbers: which of a string's forms a count
//! takes.

/// A CLDR plural category.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Category {
  Zero,
  One,
  Two,
  Few,
  Many,
  Other,
}

impl Category {
  /// Its name in CLDR and in a `locales.toml`: `one`, `few`.
  pub fn name(self) -> &'static str {
    match self {
      Self::Zero => "zero",
      Self::One => "one",
      Self::Two => "two",
      Self::Few => "few",
      Self::Many => "many",
      Self::Other => "other",
    }
  }
}

/// A language's plural rules: the categories of its forms in their order, those counts under 1000
/// take, and the category of a count.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rules {
  pub forms: &'static [Category],
  pub category: fn(u64) -> Category,
}

impl Rules {
  /// `lang`'s (`ru`, `pt-PT`, `zh-Hans`), by its tag as CLDR writes it or a shorter one; one form
  /// in a language CLDR has no rules for.
  pub fn of(lang: &str) -> Self {
    Self::find(lang).unwrap_or(Self { forms: &[Category::Other], category: |_| Category::Other })
  }

  /// `lang`'s, by its tag or a shorter one; `None` for a language CLDR has no rules for.
  pub fn find(lang: &str) -> Option<Self> {
    let mut tag = lang;
    loop {
      if let Some(r) = rules(tag) {
        return Some(r);
      }

      let (shorter, _) = tag.rsplit_once('-')?;
      tag = shorter;
    }
  }

  /// The form `n` takes: its category's, else `Other`'s (French's `many`, for millions).
  pub fn form(self, n: u64) -> usize {
    let at = |c| self.forms.iter().position(|&f| f == c);
    at((self.category)(n)).or_else(|| at(Category::Other)).unwrap_or(0)
  }
}

fn rules(tag: &str) -> Option<Rules> {
  use Category::*;
  let (forms, category): (&[Category], fn(u64) -> Category) =
    match tag {
      "af" | "an" | "asa" | "ast" | "az" | "bal" | "bem" | "bez" | "bg" | "brx" | "ce" | "cgg"
      | "chr" | "ckb" | "da" | "de" | "dv" | "ee" | "el" | "en" | "eo" | "et" | "eu" | "fi"
      | "fo" | "fur" | "fy" | "gsw" | "ha" | "haw" | "hu" | "ia" | "ie" | "io" | "jgo" | "jmc"
      | "ka" | "kaj" | "kcg" | "kk" | "kkj" | "kl" | "ks" | "ksb" | "ku" | "ky" | "lb" | "lg"
      | "lij" | "mas" | "mgo" | "ml" | "mn" | "mr" | "nah" | "nb" | "nd" | "ne" | "nl" | "nn"
      | "nnh" | "no" | "nr" | "ny" | "nyn" | "om" | "or" | "os" | "pap" | "ps" | "rm" | "rof"
      | "rwk" | "saq" | "sc" | "sd" | "sdh" | "seh" | "sn" | "so" | "sq" | "ss" | "ssy" | "st"
      | "sv" | "sw" | "syr" | "ta" | "te" | "teo" | "tig" | "tk" | "tn" | "tr" | "ts" | "ug"
      | "ur" | "uz" | "ve" | "vo" | "vun" | "wae" | "xh" | "xog" | "yi" => {
        (&[One, Other], |n| if n == 1 { One } else { Other })
      }

      "ak" | "bho" | "csw" | "ff" | "guw" | "hy" | "kab" | "ln" | "mg" | "nso" | "pa" | "si"
      | "ti" | "wa" => (&[One, Other], |n| if matches!(n, 0..=1) { One } else { Other }),

      "am" | "as" | "bn" | "doi" | "fa" | "gu" | "hi" | "kn" | "kok" | "kok-Latn" | "pcm"
      | "tg" | "vi" | "zu" => (&[One, Other], |n| if n == 0 || n == 1 { One } else { Other }),

      "ar" | "ars" => (&[Zero, One, Two, Few, Many, Other], |n| {
        if n == 0 {
          Zero
        } else if n == 1 {
          One
        } else if n == 2 {
          Two
        } else if matches!(n % 100, 3..=10) {
          Few
        } else if matches!(n % 100, 11..=99) {
          Many
        } else {
          Other
        }
      }),

      "be" | "ru" | "uk" => (&[One, Few, Many], |n| {
        if n % 10 == 1 && n % 100 != 11 {
          One
        } else if matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14) {
          Few
        } else if n % 10 == 0 || matches!(n % 10, 5..=9) || matches!(n % 100, 11..=14) {
          Many
        } else {
          Other
        }
      }),

      "blo" | "cv" | "ksh" => (&[Zero, One, Other], |n| {
        if n == 0 {
          Zero
        } else if n == 1 {
          One
        } else {
          Other
        }
      }),

      "bm" | "bo" | "dz" | "hnj" | "id" | "ig" | "ii" | "ja" | "jbo" | "jv" | "jw" | "kde"
      | "kea" | "km" | "ko" | "lkt" | "lo" | "ms" | "my" | "nqo" | "osa" | "sah" | "ses" | "sg"
      | "su" | "th" | "to" | "tpi" | "und" | "wo" | "yo" | "yue" | "zh" => (&[Other], |_| Other),

      "br" => (&[One, Two, Few, Other], |n| {
        if n % 10 == 1 && !matches!(n % 100, 11 | 71 | 91) {
          One
        } else if n % 10 == 2 && !matches!(n % 100, 12 | 72 | 92) {
          Two
        } else if matches!(n % 10, 3..=4 | 9) && !matches!(n % 100, 10..=19 | 70..=79 | 90..=99) {
          Few
        } else if n != 0 && n % 1000000 == 0 {
          Many
        } else {
          Other
        }
      }),

      "bs" | "hr" | "sh" | "sr" => (&[One, Few, Other], |n| {
        if n % 10 == 1 && n % 100 != 11 {
          One
        } else if matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14) {
          Few
        } else {
          Other
        }
      }),

      "ca" | "es" | "gl" | "it" | "lld" | "pt-PT" | "scn" | "vec" => (&[One, Other], |n| {
        if n == 1 {
          One
        } else if n != 0 && n % 1000000 == 0 {
          Many
        } else {
          Other
        }
      }),

      "ceb" | "fil" | "tl" => (&[One, Other], |n| {
        if matches!(n, 1..=3) || !matches!(n % 10, 4 | 6 | 9) { One } else { Other }
      }),

      "cs" | "sk" => (&[One, Few, Other], |n| {
        if n == 1 {
          One
        } else if matches!(n, 2..=4) {
          Few
        } else {
          Other
        }
      }),

      "cy" => (&[Zero, One, Two, Few, Many, Other], |n| {
        if n == 0 {
          Zero
        } else if n == 1 {
          One
        } else if n == 2 {
          Two
        } else if n == 3 {
          Few
        } else if n == 6 {
          Many
        } else {
          Other
        }
      }),

      "dsb" | "hsb" | "sl" => (&[One, Two, Few, Other], |n| {
        if n % 100 == 1 {
          One
        } else if n % 100 == 2 {
          Two
        } else if matches!(n % 100, 3..=4) {
          Few
        } else {
          Other
        }
      }),

      "fr" | "pt" => (&[One, Other], |n| {
        if matches!(n, 0..=1) {
          One
        } else if n != 0 && n % 1000000 == 0 {
          Many
        } else {
          Other
        }
      }),

      "ga" => (&[One, Two, Few, Many, Other], |n| {
        if n == 1 {
          One
        } else if n == 2 {
          Two
        } else if matches!(n, 3..=6) {
          Few
        } else if matches!(n, 7..=10) {
          Many
        } else {
          Other
        }
      }),

      "gd" => (&[One, Two, Few, Other], |n| {
        if matches!(n, 1 | 11) {
          One
        } else if matches!(n, 2 | 12) {
          Two
        } else if matches!(n, 3..=10 | 13..=19) {
          Few
        } else {
          Other
        }
      }),

      "gv" => (&[One, Two, Few, Other], |n| {
        if n % 10 == 1 {
          One
        } else if n % 10 == 2 {
          Two
        } else if matches!(n % 100, 0 | 20 | 40 | 60 | 80) {
          Few
        } else {
          Other
        }
      }),

      "he" | "iu" | "naq" | "sat" | "se" | "sma" | "smi" | "smj" | "smn" | "sms" => {
        (&[One, Two, Other], |n| {
          if n == 1 {
            One
          } else if n == 2 {
            Two
          } else {
            Other
          }
        })
      }

      "is" | "mk" => (&[One, Other], |n| if n % 10 == 1 && n % 100 != 11 { One } else { Other }),

      "kw" => (&[Zero, One, Two, Few, Many, Other], |n| {
        if n == 0 {
          Zero
        } else if n == 1 {
          One
        } else if matches!(n % 100, 2 | 22 | 42 | 62 | 82)
          || n % 1000 == 0 && matches!(n % 100000, 1000..=20000 | 40000 | 60000 | 80000)
          || n != 0 && n % 1000000 == 100000
        {
          Two
        } else if matches!(n % 100, 3 | 23 | 43 | 63 | 83) {
          Few
        } else if n != 1 && matches!(n % 100, 1 | 21 | 41 | 61 | 81) {
          Many
        } else {
          Other
        }
      }),

      "lag" => (&[Zero, One, Other], |n| {
        if n == 0 {
          Zero
        } else if matches!(n, 0..=1) && n != 0 {
          One
        } else {
          Other
        }
      }),

      "lt" => (&[One, Few, Other], |n| {
        if n % 10 == 1 && !matches!(n % 100, 11..=19) {
          One
        } else if matches!(n % 10, 2..=9) && !matches!(n % 100, 11..=19) {
          Few
        } else {
          Other
        }
      }),

      "lv" | "prg" => (&[Zero, One, Other], |n| {
        if n % 10 == 0 || matches!(n % 100, 11..=19) {
          Zero
        } else if n % 10 == 1 && n % 100 != 11 {
          One
        } else {
          Other
        }
      }),

      "mo" | "ro" => (&[One, Few, Other], |n| {
        if n == 1 {
          One
        } else if n == 0 || n != 1 && matches!(n % 100, 1..=19) {
          Few
        } else {
          Other
        }
      }),

      "mt" => (&[One, Two, Few, Many, Other], |n| {
        if n == 1 {
          One
        } else if n == 2 {
          Two
        } else if n == 0 || matches!(n % 100, 3..=10) {
          Few
        } else if matches!(n % 100, 11..=19) {
          Many
        } else {
          Other
        }
      }),

      "pl" => (&[One, Few, Many], |n| {
        if n == 1 {
          One
        } else if matches!(n % 10, 2..=4) && !matches!(n % 100, 12..=14) {
          Few
        } else if n != 1 && matches!(n % 10, 0..=1)
          || matches!(n % 10, 5..=9)
          || matches!(n % 100, 12..=14)
        {
          Many
        } else {
          Other
        }
      }),

      "sgs" => (&[One, Two, Few, Other], |n| {
        if n % 10 == 1 && n % 100 != 11 {
          One
        } else if n == 2 {
          Two
        } else if n != 2 && matches!(n % 10, 2..=9) && !matches!(n % 100, 11..=19) {
          Few
        } else {
          Other
        }
      }),

      "shi" => (&[One, Few, Other], |n| {
        if n == 0 || n == 1 {
          One
        } else if matches!(n, 2..=10) {
          Few
        } else {
          Other
        }
      }),

      "tzm" => {
        (&[One, Other], |n| if matches!(n, 0..=1) || matches!(n, 11..=99) { One } else { Other })
      }

      _ => return None,
    };

  Some(Rules { forms, category })
}
