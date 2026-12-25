// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app's strings in the user's language: marked with [t!](crate::t) and [tn!](crate::tn),
//! looked up in the `locales.toml` the app ships, every language side by side, keyed by the text
//! itself in the code's language, as SwiftUI's `Text("…")` keys them.
//!
//! How an app marks its strings and ships the file is in the crate's doc (`lib.rs`).

mod catalog;
mod check;
mod plural;

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{self, Display, Write};
use std::iter;
use std::ops::Deref;
use std::sync::{Mutex, MutexGuard, PoisonError};

use catalog::{Catalog, Langs};
pub use check::check_localizations;
use plural::Rules;

use crate::diag::say;
use crate::platform;

/// The translations an app ships: its `locales.toml`'s text, every language in it,
/// `include_str!("../locales.toml")`; `""` has none.
pub type Localizations = &'static str;

/// nimbo's own translations, for its strings (OK, Cancel, Copy, an icon button's name), each
/// language used with the app's (`make i18n` updates them from the code).
pub(crate) const OWN: Localizations = include_str!("../../locales.toml");

/// Between a key's context and its text, as gettext's `msgctxt` and `msgid` are joined.
pub(crate) const CONTEXT: char = '\u{4}';

/// The language the app's strings show in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Locale {
  /// The first of the user's preferred languages the app's file has, stopping at its source (macOS:
  /// `NSLocale.preferredLanguages`, the app's own from System Settings first; Windows:
  /// `GetUserPreferredUILanguages`; Linux: `LANGUAGE`, `LC_ALL`, `LC_MESSAGES` or `LANG`).
  #[default]
  System,
  /// A language tag the app picked (`ru`, `pt-BR`; the source language's for the keys).
  Tag(&'static str),
}

impl Locale {
  /// The language chosen now: the harness's on this thread ([crate::Harness::set_locale]), else
  /// the app's ([crate::Main::set_locale]).
  pub fn current() -> Self {
    THREAD.with_borrow(|s| s.as_ref().map(|s| s.locale)).unwrap_or_else(|| global().locale)
  }
}

/// A string to translate where it shows, made by [t!](crate::t): its text is the key.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Localized(&'static str);

/// As the text it shows, so a tree of labels reads the same whether a label was marked.
impl fmt::Debug for Localized {
  fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
    fmt::Debug::fmt(self.as_str(), f)
  }
}

impl Localized {
  pub const fn new(key: &'static str) -> Self {
    Self(key)
  }

  /// The text in the code's language, untranslated, without its context.
  pub fn key(self) -> &'static str {
    text_of(self.0)
  }

  /// The translation in the language chosen now, the key without one, kept as long
  /// as the program: where a `&'static str` is wanted (a field's hint); `&t!("…")` is a `&str`
  /// for the statement, as a label takes it.
  pub fn as_str(self) -> &'static str {
    lang().text(self.0)
  }
}

/// [Localized::as_str], so `&t!("Cancel")` passes as a `&str`.
impl Deref for Localized {
  type Target = str;

  fn deref(&self) -> &str {
    self.as_str()
  }
}

impl Display for Localized {
  fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
    f.write_str(self.as_str())
  }
}

/// [t!](crate::t) with arguments: `key` translated, its `{name}`s filled from `args`.
#[doc(hidden)]
pub fn format(key: &'static str, args: &[(&str, &dyn Display)]) -> String {
  fill(lang().text(key), args)
}

/// [tn!](crate::tn): the form for `n` of the source's `forms` translated, `key` the first with its
/// context, its `{name}`s filled from `args`; with another count of forms than the source's, the
/// last for the forms it lacks.
#[doc(hidden)]
pub fn plural(key: &str, forms: &[&str], n: u64, args: &[(&str, &dyn Display)]) -> String {
  let lang = lang();
  let source = forms.get(lang.source.form(n)).or(forms.last()).copied().unwrap_or_default();
  if lang.pseudo.is_some() {
    return fill(&pseudo(source), args);
  }

  let form = lang.app.as_ref().and_then(|c| c.plural(key, n));
  let form = form.or_else(|| lang.own.as_ref()?.plural(key, n));
  fill(form.unwrap_or(source), args)
}

