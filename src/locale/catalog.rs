// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! One language's strings read from a `locales.toml`, where every language is side by side: the
//! keys' language, `source`, then a `["…"]` table per key (`["…"."context"]` with a context) with
//! a string per language, or a one-line inline table of its plural forms by CLDR category. Only the
//! TOML [crate::check_localizations] writes is read: comments, `source`, those tables, bare keys,
//! basic strings and inline tables of them.

use std::collections::HashMap;
use std::fmt::{self, Display};

use super::CONTEXT;
use super::plural::{Category, Rules};

/// The translations of one language: the forms of each string by its key (one form, or one per
/// plural form of the language), and the language's plural rules, which pick a form for a count.
#[derive(Debug, Default)]
pub(crate) struct Catalog {
  msgs: HashMap<String, Vec<String>>,
  rules: Option<Rules>,
}

/// A file's languages: its keys' (`source`, English without it) and those of its tables but the
/// source's, in the order they first come.
#[derive(Debug, PartialEq)]
pub(crate) struct Langs<'a> {
  pub source: &'a str,
  pub tables: Vec<&'a str>,
}

/// A language's value in a table: its string, or its plural forms by category name.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
  Text(String),
  Forms(Vec<(String, String)>),
}

/// Why a `locales.toml` doesn't read, and on which line.
#[derive(Debug, PartialEq)]
pub(crate) struct Error {
  line: usize,
  what: &'static str,
}

impl Display for Error {
  fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
    write!(f, "line {}: {}", self.line, self.what)
  }
}

/// Reads `file`: its languages, and to `each` each table's key (`context`, [CONTEXT] and the
/// text, with a context) with no row, then with each of its rows whose language `keep` takes. The
/// languages read before a line that doesn't read come with its error.
pub(crate) fn parse<'a>(
  file: &'a str,
  keep: impl Fn(&str) -> bool,
  mut each: impl FnMut(&str, Option<(&'a str, Value)>),
) -> (Langs<'a>, Result<(), Error>) {
  let mut r = Reader { s: file, at: 0, line: 1 };
  let mut langs = Langs { source: "en", tables: Vec::new() };
  let read = r.lines(&mut langs, keep, &mut each);
  (langs, read)
}

impl Catalog {
  /// `file`'s languages and the strings of `lang` in it (none for `None`), and whether it reads:
  /// a file that doesn't has no strings and only its `source`. An empty translation is none, and
  /// so are plural forms the language's take no `other` for.
  pub fn read<'a>(file: &'a str, lang: Option<&str>) -> (Langs<'a>, Self, Result<(), Error>) {
    let rules = lang.map(Rules::of);
    let mut cat = Self { msgs: HashMap::new(), rules };
    let (mut langs, read) = parse(
      file,
      |tag| lang == Some(tag),
      |key, row| {
        let Some((_, value)) = row else { return };
        let forms = match value {
          Value::Text(s) => Some(vec![s]),
          Value::Forms(f) => rules.and_then(|r| resolve(r, &f)),
        };

        if let Some(forms) = forms.filter(|f| !f.iter().any(String::is_empty)) {
          cat.msgs.insert(key.to_owned(), forms);
        }
      },
    );

    if read.is_err() {
      (cat.msgs, langs.tables) = (HashMap::new(), Vec::new());
    }

    (langs, cat, read)
  }

  /// The strings translated.
  #[cfg(test)]
  pub fn len(&self) -> usize {
    self.msgs.len()
  }

  /// The translation of `key`; `None` when there is none.
  pub fn get(&self, key: &str) -> Option<&str> {
    self.msgs.get(key)?.first().map(String::as_str)
  }

  /// The form of plural string `key` for `n`, by the language's rules; `None` when there is no
  /// translation with the language's forms.
  pub fn plural(&self, key: &str, n: u64) -> Option<&str> {
    let (forms, rules) = (self.msgs.get(key)?, self.rules?);
    (forms.len() == rules.forms.len()).then(|| forms[rules.form(n)].as_str())
  }
}

/// `forms` in the order of `rules`' categories, a missing one as `other`; `None` when that has
/// none either.
fn resolve(rules: Rules, forms: &[(String, String)]) -> Option<Vec<String>> {
  let find = |c: Category| forms.iter().find(|f| f.0 == c.name()).map(|f| f.1.clone());
  rules.forms.iter().map(|&c| find(c).or_else(|| find(Category::Other))).collect()
}

/// The text read so far: `at` a byte of it, on `line`.
struct Reader<'a> {
  s: &'a str,
  at: usize,
  line: usize,
}

impl<'a> Reader<'a> {
  fn err<T>(&self, what: &'static str) -> Result<T, Error> {
    Err(Error { line: self.line, what })
  }

