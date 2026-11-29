// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Spell checking in a text field ([Ui::spell_checking]; on in a multi-line field, as
//! `NSTextView`'s continuous checking, off on one line, never in a password): the misspelled words
//! of its text as the OS's checker ([crate::spell]) finds them ([Spelling]), kept over its edits
//! and drawn as dots under them ([crate::FieldStyle::misspelling]).
//!
//! Each change of the text is one edit to it, found from where the text the marks are of and the
//! new one start and stop agreeing ([diff]): the marks and the parts still to check after it move
//! by its length, those it touches go, and its words are checked again. The text is checked in
//! slices cut between words ([SLICE]), the one at the caret first, several at once ([FLIGHT]);
//! the answers come from the checker's thread and wake the window, so typing never waits. A slice
//! an edit touched before its answer came is checked again. The word being typed shows its mark
//! once the caret leaves it, as AppKit's. A right-click on a mark selects its word and puts the
//! guesses for it, Ignore Spelling and Learn Spelling over the edit menu's items
//! ([Spelling::items]), as AppKit's menu has them.

use std::ops::Range;
use std::sync::{Arc, Mutex};

use crate::app::Waker;
use crate::keys::Command;
use crate::menu::Item;
use crate::spell::Checker;
use crate::t;
use crate::text::edit::Editor;
use crate::ui::{EnvironmentValue, Ui, UiState};

/// The most of the text one check is given, in bytes, cut back to the space before it.
pub(crate) const SLICE: usize = 2048;
/// The most of the text out to the checker at once, in bytes.
const FLIGHT: usize = 64 * 1024;
/// The most guesses the edit menu lists, as AppKit's.
const GUESSES: usize = 8;

/// Whether the text fields built here check their spelling: [Ui::spell_checking]'s choice, or
/// each kind's own (`None`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SpellChecking(pub Option<bool>);

impl EnvironmentValue for SpellChecking {
  fn default_value(_: &Ui) -> Self {
    Self(None)
  }
}

impl Ui<'_> {
  /// Checks the spelling of the next text field (or of those in the next container) as it is typed
  /// when `on`, as `NSTextView`'s continuous checking: the OS's checker in the user's languages,
  /// dots under its misspellings. By default a multi-line field checks, one line and a password
  /// not.
  pub fn spell_checking(&mut self, on: bool) -> &mut Self {
    self.environment(SpellChecking(Some(on)))
  }
}

impl UiState {
  /// The spell checker for the fields: the OS's, made at the first ask in a window.
  pub(crate) fn spell_checker(&mut self) -> Option<Arc<dyn Checker>> {
    if let Some(make) = self.spell_os.take() {
      self.spell = make();
    }

    self.spell.clone()
  }
}

/// An edit menu's choice: one of its own items' commands, or a spelling item's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditAction {
  Command(Command),
  /// The word replaced with its guess of this number.
  Guess(usize),
  Ignore,
  Learn,
}

/// Answers from the checker's thread: a check's number and the misspelled words it found, from
/// the start of its slice.
type Inbox = Arc<Mutex<Vec<(u64, Vec<Range<usize>>)>>>;

/// A field's spelling: off, or its marks and checks ([Checking]).
#[derive(Default)]
pub(crate) struct Spelling(Option<Checking>);

struct Checking {
  checker: Arc<dyn Checker>,
  doc: u64,
  inbox: Inbox,
  /// The text the marks and the ranges below are of.
  seen: String,
  /// The misspelled words, in order.
  marks: Vec<Range<usize>>,
  /// The parts still to check, in order, apart.
  dirty: Vec<Range<usize>>,
  /// The checks out, each by its number.
  flights: Vec<(u64, Range<usize>)>,
  seq: u64,
  /// The word just typed: its mark shows once the caret leaves it.
  typing: Option<Range<usize>>,
  /// [Checker::taught] when the text was last checked for it.
  taught: u64,
  /// The mark a right-click opened the edit menu on: its word and the guesses for it.
  menu: Option<(Range<usize>, String, Vec<String>)>,
  /// A spelling item chosen in it, done as the field is built next.
  queued: Option<EditAction>,
}

