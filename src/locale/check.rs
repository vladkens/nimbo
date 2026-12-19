// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! An app's `locales.toml` checked against the strings of `t!` and `tn!` in its code, for one of
//! its tests ([check_localizations]): the strings are read by a Rust lexer, the file is written
//! back as the reader reads it, and every string's translations are checked.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use super::catalog::{self, Value};
use super::plural::{Category, Rules};
use super::{CONTEXT, text_of};

/// The comment that goes with the string right after it.
const TAG: &str = "Translators:";
/// Set, [check_localizations] writes the file from the code first.
const WRITE: &str = "NIMBO_WRITE_LOCALES";

/// Checks the app's `locales.toml` at `file` against the strings of [t!](crate::t) and
/// [tn!](crate::tn) in the Rust files under `src` (their `#[cfg(test)]` items left out), as one
/// test of the app: `#[test] fn localizations() { nimbo::check_localizations("locales.toml",
/// "src"); }`. It panics with what is wrong: a string the code has and the file not, or the other
/// way; a string missing a language of the file; a plural whose forms aren't its language's CLDR
/// categories; a translation whose `{placeholders}` aren't the code's, or empty; a file other than
/// the rewrite's. With `NIMBO_WRITE_LOCALES=1` it first rewrites the file from the code: an empty
/// table for each new string, those it no longer has out (both printed), a plural's forms in the
/// code's language as its row, each table with the `// Translators: …` comment above its string.
pub fn check_localizations(file: impl AsRef<Path>, src: impl AsRef<Path>) {
  let (file, src) = (file.as_ref(), src.as_ref());
  let msgs = extract(src).unwrap_or_else(|e| panic!("{e}"));
  let text = match fs::read_to_string(file) {
    Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
    read => read.unwrap_or_else(|e| panic!("{}: {e}", file.display())),
  };

  let doc = Doc::read(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
  let canon = doc.render(&msgs);
  let keys = sorted(msgs.keys());
  let added: Vec<&String> = keys.iter().copied().filter(|k| !doc.tables.contains_key(*k)).collect();
  let removed: Vec<&String> = sorted(doc.tables.keys().filter(|k| !msgs.contains_key(*k)));
  let mut problems = Vec::new();
  if std::env::var_os(WRITE).is_some() {
    if canon != text {
      fs::write(file, &canon).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    }

    added.iter().for_each(|k| println!("added {}", shown_key(k)));
    removed.iter().for_each(|k| println!("removed {}", shown_key(k)));
  } else {
    problems
      .extend(added.iter().map(|k| format!("{}: not in the file, but in the code", shown_key(k))));
    problems
      .extend(removed.iter().map(|k| format!("{}: in the file, not in the code", shown_key(k))));
    if added.is_empty() && removed.is_empty() && canon != text {
      problems.push(unlike(&text, &canon));
    }
  }

  problems.extend(doc.check(&msgs));
  assert!(problems.is_empty(), "{}:\n{}", file.display(), problems.join("\n"));
}

/// A string of the code: its key (its context, [CONTEXT] and its text, with a context), its forms
/// (`t!`'s text, or `tn!`'s), whether it is `tn!`'s, its `// Translators:` comment lines and where
/// it is.
#[derive(Debug, PartialEq)]
struct Msg {
  key: String,
  forms: Vec<String>,
  plural: bool,
  notes: Vec<String>,
  at: String,
}

/// Where `text` first differs from the rewrite's `canon`, and how to have it rewritten.
fn unlike(text: &str, canon: &str) -> String {
  let lines = |s: &str| s.split('\n').map(|l| l.replace('\r', "\\r")).collect::<Vec<_>>();
  let (had, want) = (lines(text), lines(canon));
  let at = (0..).find(|&i| had.get(i) != want.get(i)).unwrap_or(0);
  let shown = |l: Option<&String>| match l {
    None => "the end of the file".into(),
    Some(l) if l.is_empty() => "a blank line".into(),
    Some(l) => format!("`{l}`"),
  };
  let (a, b) = (shown(had.get(at)), shown(want.get(at)));
  let n = at + 1;
  format!(
    "line {n} is {a}, where the rewrite writes {b}: run the test with {WRITE}=1 to rewrite it"
  )
}

/// `keys` sorted as the file has them: by text, case aside, then as it is, then by context.
fn sorted<'a>(keys: impl IntoIterator<Item = &'a String>) -> Vec<&'a String> {
  let mut keys: Vec<&String> = keys.into_iter().collect();
  keys.sort_by_cached_key(|k| (text_of(k).to_lowercase(), text_of(k), *k));
  keys
}

// MARK: Rust

/// A token of Rust the extraction needs, with its line: a string's value, a name or a number, a
/// line comment's text (no doc comment's), or a mark; a byte or C string is `Other`.
#[derive(Debug, PartialEq)]
enum Tok {
  Str(String),
  Word(String),
  Note(String),
  Mark(char),
  Other,
}

