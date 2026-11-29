// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Spell checking on Windows ([crate::spell]): the Spelling Checking API of Windows 8 and later
//! (`spellcheck.h`), Settings › Time & language › Typing's checker, called by hand through its
//! vtables as [super::super::text]'s COM. A checker (`ISpellChecker`) for each language of the
//! user's list and of the keyboard layouts that Windows has a dictionary for ([pick] of
//! `get_SupportedLanguages`); a text goes through `ComprehensiveCheck` of the first of each
//! script, and a word it flags is misspelled when the others of its script flag it too
//! ([Script]). Repeated words (the corrective action Delete) are a grammar matter, left out as
//! AppKit leaves them. On a thread of its own in the multithreaded apartment ([Worker]), where
//! the factory is made too.

use std::ffi::{OsString, c_void};
use std::ops::Range;
use std::os::windows::ffi::OsStringExt;
use std::ptr::{null, null_mut};
use std::sync::Arc;

use windows_sys::Win32::System::Com::{
  CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
};
use windows_sys::Win32::System::Registry::RRF_RT_REG_MULTI_SZ;
use windows_sys::core::{GUID, HRESULT};

use super::super::text::{Com, call, out};
use super::super::wide;
use super::autostart::value;
use super::input_source;
use crate::platform::dictionaries::{Local, Script, Worker, pick};
use crate::platform::{Utf16Bytes, languages};
use crate::spell::Checker;

const CLSID_FACTORY: u128 = 0x7ab36653_1796_484b_bdfa_e74f1db7c1dc;
const IID_FACTORY: u128 = 0x8e018a9d_2415_4677_bf08_794ea61f94bb;

// Vtable slots (IUnknown is 0–2): ISpellCheckerFactory's, ISpellChecker's, IEnumSpellingError's,
// ISpellingError's and IEnumString's, in the order of `spellcheck.h` and `objidl.h`.
const SUPPORTED_LANGUAGES: usize = 3;
const CREATE_SPELL_CHECKER: usize = 5;
const CHECK: usize = 4;
const SUGGEST: usize = 5;
const ADD: usize = 6;
const IGNORE: usize = 7;
const COMPREHENSIVE_CHECK: usize = 16;
const ERRORS_NEXT: usize = 3;
const START_INDEX: usize = 3;
const LENGTH: usize = 4;
const CORRECTIVE_ACTION: usize = 5;
const STRINGS_NEXT: usize = 3;
/// `CORRECTIVE_ACTION_DELETE`: a repeated word.
const DELETE: i32 = 3;

/// The checker, made on its thread for the user's languages and layouts, read here on the main
/// thread: the display languages, Settings › Time & language › Language & region's list (which
/// Windows' own text boxes check in) and the layouts'.
pub fn checker() -> Option<Arc<dyn Checker>> {
  let mut wanted = languages();
  let listed = value(PROFILE, "Languages", RRF_RT_REG_MULTI_SZ).map(|b| multi_sz(&b));
  let layouts = input_source::enabled().into_iter().filter_map(|s| s.language);
  let lang = |t: &str| t.split('-').next().unwrap_or_default().to_owned();
  for l in listed.unwrap_or_default().into_iter().chain(layouts) {
    if !wanted.iter().any(|w| lang(w) == lang(&l)) {
      wanted.push(l);
    }
  }

  Some(Arc::new(Worker::spawn(move || Checkers::open(&wanted))))
}

/// The user's language list, under HKCU.
const PROFILE: &str = r"Control Panel\International\User Profile";

/// The strings of a `REG_MULTI_SZ` value's bytes.
fn multi_sz(bytes: &[u8]) -> Vec<String> {
  let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
  let strings = units.split(|&u| u == 0).filter(|s| !s.is_empty());
  strings.map(String::from_utf16_lossy).collect()
}

/// A checker per language, the most wanted first, each with its script.
struct Checkers(Vec<(Script, Com)>);

impl Checkers {
  fn open(wanted: &[String]) -> Option<Self> {
    // The thread's apartment, for as long as it runs.
    if unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) } < 0 {
      return None;
    }

    let (clsid, iid) = (GUID::from_u128(CLSID_FACTORY), GUID::from_u128(IID_FACTORY));
    // SAFETY: the factory's class and interface; its calls by the slots above.
    let factory =
      out(|p| unsafe { CoCreateInstance(&clsid, null_mut(), CLSCTX_INPROC_SERVER, &iid, p) })?;
    let have =
      out(|p| unsafe { call!(factory, SUPPORTED_LANGUAGES, (*mut *mut c_void) -> HRESULT; p) });
    let have = have.map(|e| strings(&e)).unwrap_or_default();
    let mut checkers = Vec::new();
    for tag in pick(wanted, &have) {
      let w = wide(&tag);
      let make = |p| unsafe {
        call!(factory, CREATE_SPELL_CHECKER, (*const u16, *mut *mut c_void) -> HRESULT; w.as_ptr(), p)
      };
      if let Some(c) = out(make) {
        checkers.push((Script::of_language(&tag), c));
      }
    }

    (!checkers.is_empty()).then_some(Self(checkers))
  }

  /// The checkers of `word`'s script.
  fn of(&self, word: &str) -> impl Iterator<Item = &Com> {
    let script = Script::of(word);
    self.0.iter().filter(move |c| c.0 == script).map(|c| &c.1)
  }
}