// MARK: State

/// The language chosen, the translations to find it in, and the one in use once a string asked.
struct State {
  locale: Locale,
  file: Localizations,
  lang: Option<&'static Lang>,
}

/// A language as it translates: the app's strings in it and nimbo's own, the pseudo language's
/// made so far, or none (the keys), and the keys' plural rules. Made once a string asks after a
/// language is chosen, kept as long as the program so that its strings are `&'static str`.
struct Lang {
  app: Option<Catalog>,
  own: Option<Catalog>,
  pseudo: Option<Mutex<HashMap<&'static str, &'static str>>>,
  source: Rules,
}

static STATE: Mutex<State> = Mutex::new(State::new(Locale::System, ""));

thread_local! {
  /// The harness's language on its thread, over the process's: tests run side by side.
  static THREAD: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn global() -> MutexGuard<'static, State> {
  STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The language in use on this thread.
fn lang() -> &'static Lang {
  let local = THREAD.with_borrow_mut(|s| s.as_mut().map(State::lang));
  local.unwrap_or_else(|| global().lang())
}

/// The app's language from now on ([crate::Main::set_locale]).
pub(crate) fn set(locale: Locale) {
  let mut s = global();
  if s.locale != locale {
    *s = State::new(locale, s.file);
  }
}

/// The translations of a window's config: the app's from now on, unless it has none.
pub(crate) fn provide(file: Localizations) {
  if !file.is_empty() {
    replace(file);
  }
}

/// The app's translations from now on, none too ([crate::Main::set_localizations]).
pub(crate) fn replace(file: Localizations) {
  let mut s = global();
  if !same(s.file, file) {
    *s = State::new(s.locale, file);
  }
}

/// Whether `file` reads, else where and why not ([crate::Harness::set_locale]).
pub(crate) fn reads(file: Localizations) -> Result<(), String> {
  Catalog::read(file, None).2.map_err(|e| e.to_string())
}

/// The harness's `locale` and `file` on this thread ([crate::Harness::set_locale]).
pub(crate) fn set_thread(locale: Locale, file: Localizations) {
  THREAD.set(Some(State::new(locale, file)));
}

impl State {
  const fn new(locale: Locale, file: Localizations) -> Self {
    Self { locale, file, lang: None }
  }

  /// The language in use, read from the file the first time this language is chosen with this
  /// file: the languages made are kept, so that tests and a language picker read each one once.
  fn lang(&mut self) -> &'static Lang {
    static MADE: Mutex<Vec<(Locale, Localizations, &'static Lang)>> = Mutex::new(Vec::new());
    let (locale, file) = (self.locale, self.file);
    self.lang.get_or_insert_with(|| {
      let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
      if let Some(m) = made.iter().find(|m| m.0 == locale && same(m.1, file)) {
        return m.2;
      }

      let lang: &'static Lang = Box::leak(Box::new(Lang::find(locale, file)));
      made.push((locale, file, lang));
      lang
    })
  }
}

/// The same translations: the same text, one the program holds once.
fn same(a: Localizations, b: Localizations) -> bool {
  std::ptr::eq(a, b)
}

impl Lang {
  /// The first of the languages `locale` wants that `file` has, with nimbo's own strings in it;
  /// the keys' language ends the search.
  fn find(locale: Locale, file: Localizations) -> Self {
    let wanted = match locale {
      Locale::System => platform::languages(),
      Locale::Tag(tag) => vec![tag.to_owned()],
    };

    Self::first(wanted.iter().map(String::as_str), file)
  }