/// The strings of `t!` and `tn!` in the Rust files under `src` (or the file `src`), by key.
fn extract(src: &Path) -> Result<HashMap<String, Msg>, String> {
  let mut paths = Vec::new();
  let mut dirs = vec![src.to_path_buf()];
  while let Some(dir) = dirs.pop() {
    let Ok(read) = fs::read_dir(&dir) else {
      paths.push(dir);
      continue;
    };

    for entry in read.flatten() {
      let path = entry.path();
      if path.is_dir() {
        dirs.push(path);
      } else if path.extension().is_some_and(|e| e == "rs") {
        paths.push(path);
      }
    }
  }

  paths.sort();
  let mut msgs = HashMap::new();
  for path in paths {
    let at = path.display().to_string();
    let code = fs::read_to_string(&path).map_err(|e| format!("{at}: {e}"))?;
    let toks = tokens(&code).map_err(|e| format!("{at}:{e}"))?;
    scan(toks, &at, &mut msgs)?;
  }

  match msgs.get("source") {
    Some(m) => Err(format!("{}: the string \"source\" is the file's language's key", m.at)),
    None => Ok(msgs),
  }
}

/// Rust's tokens in `src`, each with its line; comments, chars and lifetimes skipped.
fn tokens(src: &str) -> Result<Vec<(Tok, usize)>, String> {
  let breaks: Vec<usize> = src.match_indices('\n').map(|(i, _)| i).collect();
  let (mut out, mut i) = (Vec::new(), 0);
  while i < src.len() {
    let at = breaks.partition_point(|&b| b < i) + 1;
    let (tok, next) = token(src, i).map_err(|e| format!("{at}: {e}"))?;
    out.extend(tok.map(|t| (t, at)));
    i = next;
  }

  Ok(out)
}

/// The token at `i` of `src`, when it is one the extraction needs, and where the next starts.
fn token(src: &str, i: usize) -> Result<(Option<Tok>, usize), String> {
  let rest = &src[i..];
  let c = rest.chars().next().unwrap_or(' ');
  if c.is_whitespace() {
    return Ok((None, i + c.len_utf8()));
  }

  if let Some(text) = rest.strip_prefix("//") {
    let end = text.find('\n').unwrap_or(text.len());
    let doc = text.starts_with(['/', '!']) && !text.starts_with("//");
    return Ok(((!doc).then(|| Tok::Note(text[..end].trim().to_owned())), i + 2 + end));
  }

  if rest.starts_with("/*") {
    return Ok((None, comment(src, i).ok_or("a comment never ends")?));
  }

  if let Some((hashes, start)) = raw(rest) {
    let close = format!("\"{}", "#".repeat(hashes));
    let end = rest[start..].find(&close).ok_or("a raw string never ends")?;
    let tok = if c == 'r' { Tok::Str(rest[start..start + end].to_owned()) } else { Tok::Other };
    return Ok((Some(tok), i + start + end + close.len()));
  }

  if let Some(quote) = ["\"", "b\"", "c\""].iter().find(|q| rest.starts_with(**q)) {
    let (text, end) = string(src, i + quote.len())?;
    return Ok((Some(if c == '"' { Tok::Str(text) } else { Tok::Other }), end));
  }

  if c == '\'' {
    return Ok((None, char_end(src, i)));
  }

  if c.is_alphanumeric() || c == '_' {
    let end = rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len());
    return Ok((Some(Tok::Word(rest[..end].to_owned())), i + end));
  }

  Ok((Some(Tok::Mark(c)), i + c.len_utf8()))
}

/// The end of the block comment at `i`, nested ones in it; `None` when it never ends.
fn comment(src: &str, mut i: usize) -> Option<usize> {
  let mut depth = 0;
  loop {
    let rest = src.get(i..).filter(|r| !r.is_empty())?;
    if rest.starts_with("/*") {
      (depth, i) = (depth + 1, i + 2);
    } else if rest.starts_with("*/") {
      (depth, i) = (depth - 1, i + 2);
      if depth == 0 {
        return Some(i);
      }
    } else {
      i += rest.chars().next().map_or(1, char::len_utf8);
    }
  }
}

/// A raw string's start in `rest` (`r#"`, `br"`, `cr##"`): its `#`s and where its text starts.
fn raw(rest: &str) -> Option<(usize, usize)> {
  let after = rest.strip_prefix(['b', 'c']).unwrap_or(rest).strip_prefix('r')?;
  let hashes = after.len() - after.trim_start_matches('#').len();
  after[hashes..].starts_with('"').then(|| (hashes, rest.len() - after.len() + hashes + 1))
}

