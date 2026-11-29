// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Spell checking with dictionaries that answer at once, Windows' and Linux's: a [Local]
//! checker on a thread of its own ([Worker]), the script of a word, which says which
//! dictionaries check it ([Script]), and the dictionaries picked for the user's languages
//! ([pick]).

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use crate::spell::{Checker, Done};

/// The writing system of a word or a language: a word is checked only by the dictionaries of
/// its script, so a Russian word in a text the user has only English for is no misspelling.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Script {
  Latin,
  Cyrillic,
  Greek,
  Armenian,
  Hebrew,
  Arabic,
  Georgian,
  Other,
}

impl Script {
  /// The script of `word`'s first letter.
  pub fn of(word: &str) -> Self {
    let Some(c) = word.chars().find(|c| c.is_alphabetic()) else { return Self::Other };
    match c as u32 {
      0x41..=0x24F | 0x1E00..=0x1EFF => Self::Latin,
      0x370..=0x3FF | 0x1F00..=0x1FFF => Self::Greek,
      0x400..=0x52F | 0x1C80..=0x1C8F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => Self::Cyrillic,
      0x530..=0x58F => Self::Armenian,
      0x590..=0x5FF => Self::Hebrew,
      0x600..=0x6FF | 0x750..=0x77F => Self::Arabic,
      0x10A0..=0x10FF => Self::Georgian,
      _ => Self::Other,
    }
  }

  /// The script language `tag` (`ru-RU`, `sr_Latn`, `en_US`) is written in.
  pub fn of_language(tag: &str) -> Self {
    let mut parts = tag.split(['-', '_']);
    let lang = parts.next().unwrap_or_default().to_ascii_lowercase();
    if parts.any(|p| p.eq_ignore_ascii_case("latn")) {
      return Self::Latin;
    }

    match lang.as_str() {
      "ru" | "uk" | "be" | "bg" | "sr" | "mk" | "kk" | "ky" | "tg" | "mn" | "tt" | "ba" => {
        Self::Cyrillic
      }
      "el" => Self::Greek,
      "hy" => Self::Armenian,
      "he" | "yi" => Self::Hebrew,
      "ar" | "fa" | "ur" | "ps" => Self::Arabic,
      "ka" => Self::Georgian,
      _ => Self::Latin,
    }
  }
}

/// The dictionaries of `have` (`en_US`, `ru_RU`, `en-GB`: an OS's tags) for the languages of
/// `wanted` (BCP 47, the most wanted first), in that order, each once: the tag itself, else its
/// language's own region (`de` finds `de_DE`, `en` finds `en_US`), else the language's first.
pub(crate) fn pick(wanted: &[String], have: &[String]) -> Vec<String> {
  let norm = |t: &str| t.replace('-', "_").to_ascii_lowercase();
  let lang = |t: &str| norm(t).split('_').next().unwrap_or_default().to_owned();
  let mut sorted: Vec<&String> = have.iter().collect();
  sorted.sort();

  let mut out: Vec<String> = Vec::new();
  for w in wanted {
    let (n, l) = (norm(w), lang(w));
    let home = if l == "en" { "en_us".to_owned() } else { format!("{l}_{l}") };
    let found = sorted.iter().find(|h| norm(h) == n);
    let found = found.or_else(|| sorted.iter().find(|h| norm(h) == l || norm(h) == home));
    let found = found.or_else(|| sorted.iter().find(|h| lang(h) == l));
    if let Some(h) = found.filter(|h| !out.contains(h)) {
      out.push((*h).clone());
    }
  }

  out
}

/// A checker that answers at once, word by word or a text at a time, on the thread it was made
/// on ([Worker]): Windows' and Linux's.
pub(crate) trait Local {
  fn misspelled(&mut self, text: &str) -> Vec<Range<usize>>;
  fn guesses(&mut self, word: &str) -> Vec<String>;
  fn ignore(&mut self, word: &str);
  fn learn(&mut self, word: &str);
}

/// What the [Worker]'s thread is asked.
enum Job {
  Check(String, Done),
  Guesses(String, mpsc::Sender<Vec<String>>),
  Ignore(String),
  Learn(String),
}

/// How long a right-click waits for the guesses: a check of a slice ahead of them is shorter.
const GUESSES: Duration = Duration::from_millis(400);

/// A [Local] checker on a thread of its own, made there: the checks and the rest in the order
/// asked. One the OS can't make (no library, no dictionary) finds no misspellings.
pub(crate) struct Worker {
  jobs: mpsc::Sender<Job>,
  docs: AtomicU64,
  taught: AtomicU64,
}