impl Drop for Checking {
  fn drop(&mut self) {
    self.checker.close(self.doc);
  }
}

impl Spelling {
  /// Follows the field's `text` with `checker` (none: off), the caret at `caret`, `typed` when the
  /// user changed it (not the app): takes the answers come, moves the marks over an edit, and
  /// sends what is left to check; an answer wakes the window with `w`.
  pub fn update(
    &mut self,
    checker: Option<Arc<dyn Checker>>,
    text: &str,
    caret: usize,
    typed: bool,
    w: &Waker,
  ) {
    let Some(checker) = checker else {
      self.0 = None;
      return;
    };

    let same = self.0.as_ref().is_some_and(|c| Arc::ptr_eq(&c.checker, &checker));
    if !same {
      self.0 = Some(Checking::new(checker));
    }

    let Some(c) = &mut self.0 else { return };
    c.take();
    c.follow(text, caret, typed);
    let taught = c.checker.taught();
    if taught != c.taught {
      c.taught = taught;
      c.dirty.clear();
      c.dirty.push(0..text.len());
    }

    c.send(caret, w);
    // A checker that answered at once (the harness's) shows in this frame.
    c.take();
  }

  /// The marks to draw with the caret at `caret` and an input method's composition at `marked`:
  /// none in the word being typed while the caret is in it, nor in the composition.
  pub fn shown(&self, caret: usize, marked: Option<Range<usize>>) -> Vec<(u32, u32)> {
    let Some(c) = &self.0 else { return Vec::new() };
    let typing = c.typing.clone().filter(|t| t.start <= caret && caret <= t.end);
    let hidden = |m: &Range<usize>| {
      typing.as_ref().is_some_and(|t| t.start <= m.start && m.end <= t.end)
        || marked.as_ref().is_some_and(|k| m.start < k.end && k.start < m.end)
    };
    c.marks.iter().filter(|m| !hidden(m)).map(|m| (m.start as u32, m.end as u32)).collect()
  }

  /// A right-click at offset `at`: on a mark, its word and the guesses for it are what the edit
  /// menu offers ([Spelling::items]); returns the mark, which the field selects, as AppKit does.
  pub fn open_menu(&mut self, at: usize) -> Option<Range<usize>> {
    let c = self.0.as_mut()?;
    c.menu = None;
    let m = c.marks.iter().find(|m| m.start <= at && at < m.end)?.clone();
    let word = c.seen[m.clone()].to_owned();
    let mut guesses = c.checker.guesses(c.doc, &word);
    guesses.truncate(GUESSES);
    c.menu = Some((m.clone(), word, guesses));
    Some(m)
  }

  /// The spelling items over the edit menu's, when it opened on a mark: the guesses (No Guesses
  /// Found when none, disabled), a line, Ignore Spelling, Learn Spelling and a line.
  pub fn items(&self) -> Vec<Item<EditAction>> {
    let Some((_, _, guesses)) = self.0.as_ref().and_then(|c| c.menu.as_ref()) else {
      return Vec::new();
    };

    let mut items: Vec<_> =
      guesses.iter().enumerate().map(|(i, g)| Item::full(EditAction::Guess(i), g)).collect();
    if items.is_empty() {
      items.push(Item::button(EditAction::Ignore, &t!("No Guesses Found")).enabled(false));
    }

    let ignore = Item::button(EditAction::Ignore, &t!("Ignore Spelling"));
    items.extend([Item::Divider, ignore, Item::button(EditAction::Learn, &t!("Learn Spelling"))]);
    items.push(Item::Divider);
    items
  }

  /// Does spelling item `a` of the edit menu as the field is built next ([Spelling::answer]).
  pub fn queue(&mut self, a: EditAction) {
    if let Some(c) = &mut self.0 {
      c.queued = Some(a);
    }
  }