  /// The first of `wanted` that `file` has, else the keys' language ([Lang::find]).
  fn first<'a>(wanted: impl IntoIterator<Item = &'a str>, file: Localizations) -> Self {
    let (langs, own) = (read(file, None).0, read(OWN, None).0.tables);
    let mut lang = Self { app: None, own: None, pseudo: None, source: Rules::of(langs.source) };
    let has = |want| tag_of(&langs.tables, want).or_else(|| tag_of(&[langs.source], want));
    let mut found = langs.source;
    for want in wanted {
      if want == "pseudo" {
        lang.pseudo = Some(Mutex::default());
        return lang;
      }

      if has(want).is_some() {
        found = want;
        break;
      }
    }

    lang.app = tag_of(&langs.tables, found).map(|tag| read(file, Some(tag)).1);
    lang.own = tag_of(&own, found).map(|tag| read(OWN, Some(tag)).1);
    lang
  }

  /// `key` in this language: the app's, else nimbo's translation, else the key.
  fn text(&'static self, key: &'static str) -> &'static str {
    if let Some(made) = &self.pseudo {
      let mut made = made.lock().unwrap_or_else(PoisonError::into_inner);
      return made.entry(key).or_insert_with(|| pseudo(text_of(key)).leak());
    }

    let found = self.app.as_ref().and_then(|c| c.get(key));
    found.or_else(|| self.own.as_ref()?.get(key)).unwrap_or(text_of(key))
  }
}

/// `file`'s languages and its strings in `lang`; a file that doesn't read is logged once
/// and has none but its `source`, its strings the keys.
fn read<'a>(file: &'a str, lang: Option<&str>) -> (Langs<'a>, Catalog) {
  let (langs, cat, read) = Catalog::read(file, lang);
  if let (Err(e), None) = (read, lang) {
    say!(Warn, "locales.toml, {e}");
  }

  (langs, cat)
}

/// `key`'s text, after its context if it has one.
pub(crate) fn text_of(key: &str) -> &str {
  key.split_once(CONTEXT).map_or(key, |(_, text)| text)
}

/// The language of `langs` for `want`, else for a shorter tag (`zh-Hant-TW`, `zh-Hant`, `zh`); a
/// language alone also takes the first longer one of it, as Apple's bundles match `zh` to
/// `zh-Hans` and `pt` to `pt-BR`.
fn tag_of<'a>(langs: &[&'a str], want: &str) -> Option<&'a str> {
  let mut tag = want;
  loop {
    if let Some(&found) = langs.iter().find(|l| l.eq_ignore_ascii_case(tag)) {
      return Some(found);
    }

    let Some((shorter, _)) = tag.rsplit_once('-') else { break };
    tag = shorter;
  }

  // A script or a region never takes another's: `zh-Hant-TW` leaves `zh-Hans` for the next
  // language the user wants, as macOS does.
  if want.contains('-') {
    return None;
  }

  let longer =
    |l: &&&str| l.split_once('-').is_some_and(|(lang, _)| lang.eq_ignore_ascii_case(tag));
  langs.iter().find(longer).copied()
}

/// The languages of `file` (`OWN`'s in the tests of other modules).
#[cfg(test)]
pub(crate) fn languages(file: Localizations) -> Vec<&'static str> {
  read(file, None).0.tables
}

// MARK: Text

/// `s` with each `{name}` of `args` filled, `{{` and `}}` as braces; other braces kept.
fn fill(s: &str, args: &[(&str, &dyn Display)]) -> String {
  let mut out = String::with_capacity(s.len());
  let mut rest = s;
  while let Some(i) = rest.find(['{', '}']) {
    out += &rest[..i];
    rest = &rest[i..];
    if rest.starts_with("{{") || rest.starts_with("}}") {
      out += &rest[..1];
      rest = &rest[2..];
      continue;
    }

    let arg = rest.strip_prefix('{').and_then(|r| r.split_once('}'));
    let arg = arg.and_then(|(name, tail)| Some((args.iter().find(|a| a.0 == name)?.1, tail)));
    match arg {
      Some((v, tail)) => {
        let _ = write!(out, "{v}");
        rest = tail;
      }
      None => {
        out += &rest[..1];
        rest = &rest[1..];
      }
    }
  }

  out + rest
}

