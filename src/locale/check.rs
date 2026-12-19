// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! An app's `locales.toml` checked against the strings of `t!` and `tn!` in its code, for one of
//! its tests ([check_localizations]): the strings are read by a Rust lexer, the file is written
//! back as the reader reads it, and every string's translations are checked.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use super::catalog;
use super::plural::{Category, Rules};

/// An array longer than this on one line goes one form per line.
const WIDTH: usize = 100;
/// The comment that goes with the string right after it.
const TAG: &str = "Translators:";
/// Set, [check_localizations] writes the file from the code first.
const WRITE: &str = "NIMBO_WRITE_LOCALES";

/// Checks the app's `locales.toml` at `file` against the strings of [t!](crate::t) and
/// [tn!](crate::tn) in the Rust files under `src`, as one test of the app: `#[test] fn
/// localizations() { nimbo::check_localizations("locales.toml", "src"); }`. It panics with what is
/// wrong: a string the code has and the file not, or the other way; a string missing a language
/// of the file; a `tn!` or a plural with another count of forms than its language's; a translation
/// whose `{placeholders}` aren't the code's, or empty; a file other than the rewrite's. With
/// `NIMBO_WRITE_LOCALES=1` it first rewrites the file: an empty table for each new string, those
/// the code no longer has out (both printed), sorted, each with the `// Translators: …` comment
/// right before its string in the code. The code's tests (`#[cfg(test)]` items) are left out.
pub fn check_localizations(file: impl AsRef<Path>, src: impl AsRef<Path>) {
  let (file, src) = (file.as_ref(), src.as_ref());
  let msgs = extract(src).unwrap_or_else(|e| panic!("{e}"));
  let text = fs::read_to_string(file).unwrap_or_default();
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

    added.iter().for_each(|k| println!("added {}", quote(k)));
    removed.iter().for_each(|k| println!("removed {}", quote(k)));
  } else {
    problems
      .extend(added.iter().map(|k| format!("{}: not in the file, but in the code", quote(k))));
    problems.extend(removed.iter().map(|k| format!("{}: in the file, not in the code", quote(k))));
    if added.is_empty() && removed.is_empty() && canon != text {
      problems.push(format!("not as {WRITE}=1 writes it (order, quotes, comments)"));
    }
  }

  problems.extend(doc.check(&msgs));
  assert!(problems.is_empty(), "{}:\n{}", file.display(), problems.join("\n"));
}

/// A string of the code: its forms (`t!`'s text, or `tn!`'s), whether it is `tn!`'s, its
/// `// Translators:` comment lines and where it is.
#[derive(Debug, PartialEq)]
struct Msg {
  forms: Vec<String>,
  plural: bool,
  notes: Vec<String>,
  at: String,
}

/// `keys` sorted as the file has them: case aside, then as they are.
fn sorted<'a>(keys: impl IntoIterator<Item = &'a String>) -> Vec<&'a String> {
  let mut keys: Vec<&String> = keys.into_iter().collect();
  keys.sort_by_cached_key(|k| (k.to_lowercase(), *k));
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
    while let Some((Tok::Str(s), _)) = toks.get(j) {
      forms.push(s.clone());
      if !is(j + 1, ",") || !plural {
        break;
      }

      j += 2;
    }

    if !forms.is_empty() {
      let at = toks[i + 3].1;
      let notes = notes.remove(&at).unwrap_or_default();
      add(msgs, Msg { forms, plural, notes, at: format!("{path}:{at}") })?;
    }

    i += 3;
  }

  Ok(())
}