impl Local for Checkers {
  fn misspelled(&mut self, text: &str) -> Vec<Range<usize>> {
    let (w, bytes) = (wide(text), Utf16Bytes::new(text));
    let mut found = Vec::new();
    for (k, (script, c)) in self.0.iter().enumerate() {
      // The first checker of its script reads the text; the others only its words.
      if self.0[..k].iter().any(|o| o.0 == *script) {
        continue;
      }

      for (a, n) in errors(c, COMPREHENSIVE_CHECK, &w) {
        let r = bytes.at(a) as usize..bytes.at(a + n) as usize;
        let word = &text[r.clone()];
        let mut others = self.of(word).filter(|o| o.ptr() != c.ptr());
        if Script::of(word) == *script && others.all(|o| !errors(o, CHECK, &wide(word)).is_empty())
        {
          found.push(r);
        }
      }
    }

    found.sort_by_key(|r| r.start);
    found.dedup();
    found
  }

  fn guesses(&mut self, word: &str) -> Vec<String> {
    let w = wide(word);
    let mut out_: Vec<String> = Vec::new();
    for c in self.of(word) {
      let e = out(|p| unsafe {
        call!(c, SUGGEST, (*const u16, *mut *mut c_void) -> HRESULT; w.as_ptr(), p)
      });
      for s in e.map(|e| strings(&e)).unwrap_or_default() {
        if !out_.contains(&s) {
          out_.push(s);
        }
      }
    }

    out_
  }

  fn ignore(&mut self, word: &str) {
    let w = wide(word);
    for c in self.of(word) {
      unsafe { call!(c, IGNORE, (*const u16) -> HRESULT; w.as_ptr()) };
    }
  }

  /// Into the user's dictionary of the most wanted language of its script.
  fn learn(&mut self, word: &str) {
    let w = wide(word);
    if let Some(c) = self.of(word).next() {
      unsafe { call!(c, ADD, (*const u16) -> HRESULT; w.as_ptr()) };
    }
  }
}

/// The misspellings `slot` (`Check` or `ComprehensiveCheck`) of checker `c` finds in the
/// NUL-terminated `text`: each one's start and length in UTF-16 units, repeated words left out.
fn errors(c: &Com, slot: usize, text: &[u16]) -> Vec<(usize, usize)> {
  let list =
    out(|p| unsafe { call!(c, slot, (*const u16, *mut *mut c_void) -> HRESULT; text.as_ptr(), p) });
  let Some(list) = list else { return Vec::new() };
  let mut found = Vec::new();
  // S_FALSE (1) and no error once they are all read.
  while let Some(e) = out(|p| unsafe { call!(list, ERRORS_NEXT, (*mut *mut c_void) -> HRESULT; p) })
  {
    let (mut a, mut n, mut action) = (0u32, 0u32, 0i32);
    unsafe {
      call!(e, START_INDEX, (*mut u32) -> HRESULT; &mut a);
      call!(e, LENGTH, (*mut u32) -> HRESULT; &mut n);
      call!(e, CORRECTIVE_ACTION, (*mut i32) -> HRESULT; &mut action);
    }

    if action != DELETE && n > 0 {
      found.push((a as usize, n as usize));
    }
  }

  found
}

/// The strings of an `IEnumString`, each freed after its copy.
fn strings(e: &Com) -> Vec<String> {
  let mut all = Vec::new();
  loop {
    let (mut s, mut got) = (null_mut::<u16>(), 0u32);
    let hr = unsafe {
      call!(e, STRINGS_NEXT, (u32, *mut *mut u16, *mut u32) -> HRESULT; 1, &mut s, &mut got)
    };
    if hr != 0 || got == 0 || s.is_null() {
      return all;
    }

    // SAFETY: a NUL-terminated string the enumerator allocated, freed after the copy.
    let n = (0..).take_while(|&i| unsafe { *s.add(i) } != 0).count();
    let text = OsString::from_wide(unsafe { std::slice::from_raw_parts(s, n) });
    all.push(text.to_string_lossy().into_owned());
    unsafe { CoTaskMemFree(s.cast()) };
  }
}
