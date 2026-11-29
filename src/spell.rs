// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Spell checking as a text field asks for it ([Checker]): the OS's checker behind one seam
//! (`platform::spell`: `NSSpellChecker` on macOS, `ISpellChecker` on Windows, enchant on Linux),
//! each field a document of its own, its checks answered later from any thread so typing never
//! waits for them; the words of a text as a checker that checks word by word sees them ([words]);
//! and the checker the harness plays from a word list ([Played]).

use std::collections::HashSet;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

/// Where a check's answer goes: the misspelled words of the text it was given, as byte ranges in
/// order; called once, from any thread.
pub(crate) type Done = Box<dyn FnOnce(Vec<Range<usize>>) + Send>;

/// Makes the OS's checker: `platform::spell::checker`, handed to the ui core by the shell.
pub(crate) type Make = fn() -> Option<Arc<dyn Checker>>;

/// The OS's spell checker as a field uses it, shared by every window of the process.
pub(crate) trait Checker: Send + Sync {
  /// A document of a field's own, which [Checker::ignore] keeps its words for.
  fn open(&self) -> u64;
  /// The field is gone.
  fn close(&self, doc: u64);
  /// Finds the misspelled words of `text` in the user's languages and gives them to `done`
  /// later, from any thread (or at once).
  fn check(&self, doc: u64, text: String, done: Done);
  /// What `word` may have meant, the likeliest first; on the main thread, at a right-click.
  fn guesses(&self, doc: u64, word: &str) -> Vec<String>;
  /// Takes `word` as spelled right in `doc` from now on (on Windows and Linux in every document
  /// until the app quits).
  fn ignore(&self, doc: u64, word: &str);
  /// Adds `word` to the user's dictionary, for every app.
  fn learn(&self, word: &str);
  /// How many words were learned or ignored so far: a field seeing it change checks its text
  /// again.
  fn taught(&self) -> u64;
}

/// The words of `s` as byte ranges, for a checker that checks word by word: runs of letters and
/// marks, an inner apostrophe joining one (`l’homme`); a run touching a digit, `_`, `@`, `/` or
/// `\` is a name, a number, an address or a path.
pub(crate) fn words(s: &str) -> impl Iterator<Item = Range<usize>> + '_ {
  let letter = |c: char| c.is_alphabetic() || is_mark(c);
  let name = |c: char| c.is_ascii_digit() || matches!(c, '_' | '@' | '/' | '\\') || c.is_numeric();
  let mut it = s.char_indices().peekable();
  std::iter::from_fn(move || {
    loop {
      let (a, c) = it.next()?;
      if !letter(c) {
        continue;
      }

      let (mut b, mut named) = (a + c.len_utf8(), s[..a].chars().next_back().is_some_and(name));
      while let Some(&(i, c)) = it.peek() {
        let apostrophe = matches!(c, '\'' | '’') && s[i + c.len_utf8()..].starts_with(letter);
        if !letter(c) && !apostrophe {
          named |= name(c);
          break;
        }

        b = i + c.len_utf8();
        it.next();
      }

      if !named {
        return Some(a..b);
      }
    }
  })
}

/// A combining mark (accents typed apart, Devanagari's vowel signs): part of the word before it.
fn is_mark(c: char) -> bool {
  matches!(c as u32, 0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05C7 | 0x064B..=0x065F
    | 0x0900..=0x0903 | 0x093A..=0x094F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF)
}

// MARK: Played

/// The checker the harness plays ([crate::Harness::set_misspellings]): the words of a list are
/// misspelled (in any case), each with its guesses, the rest spelled right; it answers a check at
/// once, on the calling thread.
#[derive(Default)]
pub(crate) struct Played {
  list: Vec<(String, Vec<String>)>,
  /// Learned for all, and ignored by document.
  learned: Mutex<HashSet<String>>,
  ignored: Mutex<HashSet<(u64, String)>>,
  docs: AtomicU64,
  /// The texts checked, for tests of the slicing.
  pub checked: Mutex<Vec<String>>,
}