impl Worker {
  pub fn spawn<L: Local>(make: impl FnOnce() -> Option<L> + Send + 'static) -> Self {
    let (jobs, rx) = mpsc::channel::<Job>();
    let run = move || {
      let mut local = make();
      for job in rx {
        match (job, &mut local) {
          (Job::Check(text, done), Some(l)) => done(l.misspelled(&text)),
          (Job::Check(_, done), None) => done(Vec::new()),
          (Job::Guesses(word, to), l) => {
            _ = to.send(l.as_mut().map(|l| l.guesses(&word)).unwrap_or_default())
          }
          (Job::Ignore(word), Some(l)) => l.ignore(&word),
          (Job::Learn(word), Some(l)) => l.learn(&word),
          (Job::Ignore(_) | Job::Learn(_), None) => {}
        }
      }
    };

    let _ = std::thread::Builder::new().name("spell".into()).spawn(run);
    Self { jobs, docs: AtomicU64::new(0), taught: AtomicU64::new(0) }
  }
}

impl Checker for Worker {
  fn open(&self) -> u64 {
    self.docs.fetch_add(1, Ordering::Relaxed) + 1
  }

  fn close(&self, _: u64) {}

  fn check(&self, _: u64, text: String, done: Done) {
    if let Err(mpsc::SendError(Job::Check(_, done))) = self.jobs.send(Job::Check(text, done)) {
      done(Vec::new());
    }
  }

  fn guesses(&self, _: u64, word: &str) -> Vec<String> {
    let (to, from) = mpsc::channel();
    let _ = self.jobs.send(Job::Guesses(word.into(), to));
    from.recv_timeout(GUESSES).unwrap_or_default()
  }

  fn ignore(&self, _: u64, word: &str) {
    let _ = self.jobs.send(Job::Ignore(word.into()));
    self.taught.fetch_add(1, Ordering::Relaxed);
  }

  fn learn(&self, word: &str) {
    let _ = self.jobs.send(Job::Learn(word.into()));
    self.taught.fetch_add(1, Ordering::Relaxed);
  }

  fn taught(&self) -> u64 {
    self.taught.load(Ordering::Relaxed)
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::spell::words;

  #[test]
  fn scripts_of_words_and_languages() {
    assert_eq!(Script::of("hello"), Script::Latin);
    assert_eq!(Script::of("Ärger"), Script::Latin);
    assert_eq!(Script::of("привет"), Script::Cyrillic);
    assert_eq!(Script::of("γεια"), Script::Greek);
    assert_eq!(Script::of("שלום"), Script::Hebrew);
    assert_eq!(Script::of("日本"), Script::Other);
    assert_eq!(Script::of_language("ru-RU"), Script::Cyrillic);
    assert_eq!(Script::of_language("uk_UA"), Script::Cyrillic);
    assert_eq!(Script::of_language("sr-Latn-RS"), Script::Latin);
    assert_eq!(Script::of_language("en_US"), Script::Latin);
    assert_eq!(Script::of_language("el"), Script::Greek);
  }

  /// The tag itself, else the language's own region, else its first; each once, in order.
  #[test]
  fn dictionaries_for_the_languages() {
    let have: Vec<String> = ["en_GB", "en_US", "ru_RU", "de_AT", "de_DE", "pt_BR", "pt_PT", "fr"]
      .map(String::from)
      .into();
    let pick = |w: &[&str]| pick(&w.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &have);
    assert_eq!(pick(&["en-GB", "ru"]), ["en_GB", "ru_RU"]);
    assert_eq!(pick(&["en", "de", "pt"]), ["en_US", "de_DE", "pt_PT"]);
    assert_eq!(pick(&["fr-CA", "en-US", "en"]), ["fr", "en_US"]);
    assert_eq!(pick(&["ja", "de-CH"]), ["de_DE"]);
    assert!(pick(&[]).is_empty());
  }

  /// The worker answers on its thread in the order asked; with no checker made, nothing is
  /// misspelled and there are no guesses.
  #[test]
  fn the_worker_answers_on_its_thread() {
    struct Upper;

    impl Local for Upper {
      fn misspelled(&mut self, text: &str) -> Vec<Range<usize>> {
        words(text).filter(|r| text[r.clone()].chars().all(char::is_uppercase)).collect()
      }

      fn guesses(&mut self, word: &str) -> Vec<String> {
        vec![word.to_lowercase()]
      }

      fn ignore(&mut self, _: &str) {}

      fn learn(&mut self, _: &str) {}
    }

    let w = Worker::spawn(|| Some(Upper));
    let (to, from) = mpsc::channel();
    w.check(w.open(), "ok BAD fine WORSE".into(), Box::new(move |r| to.send(r).unwrap()));
    assert_eq!(from.recv().unwrap(), [3..6, 12..17]);
    assert_eq!(w.guesses(1, "BAD"), ["bad"]);
    w.learn("BAD");
    assert_eq!(w.taught(), 1);

    let none = Worker::spawn(|| None::<Upper>);
    let (to, from) = mpsc::channel();
    none.check(1, "BAD".into(), Box::new(move |r| to.send(r).unwrap()));
    assert!(from.recv().unwrap().is_empty() && none.guesses(1, "BAD").is_empty());
  }
}