/// The value of the string whose text starts at `i`, and the end of its closing quote.
fn string(src: &str, mut i: usize) -> Result<(String, usize), String> {
  let mut out = String::new();
  loop {
    let rest = &src[i..];
    let Some(c) = rest.chars().next() else { return Err("a string never ends".into()) };
    if c == '"' {
      return Ok((out, i + 1));
    }

    if c != '\\' {
      out.push(c);
      i += c.len_utf8();
      continue;
    }

    let e = rest[1..].chars().next().unwrap_or(' ');
    let simple = match e {
      'n' => Some('\n'),
      'r' => Some('\r'),
      't' => Some('\t'),
      '0' => Some('\0'),
      '\\' | '\'' | '"' => Some(e),
      _ => None,
    };

    if let Some(c) = simple {
      out.push(c);
      i += 2;
    } else if e == '\n' || e == '\r' {
      i += 1 + rest[1..].len() - rest[1..].trim_start().len();
    } else if e == 'u' {
      let end = rest.find('}').ok_or("a \\u escape never ends")?;
      out.extend(u32::from_str_radix(&rest[3..end], 16).ok().and_then(char::from_u32));
      i += end + 1;
    } else if e == 'x' {
      out.extend(rest.get(2..4).and_then(|h| u8::from_str_radix(h, 16).ok()).map(char::from));
      i += 4;
    } else {
      return Err(format!("an escape Rust has not: \\{e}"));
    }
  }
}

/// The end of the char literal, lifetime or label at `i`.
fn char_end(src: &str, i: usize) -> usize {
  let rest = &src[i + 1..];
  let mut chars = rest.chars();
  let first = chars.next().unwrap_or(' ');
  if first == '\\' {
    return rest.get(2..).and_then(|r| r.find('\'')).map_or(src.len(), |e| i + 1 + 2 + e + 1);
  }

  if chars.next() == Some('\'') {
    return i + 1 + first.len_utf8() + 1;
  }

  i + 1 + rest.find(|c: char| !c.is_alphanumeric() && c != '_').unwrap_or(rest.len())
}

/// The index past the item at `i`: past the `}` closing its first `{`, else past its `;`; or at
/// the bracket that closes the block around it.
fn skip(toks: &[(Tok, usize)], mut i: usize) -> usize {
  let (mut depth, mut opened) = (0, false);
  while let Some((tok, _)) = toks.get(i) {
    i += 1;
    match tok {
      Tok::Mark('(' | '[' | '{') => {
        depth += 1;
        opened |= *tok == Tok::Mark('{') && depth == 1;
      }
      Tok::Mark(c @ (')' | ']' | '}')) => {
        depth -= 1;
        if depth < 0 {
          return i - 1;
        }

        if depth == 0 && opened && *c == '}' {
          return i;
        }
      }
      Tok::Mark(';') if depth == 0 => return i,
      _ => {}
    }
  }

  i
}

/// Adds the strings of `t!` and `tn!` in `toks` to `msgs`, with their comments: a `//
/// Translators: …` comment and the comment lines right under it go with the string on the next
/// line.
fn scan(
  toks: Vec<(Tok, usize)>,
  path: &str,
  msgs: &mut HashMap<String, Msg>,
) -> Result<(), String> {
  let (mut notes, mut note, mut end, mut code) = (HashMap::new(), Vec::new(), 0, 0);
  for (tok, line) in &toks {
    let Tok::Note(text) = tok else {
      code = *line;
      continue;
    };

    // A comment after code on its line is no note.
    if *line == code {
      continue;
    }

    if text.starts_with(TAG) {
      (note, end) = (vec![text.clone()], *line);
    } else if !note.is_empty() && *line == end + 1 {
      notes.remove(&(end + 1));
      note.push(text.clone());
      end = *line;
    } else {
      continue;
    }

    notes.insert(end + 1, note.clone());
  }

  let toks: Vec<(Tok, usize)> = toks.into_iter().filter(|t| !matches!(t.0, Tok::Note(_))).collect();
  let is = |i: usize, s: &str| match toks.get(i) {
    Some((Tok::Mark(c), _)) => s.chars().eq([*c]),
    Some((Tok::Word(w), _)) => w == s,
    _ => false,
  };

  let seq = |i: usize, s: &[&str]| s.iter().enumerate().all(|(j, s)| is(i + j, s));
  let mut i = 0;
  while i < toks.len() {
    let test = ["#", "[", "cfg", "(", "test"];
    if seq(i, &test) || seq(i, &["#", "[", "cfg", "(", "all", "(", "test"]) {
      i = skip(&toks, i + 1);
      continue;
    }

    let plural = is(i, "tn");
    if !(plural || is(i, "t")) || !is(i + 1, "!") || !is(i + 2, "(") {
      i += 1;
      continue;
    }

    let (mut forms, mut j) = (Vec::new(), i + 3);
    let context = match toks.get(j + 2) {
      Some((Tok::Str(c), _)) if is(j, "context") && is(j + 1, "=") && is(j + 3, ",") => {
        j += 4;
        Some(c.clone())
      }
      _ => None,
    };

    let first = j;
    while let Some((Tok::Str(s), _)) = toks.get(j) {
      forms.push(s.clone());
      if !is(j + 1, ",") || !plural {
        break;
      }

      j += 2;
    }

    if !forms.is_empty() {
      let at = toks[i + 3].1;
      let notes = notes.remove(&at).or_else(|| notes.remove(&toks[first].1)).unwrap_or_default();
      let key = context.map_or(forms[0].clone(), |c| format!("{c}{CONTEXT}{}", forms[0]));
      add(msgs, Msg { key, forms, plural, notes, at: format!("{path}:{at}") })?;
    }

    i += 3;
  }

  Ok(())
}