/// The pseudo language's `a` to `z` and `A` to `Z`.
const LOWER: &str = "åƀçđéƒĝĥîĵķĺɱñöþǫŕšţûṽŵẋýž";
const UPPER: &str = "ÅƁÇĐÉƑĜĤÎĴҜĹṀÑÖÞǪŔŠŢÛṼŴẊÝŽ";

/// `s` in the pseudo language: its letters accented, in brackets and about 35% longer with
/// tildes, its `{placeholders}` kept: `[Ҝééþ ţĥé ĥîšţöŕý ~~~]`.
fn pseudo(s: &str) -> String {
  let mut out = String::from("[");
  let mut inside = false;
  for c in s.chars() {
    inside |= c == '{';
    let accented = match c {
      'a'..='z' if !inside => LOWER.chars().nth(c as usize - 'a' as usize),
      'A'..='Z' if !inside => UPPER.chars().nth(c as usize - 'A' as usize),
      _ => None,
    };

    out.push(accented.unwrap_or(c));
    inside &= c != '}';
  }

  // The brackets and the space are 3 of the added third.
  let tildes = (s.chars().count() * 35).div_ceil(100).saturating_sub(3).max(1);
  out.push(' ');
  out.extend(iter::repeat_n('~', tildes));
  out + "]"
}

// MARK: Macros

/// A string of the app's to translate (the crate's doc has how): `t!("Keep the history")` is a
/// [Localized], translated where it shows; with arguments, `t!("{name} is {size}", name, size =
/// f.size)` is a `String` translated now, each `{name}` filled by its `Display`, a `{name}` without
/// its argument or an argument without its `{name}` an error at compile time. A string that means
/// another thing elsewhere takes a context first: `t!(context = "short month", "May")`.
#[macro_export]
macro_rules! t {
  (context = $context:literal, $key:literal $(,)?) => {
    $crate::Localized::new(::core::concat!($context, "\u{4}", $key))
  };
  (context = $context:literal, $key:literal, $($args:tt)+) => {{
    const { $crate::__private::check_args(&[$key], &$crate::__t_names!([] $($args)+), false) };
    let key = ::core::concat!($context, "\u{4}", $key);
    $crate::__private::format(key, &$crate::__t_args!([] $($args)+))
  }};
  ($key:literal $(,)?) => {
    $crate::Localized::new($key)
  };
  ($key:literal, $($args:tt)+) => {{
    const { $crate::__private::check_args(&[$key], &$crate::__t_names!([] $($args)+), false) };
    $crate::__private::format($key, &$crate::__t_args!([] $($args)+))
  }};
}

/// A string with a count, translated now ([t!](crate::t)): `tn!("{n} file", "{n} files", count)`,
/// the code language's forms in its CLDR categories' order, the first the key, then the count, an
/// integer, `{n}`; more arguments and a context as [t!](crate::t) takes them.
#[macro_export]
macro_rules! tn {
  (context = $context:literal, $($t:tt)+) => {
    $crate::__tn!([$context] [] $($t)+)
  };
  ($($t:tt)+) => {
    $crate::__tn!([] [] $($t)+)
  };
}

/// [tn!](crate::tn)'s context, its forms, its leading literals, and its count, the expression
/// after them, or their last when only the end or `name = value`s follow it.
#[doc(hidden)]
#[macro_export]
macro_rules! __tn {
  (@ [$($context:literal)?] [$first:literal, $($form:literal,)*] $n:expr, $($args:tt)*) => {{
    const FORMS: &[&str] = &[$first, $($form),*];
    const { $crate::__private::check_args(FORMS, &$crate::__t_names!([] $($args)*), true) };
    let n = $n;
    let args = $crate::__t_args!([("n", &n as &dyn ::core::fmt::Display),] $($args)*);
    let key = ::core::concat!($($context, "\u{4}",)? $first);
    $crate::__private::plural(key, FORMS, $crate::__private::count(n), &args)
  }};
  ([$($c:literal)?] [$($form:literal,)*] $n:literal $(,)?) => {
    $crate::__tn!(@ [$($c)?] [$($form,)*] $n,)
  };
  ([$($c:literal)?] [$($form:literal,)*] $n:literal, $name:ident = $($args:tt)*) => {
    $crate::__tn!(@ [$($c)?] [$($form,)*] $n, $name = $($args)*)
  };
  ([$($c:literal)?] [$($form:literal,)*] $next:literal, $($rest:tt)+) => {
    $crate::__tn!([$($c)?] [$($form,)* $next,] $($rest)+)
  };
  ([$($c:literal)?] [$($form:literal,)*] $n:expr $(, $($args:tt)*)?) => {
    $crate::__tn!(@ [$($c)?] [$($form,)*] $n, $($($args)*)?)
  };
}