  /// The spelling item chosen in the edit menu, done on the field's editor `ed`: its guess in
  /// place of the word (an edit that undoes), or the word ignored in this field or learned for
  /// all, its marks gone at once.
  pub fn answer(&mut self, ed: &mut Editor) {
    let Some(c) = self.0.as_mut().filter(|c| c.queued.is_some()) else { return };
    let (Some(a), Some((r, word, guesses))) = (c.queued.take(), c.menu.take()) else { return };
    match a {
      EditAction::Guess(i) => {
        if let Some(g) = guesses.get(i).filter(|_| ed.text().get(r.clone()) == Some(&word)) {
          ed.replace(r, g);
        }
      }
      EditAction::Ignore => c.checker.ignore(c.doc, &word),
      EditAction::Learn => c.checker.learn(&word),
      EditAction::Command(_) => {}
    }

    if matches!(a, EditAction::Ignore | EditAction::Learn) {
      let seen = &c.seen;
      c.marks.retain(|m| seen[m.clone()] != word);
      // Its own marks are gone; the other fields check theirs again.
      c.taught = c.checker.taught();
    }
  }
}

impl Checking {
  fn new(checker: Arc<dyn Checker>) -> Self {
    Self {
      doc: checker.open(),
      taught: checker.taught(),
      checker,
      inbox: Inbox::default(),
      seen: String::new(),
      marks: Vec::new(),
      dirty: Vec::new(),
      flights: Vec::new(),
      seq: 0,
      typing: None,
      menu: None,
      queued: None,
    }
  }

  /// The answers come: each one's marks in place of those of its slice; an answer to a check no
  /// longer out (its slice edited since) is dropped.
  fn take(&mut self) {
    let got = std::mem::take(&mut *self.inbox.lock().unwrap_or_else(|e| e.into_inner()));
    for (seq, found) in got {
      let Some(k) = self.flights.iter().position(|f| f.0 == seq) else { continue };
      let (_, r) = self.flights.remove(k);
      let s = &self.seen;
      let ok = |m: &Range<usize>| {
        m.start < m.end
          && m.end <= r.end
          && s.is_char_boundary(m.start)
          && s.is_char_boundary(m.end)
      };
      let found = found.into_iter().map(|m| m.start + r.start..m.end + r.start).filter(ok);
      self.marks.retain(|m| m.end <= r.start || m.start >= r.end);
      let at = self.marks.partition_point(|m| m.start < r.start);
      self.marks.splice(at..at, found);
    }
  }

  /// Follows the text to `text`, the caret at `caret`: one edit from the text seen, the marks,
  /// the parts still to check and the checks out moved over it; what it touches checked again,
  /// out to its words' ends. A word the user `typed` up to the caret is the one being typed.
  fn follow(&mut self, text: &str, caret: usize, typed: bool) {
    if text == self.seen {
      if self.typing.as_ref().is_some_and(|t| caret < t.start || t.end < caret) {
        self.typing = None;
      }

      return;
    }

    let (a, old, new) = diff(&self.seen, text);
    let map = |i: usize| match i {
      i if i <= a => i,
      i if i >= old => i + new - old,
      _ => new,
    };
    let touches = |r: &Range<usize>| r.end >= a && r.start <= old;
    let words = word_around(text, a, new);
    let (mut lo, mut hi) = (words.start, words.end);
    // The parts to check and the checks out it touches, checked again whole.
    let flights = self.flights.iter().map(|f| &f.1);
    for r in self.dirty.iter().chain(flights).filter(|r| touches(r)) {
      (lo, hi) = (lo.min(map(r.start)), hi.max(map(r.end)));
    }

    self.marks.retain(|m| !touches(m));
    self.dirty.retain(|r| !touches(r));
    self.flights.retain(|f| !touches(&f.1));
    let moved = |r: &mut Range<usize>| {
      if r.start > old {
        *r = map(r.start)..map(r.end);
      }
    };
    self.marks.iter_mut().for_each(moved);
    self.dirty.iter_mut().for_each(moved);
    self.flights.iter_mut().for_each(|f| moved(&mut f.1));
    self.marks.retain(|m| m.end <= lo || m.start >= hi);
    add(&mut self.dirty, lo..hi);

    self.seen.clear();
    self.seen.push_str(text);
    let typed = typed && caret == new && text[..caret].chars().next_back().is_some_and(word_char);
    self.typing = typed.then(|| word_around(text, caret, caret));
  }