/// Adds `m` to `msgs` under its key; the same key twice must have the same forms.
fn add(msgs: &mut HashMap<String, Msg>, m: Msg) -> Result<(), String> {
  let Some(had) = msgs.get_mut(&m.key) else {
    msgs.insert(m.key.clone(), m);
    return Ok(());
  };

  if m.plural && had.plural && m.forms != had.forms {
    let listed = |f: &[String]| f.iter().map(|s| quote(s)).collect::<Vec<_>>().join(", ");
    let (a, b) = (listed(&m.forms), listed(&had.forms));
    return Err(format!("{}: {} has the forms {a}, {} {b}", m.at, quote(&m.forms[0]), had.at));
  }

  if m.plural && !had.plural {
    (had.forms, had.plural) = (m.forms, true);
  }

  had.notes.extend(m.notes.into_iter().filter(|n| !had.notes.contains(n)).collect::<Vec<_>>());
  Ok(())
}

// MARK: File

/// A table's line: a language and its value.
type Row = (String, Value);

/// A `locales.toml` as read: its comment lines atop, the keys' language, each table's rows in the
/// file's order, and the languages a table has twice.
struct Doc {
  header: Vec<String>,
  source: String,
  tables: HashMap<String, Vec<Row>>,
  twice: Vec<String>,
}

impl Doc {
  fn read(text: &str) -> Result<Self, catalog::Error> {
    let (mut tables, mut twice) = (HashMap::<String, Vec<Row>>::new(), Vec::new());
    let (langs, read) = catalog::parse(
      text,
      |_| true,
      |key, row| {
        let table = tables.entry(key.to_owned()).or_default();
        let Some((lang, value)) = row else { return };
        if table.iter().any(|t| t.0 == lang) {
          twice.push(format!("{}: {lang} twice", shown_key(key)));
        }

        table.push((lang.to_owned(), value));
      },
    );

    read?;
    let lines: Vec<&str> = text.lines().chain([""]).collect();
    let top = lines.iter().position(|l| !l.starts_with('#')).unwrap_or(0);
    let header = if lines[top].is_empty() { &lines[..top] } else { &[] };
    let header = header.iter().map(|l| l.to_string()).collect();
    Ok(Self { header, source: langs.source.to_owned(), tables, twice })
  }

  /// The languages of the tables of `msgs` but the source's, sorted.
  fn langs(&self, msgs: &HashMap<String, Msg>) -> Vec<&String> {
    let tables = msgs.keys().filter_map(|k| self.tables.get(k));
    let all: HashSet<&String> = tables.flat_map(|t| t.iter().map(|l| &l.0)).collect();
    sorted(all.into_iter().filter(|l| **l != self.source))
  }

  /// The file as the rewrite writes it: the header, `source` and the comment of each language's
  /// forms, then a table per string of `msgs`, sorted, its comments the code's, a plural's row in
  /// the source language from the code, then the other languages, sorted.
  fn render(&self, msgs: &HashMap<String, Msg>) -> String {
    let langs = self.langs(msgs);
    let mut out: Vec<String> = self.header.clone();
    if !out.is_empty() {
      out.push(String::new());
    }

    out.push(format!("source = {}", quote(&self.source)));
    out.push("# A plural's forms in each language, by CLDR's categories:".into());
    let mut by: Vec<(String, Vec<&str>)> = Vec::new();
    for lang in sorted(langs.iter().copied().chain([&self.source]).collect::<HashSet<_>>()) {
      let cats: Vec<&str> = forms(lang).iter().map(|f| f.0.name()).collect();
      match by.iter_mut().find(|b| b.0 == cats.join(", ")) {
        Some(b) => b.1.push(lang),
        None => by.push((cats.join(", "), vec![lang])),
      }
    }

    out.extend(by.iter().map(|(cats, tags)| format!("# {}: {cats}", tags.join(", "))));
    for key in sorted(msgs.keys()) {
      let m = &msgs[key];
      out.push(String::new());
      out.extend(m.notes.iter().map(|n| format!("# {n}").trim_end().to_owned()));
      out.push(match key.split_once(CONTEXT) {
        Some((context, text)) => format!("[{}.{}]", quote(text), quote(context)),
        None => format!("[{}]", quote(key)),
      });

      if m.plural {
        let cats = forms(&self.source);
        let named = cats.iter().map(|c| c.0.name().to_owned()).zip(m.forms.iter().cloned());
        out.push(row(&self.source, &Value::Forms(named.collect())));
      }

      let mut have: Vec<&Row> = self.tables.get(key).into_iter().flatten().collect();
      have.retain(|r| r.0 != self.source);
      have.sort_by_cached_key(|r| (r.0.to_lowercase(), r.0.clone()));
      have.dedup_by(|a, b| a.0 == b.0);
      out.extend(have.iter().map(|(lang, value)| row(lang, value)));
    }

    out.join("\n") + "\n"
  }

