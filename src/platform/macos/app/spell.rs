// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Spell checking on macOS ([crate::spell]): the shared `NSSpellChecker` in the languages System
//! Settings › Keyboard › Text Input › Spelling sets ("Automatic by Language", its default, finds
//! each text's), a document tag per field (`uniqueSpellDocumentTag`) for the words ignored in it.
//! A check is `requestCheckingOfString:range:types:options:inSpellDocumentWithTag:
//! completionHandler:` (10.6), which answers on a queue of its own, as `NSTextView`'s continuous
//! checking does; the guesses, Learn and Ignore are asked on the main thread.

use std::ptr::NonNull;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use block2::RcBlock;
use objc2_app_kit::NSSpellChecker;
use objc2_foundation::{
  NSArray, NSInteger, NSOrthography, NSRange, NSString, NSTextCheckingResult, NSTextCheckingType,
};

use crate::platform::Utf16Bytes;
use crate::spell::{Checker, Done};

/// The shared checker, made on the main thread.
pub fn checker() -> Option<Arc<dyn Checker>> {
  Some(Arc::new(Mac { taught: AtomicU64::new(0) }))
}

/// `NSSpellChecker.sharedSpellChecker`, asked on the main thread.
struct Mac {
  taught: AtomicU64,
}

impl Checker for Mac {
  fn open(&self) -> u64 {
    NSSpellChecker::uniqueSpellDocumentTag() as u64
  }

  fn close(&self, doc: u64) {
    NSSpellChecker::sharedSpellChecker().closeSpellDocumentWithTag(doc as NSInteger);
  }

  fn check(&self, doc: u64, text: String, done: Done) {
    let s = NSString::from_str(&text);
    let all = NSRange::new(0, s.length());
    // Called once, on the checker's queue: the text and where its answer goes move there.
    let once = Mutex::new(Some((text, done)));
    let answer = move |_: NSInteger,
                       found: NonNull<NSArray<NSTextCheckingResult>>,
                       _: NonNull<NSOrthography>,
                       _: NSInteger| {
      let Some((text, done)) = once.lock().ok().and_then(|mut o| o.take()) else { return };
      // SAFETY: the results the checker hands its handler, alive while it runs.
      let found = unsafe { found.as_ref() };
      let bytes = Utf16Bytes::new(&text);
      let at = |u: usize| bytes.at(u) as usize;
      done(
        found
          .iter()
          .map(|r| r.range())
          .map(|r| at(r.location)..at(r.location + r.length))
          .collect(),
      );
    };

    let block = RcBlock::new(answer);
    let spelling = NSTextCheckingType::Spelling.0;
    // SAFETY: no options dictionary; the block's arguments as the header declares them.
    unsafe {
      NSSpellChecker::sharedSpellChecker()
        .requestCheckingOfString_range_types_options_inSpellDocumentWithTag_completionHandler(
          &s,
          all,
          spelling,
          None,
          doc as NSInteger,
          Some(&block),
        );
    }
  }

  fn guesses(&self, doc: u64, word: &str) -> Vec<String> {
    let s = NSString::from_str(word);
    let all = NSRange::new(0, s.length());
    let c = NSSpellChecker::sharedSpellChecker();
    let found = c.guessesForWordRange_inString_language_inSpellDocumentWithTag(
      all,
      &s,
      None,
      doc as NSInteger,
    );
    found.map(|g| g.iter().map(|s| s.to_string()).collect()).unwrap_or_default()
  }

  fn ignore(&self, doc: u64, word: &str) {
    let c = NSSpellChecker::sharedSpellChecker();
    c.ignoreWord_inSpellDocumentWithTag(&NSString::from_str(word), doc as NSInteger);
    self.taught.fetch_add(1, Ordering::Relaxed);
  }

  fn learn(&self, word: &str) {
    NSSpellChecker::sharedSpellChecker().learnWord(&NSString::from_str(word));
    self.taught.fetch_add(1, Ordering::Relaxed);
  }

  fn taught(&self) -> u64 {
    self.taught.load(Ordering::Relaxed)
  }
}
