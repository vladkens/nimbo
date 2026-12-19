// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! One language's strings read from a `locales.toml`, where every language is side by side: the
//! keys' language, `source`, then a `["…"]` table per key with a string per language, or an array
//! of its plural forms. Only the TOML [crate::check_localizations] writes is read: comments,
//! `source`, those tables, bare keys, basic strings and arrays of them.

use std::collections::HashMap;
use std::fmt::{self, Display};

use super::plural::Rules;

/// The translations of one language: the forms of each string by its key (one form, or one per
/// plural form), and the language's plural rules, which pick a form for a count.
#[derive(Debug, Default)]
pub(crate) struct Catalog {
  msgs: HashMap<String, Vec<String>>,
  rules: Option<Rules>,
}

/// A file's languages: its keys' (`source`, English without it) and those of its tables, in the
/// order they first come.
#[derive(Debug, PartialEq)]
pub(crate) struct Langs<'a> {
  pub source: &'a str,
  pub tables: Vec<&'a str>,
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

/// Reads `file`: its languages, and each line of its tables whose language `keep` takes, to
/// `each`: the table's key, the language, its forms and whether they are an array.
pub(crate) fn parse<'a>(
  file: &'a str,
  keep: impl Fn(&str) -> bool,
  mut each: impl FnMut(&str, &'a str, Vec<String>, bool),
) -> Result<Langs<'a>, Error> {
  let mut r = Reader { s: file, at: 0, line: 1 };
  let mut langs = Langs { source: "en", tables: Vec::new() };
  let (mut table, mut key) = (false, String::new());
  r.space()?;
  while r.peek().is_some() {
    if r.eat(b'[') {
      r.blank();
      if r.peek() != Some(b'"') {
        return r.err("a table's name is a [\"quoted key\"]");
      }

      key.clear();
      r.string(Some(&mut key))?;
      r.blank();
      if !r.eat(b']') {
        return r.err("a table's name ends with ]");
      }

      table = true;
    } else {
      let tag = r.word();
      if tag.is_empty() {
        return r.err("a line is a [table], a language = its value, or a # comment");
      }

      r.blank();
      if !r.eat(b'=') {
        return r.err("a language's value comes after =");
      }

      r.blank();
      if !table {
        let start = r.at;
        if tag != "source" || r.value(None)? {
          return r.err("before the tables is only source = \"its language\"");
        }

        langs.source = &file[start + 1..r.at - 1];
      } else {
        if !langs.tables.contains(&tag) {
          langs.tables.push(tag);
        }

        let mut forms = Vec::new();
        let kept = keep(tag);
        let array = r.value(kept.then_some(&mut forms))?;
        if kept {
          each(&key, tag, forms, array);
        }
      }
    }

    r.end()?;
    r.space()?;
  }

  Ok(langs)
}