  /// What is wrong with the code's `tn!` and with the file's translations of `msgs`.
  fn check(&self, msgs: &HashMap<String, Msg>) -> Vec<String> {
    let (langs, mut out) = (self.langs(msgs), self.twice.clone());
    let names =
      |cats: &[(Category, bool)]| cats.iter().map(|c| c.0.name()).collect::<Vec<_>>().join(", ");
    for lang in [&self.source].into_iter().chain(langs.iter().copied()) {
      if Rules::find(lang).is_none() {
        out.push(format!("{lang}: not a language CLDR knows"));
      }
    }

    // An unknown tag's strings aren't missing, once it is said.
    let known: Vec<&String> = langs.iter().copied().filter(|l| Rules::find(l).is_some()).collect();

    for key in sorted(msgs.keys()) {
      let (m, k) = (&msgs[key], shown_key(key));
      let got: Option<Vec<HashSet<&str>>> = m.forms.iter().map(|s| placeholders(s)).collect();
      let Some(got) = got else {
        out.push(format!("{k}: the code's has an unbalanced {{ or }} ({})", m.at));
        continue;
      };

      if key
        .split_once(CONTEXT)
        .is_some_and(|(c, _)| langs.iter().any(|l| *l == c) || c == self.source)
      {
        out.push(format!("{k}: a context named as a language"));
      }

      let want: HashSet<&str> = got.iter().flatten().copied().collect();
      let cats = forms(&self.source);
      if m.plural && m.forms.len() != cats.len() {
        let n = m.forms.len();
        out.push(format!(
          "{k}: tn! has {n} forms, {} {}: {}",
          self.source,
          cats.len(),
          names(&cats)
        ));
      } else if m.plural {
        for ((s, (_, rare)), g) in m.forms.iter().zip(&cats).zip(&got) {
          if *g != want && !rare {
            out.push(format!("{k}: tn!'s {} has {}, not {}", quote(s), shown(g), shown(&want)));
          }
        }
      }

      let have = self.tables.get(key).map_or(&[][..], Vec::as_slice);
      let missing: Vec<&str> =
        known.iter().filter(|l| !have.iter().any(|h| h.0 == ***l)).map(|l| l.as_str()).collect();
      if !missing.is_empty() {
        out.push(format!("{k}: no {}", missing.join(", ")));
      }

      for (lang, value) in have.iter().filter(|r| r.0 != self.source) {
        let cats = forms(lang);

        let texts: Vec<(Option<Category>, &String)> = match value {
          Value::Text(_) if m.plural && cats.len() > 1 => {
            out.push(format!("{k}: {lang} has a string, not its forms {}", names(&cats)));
            continue;
          }
          Value::Forms(_) if !m.plural => {
            out.push(format!("{k}: {lang} has plural forms, not t!'s string"));
            continue;
          }
          Value::Text(s) => vec![(cats.first().map(|c| c.0), s)],
          Value::Forms(f) => {
            if let Some(odd) = odd_forms(f, &cats) {
              out.push(format!("{k}: {lang} {odd}: its forms are {}", names(&cats)));
              continue;
            }

            let cat = |name: &str| cats.iter().find(|c| c.0.name() == name).map(|c| c.0);
            f.iter().map(|f| (cat(&f.0), &f.1)).collect()
          }
        };

        for (cat, s) in texts {
          let rare = m.plural && cats.iter().any(|c| Some(c.0) == cat && c.1);
          let at = match cat {
            Some(c) if m.plural && cats.len() > 1 => format!("{lang}.{}", c.name()),
            _ => lang.clone(),
          };

          match placeholders(s) {
            _ if s.is_empty() => out.push(format!("{k}: {at} is empty")),
            None => out.push(format!("{k}: {at} has an unbalanced {{ or }}: {}", quote(s))),
            Some(g) if if rare { !g.is_subset(&want) } else { g != want } => {
              out.push(format!("{k}: {at} has {}, the code's {}", shown(&g), shown(&want)));
            }
            Some(_) => {}
          }
        }
      }
    }

    out
  }
}