impl Played {
  pub fn new(list: &[(&str, &[&str])]) -> Self {
    let list = list.iter().map(|(w, g)| (w.to_lowercase(), g.iter().map(|&g| g.into()).collect()));
    Self { list: list.collect(), ..Self::default() }
  }

  fn misspelled(&self, doc: u64, word: &str) -> bool {
    let w = word.to_lowercase();
    let known = self.learned.lock().unwrap_or_else(PoisonError::into_inner).contains(&w);
    let ignored =
      self.ignored.lock().unwrap_or_else(PoisonError::into_inner).contains(&(doc, w.clone()));
    !known && !ignored && self.list.iter().any(|(l, _)| *l == w)
  }
}

impl Checker for Played {
  fn open(&self) -> u64 {
    self.docs.fetch_add(1, Ordering::Relaxed) + 1
  }

  fn close(&self, _: u64) {}

  fn check(&self, doc: u64, text: String, done: Done) {
    let found = words(&text).filter(|r| self.misspelled(doc, &text[r.clone()])).collect();
    self.checked.lock().unwrap_or_else(PoisonError::into_inner).push(text);
    done(found);
  }

  fn guesses(&self, _: u64, word: &str) -> Vec<String> {
    let w = word.to_lowercase();
    self.list.iter().find(|(l, _)| *l == w).map(|(_, g)| g.clone()).unwrap_or_default()
  }

  fn ignore(&self, doc: u64, word: &str) {
    self.ignored.lock().unwrap_or_else(PoisonError::into_inner).insert((doc, word.to_lowercase()));
  }

  fn learn(&self, word: &str) {
    self.learned.lock().unwrap_or_else(PoisonError::into_inner).insert(word.to_lowercase());
  }

  fn taught(&self) -> u64 {
    let learned = self.learned.lock().unwrap_or_else(PoisonError::into_inner).len();
    (learned + self.ignored.lock().unwrap_or_else(PoisonError::into_inner).len()) as u64
  }
}

#[cfg(test)]
#[expect(clippy::single_range_in_vec_init, reason = "lists of ranges, one in some")]
mod tests {
  use super::*;

  fn split(s: &str) -> Vec<&str> {
    words(s).map(|r| &s[r]).collect()
  }

  /// Words are runs of letters with their marks and inner apostrophes; names, numbers, paths and
  /// addresses are none.
  #[test]
  fn words_are_runs_of_letters() {
    assert_eq!(split("Teh cat's  “quick”, brown-fox!"), ["Teh", "cat's", "quick", "brown", "fox"]);
    assert_eq!(split("Привет, мир — ёлка"), ["Привет", "мир", "ёлка"]);
    assert_eq!(split("l’homme 'quoted' it’"), ["l’homme", "quoted", "it"]);
    assert_eq!(split("cafe\u{301} naïve"), ["cafe\u{301}", "naïve"]);
    assert_eq!(split("abc123 x_y v2 user@host /usr/lib ok"), ["ok"]);
    assert_eq!(split("C:\\Windows dir\\name 42nd ok"), ["C", "ok"]);
    assert_eq!(split(""), Vec::<&str>::new());
    assert_eq!(split("  ...  "), Vec::<&str>::new());
  }

  /// A word list played: its words misspelled in any case, until learned (for every document)
  /// or ignored (for one).
  #[test]
  fn the_played_checker_learns_and_ignores() {
    let c = Played::new(&[("teh", &["the", "tea"]), ("recieve", &["receive"])]);
    let found = |doc: u64, s: &str| {
      let out = Arc::new(Mutex::new(Vec::new()));
      let to = out.clone();
      c.check(doc, s.into(), Box::new(move |r| *to.lock().unwrap() = r));
      out.lock().unwrap().clone()
    };
    assert_eq!(found(1, "Teh cat will recieve teh mail"), [0..3, 13..20, 21..24]);
    assert_eq!(c.guesses(1, "Teh"), ["the", "tea"]);

    c.ignore(1, "teh");
    assert_eq!(found(1, "teh recieve"), [4..11]);
    assert_eq!(found(2, "teh"), [0..3]);
    c.learn("recieve");
    assert!(found(1, "recieve").is_empty());
    assert_eq!(c.taught(), 2);
  }
}