/// The names of [t!](crate::t)'s and [tn!](crate::tn)'s arguments, for [check_args].
#[doc(hidden)]
#[macro_export]
macro_rules! __t_names {
  ([$($out:tt)*] $(,)?) => {
    [$($out)*]
  };
  ([$($out:tt)*] $name:ident = $v:expr $(, $($rest:tt)*)?) => {
    $crate::__t_names!([$($out)* ::core::stringify!($name),] $($($rest)*)?)
  };
  ([$($out:tt)*] $name:ident $(, $($rest:tt)*)?) => {
    $crate::__t_names!([$($out)* ::core::stringify!($name),] $($($rest)*)?)
  };
}

/// [tn!](crate::tn)'s count as the choice of a form: an integer, by its absolute value.
#[doc(hidden)]
pub fn count(n: impl TryInto<i128>) -> u64 {
  let n: Option<i128> = n.try_into().ok();
  n.map_or(u64::MAX, |n| u64::try_from(n.unsigned_abs()).unwrap_or(u64::MAX))
}

/// Fails the build when a `{name}` of `forms` has no argument of `names` (`n` has, `counted`), or
/// an argument no `{name}`: [t!](crate::t) and [tn!](crate::tn) call it in a `const` block.
#[doc(hidden)]
pub const fn check_args(forms: &[&str], names: &[&str], counted: bool) {
  let mut f = 0;
  while f < forms.len() {
    let s = forms[f].as_bytes();
    let mut at = 0;
    while let Some((a, b)) = placeholder(s, at) {
      let mut found = counted && is(s, a, b, b"n");
      let mut j = 0;
      while j < names.len() {
        found |= is(s, a, b, names[j].as_bytes());
        j += 1;
      }

      assert!(found, "a {{name}} of t! or tn! has no argument");
      at = b + 1;
    }

    f += 1;
  }

  let mut j = 0;
  while j < names.len() {
    assert!(named(forms, names[j].as_bytes()), "an argument of t! or tn! has no {{name}}");
    j += 1;
  }
}

/// The next `{name}` of `s` from byte `at`: where the name starts and ends; `{{` and `}}` are
/// braces.
const fn placeholder(s: &[u8], mut at: usize) -> Option<(usize, usize)> {
  while at < s.len() {
    if (s[at] == b'{' || s[at] == b'}') && at + 1 < s.len() && s[at + 1] == s[at] {
      at += 2;
      continue;
    }

    if s[at] == b'{' {
      let mut end = at + 1;
      while end < s.len() && s[end] != b'}' {
        end += 1;
      }

      return if end < s.len() { Some((at + 1, end)) } else { None };
    }

    at += 1;
  }

  None
}

/// Whether `s[a..b]` is `name`.
const fn is(s: &[u8], a: usize, b: usize, name: &[u8]) -> bool {
  if b - a != name.len() {
    return false;
  }

  let mut i = 0;
  while i < name.len() && s[a + i] == name[i] {
    i += 1;
  }

  i == name.len()
}

/// Whether one of `forms` has the `{name}`.
const fn named(forms: &[&str], name: &[u8]) -> bool {
  let mut f = 0;
  while f < forms.len() {
    let (s, mut at) = (forms[f].as_bytes(), 0);
    while let Some((a, b)) = placeholder(s, at) {
      if is(s, a, b, name) {
        return true;
      }

      at = b + 1;
    }

    f += 1;
  }

  false
}