  fn peek(&self) -> Option<u8> {
    self.s.as_bytes().get(self.at).copied()
  }

  /// Takes `c` if it is next.
  fn eat(&mut self, c: u8) -> bool {
    let next = self.peek() == Some(c);
    self.at += next as usize;
    next
  }

  /// Spaces and tabs.
  fn blank(&mut self) {
    while matches!(self.peek(), Some(b' ' | b'\t')) {
      self.at += 1;
    }
  }

  /// The end of a line: blanks, a comment, then a line break or the end of the file.
  fn end(&mut self) -> Result<(), Error> {
    self.blank();
    if self.peek() == Some(b'#') {
      self.at = self.s[self.at..].find('\n').map_or(self.s.len(), |i| self.at + i);
    } else {
      self.eat(b'\r');
    }

    match self.peek() {
      None => Ok(()),
      Some(b'\n') => {
        (self.at, self.line) = (self.at + 1, self.line + 1);
        Ok(())
      }
      _ => self.err("more on the line after its value"),
    }
  }

  /// Blank lines and comments, as between the lines.
  fn space(&mut self) -> Result<(), Error> {
    loop {
      self.blank();
      match self.peek() {
        Some(b'#' | b'\r' | b'\n') => self.end()?,
        _ => return Ok(()),
      }
    }
  }