  /// Sends the parts still to check in slices, the one at the caret first, until [FLIGHT] is
  /// out; blank ones need no check.
  fn send(&mut self, caret: usize, waker: &Waker) {
    let mut out: usize = self.flights.iter().map(|f| f.1.len()).sum();
    while out < FLIGHT
      && let Some(s) = next_slice(&mut self.dirty, &self.seen, caret)
    {
      if self.seen[s.clone()].trim().is_empty() {
        continue;
      }

      self.seq += 1;
      let (seq, inbox, waker) = (self.seq, self.inbox.clone(), waker.clone());
      self.flights.push((seq, s.clone()));
      out += s.len();
      let done = move |found| {
        inbox.lock().unwrap_or_else(|e| e.into_inner()).push((seq, found));
        waker.wake();
      };
      self.checker.check(self.doc, self.seen[s].to_owned(), Box::new(done));
    }
  }
}

/// A letter, a digit, a mark or an apostrophe: part of a word to check again around an edit.
fn word_char(c: char) -> bool {
  c.is_alphanumeric() || matches!(c, '\'' | '’') || ('\u{300}'..='\u{36F}').contains(&c)
}

/// The edit that makes `new` of `old`: where they stop agreeing from the start, and where it ends
/// in each, on character boundaries.
pub(crate) fn diff(old: &str, new: &str) -> (usize, usize, usize) {
  let (a, b) = (old.as_bytes(), new.as_bytes());
  let mut start = a.iter().zip(b).take_while(|(x, y)| x == y).count();
  while !old.is_char_boundary(start) || !new.is_char_boundary(start) {
    start -= 1;
  }

  let most = a.len().min(b.len()) - start;
  let mut end = a.iter().rev().zip(b.iter().rev()).take(most).take_while(|(x, y)| x == y).count();
  while !old.is_char_boundary(a.len() - end) || !new.is_char_boundary(b.len() - end) {
    end -= 1;
  }

  (start, a.len() - end, b.len() - end)
}

/// `a..b` of `s` out to the ends of the words it starts and ends in.
fn word_around(s: &str, a: usize, b: usize) -> Range<usize> {
  let back = s[..a].char_indices().rev().take_while(|&(_, c)| word_char(c)).last();
  let on = s[b..].char_indices().take_while(|&(_, c)| word_char(c)).last();
  back.map_or(a, |(i, _)| i)..on.map_or(b, |(i, c)| b + i + c.len_utf8())
}

/// Adds `r` to the ranges `to`, in order and apart: joined with those it meets.
fn add(to: &mut Vec<Range<usize>>, r: Range<usize>) {
  if r.is_empty() {
    return;
  }

  let (first, last) =
    (to.partition_point(|x| x.end < r.start), to.partition_point(|x| x.start <= r.end));
  let joined = to[first..last].iter().fold(r, |j, x| j.start.min(x.start)..j.end.max(x.end));
  to.splice(first..last, [joined]);
}

/// The next slice of `text` to check, taken from the parts still to check `dirty`: of the one at
/// `caret` (else the nearest) the [SLICE] around the caret, else its start, cut back to the space
/// before its end; `None` when nothing is left.
pub(crate) fn next_slice(
  dirty: &mut Vec<Range<usize>>,
  text: &str,
  caret: usize,
) -> Option<Range<usize>> {
  let dist = |r: &Range<usize>| r.start.saturating_sub(caret).max(caret.saturating_sub(r.end));
  let (k, r) =
    dirty.iter().enumerate().min_by_key(|(_, r)| dist(r)).map(|(k, r)| (k, r.clone()))?;
  let from = match r.contains(&caret) && r.len() > SLICE {
    true => word_start(text, r.start, caret.saturating_sub(SLICE / 2).max(r.start)),
    false => r.start,
  };

  let to = cut(text, from, r.end);
  let rest = [r.start..from, to..r.end].into_iter().filter(|p| !p.is_empty());
  dirty.splice(k..=k, rest);
  Some(from..to)
}

/// Where a slice from `a` to at most `b` ends: `b` within [SLICE], else after the last space
/// within it (inside a word only when it has none).
fn cut(s: &str, a: usize, b: usize) -> usize {
  if b - a <= SLICE {
    return b;
  }

  let mut lim = a + SLICE;
  while !s.is_char_boundary(lim) {
    lim -= 1;
  }

  s[a..lim].rfind(char::is_whitespace).map_or(lim, |i| a + i + 1).max(a + 1)
}