/// The arguments of [t!](crate::t) and [tn!](crate::tn) as `(name, &dyn Display)` pairs:
/// `name` alone or `name = expr`.
#[doc(hidden)]
#[macro_export]
macro_rules! __t_args {
  ([$($out:tt)*] $(,)?) => {
    [$($out)*]
  };
  ([$($out:tt)*] $name:ident = $v:expr $(, $($rest:tt)*)?) => {
    $crate::__t_args!(
      [$($out)* (::core::stringify!($name), &$v as &dyn ::core::fmt::Display),] $($($rest)*)?
    )
  };
  ([$($out:tt)*] $name:ident $(, $($rest:tt)*)?) => {
    $crate::__t_args!(
      [$($out)* (::core::stringify!($name), &$name as &dyn ::core::fmt::Display),] $($($rest)*)?
    )
  };
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::{App, Harness, Id, Size, Ui};

  const FILE: Localizations = r#"
source = "en"

["Keep the history"]
de = "Verlauf"
ru = "Хранить историю"

["{chosen} is not on disk: {fallback} transcribes instead."]
ru = "{chosen} нет на диске: вместо него распознаёт {fallback}."

["May"]
ru = "май"

["May"."short month"]
ru = "мая"

["{n} dictation"]
en = { one = "{n} dictation", other = "{n} dictations" }
ru = { one = "{n} диктовка", few = "{n} диктовки", many = "{n} диктовок" }

["{n} left"]
ru = { one = "остался {n}", few = "осталось {n}", other = "осталось {n}" }

["{n} hour"]
ru = { one = "{n} час", few = "{n} часа" }
"#;
  const KEEP: Localized = t!("Keep the history");

  #[test]
  fn translates_on_this_thread() {
    set_thread(Locale::Tag("ru"), FILE);
    assert_eq!(Locale::current(), Locale::Tag("ru"));
    assert_eq!(KEEP.to_string(), "Хранить историю");
    assert_eq!(format!("{KEEP}!"), "Хранить историю!");

    let (chosen, model) = ("parakeet", ("whisper",));
    let s =
      t!("{chosen} is not on disk: {fallback} transcribes instead.", chosen, fallback = model.0);
    assert_eq!(s, "parakeet нет на диске: вместо него распознаёт whisper.");
    let forms = [1, 2, 5, 11, 21, 111].map(|n| tn!("{n} dictation", "{n} dictations", n));
    assert_eq!(tn!("{n} dictation", "{n} dictations", 3), "3 диктовки");
    let want =
      ["1 диктовка", "2 диктовки", "5 диктовок", "11 диктовок", "21 диктовка", "111 диктовок"];
    assert_eq!(forms, want);

    // A negative count takes its form by its absolute value.
    assert_eq!(tn!("{n} dictation", "{n} dictations", -21), "-21 диктовка");
    assert_eq!(tn!("{n} dictation", "{n} dictations", i64::MIN), "-9223372036854775808 диктовок");
    // A missing form is the other one, and with no other the string is the code's.
    assert_eq!([1, 5].map(|n| tn!("{n} left", "{n} left", n)), ["остался 1", "осталось 5"]);
    assert_eq!([1, 5].map(|n| tn!("{n} hour", "{n} hours", n)), ["1 hour", "5 hours"]);
    assert_eq!([t!("May"), t!(context = "short month", "May")].map(|s| s.as_str()), ["май", "мая"]);
    assert_eq!(t!(context = "short month", "May").key(), "May");

    assert_eq!(t!("Not in the catalog").to_string(), "Not in the catalog");
    let s: &str = &KEEP;
    assert_eq!((s, KEEP.as_str()), ("Хранить историю", "Хранить историю"));
    assert_eq!(format!("{KEEP:?}"), "\"Хранить историю\"");
  }

  /// nimbo's own strings, in the language the app's file gives.
  #[test]
  fn own_strings_follow_the_app() {
    set_thread(Locale::Tag("ru-RU"), FILE);
    assert_eq!([t!("Cancel"), t!("Copy")].map(Localized::as_str), ["Отменить", "Скопировать"]);
    let de = "[\"Keep the history\"]\nde = \"Verlauf\"\n";
    set_thread(Locale::Tag("ru"), de);
    assert_eq!(t!("Cancel").as_str(), "Cancel");
    set_thread(Locale::Tag("de-AT"), de);
    assert_eq!(t!("Cancel").as_str(), "Abbrechen");
    set_thread(Locale::Tag("zh-Hans-CN"), "[\"Copy\"]\nzh-Hans = \"\"");
    assert_eq!(t!("Copy").as_str(), "拷贝");
    assert_eq!(languages(OWN).len(), 12);
  }

  /// A language alone takes its first longer one, as Apple's (`zh` `zh-Hans`, `PT` `pt-BR`); a
  /// tag with a script or a region doesn't take another's: `zh-Hant-TW` passes `zh-Hans` by for
  /// the next language the user wants.
  #[test]
  fn a_language_alone_takes_a_longer_one() {
    let file = "[\"a\"]\nzh-Hans = \"a\"\nja = \"a\"\npt-BR = \"a\"\n";
    let cases: [(&[&str], &str); 4] = [
      (&["zh-Hant-TW", "ja"], "キャンセル"),
      (&["zh"], "取消"),
      (&["PT"], "Cancelar"),
      (&["pt-PT", "zh-Hans-CN"], "取消"),
    ];
    for (wanted, cancel) in cases {
      let lang: &'static Lang = Box::leak(Box::new(Lang::first(wanted.iter().copied(), file)));
      assert_eq!(lang.text("Cancel"), cancel, "{wanted:?}");
    }
  }

  /// The tag, then shorter ones, then the key.
  #[test]
  fn falls_back_to_the_language_then_english() {
    for (tag, want) in [("ru-RU", "Хранить историю"), ("DE", "Verlauf"), ("fr", "Keep the history")]
    {
      set_thread(Locale::Tag(tag), FILE);
      assert_eq!(KEEP.to_string(), want, "{tag}");
    }

    // A string the file has in other languages only.
    set_thread(Locale::Tag("de"), FILE);
    assert_eq!(
      t!("{chosen} is not on disk: {fallback} transcribes instead.", chosen = 1, fallback = 2),
      "1 is not on disk: 2 transcribes instead."
    );
    assert_eq!(tn!("{n} dictation", "{n} dictations", 2), "2 dictations");

    set_thread(Locale::Tag("ru"), "");
    assert_eq!(KEEP.to_string(), "Keep the history");
    assert_eq!(tn!("{n} dictation", "{n} dictations", 1usize), "1 dictation");
    assert_eq!(tn!("{n} dictation", "{n} dictations", 0), "0 dictations");
    // A file that doesn't read shows the keys.
    set_thread(Locale::Tag("ru"), "[\"Keep the history\"]\nru = 0\n");
    assert_eq!(KEEP.to_string(), "Keep the history");
  }

  /// Keys in another language: its plural rules pick their forms, and it ends the search, nimbo's
  /// own strings in it.
  #[test]
  fn keys_in_another_language() {
    let file =
      "source = \"ru\"\n\n[\"{n} файл\"]\nde = { one = \"{n} Datei\", other = \"{n} Dateien\" }\n";
    let files = |n: u64| tn!("{n} файл", "{n} файла", "{n} файлов", n);
    set_thread(Locale::Tag("ru"), file);
    assert_eq!([1, 2, 5, 21].map(files), ["1 файл", "2 файла", "5 файлов", "21 файл"]);
    assert_eq!(t!("Cancel").as_str(), "Отменить");
    set_thread(Locale::Tag("de"), file);
    assert_eq!([1, 2].map(files), ["1 Datei", "2 Dateien"]);
    for wanted in [["ru-RU", "de"], ["fr", "ja"]] {
      let lang: &'static Lang = Box::leak(Box::new(Lang::first(wanted, file)));
      assert_eq!((lang.app.is_none(), lang.text("Cancel")), (true, "Отменить"), "{wanted:?}");
    }

    assert_eq!(tn!("{n} 个文件", 1), "1 个文件");
  }

  #[test]
  fn fills_placeholders() {
    let (a, b) = (1, "two");
    let args: [(&str, &dyn Display); 2] = [("a", &a), ("b", &b)];
    assert_eq!(fill("{b} {a}{a}", &args), "two 11");
    assert_eq!(fill("{{a}} }} {{", &args), "{a} } {");
    assert_eq!(fill("{c} {a", &args), "{c} {a");
    assert_eq!(t!("{x} of {y}", x = 1 + 1, y = "z"), "2 of z");
    assert_eq!(tn!("{n} of {y}", "{n} of {y}s", 3u8, y = "z"), "3 of zs");
  }

  /// The macros' check of the placeholders, which runs as they compile.
  #[test]
  fn checks_the_arguments() {
    check_args(&["{a} {{b}} {a}"], &["a"], false);
    check_args(&["One file", "{n} files {x}"], &["x"], true);
    check_args(&["{{n}}"], &[], false);
    let wrong = |forms: &'static [&'static str], names: &'static [&'static str]| {
      let e = std::panic::catch_unwind(|| check_args(forms, names, false)).unwrap_err();
      e.downcast_ref::<&str>().map(|s| s.to_string()).or(e.downcast_ref::<String>().cloned())
    };

    let no_arg = "a {name} of t! or tn! has no argument";
    assert_eq!(wrong(&["{a} {b}"], &["a"]).as_deref(), Some(no_arg));
    assert_eq!(wrong(&["{n} file"], &[]).as_deref(), Some(no_arg));
    assert_eq!(
      wrong(&["{a}"], &["a", "b"]).as_deref(),
      Some("an argument of t! or tn! has no {name}")
    );
  }

  #[test]
  fn pseudo_is_longer_and_keeps_placeholders() {
    assert_eq!(pseudo("Keep the history"), "[Ҝééþ ţĥé ĥîšţöŕý ~~~]");
    assert_eq!(pseudo("Hi {name}"), "[Ĥî {name} ~]");
    assert_eq!([LOWER, UPPER].map(|s| s.chars().count()), [26, 26]);
    set_thread(Locale::Tag("pseudo"), FILE);
    assert_eq!(t!("{n} left", n = 3), "[3 ĺéƒţ ~]");
  }

  /// What the system prefers, as tags: printed for a look on each OS.
  #[test]
  fn system_languages_are_tags() {
    let langs = platform::languages();
    println!("system languages: {langs:?}");
    assert!(langs.iter().all(|l| !l.is_empty() && !l.contains(['_', '.', '@'])), "{langs:?}");
  }

  struct Shows;

  impl App for Shows {
    fn view(&mut self, ui: &mut Ui) {
      let t = ui.theme();
      ui.id("keep").text(KEEP, t.label());
    }
  }

  /// A window shows the file's string in its language, the key without one, and the
  /// next language set redraws it.
  #[test]
  fn a_window_shows_its_language() {
    let mut h = Harness::new(Shows, Size::new(200.0, 60.0), 1.0);
    h.set_locale(Locale::Tag("ru"), FILE);
    h.frame();
    assert_eq!(h.text(Id::of("keep")), Some("Хранить историю"));
    h.set_locale(Locale::Tag("ru"), "");
    assert!(h.frame());
    assert_eq!(h.text(Id::of("keep")), Some("Keep the history"));
  }

  /// A test catches a file that doesn't read, which an app shows as its keys.
  #[test]
  #[should_panic(
    expected = "locales.toml, line 2: a value is a \"string\" or a { plural = \"form\" }"
  )]
  fn a_harness_panics_on_a_file_that_doesn_t_read() {
    let mut h = Harness::new(Shows, Size::new(200.0, 60.0), 1.0);
    h.set_locale(Locale::Tag("ru"), "[\"Keep the history\"]\nru = 0\n");
  }
}
