// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Spell checking on Linux ([crate::spell]): enchant 2 (`libenchant-2.so.2`, loaded at run time
//! as GTK is), which GNOME's and KDE's editors check with, over the system's Hunspell or
//! Nuspell dictionaries. A dictionary for each language of the locale (`LANGUAGE`, `LANG`) and of
//! the keyboard layouts, the best of those enchant lists ([pick]); each word checked by those of
//! its script, misspelled when none knows it ([Script]). No library or no dictionary: no
//! misspellings, no error. On a thread of its own ([Worker]), where enchant is set up too.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::ops::Range;
use std::sync::Arc;

use super::super::dl::{Lib, fns};
use super::input_source;
use crate::platform::dictionaries::{Local, Script, Worker, pick};
use crate::platform::languages;
use crate::spell::{Checker, words};

type P = *mut c_void;
type S = *const c_char;
/// `EnchantDictDescribeFn`: a dictionary's tag, its provider's name, description and file.
type Describe = unsafe extern "C" fn(tag: S, name: S, desc: S, file: S, data: P);

fns!(Enchant {
  fn enchant_broker_init() -> P;
  fn enchant_broker_list_dicts(broker: P, f: Describe, data: P);
  fn enchant_broker_request_dict(broker: P, tag: S) -> P;
  fn enchant_dict_check(dict: P, word: S, len: isize) -> c_int;
  fn enchant_dict_suggest(dict: P, word: S, len: isize, n: *mut usize) -> *mut *mut c_char;
  fn enchant_dict_free_string_list(dict: P, list: *mut *mut c_char);
  fn enchant_dict_add(dict: P, word: S, len: isize);
  fn enchant_dict_add_to_session(dict: P, word: S, len: isize);
});

/// The checker, its dictionaries for the user's languages, made on its thread; on the main
/// thread, where the layouts are read.
pub fn checker() -> Option<Arc<dyn Checker>> {
  let mut wanted = languages();
  for l in input_source::enabled().into_iter().filter_map(|s| s.language) {
    if !wanted.iter().any(|w| w.split('-').next() == Some(&l)) {
      wanted.push(l);
    }
  }

  if wanted.is_empty() {
    wanted.push("en-US".into());
  }

  Some(Arc::new(Worker::spawn(move || Dicts::open(&wanted))))
}

/// The dictionaries, the most wanted first, each with its script.
struct Dicts {
  e: Enchant,
  dicts: Vec<(Script, P)>,
}

impl Dicts {
  fn open(wanted: &[String]) -> Option<Self> {
    let e = Enchant::load(&Lib::open(&[c"libenchant-2.so.2"])?)?;
    // SAFETY: enchant's calls as <enchant.h> declares them; the broker lives as the process.
    let broker = unsafe { (e.enchant_broker_init)() };
    if broker.is_null() {
      return None;
    }

    let mut have: Vec<String> = Vec::new();
    unsafe extern "C" fn listed(tag: S, _: S, _: S, _: S, data: P) {
      // SAFETY: the list given as `data` below, and a tag enchant passes NUL-terminated.
      let (have, tag) = unsafe { (&mut *data.cast::<Vec<String>>(), CStr::from_ptr(tag)) };
      have.push(tag.to_string_lossy().into_owned());
    }

    unsafe { (e.enchant_broker_list_dicts)(broker, listed, (&raw mut have).cast()) };
    let mut dicts = Vec::new();
    for tag in pick(wanted, &have) {
      let Ok(c) = CString::new(tag.as_str()) else { continue };
      let d = unsafe { (e.enchant_broker_request_dict)(broker, c.as_ptr()) };
      if !d.is_null() {
        dicts.push((Script::of_language(&tag), d));
      }
    }

    (!dicts.is_empty()).then_some(Self { e, dicts })
  }

  /// The dictionaries of `word`'s script, and the word as they take it (a typographic
  /// apostrophe as a straight one).
  fn of(&self, word: &str) -> (impl Iterator<Item = P> + '_, String) {
    let script = Script::of(word);
    let dicts = self.dicts.iter().filter(move |d| d.0 == script).map(|d| d.1);
    (dicts, word.replace('’', "'"))
  }
}

impl Local for Dicts {
  fn misspelled(&mut self, text: &str) -> Vec<Range<usize>> {
    let known = |d: P, w: &str| unsafe {
      (self.e.enchant_dict_check)(d, w.as_ptr().cast(), w.len() as isize) == 0
    };
    let wrong = |r: &Range<usize>| {
      let (mut dicts, w) = self.of(&text[r.clone()]);
      let first = dicts.next();
      first.is_some_and(|d| !known(d, &w) && dicts.all(|d| !known(d, &w)))
    };
    words(text).filter(wrong).collect()
  }

  fn guesses(&mut self, word: &str) -> Vec<String> {
    let (dicts, w) = self.of(word);
    let mut out: Vec<String> = Vec::new();
    for d in dicts {
      let mut n = 0;
      // SAFETY: a list of `n` NUL-terminated strings of the dictionary's, freed by it after.
      unsafe {
        let list = (self.e.enchant_dict_suggest)(d, w.as_ptr().cast(), w.len() as isize, &mut n);
        if list.is_null() {
          continue;
        }

        for i in 0..n {
          let s = CStr::from_ptr(*list.add(i)).to_string_lossy().into_owned();
          if !out.contains(&s) {
            out.push(s);
          }
        }

        (self.e.enchant_dict_free_string_list)(d, list);
      }
    }

    out
  }

  fn ignore(&mut self, word: &str) {
    let (dicts, w) = self.of(word);
    for d in dicts {
      unsafe { (self.e.enchant_dict_add_to_session)(d, w.as_ptr().cast(), w.len() as isize) };
    }
  }

  /// Into the personal word list of the most wanted dictionary of its script
  /// (`~/.config/enchant/<tag>.dic`), as GNOME's Text Editor adds it.
  fn learn(&mut self, word: &str) {
    let (mut dicts, w) = self.of(word);
    if let Some(d) = dicts.next() {
      unsafe { (self.e.enchant_dict_add)(d, w.as_ptr().cast(), w.len() as isize) };
    }
  }
}