/// The start of the word at `i`, no further back than `lo`: after the space before it.
fn word_start(s: &str, lo: usize, mut i: usize) -> usize {
  while !s.is_char_boundary(i) {
    i -= 1;
  }

  s[lo..i].rfind(char::is_whitespace).map_or(lo, |k| lo + k + 1)
}

#[cfg(test)]
#[expect(clippy::single_range_in_vec_init, reason = "lists of ranges, one in some")]
mod tests {
  use super::*;
  use crate::spell::Played;

  #[test]
  fn an_edit_is_where_the_texts_stop_agreeing() {
    assert_eq!(diff("hello", "help me"), (3, 5, 7));
    assert_eq!(diff("abc", "abc"), (3, 3, 3));
    assert_eq!(diff("", "abc"), (0, 0, 3));
    assert_eq!(diff("abcabc", "abc"), (3, 6, 3));
    assert_eq!(diff("aXc", "aYc"), (1, 2, 2));
    // On character boundaries: é and è share their first byte.
    assert_eq!(diff("café", "cafè"), (3, 5, 5));
    assert_eq!(diff("ёж", "еж"), (0, 2, 2));
  }

  #[test]
  fn ranges_join_and_stay_apart() {
    let mut r = vec![0..2, 5..7, 10..12];
    add(&mut r, 6..9);
    assert_eq!(r, [0..2, 5..9, 10..12]);
    add(&mut r, 2..3);
    assert_eq!(r, [0..3, 5..9, 10..12]);
    add(&mut r, 4..11);
    assert_eq!(r, [0..3, 4..12]);
    add(&mut r, 20..20);
    assert_eq!(r, [0..3, 4..12]);
  }

  /// A long part is checked a slice at a time, each cut after a space, the caret's first.
  #[test]
  fn slices_are_cut_between_words_the_carets_first() {
    let text = "word ".repeat(1000);
    let mut dirty = vec![0..text.len()];
    let s = next_slice(&mut dirty, &text, 0).unwrap();
    assert!(s.start == 0 && s.len() <= SLICE && text[..s.end].ends_with(' '), "{s:?}");
    assert_eq!(dirty, [s.end..text.len()]);

    // The caret in the middle: the slice around it, the parts before and after left.
    let mut dirty = vec![0..text.len()];
    let s = next_slice(&mut dirty, &text, 2502).unwrap();
    assert!(s.start < 2502 && 2502 < s.end && text[..s.start].ends_with(' '), "{s:?}");
    assert_eq!(dirty, [0..s.start, s.end..text.len()]);

    // The nearest part to the caret first; every byte once.
    let mut dirty = vec![0..10, 40..50, 90..100];
    let order: Vec<_> = std::iter::from_fn(|| next_slice(&mut dirty, &text, 45)).collect();
    assert_eq!(order, [40..50, 0..10, 90..100]);

    let mut dirty = vec![0..text.len()];
    let mut covered = 0;
    while let Some(s) = next_slice(&mut dirty, &text, 3000) {
      covered += s.len();
    }

    assert_eq!(covered, text.len());
    // No space: cut inside, at a character's boundary.
    let long = "я".repeat(SLICE);
    assert_eq!(cut(&long, 0, long.len()), SLICE);
  }

  fn checked(list: &[(&str, &[&str])]) -> (Spelling, Arc<Played>) {
    (Spelling::default(), Arc::new(Played::new(list)))
  }

  fn marks(s: &Spelling, text: &str) -> Vec<String> {
    s.shown(usize::MAX, None).iter().map(|&(a, b)| text[a as usize..b as usize].into()).collect()
  }