/// Adds `m` to `msgs` under its first form; the same key twice must have the same forms.
fn add(msgs: &mut HashMap<String, Msg>, m: Msg) -> Result<(), String> {
  let Some(had) = msgs.get_mut(&m.forms[0]) else {
    msgs.insert(m.forms[0].clone(), m);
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

/// A `locales.toml` as read: its comment lines atop, the keys' language, and each table's
/// languages with their forms and whether they are an array, in the file's order.
struct Doc {
  header: Vec<String>,
  source: String,
  tables: HashMap<String, Vec<(String, Vec<String>, bool)>>,
  twice: Vec<String>,
}

impl Doc {
  fn read(text: &str) -> Result<Self, catalog::Error> {
    let mut tables: HashMap<String, Vec<(String, Vec<String>, bool)>> = HashMap::new();
    let mut twice = Vec::new();
    let langs = catalog::parse(
      text,
      |_| true,
      |key, lang, forms, array| {
        let table = tables.entry(key.to_owned()).or_default();
        if table.iter().any(|t| t.0 == lang) {
          twice.push(format!("{}: {lang} twice", quote(key)));
        }

        table.push((lang.to_owned(), forms, array));
      },
    )?;

    let lines: Vec<&str> = text.lines().chain([""]).collect();
    let top = lines.iter().position(|l| !l.starts_with('#')).unwrap_or(0);
    let header = if lines[top].is_empty() { &lines[..top] } else { &[] };
    let header = header.iter().map(|l| l.to_string()).collect();
    Ok(Self { header, source: langs.source.to_owned(), tables, twice })
  }

  /// The languages of the tables of `msgs`, sorted.
  fn langs(&self, msgs: &HashMap<String, Msg>) -> Vec<&String> {
    let tables = msgs.keys().filter_map(|k| self.tables.get(k));
    let all: HashSet<&String> = tables.flat_map(|t| t.iter().map(|l| &l.0)).collect();
    sorted(all)
  }

  /// The file as the rewrite writes it: the header, `source` and the comment of each language's
  /// forms, then a table per string of `msgs`, sorted, its comments the code's, its languages
  /// sorted.
  fn render(&self, msgs: &HashMap<String, Msg>) -> String {
    let langs = self.langs(msgs);
    let mut out: Vec<String> = self.header.clone();
    if !out.is_empty() {
      out.push(String::new());
    }

    out.push(format!("source = {}", quote(&self.source)));
    out.push("# A plural's forms in each language, by CLDR's categories:".into());
    let mut by: Vec<(String, Vec<&str>)> = Vec::new();
    let mut all: Vec<&String> = langs.clone();
    all.push(&self.source);
    for lang in sorted(all.into_iter().collect::<HashSet<_>>()) {
      let cats = forms(lang).iter().map(|f| name(f.0)).collect::<Vec<_>>().join(", ");
      match by.iter_mut().find(|b| b.0 == cats) {
        Some(b) => b.1.push(lang),
        None => by.push((cats, vec![lang])),
      }
    }

    out.extend(by.iter().map(|(cats, tags)| format!("# {}: {cats}", tags.join(", "))));
    for key in sorted(msgs.keys()) {
      out.push(String::new());
      out.extend(msgs[key].notes.iter().map(|n| format!("# {n}").trim_end().to_owned()));
      out.push(format!("[{}]", quote(key)));
      let mut have: Vec<&(String, Vec<String>, bool)> =
        self.tables.get(key).into_iter().flatten().collect();
      have.sort_by_cached_key(|t| (t.0.to_lowercase(), t.0.clone()));
      have.dedup_by(|a, b| a.0 == b.0);
      out.extend(have.iter().map(|(lang, forms, array)| entry(lang, forms, *array)));
    }

    out.join("\n") + "\n"
  }

  /// What is wrong with the code's `tn!` and with the file's translations of `msgs`.
  fn check(&self, msgs: &HashMap<String, Msg>) -> Vec<String> {
    let (langs, mut out) = (self.langs(msgs), self.twice.clone());
    let names =
      |cats: &[(Category, bool)]| cats.iter().map(|c| name(c.0)).collect::<Vec<_>>().join(", ");

    for key in sorted(msgs.keys()) {
      let (m, k) = (&msgs[key], quote(key));
      let got: Option<Vec<HashSet<&str>>> = m.forms.iter().map(|s| placeholders(s)).collect();
      let Some(got) = got else {
        out.push(format!("{k}: the code's has an unbalanced {{ or }} ({})", m.at));
        continue;
      };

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
        langs.iter().filter(|l| !have.iter().any(|h| h.0 == ***l)).map(|l| l.as_str()).collect();
      if !missing.is_empty() {
        out.push(format!("{k}: no {}", missing.join(", ")));
      }

      for (lang, v, array) in have {
        let cats = forms(lang);
        if !m.plural && *array {
          out.push(format!("{k}: {lang} is an array, not t!'s string"));
          continue;
        }

        if m.plural && (!array || v.len() != cats.len()) {
          let count = if *array { format!("{} forms", v.len()) } else { "a string".into() };
          out.push(format!("{k}: {lang} has {count}, not its {}: {}", cats.len(), names(&cats)));
          continue;
        }

        for (j, s) in v.iter().enumerate() {
          let rare = m.plural && cats[j].1;
          let at = if m.plural { format!("{lang}[{j}]") } else { lang.clone() };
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

fn name(c: Category) -> String {
  format!("{c:?}").to_lowercase()
}

/// A table's line: a string, or an array on one line or, longer than WIDTH, a form per line.
fn entry(lang: &str, forms: &[String], array: bool) -> String {
  let quoted: Vec<String> = forms.iter().map(|s| quote(s)).collect();
  if !array {
    return format!("{lang} = {}", quoted.first().map_or("\"\"", String::as_str));
  }

  let line = format!("{lang} = [{}]", quoted.join(", "));
  if line.chars().count() <= WIDTH {
    return line;
  }

  let lines: Vec<String> = quoted.iter().map(|q| format!("  {q},")).collect();
  format!("{lang} = [\n{}\n]", lines.join("\n"))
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
    assert_eq!(keys, ["C:\\path", "Hello", "Inside", "Wor\"ldé!!", "{n} day", "{n} file"]);
    let notes = |k: &str| msgs[k].notes.clone();
    assert_eq!(notes("Hello"), ["Translators: a greeting,", "on two lines."]);
    assert_eq!(notes("Inside"), ["Translators: inside."]);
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
de = ["{n} Tag", "{n} Tage"]
ru = ["{n} день", "{n} дня", "{n} дней"]

["{n} file"]
de = ["Eine Datei", "{n} Dateien"]
ru = ["{n} файл", "{n} файла"]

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

["Wor\"ldé!!"]
de = ["Welt"]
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
        "\"Wor\\\"ldé!!\": de is an array, not t!'s string",
        "\"{n} file\": ru has 2 forms, not its 3: one, few, many",
      ]
    );

    // A rare form may leave the placeholders out, a frequent one not.
    let ru = "source = \"ru\"\n\n[\"{n} файл\"]\nen = [\"One file\", \"{n} files\"]\n";
    let mut msgs = HashMap::new();
    let code = "tn!(\"{n} файл\", \"{n} файла\", \"файлов\", n); tn!(\"a\", n);";
    scan(tokens(code).unwrap(), "c.rs", &mut msgs).unwrap();
    assert_eq!(
      Doc::read(ru).unwrap().check(&msgs),
      [
        "\"a\": tn! has 1 forms, ru 3: one, few, many",
        "\"a\": no en",
        "\"{n} файл\": tn!'s \"файлов\" has none, not {n}",
      ]
    );
  }

  #[test]
  fn rewrites_the_file() {
    let doc = Doc::read(FILE).unwrap();
    let mut msgs: HashMap<String, Msg> = msgs();
    msgs.remove("{n} day");
    let out = doc.render(&msgs);
    assert!(out.starts_with("# A header.\n\nsource = \"en\"\n# A plural's forms"), "{out}");
    assert!(!out.contains("Gone") && !out.contains("{n} day"), "{out}");
    assert!(out.contains("\n# Translators: inside.\n[\"Inside\"]\n\n"), "{out}");
    let long = entry("ru", &["x".repeat(50), "y".repeat(50)], true);
    assert_eq!(long, format!("ru = [\n  \"{}\",\n  \"{}\",\n]", "x".repeat(50), "y".repeat(50)));
    assert_eq!(quote("a\"\\\u{1}\u{7f}\n"), "\"a\\\"\\\\\\u0001\\u007F\\n\"");
    let twice = Doc::read("[\"a\"]\nde = \"x\"\nde = \"y\"\n").unwrap();
    assert_eq!(twice.twice, ["\"a\": de twice"]);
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