impl Catalog {
  /// `file`'s languages and the strings of `lang` in it (none for `None`). Every line is read, the
  /// other languages' strings left out as they are; an empty translation is none.
  pub fn read<'a>(file: &'a str, lang: Option<&str>) -> Result<(Langs<'a>, Self), Error> {
    let mut cat = Self { msgs: HashMap::new(), rules: lang.map(Rules::of) };
    let langs = parse(
      file,
      |tag| lang == Some(tag),
      |key, _, forms, _| {
        if !forms.contains(&String::new()) {
          cat.msgs.insert(key.to_owned(), forms);
        }
      },
    )?;

    Ok((langs, cat))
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
  /// translation or it has fewer forms than the rules.
  pub fn plural(&self, key: &str, n: u64) -> Option<&str> {
    let forms = self.msgs.get(key)?;
    forms.get(self.rules?.form(n)).map(String::as_str)
  }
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

  /// Blank lines and comments, as between the lines and inside an array.
  fn space(&mut self) -> Result<(), Error> {
    loop {
      self.blank();
      match self.peek() {
        Some(b'#' | b'\r' | b'\n') => self.end()?,
        _ => return Ok(()),
      }
    }
  }

  /// A bare key: a language's tag (`pt-BR`), or `plural`.
  fn word(&mut self) -> &'a str {
    let start = self.at;
    while matches!(self.peek(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-')) {
      self.at += 1;
    }

    &self.s[start..self.at]
  }

  /// A string, or an array of them over any lines, into `forms` when given; whether it was an
  /// array.
  fn value(&mut self, mut forms: Option<&mut Vec<String>>) -> Result<bool, Error> {
    let array = self.eat(b'[');
    loop {
      if array {
        self.space()?;
        if self.eat(b']') {
          return Ok(true);
        }
      }

      let mut s = String::new();
      self.string(forms.is_some().then_some(&mut s))?;
      if let Some(forms) = forms.as_deref_mut() {
        forms.push(s);
      }

      if !array {
        return Ok(false);
      }

      self.space()?;
      if !self.eat(b',') {
        return if self.eat(b']') {
          Ok(true)
        } else {
          self.err("an array's strings go apart by ,")
        };
      }
    }
  }

  /// A basic string, its escapes undone into `out` when given.
  fn string(&mut self, mut out: Option<&mut String>) -> Result<(), Error> {
    if !self.eat(b'"') {
      return self.err("a value is a \"string\" or an [array] of them");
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
        _ => return self.err("a string ends on its line, with no control characters in it"),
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
  use crate::locale::OWN;
  use crate::locale::plural::Category;

  const FILE: &str = r#"# A header.

source = "en"   # English
# A comment.

# Translators: a comment.
["Keep the history"]
de = "Verlauf behalten"
ru = "Хранить историю"

["Two \"lines\""]
ru	=	"Две\n\"строки\" \\ \t\u00e9\U0001F600 \b\f\r"

["{n} file"]
de = ["{n} Datei", "{n} Dateien"]
pt-BR = ["{n} arquivo", "{n} arquivos"]
ru = [
  "{n} файл",  # one
  "{n} файла",

  "{n} файлов",
]

["Only in German"]
de = "Nur auf Deutsch"

["Empty"]

["Blank"]
ru = ""

["{n} blank"]
ru = ["{n} пустой", "", "{n} пустых"]
"#;

  #[test]
  fn reads_a_language() {
    let (langs, ru) = Catalog::read(FILE, Some("ru")).unwrap();
    assert_eq!(langs, Langs { source: "en", tables: vec!["de", "ru", "pt-BR"] });
    assert_eq!(ru.get("Keep the history"), Some("Хранить историю"));
    assert_eq!(ru.get("Two \"lines\""), Some("Две\n\"строки\" \\ \té😀 \u{8}\u{c}\r"));
    let forms = [1, 3, 5, 21, 0].map(|n| ru.plural("{n} file", n));
    assert_eq!(forms, ["{n} файл", "{n} файла", "{n} файлов", "{n} файл", "{n} файлов"].map(Some));
    assert_eq!(ru.get("{n} file"), Some("{n} файл"));
    assert_eq!(ru.len(), 3);
    for key in ["Only in German", "Empty", "Missing", "Blank", "{n} blank"] {
      assert_eq!(ru.get(key), None, "{key}");
    }

    let (_, de) = Catalog::read(FILE, Some("de")).unwrap();
    let forms = [0, 1, 2].map(|n| de.plural("{n} file", n));
    assert_eq!(forms, ["{n} Dateien", "{n} Datei", "{n} Dateien"].map(Some));
    assert_eq!(de.get("Only in German"), Some("Nur auf Deutsch"));

    // Portuguese's one is 0 and 1; its many, for millions, shows its other.
    let (_, pt) = Catalog::read(FILE, Some("pt-BR")).unwrap();
    let forms = [0, 1, 2, 1_000_000].map(|n| pt.plural("{n} file", n));
    assert_eq!(forms, ["{n} arquivo", "{n} arquivo", "{n} arquivos", "{n} arquivos"].map(Some));

    let (_, none) = Catalog::read(FILE, None).unwrap();
    assert_eq!(none.len(), 0);
    let (langs, _) = Catalog::read("[\"a\"]\nja = \"x\"\n", None).unwrap();
    assert_eq!(langs, Langs { source: "en", tables: vec!["ja"] });
    let (langs, _) = Catalog::read("source = \"zh-Hans\"\n", None).unwrap();
    assert_eq!(langs, Langs { source: "zh-Hans", tables: vec![] });
  }

  /// A file with Windows's line breaks reads the same.
  #[test]
  fn reads_crlf() {
    let crlf = FILE.replace('\n', "\r\n");
    let (langs, ru) = Catalog::read(&crlf, Some("ru")).unwrap();
    assert_eq!(langs.tables.len(), 3);
    assert_eq!(ru.plural("{n} file", 5), Some("{n} файлов"));
  }

  /// A language CLDR has no rules for has one form; a translation with fewer forms than its
  /// language's has none for the rest.
  #[test]
  fn plurals_by_the_language() {
    let (_, xx) = Catalog::read("[\"a\"]\nxx = [\"x\", \"y\"]\n", Some("xx")).unwrap();
    assert_eq!([0, 1, 2].map(|n| xx.plural("a", n)), [Some("x"); 3]);
    assert_eq!(xx.plural("b", 2), None);
    let (_, ru) = Catalog::read("[\"a\"]\nru = [\"x\", \"y\"]\n", Some("ru")).unwrap();
    assert_eq!([1, 2, 5].map(|n| ru.plural("a", n)), [Some("x"), Some("y"), None]);
  }

  /// What isn't the TOML the script writes stops the reading at its line.
  #[test]
  fn errors_name_the_line() {
    let before = "before the tables is only source = \"its language\"";
    let cases = [
      ("de = \"x\"", 1, before),
      ("source = [\"en\"]", 1, before),
      ("source = \"en\"\n\n[other]", 3, "a table's name is a [\"quoted key\"]"),
      ("[\"a\"\n", 1, "a table's name ends with ]"),
      ("source = 'en'", 1, "a value is a \"string\" or an [array] of them"),
      ("[\"a\"]\nde = \"x\" \"y\"", 2, "more on the line after its value"),
      ("[\"a\"]\nde = \"x\ny\"", 2, "a string ends on its line, with no control characters in it"),
      ("[\"a\"]\nde = \"\\x41\"", 2, "an escape TOML has not"),
      ("[\"a\"]\nde = \"\\uD800\"", 2, "a \\u escape of no character"),
      ("[\"a\"]\nde = \"\\u+041\"", 2, "a \\u escape of no character"),
      ("[\"a\"]\nde = [\n  \"x\"\n  \"y\"\n]", 4, "an array's strings go apart by ,"),
      ("[\"a\"]\nde = [\"x\",", 2, "a value is a \"string\" or an [array] of them"),
      ("[\"a\"]\n\"de\" = \"x\"", 2, "a line is a [table], a language = its value, or a # comment"),
      ("[\"a\"]\nde: \"x\"", 2, "a language's value comes after ="),
      ("[\"a\"]\nde = \"x\"\r\r\n", 2, "more on the line after its value"),
    ];
    for (file, line, what) in cases {
      assert_eq!(Catalog::read(file, Some("de")).map(|_| ()), Err(Error { line, what }), "{file}");
    }

    let e = Error { line: 3, what: "a table's name ends with ]" };
    assert_eq!(e.to_string(), "line 3: a table's name ends with ]");
  }

  /// nimbo's own file has every string in every language, a plural in as many forms as the
  /// language has.
  #[test]
  fn own_strings_are_in_every_language() {
    let (langs, _) = Catalog::read(OWN, None).expect("nimbo's locales.toml reads");
    let tables = OWN.matches("\n[\"").count();
    let cats = langs.tables.iter().map(|&l| (l, Catalog::read(OWN, Some(l)).expect("reads").1));
    let cats: Vec<(&str, Catalog)> = cats.collect();
    let plural = |key: &str| cats.iter().any(|c| c.1.msgs.get(key).is_some_and(|f| f.len() > 1));
    assert_eq!((langs.source, langs.tables.len()), ("en", 12));

    for (lang, cat) in &cats {
      assert_eq!(cat.len(), tables, "{lang}: every string");
      let forms = Rules::of(lang).forms;
      assert!(forms.len() == 1 || forms.contains(&Category::One), "{lang}: CLDR's rules");
      for (key, got) in &cat.msgs {
        let want = if plural(key) { forms.len() } else { 1 };
        assert_eq!(got.len(), want, "{lang}: {key}");
      }
    }
  }
}