  /// Marks follow edits before and after them; an edit touching one checks its word again; the
  /// word typed shows its mark once the caret leaves it.
  #[test]
  fn marks_follow_the_edits() {
    let (mut s, c) = checked(&[("teh", &["the"]), ("helo", &["hello"])]);
    let w = Waker::default();
    let up =
      |s: &mut Spelling, text: &str, caret: usize| s.update(Some(c.clone()), text, caret, true, &w);
    up(&mut s, "teh cat and teh dog", 0);
    assert_eq!(marks(&s, "teh cat and teh dog"), ["teh", "teh"]);

    // Typed before both: they move along, unchecked.
    let n = c.checked.lock().unwrap().len();
    up(&mut s, "A teh cat and teh dog", 1);
    assert_eq!(s.shown(99, None), [(2, 5), (14, 17)]);
    assert_eq!(c.checked.lock().unwrap()[n..], ["A teh"]);

    // An edit inside one: its word again; the other stays.
    up(&mut s, "A the cat and teh dog", 5);
    assert_eq!(s.shown(99, None), [(14, 17)]);

    // Typing a word: hidden while the caret is in it, shown once it leaves.
    let text = "A the cat and teh dog helo";
    up(&mut s, text, text.len());
    assert_eq!(s.shown(text.len(), None), [(14, 17)]);
    assert_eq!(s.shown(0, None), [(14, 17), (22, 26)]);
    up(&mut s, text, 0);
    assert_eq!(s.shown(text.len(), None), [(14, 17), (22, 26)], "left, it shows");

    // Nor in a composition.
    assert_eq!(s.shown(0, Some(15..16)), [(22, 26)]);
  }

  /// A check whose slice an edit touched before its answer came is dropped, the slice checked
  /// again; an answer for a slice untouched lands where the slice moved.
  #[test]
  fn an_answer_for_an_edited_slice_is_dropped() {
    let mut c2 = Checking::new(Arc::new(Played::new(&[("teh", &[])])));
    c2.follow("teh one", 0, true);
    // Sent but not answered: the inbox filled by hand later.
    c2.dirty.clear();
    c2.flights.push((1, 0..7));
    c2.seq = 1;
    c2.follow("xteh one", 1, true);
    assert!(c2.flights.is_empty() && c2.dirty == [0..8], "{:?} {:?}", c2.flights, c2.dirty);
    c2.inbox.lock().unwrap().push((1, vec![0..3]));
    c2.take();
    assert!(c2.marks.is_empty(), "dropped");

    // Out for a slice after the edit: it lands moved.
    c2.flights.push((2, 5..8));
    c2.follow("xxteh one", 1, true);
    assert_eq!(c2.flights, [(2, 6..9)]);
    c2.inbox.lock().unwrap().push((2, vec![0..3]));
    c2.take();
    assert_eq!(c2.marks, [6..9]);
  }

  /// A right-click on a mark offers its guesses; one chosen replaces the word; Ignore and Learn
  /// take its marks away.
  #[test]
  fn the_menu_replaces_ignores_and_learns() {
    let (mut s, c) = checked(&[("teh", &["the", "tea"]), ("wrd", &[])]);
    let w = Waker::default();
    let mut ed = Editor::new("teh wrd teh");
    s.update(Some(c.clone()), ed.text(), 0, true, &w);
    assert_eq!(s.open_menu(5), Some(4..7));
    let labels = |s: &Spelling| s.items().iter().map(|i| i.label().to_owned()).collect::<Vec<_>>();
    assert_eq!(labels(&s), ["No Guesses Found", "", "Ignore Spelling", "Learn Spelling", ""]);
    s.queue(EditAction::Ignore);
    s.answer(&mut ed);
    assert_eq!(marks(&s, ed.text()), ["teh", "teh"]);

    assert_eq!(s.open_menu(1), Some(0..3));
    assert_eq!(labels(&s)[..2], ["the", "tea"]);
    s.queue(EditAction::Guess(1));
    s.answer(&mut ed);
    assert_eq!(ed.text(), "tea wrd teh");
    s.update(Some(c.clone()), ed.text(), 3, true, &w);
    assert_eq!(marks(&s, ed.text()), ["teh"]);

    assert_eq!(s.open_menu(9), Some(8..11));
    s.queue(EditAction::Learn);
    s.answer(&mut ed);
    s.update(Some(c.clone()), ed.text(), 3, true, &w);
    assert!(marks(&s, ed.text()).is_empty() && s.items().is_empty());
    assert_eq!(s.open_menu(1), None, "no mark there");
  }
}