/// A language's plural forms, each a category and whether fewer than 5 counts under 1000 take
/// it, so that it may leave out placeholders (English's one: "One file").
fn forms(lang: &str) -> Vec<(Category, bool)> {
  let rules = Rules::of(lang);
  let count = |c| (0..1000).filter(|&n| (rules.category)(n) == c).count();
  rules.forms.iter().map(|&c| (c, count(c) < 5)).collect()
}

/// What plural `forms` have besides a language's `cats`, twice, or lack of them: `has meny and
/// lacks many`; `None` when they are its forms.
fn odd_forms(forms: &[(String, String)], cats: &[(Category, bool)]) -> Option<String> {
  let all: Vec<&str> = cats.iter().map(|c| c.0.name()).collect();
  let times = |c: &&str| forms.iter().filter(|f| f.0 == *c).count();
  let odd: Vec<&str> = forms.iter().map(|f| f.0.as_str()).filter(|f| !all.contains(f)).collect();
  let twice: Vec<&str> = all.iter().copied().filter(|c| times(c) > 1).collect();
  let lacks: Vec<&str> = all.iter().copied().filter(|c| times(c) == 0).collect();
  let parts = [(odd, "has ", ""), (twice, "has ", " twice"), (lacks, "lacks ", "")];
  let parts: Vec<String> = parts
    .into_iter()
    .filter(|p| !p.0.is_empty())
    .map(|(names, has, end)| format!("{has}{}{end}", names.join(", ")))
    .collect();
  (!parts.is_empty()).then(|| parts.join(" and "))
}

/// A table's line: a string, or the forms on one line in CLDR's order; a language with one form
/// takes it as a string.
fn row(lang: &str, value: &Value) -> String {
  let forms = match value {
    Value::Text(s) => return format!("{lang} = {}", quote(s)),
    Value::Forms(f) if forms(lang).len() == 1 && f.len() == 1 && f[0].0 == "other" => {
      return format!("{lang} = {}", quote(&f[0].1));
    }
    Value::Forms(f) => f,
  };

  let at =
    |name: &str| ["zero", "one", "two", "few", "many", "other"].iter().position(|c| *c == name);
  let mut forms: Vec<&(String, String)> = forms.iter().collect();
  forms.sort_by_key(|f| at(&f.0).unwrap_or(6));
  let forms: Vec<String> = forms.iter().map(|(c, s)| format!("{c} = {}", quote(s))).collect();
  format!("{lang} = {{ {} }}", forms.join(", "))
}

/// A key as the messages show it: its text quoted, then its context's.
fn shown_key(key: &str) -> String {
  match key.split_once(CONTEXT) {
    Some((context, text)) => format!("{}.{}", quote(text), quote(context)),
    None => quote(key),
  }
}

/// `s` as a TOML basic string.
fn quote(s: &str) -> String {
  let mut out = String::from("\"");
  for c in s.chars() {
    match c {
      '"' => out += "\\\"",
      '\\' => out += "\\\\",
      '\u{8}' => out += "\\b",
      '\t' => out += "\\t",
      '\n' => out += "\\n",
      '\u{c}' => out += "\\f",
      '\r' => out += "\\r",
      c if c < ' ' || c == '\u{7f}' => out += &format!("\\u{:04X}", c as u32),
      c => out.push(c),
    }
  }

  out + "\""
}

/// The `{names}` of `s`; `None` when a `{` or `}` is unbalanced (`{{` and `}}` are braces).
fn placeholders(s: &str) -> Option<HashSet<&str>> {
  let (mut names, mut rest) = (HashSet::new(), s);
  while let Some(i) = rest.find(['{', '}']) {
    rest = &rest[i..];
    if rest.starts_with("{{") || rest.starts_with("}}") {
      rest = &rest[2..];
      continue;
    }

    let (name, tail) = rest.strip_prefix('{')?.split_once('}')?;
    if name.contains('{') {
      return None;
    }

    names.insert(name);
    rest = tail;
  }

  Some(names)
}

fn shown(names: &HashSet<&str>) -> String {
  let mut all: Vec<&&str> = names.iter().collect();
  all.sort();
  let all: Vec<String> = all.iter().map(|n| format!("{{{n}}}")).collect();
  if all.is_empty() { "none".into() } else { all.join(", ") }
}

#[cfg(test)]
mod tests {
  use super::*;