  /// The file's lines, `langs` as they come and the kept values to `each`.
  fn lines(
    &mut self,
    langs: &mut Langs<'a>,
    keep: impl Fn(&str) -> bool,
    each: &mut impl FnMut(&str, Option<(&'a str, Value)>),
  ) -> Result<(), Error> {
    let (mut table, mut key) = (false, String::new());
    self.space()?;
    while self.peek().is_some() {
      if self.eat(b'[') {
        key = self.header()?;
        table = true;
        each(&key, None);
      } else {
        let tag = self.word();
        if tag.is_empty() {
          return self.err("a line is a [table], a language = its value, or a # comment");
        }

        self.blank();
        if !self.eat(b'=') {
          return self.err("a language's value comes after =");
        }

        self.blank();
        if !table {
          let start = self.at;
          if tag != "source" || self.value(false)?.is_some() || self.s[start..].starts_with('{') {
            return self.err("before the tables is only source = \"its language\"");
          }

          langs.source = &self.s[start + 1..self.at - 1];
        } else {
          if tag != langs.source && !langs.tables.contains(&tag) {
            langs.tables.push(tag);
          }

          if let Some(value) = self.value(keep(tag))? {
            each(&key, Some((tag, value)));
          }
        }
      }

      self.end()?;
      self.space()?;
    }

    Ok(())
  }

  /// A table's name after its `[`: its quoted key, then `.` and its context's, as one key.
  fn header(&mut self) -> Result<String, Error> {
    let mut key = String::new();
    self.blank();
    if self.peek() != Some(b'"') {
      return self.err("a table's name is a [\"quoted key\"]");
    }

    self.string(Some(&mut key))?;
    self.blank();
    if self.eat(b'.') {
      let mut context = String::new();
      self.blank();
      self.string(Some(&mut context))?;
      key = format!("{context}{CONTEXT}{key}");
      self.blank();
    }

    if !self.eat(b']') {
      return self.err("a table's name ends with ]");
    }

    Ok(key)
  }

  /// A bare key: a language's tag (`pt-BR`), a plural category, or `source`.
  fn word(&mut self) -> &'a str {
    let start = self.at;
    while matches!(self.peek(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-')) {
      self.at += 1;
    }

    &self.s[start..self.at]
  }

  /// A string, or an inline table of plural forms on its line, read when `keep`.
  fn value(&mut self, keep: bool) -> Result<Option<Value>, Error> {
    let mut s = String::new();
    if !self.eat(b'{') {
      self.string(keep.then_some(&mut s))?;
      return Ok(keep.then_some(Value::Text(s)));
    }

    let mut forms = Vec::new();
    loop {
      self.blank();
      let name = self.word();
      self.blank();
      if name.is_empty() || !self.eat(b'=') {
        return self.err("a plural form is its category = its \"string\"");
      }

      self.blank();
      self.string(keep.then_some(&mut s))?;
      if keep {
        forms.push((name.to_owned(), std::mem::take(&mut s)));
      }

      self.blank();
      if self.eat(b'}') {
        return Ok(keep.then_some(Value::Forms(forms)));
      }

      if !self.eat(b',') {
        return self.err("a plural's forms go apart by , and end with } on its line");
      }
    }
  }

  /// A basic string, its escapes undone into `out` when given.
  fn string(&mut self, mut out: Option<&mut String>) -> Result<(), Error> {
    if !self.eat(b'"') {
      return self.err("a value is a \"string\" or a { plural = \"form\" }");
    }

    loop {
      let rest = &self.s[self.at..];
      let plain = rest.find(|c| matches!(c, '"' | '\\' | '\0'..='\x08' | '\n'..='\x1f' | '\x7f'));
      let plain = plain.unwrap_or(rest.len());
      if let Some(out) = out.as_deref_mut() {
        out.push_str(&rest[..plain]);
      }

      self.at += plain;
      let c = match self.peek() {
        Some(b'"') => {
          self.at += 1;
          return Ok(());
        }
        Some(b'\\') => self.escape()?,
        None | Some(b'\n') => return self.err("a string with no closing \" on its line"),
        Some(b'\r') if self.s[self.at..].starts_with("\r\n") => {
          return self.err("a string with no closing \" on its line");
        }
        _ => return self.err("a control character in a string, not as its escape"),
      };

      if let Some(out) = out.as_deref_mut() {
        out.push(c);
      }
    }
  }

  /// The character of the escape at `\`: TOML's `\b \t \n \f \r \" \\ \uXXXX \UXXXXXXXX`.
  fn escape(&mut self) -> Result<char, Error> {
    let e = self.s.as_bytes().get(self.at + 1).copied();
    self.at += 2;
    let digits = match e {
      Some(b'u') => 4,
      Some(b'U') => 8,
      Some(b'b') => return Ok('\u{8}'),
      Some(b't') => return Ok('\t'),
      Some(b'n') => return Ok('\n'),
      Some(b'f') => return Ok('\u{c}'),
      Some(b'r') => return Ok('\r'),
      Some(b'"') => return Ok('"'),
      Some(b'\\') => return Ok('\\'),
      _ => return self.err("an escape TOML has not"),
    };

    let hex =
      self.s.get(self.at..self.at + digits).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
    let c = hex.and_then(|h| char::from_u32(u32::from_str_radix(h, 16).ok()?));
    self.at += digits;
    c.map_or_else(|| self.err("a \\u escape of no character"), Ok)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const FILE: &str = r#"# A header.

source = "en"   # English
# A comment.

# Translators: a comment.
["Keep the history"]
de = "Verlauf behalten"
ru = "Хранить историю"

["May"]
ru = "май"

["May"."short month"]
ru = "мая"

["Two \"lines\""]
ru	=	"Две\n\"строки\" \\ \t\u00e9\U0001F600 \b\f\r"

["{n} file"]
en = { one = "{n} file", other = "{n} files" }
de = { one = "{n} Datei", other = "{n} Dateien" }
ja = "{n} 個のファイル"
pt-BR = {one="{n} arquivo",other = "{n} arquivos"}
ru = { one = "{n} файл", few = "{n} файла", many = "{n} файлов" }

["Only in German"]
de = "Nur auf Deutsch"

["Empty"]

["Blank"]
ru = ""

["{n} blank"]
ru = { one = "{n} пустой", few = "", many = "{n} пустых" }

["{n} short"]
ru = { one = "{n} короткий", few = "{n} коротких" }

["{n} other"]
de = { other = "{n} andere" }
"#;

  fn read<'a>(file: &'a str, lang: Option<&str>) -> (Langs<'a>, Catalog) {
    let (langs, cat, read) = Catalog::read(file, lang);
    read.expect("reads");
    (langs, cat)
  }

  #[test]
  fn reads_a_language() {
    let (langs, ru) = read(FILE, Some("ru"));
    assert_eq!(langs, Langs { source: "en", tables: vec!["de", "ru", "ja", "pt-BR"] });
    assert_eq!(ru.get("Keep the history"), Some("Хранить историю"));
    assert_eq!([ru.get("May"), ru.get("short month\u{4}May")], [Some("май"), Some("мая")]);
    assert_eq!(ru.get("Two \"lines\""), Some("Две\n\"строки\" \\ \té😀 \u{8}\u{c}\r"));
    let forms = [1, 3, 5, 21, 0].map(|n| ru.plural("{n} file", n));
    assert_eq!(forms, ["{n} файл", "{n} файла", "{n} файлов", "{n} файл", "{n} файлов"].map(Some));
    assert_eq!(ru.len(), 5);
    for key in ["Only in German", "Empty", "Missing", "Blank", "{n} blank", "{n} short"] {
      assert_eq!(ru.get(key), None, "{key}");
    }

    let (_, de) = read(FILE, Some("de"));
    let forms = [0, 1, 2].map(|n| de.plural("{n} file", n));
    assert_eq!(forms, ["{n} Dateien", "{n} Datei", "{n} Dateien"].map(Some));
    assert_eq!(de.get("Only in German"), Some("Nur auf Deutsch"));
    // A missing form is the other one.
    assert_eq!([1, 2].map(|n| de.plural("{n} other", n)), [Some("{n} andere"); 2]);

    // Portuguese's one is 0 and 1; its many, for millions, shows its other.
    let (_, pt) = read(FILE, Some("pt-BR"));
    let forms = [0, 1, 2, 1_000_000].map(|n| pt.plural("{n} file", n));
    assert_eq!(forms, ["{n} arquivo", "{n} arquivo", "{n} arquivos", "{n} arquivos"].map(Some));
    let (_, ja) = read(FILE, Some("ja"));
    assert_eq!(ja.plural("{n} file", 1), Some("{n} 個のファイル"));

    let (_, none) = read(FILE, None);
    assert_eq!(none.len(), 0);
    let (langs, _) = read("source = \"zh-Hans\"\n", None);
    assert_eq!(langs, Langs { source: "zh-Hans", tables: vec![] });
  }

  /// A file with Windows's line breaks reads the same.
  #[test]
  fn reads_crlf() {
    let crlf = FILE.replace('\n', "\r\n");
    let (langs, ru) = read(&crlf, Some("ru"));
    assert_eq!(langs.tables.len(), 4);
    assert_eq!(ru.plural("{n} file", 5), Some("{n} файлов"));
  }

  /// A language CLDR has no rules for has one form; a plain string for a language with more
  /// is none for counts.
  #[test]
  fn plurals_by_the_language() {
    let (_, xx) = read("[\"a\"]\nxx = \"x\"\n", Some("xx"));
    assert_eq!([0, 1, 2].map(|n| xx.plural("a", n)), [Some("x"); 3]);
    assert_eq!(xx.plural("b", 2), None);
    let (_, ru) = read("[\"a\"]\nru = \"x\"\n", Some("ru"));
    assert_eq!([1, 5].map(|n| ru.plural("a", n)), [None; 2]);
  }

  /// A file that doesn't read keeps its `source` and has no strings.
  #[test]
  fn a_file_that_doesn_t_read() {
    let (langs, cat, read) =
      Catalog::read("source = \"ru\"\n\n[\"a\"]\nde = \"x\"\nde = 1\n", Some("de"));
    assert_eq!((langs, cat.len()), (Langs { source: "ru", tables: vec![] }, 0));
    assert_eq!(read.map_err(|e| e.line), Err(5));
  }

  /// What isn't the TOML the rewrite writes stops the reading at its line.
  #[test]
  fn errors_name_the_line() {
    let before = "before the tables is only source = \"its language\"";
    let value = "a value is a \"string\" or a { plural = \"form\" }";
    let forms = "a plural's forms go apart by , and end with } on its line";
    let cases = [
      ("de = \"x\"", 1, before),
      ("source = { one = \"en\" }", 1, before),
      ("source = \"en\"\n\n[other]", 3, "a table's name is a [\"quoted key\"]"),
      ("[\"a\"\n", 1, "a table's name ends with ]"),
      ("[\"a\".b]", 1, value),
      ("source = 'en'", 1, value),
      ("[\"a\"]\nde = [\"x\"]", 2, value),
      ("[\"a\"]\nde = \"x\" \"y\"", 2, "more on the line after its value"),
      ("[\"a\"]\nde = \"x\ny\"", 2, "a string with no closing \" on its line"),
      ("[\"a\"]\nde = \"x\r\n", 2, "a string with no closing \" on its line"),
      ("[\"a\"]\nde = \"x", 2, "a string with no closing \" on its line"),
      ("[\"a\"]\nde = \"x\u{1}\"", 2, "a control character in a string, not as its escape"),
      ("[\"a\"]\nde = \"\\x41\"", 2, "an escape TOML has not"),
      ("[\"a\"]\nde = \"\\uD800\"", 2, "a \\u escape of no character"),
      ("[\"a\"]\nde = \"\\u+041\"", 2, "a \\u escape of no character"),
      ("[\"a\"]\nde = { one = \"x\"\n}", 2, forms),
      ("[\"a\"]\nde = { one = \"x\", }", 2, "a plural form is its category = its \"string\""),
      ("[\"a\"]\nde = {}", 2, "a plural form is its category = its \"string\""),
      ("[\"a\"]\nde = { one: \"x\" }", 2, "a plural form is its category = its \"string\""),
      ("[\"a\"]\n\"de\" = \"x\"", 2, "a line is a [table], a language = its value, or a # comment"),
      ("[\"a\"]\nde: \"x\"", 2, "a language's value comes after ="),
      ("[\"a\"]\nde = \"x\"\r\r\n", 2, "more on the line after its value"),
    ];
    for (file, line, what) in cases {
      assert_eq!(Catalog::read(file, Some("de")).2, Err(Error { line, what }), "{file}");
    }

    let e = Error { line: 3, what: "a table's name ends with ]" };
    assert_eq!(e.to_string(), "line 3: a table's name ends with ]");
  }
}