  const CODE: &str = r##"
// Translators: a greeting,
// on two lines.
let a = t!("Hello"); // not a note
let b = t!("Wor\"ld\u{e9}\x21\
    !", name);
/* t!("In a comment") /* nested */ */
/// t!("In a doc comment")
let c = tn!("{n} file", "{n} files", n.len(), x = 1);
let d = tn!("{n} day", "{n} days", 2);
let e = (r#"t!("raw")"#, b"t!(\"bytes\")", 'x', '\'', 'é', &'a str);
let f = t!(r"C:\path");
#[cfg(test)]
mod tests { let g = t!("In a test"); }
#[cfg(all(test, unix))]
fn only() { t!("In a test too") }
let h = t!(
  // Translators: inside.
  "Inside",
);
// Translators: the month, short.
let i = t!(context = "short month", "May");
"##;

  fn msgs() -> HashMap<String, Msg> {
    let mut msgs = HashMap::new();
    scan(tokens(CODE).unwrap(), "a.rs", &mut msgs).unwrap();
    msgs
  }

  #[test]
  fn reads_the_code_s_strings() {
    let msgs = msgs();
    let keys: Vec<&str> = sorted(msgs.keys()).into_iter().map(String::as_str).collect();
    let may = "short month\u{4}May";
    assert_eq!(keys, ["C:\\path", "Hello", "Inside", may, "Wor\"ldé!!", "{n} day", "{n} file"]);

    let notes = |k: &str| msgs[k].notes.clone();
    assert_eq!(notes("Hello"), ["Translators: a greeting,", "on two lines."]);
    assert_eq!(notes("Inside"), ["Translators: inside."]);
    assert_eq!(notes(may), ["Translators: the month, short."]);
    assert_eq!(msgs[may].forms, ["May"]);
    assert!(notes("Wor\"ldé!!").is_empty());
    assert_eq!(msgs["{n} file"].forms, ["{n} file", "{n} files"]);
    assert_eq!((msgs["{n} day"].forms.len(), msgs["{n} day"].plural), (2, true));
    assert_eq!(
      (msgs["Hello"].forms.len(), msgs["Hello"].plural, &*msgs["Hello"].at),
      (1, false, "a.rs:4")
    );
  }

  #[test]
  fn code_that_doesn_t_read() {
    assert_eq!(tokens("x = \"abc").unwrap_err(), "1: a string never ends");
    assert_eq!(tokens("\n/* a").unwrap_err(), "2: a comment never ends");
    assert_eq!(tokens("r#\"a\"").unwrap_err(), "1: a raw string never ends");
    assert_eq!(tokens("\"\\q\"").unwrap_err(), "1: an escape Rust has not: \\q");
    let mut msgs = msgs();
    let other = tokens("tn!(\"{n} file\", \"{n} filez\", n)").unwrap();
    let e = scan(other, "b.rs", &mut msgs).unwrap_err();
    assert!(e.starts_with("b.rs:1: \"{n} file\" has the forms"), "{e}");
  }

  const FILE: &str = r#"# A header.

source = "en"
# A plural's forms in each language, by CLDR's categories:
# de, en: one, other
# ru: one, few, many

["{n} day"]
en = { one = "{n} day", other = "{n} days" }
de = { one = "{n} Tag", few = "{n} Tage", other = "{n} Tage" }
ru = "{n} дней"

["{n} file"]
en = { other = "{n} filez", one = "{n} file" }
de = { one = "Eine Datei", other = "{n} Dateien" }
ru = { one = "{n} файл", few = "{n} файла", other = "{n} файлов" }

["C:\\path"]
de = "C:\\Pfad"
ru = ""

["Gone"]
de = "Weg"

# Translators: a greeting,
# on two lines.
["Hello"]
de = "Hallo"
ru = "Привет {name}"

["May"."short month"]
de = "Mai"
ru = "мая"

["Wor\"ldé!!"]
de = { other = "Welt" }
"#;

  #[test]
  fn checks_the_translations() {
    let doc = Doc::read(FILE).unwrap();
    let msgs: HashMap<String, Msg> = msgs().into_iter().filter(|(k, _)| k != "Inside").collect();
    assert_eq!(
      doc.check(&msgs),
      [
        "\"C:\\\\path\": ru is empty",
        "\"Hello\": ru has {name}, the code's none",
        "\"Wor\\\"ldé!!\": no ru",
        "\"Wor\\\"ldé!!\": de has plural forms, not t!'s string",
        "\"{n} day\": de has few: its forms are one, other",
        "\"{n} day\": ru has a string, not its forms one, few, many",
        "\"{n} file\": ru has other and lacks many: its forms are one, few, many",
      ]
    );

    // A rare form may leave the placeholders out, a frequent one not.
    let ru =
      "source = \"ru\"\n\n[\"{n} файл\"]\nen = { one = \"One file\", other = \"{n} files\" }\n";
    let mut msgs = HashMap::new();
    let code =
      "tn!(\"{n} файл\", \"{n} файла\", \"файлов\", n); tn!(\"a\", n); t!(context = \"en\", \"b\")";
    scan(tokens(code).unwrap(), "c.rs", &mut msgs).unwrap();
    assert_eq!(
      Doc::read(ru).unwrap().check(&msgs),
      [
        "\"a\": tn! has 1 forms, ru 3: one, few, many",
        "\"a\": no en",
        "\"b\".\"en\": a context named as a language",
        "\"b\".\"en\": no en",
        "\"{n} файл\": tn!'s \"файлов\" has none, not {n}",
      ]
    );

    // A category twice is no form of the language.
    let twice = "[\"{n} file\"]\nde = { one = \"{n} a\", one = \"{n} b\", other = \"{n} c\" }\n\
      rus = \"{n} d\"\n";
    let mut msgs = HashMap::new();
    let code = "tn!(\"{n} file\", \"{n} files\", n); t!(\"b\")";
    scan(tokens(code).unwrap(), "d.rs", &mut msgs).unwrap();
    let want = [
      "rus: not a language CLDR knows",
      "\"b\": no de",
      "\"{n} file\": de has one twice: its forms are one, other",
    ];
    assert_eq!(Doc::read(twice).unwrap().check(&msgs), want);
  }

  #[test]
  fn rewrites_the_file() {
    let doc = Doc::read(FILE).unwrap();
    let mut msgs: HashMap<String, Msg> = msgs();
    msgs.remove("{n} day");
    let out = doc.render(&msgs);
    let top = "# A header.\n\nsource = \"en\"\n# A plural's forms in each language, by CLDR's \
      categories:\n# de, en: one, other\n# ru: one, few, many\n\n";
    assert!(out.starts_with(top), "{out}");
    assert!(!out.contains("Gone") && !out.contains("{n} day"), "{out}");
    assert!(out.contains("\n# Translators: inside.\n[\"Inside\"]\n\n"), "{out}");

    let may = "\n# Translators: the month, short.\n[\"May\".\"short month\"]\nde = \"Mai\"\n";
    assert!(out.contains(may), "{out}");
    // The source's forms are the code's.
    let file = "[\"{n} file\"]\nen = { one = \"{n} file\", other = \"{n} files\" }\n\
      de = { one = \"Eine Datei\", other = \"{n} Dateien\" }\n\
      ru = { one = \"{n} файл\", few = \"{n} файла\", other = \"{n} файлов\" }\n";
    assert!(out.contains(file), "{out}");
    assert_eq!(Doc::read(&out).unwrap().render(&msgs), out);

    let forms = |f: &[(&str, &str)]| {
      Value::Forms(f.iter().map(|(c, s)| (c.to_string(), s.to_string())).collect())
    };
    assert_eq!(row("ja", &forms(&[("other", "x")])), "ja = \"x\"");
    let ru = row("ru", &forms(&[("many", "c"), ("one", "a"), ("few", "b")]));
    assert_eq!(ru, "ru = { one = \"a\", few = \"b\", many = \"c\" }");
    assert_eq!(quote("a\"\\\u{1}\u{7f}\n"), "\"a\\\"\\\\\\u0001\\u007F\\n\"");
    let twice = Doc::read("[\"a\"]\nde = \"x\"\nde = \"y\"\n").unwrap();
    assert_eq!(twice.twice, ["\"a\": de twice"]);
    // An empty table is the string's, in the file.
    assert_eq!(Doc::read("[\"a\"]\n").unwrap().tables["a"], []);

    let run = "run the test with NIMBO_WRITE_LOCALES=1 to rewrite it";
    let cases = [
      ("a\nde=\"b\"\n", "line 2 is `de=\"b\"`, where the rewrite writes `de = \"b\"`"),
      ("a\r\nb\n", "line 1 is `a\\r`, where the rewrite writes `a`"),
      ("a\nde = \"b\"\n\n", "line 4 is a blank line, where the rewrite writes the end of the file"),
    ];
    for (text, want) in cases {
      assert_eq!(unlike(text, "a\nde = \"b\"\n"), format!("{want}: {run}"), "{text}");
    }
  }

  #[test]
  fn finds_placeholders() {
    let names = |s| placeholders(s).map(|n| shown(&n));
    assert_eq!(names("{a} {{b}} }} {c}"), Some("{a}, {c}".into()));
    assert_eq!(names("none"), Some("none".into()));
    for bad in ["{a", "a}", "{a{b}}", "}"] {
      assert_eq!(names(bad), None, "{bad}");
    }
  }

  /// nimbo's own strings: every one in its file, translated into every language.
  #[test]
  fn own_localizations() {
    check_localizations("locales.toml", "src");
  }
}
