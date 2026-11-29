// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The settings file's text: one JSON object of the keys and their [Value]s, a key a line in
//! the keys' order, as an editor shows it; read back strictly, so a file another program spoiled
//! is refused whole rather than half read.

use std::collections::BTreeMap;
use std::fmt::Write;

use super::Value;

/// `values` as a JSON object; a float JSON can't hold (NaN, infinity) as `null`, read back as
/// no value.
pub fn write(values: &BTreeMap<String, Value>) -> String {
  let mut out = String::from("{");
  for (i, (k, v)) in values.iter().enumerate() {
    out += if i == 0 { "\n  " } else { ",\n  " };
    string(&mut out, k);
    out += ": ";
    value(&mut out, v);
  }

  out += if values.is_empty() { "}\n" } else { "\n}\n" };
  out
}

fn value(out: &mut String, v: &Value) {
  match v {
    Value::Bool(b) => _ = write!(out, "{b}"),
    Value::Int(n) => _ = write!(out, "{n}"),
    // Rust's shortest form that reads back the same; a whole number as `2.0`, still a float.
    Value::Float(f) if f.is_finite() => _ = write!(out, "{f:?}"),
    Value::Float(_) => *out += "null",
    Value::String(s) => string(out, s),
    Value::List(items) => {
      out.push('[');
      for (i, item) in items.iter().enumerate() {
        out.push_str(if i == 0 { "" } else { ", " });
        value(out, item);
      }

      out.push(']');
    }
  }
}

fn string(out: &mut String, s: &str) {
  out.push('"');
  for c in s.chars() {
    match c {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\n' => out.push_str("\\n"),
      '\t' => out.push_str("\\t"),
      c if (c as u32) < 0x20 => _ = write!(out, "\\u{:04x}", c as u32),
      c => out.push(c),
    }
  }

  out.push('"');
}

/// The object in `text` (RFC 8259): its keys with their values, a `null` one left out; `Err`
/// with where it went wrong for anything else, an object inside one among them.
pub fn read(text: &str) -> Result<BTreeMap<String, Value>, String> {
  let mut p = Parser { s: text.as_bytes(), at: 0 };
  let mut out = BTreeMap::new();
  p.expect(b'{')?;
  if !p.eat(b'}') {
    loop {
      let k = p.string()?;
      p.expect(b':')?;
      if let Some(v) = p.value()? {
        out.insert(k, v);
      }

      if p.eat(b'}') {
        break;
      }

      p.expect(b',')?;
    }
  }

  p.space();
  if p.at < p.s.len() {
    return Err(p.error("text after the object"));
  }

  Ok(out)
}

struct Parser<'a> {
  s: &'a [u8],
  at: usize,
}

impl Parser<'_> {
  fn error(&self, what: &str) -> String {
    format!("{what} at byte {}", self.at)
  }

  fn space(&mut self) {
    while self.s.get(self.at).is_some_and(|c| matches!(c, b' ' | b'\t' | b'\n' | b'\r')) {
      self.at += 1;
    }
  }

  /// `c` next, after the blanks: taken.
  fn eat(&mut self, c: u8) -> bool {
    self.space();
    let next = self.s.get(self.at) == Some(&c);
    self.at += usize::from(next);
    next
  }

  fn expect(&mut self, c: u8) -> Result<(), String> {
    if !self.eat(c) {
      return Err(self.error(&format!("no '{}'", c as char)));
    }

    Ok(())
  }

  /// A value, `None` for `null`.
  fn value(&mut self) -> Result<Option<Value>, String> {
    self.space();
    let rest = &self.s[self.at..];
    let word = |w: &str| rest.starts_with(w.as_bytes());
    let (v, len) = match rest.first() {
      Some(b'"') => return self.string().map(|s| Some(Value::String(s))),
      Some(b'[') => return self.list().map(Some),
      _ if word("true") => (Some(Value::Bool(true)), 4),
      _ if word("false") => (Some(Value::Bool(false)), 5),
      _ if word("null") => (None, 4),
      Some(b'-' | b'0'..=b'9') => return self.number().map(Some),
      _ => return Err(self.error("no value")),
    };

    self.at += len;
    Ok(v)
  }

  fn list(&mut self) -> Result<Value, String> {
    self.expect(b'[')?;
    let mut items = Vec::new();
    if self.eat(b']') {
      return Ok(Value::List(items));
    }

    loop {
      items.extend(self.value()?);
      if self.eat(b']') {
        return Ok(Value::List(items));
      }

      self.expect(b',')?;
    }
  }

  /// A number: an [Value::Int] when it is whole as written and fits, else a [Value::Float].
  fn number(&mut self) -> Result<Value, String> {
    let start = self.at;
    let num = |c: &u8| c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E');
    while self.s.get(self.at).is_some_and(num) {
      self.at += 1;
    }

    let text = std::str::from_utf8(&self.s[start..self.at]).map_err(|e| e.to_string())?;
    if let Ok(n) = text.parse::<i64>() {
      return Ok(Value::Int(n));
    }

    let f = text.parse::<f64>().ok().filter(|f| f.is_finite());
    f.map(Value::Float).ok_or_else(|| self.error(&format!("{text} is not a number")))
  }

  fn string(&mut self) -> Result<String, String> {
    self.expect(b'"')?;
    let mut out = Vec::new();
    loop {
      let Some(&c) = self.s.get(self.at) else { return Err(self.error("no closing '\"'")) };
      self.at += 1;
      match c {
        b'"' => break,
        b'\\' => {
          let Some(&e) = self.s.get(self.at) else { return Err(self.error("a bare '\\'")) };
          self.at += 1;
          let c = match e {
            b'"' | b'\\' | b'/' => e as char,
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => self.unicode()?,
            _ => return Err(self.error("an unknown escape")),
          };

          out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
        }
        c if c < 0x20 => return Err(self.error("a control character in a string")),
        c => out.push(c),
      }
    }

    String::from_utf8(out).map_err(|_| self.error("not UTF-8"))
  }

  /// The character of a `\uXXXX`, a UTF-16 surrogate pair's from two of them.
  fn unicode(&mut self) -> Result<char, String> {
    let hex = |p: &mut Self| {
      let digits = p.s.get(p.at..p.at + 4).and_then(|d| std::str::from_utf8(d).ok());
      let n = digits.and_then(|d| u32::from_str_radix(d, 16).ok());
      p.at += 4;
      n.ok_or_else(|| p.error("a bad \\u escape"))
    };
    let hi = hex(self)?;
    if !(0xd800..0xdc00).contains(&hi) {
      return char::from_u32(hi).ok_or_else(|| self.error("a lone surrogate"));
    }

    if self.s.get(self.at..self.at + 2) != Some(b"\\u") {
      return Err(self.error("a lone surrogate"));
    }

    self.at += 2;
    let lo = hex(self)?;
    let c = (0xdc00..0xe000).contains(&lo).then(|| 0x10000 + ((hi - 0xd800) << 10) + (lo - 0xdc00));
    c.and_then(char::from_u32).ok_or_else(|| self.error("a lone surrogate"))
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Every kind of value, and strings that need escapes, read back as written.
  #[test]
  fn round_trip() {
    let values = BTreeMap::from([
      ("on".to_string(), Value::Bool(true)),
      ("off".to_string(), Value::Bool(false)),
      ("count".to_string(), Value::Int(-42)),
      ("big".to_string(), Value::Int(i64::MAX)),
      ("zoom".to_string(), Value::Float(1.25)),
      ("whole".to_string(), Value::Float(2.0)),
      ("name".to_string(), Value::String("Ünïcode \"q\" \\ \n\t\u{1} 🦀".into())),
      ("recent".to_string(), Value::List(vec![Value::String("a".into()), Value::Int(1)])),
      ("empty".to_string(), Value::List(vec![])),
      ("key \"odd\"".to_string(), Value::String(String::new())),
    ]);
    let text = write(&values);
    assert_eq!(read(&text), Ok(values));
    assert!(text.contains("\n  \"count\": -42,\n"), "{text}");
    assert_eq!(write(&BTreeMap::new()), "{}\n");
    assert_eq!(read("{}"), Ok(BTreeMap::new()));
  }

  /// What another writer may put: escapes nimbo doesn't write, exponents, `null`s, blanks.
  #[test]
  fn reads_json_as_written_elsewhere() {
    let got =
      read(" {\r\n\"a\" : \"\\u00e9\\ud83e\\udd80\\/\", \"b\":1e2,\"c\":null,\"d\":[null,true]}\n");
    let want = BTreeMap::from([
      ("a".to_string(), Value::String("é🦀/".into())),
      ("b".to_string(), Value::Float(100.0)),
      ("d".to_string(), Value::List(vec![Value::Bool(true)])),
    ]);
    assert_eq!(got, Ok(want));
  }

  /// NaN and infinity can't be JSON: written as `null`, they read back as no value.
  #[test]
  fn a_float_json_cant_hold_is_null() {
    let values = BTreeMap::from([("nan".to_string(), Value::Float(f64::NAN))]);
    assert_eq!(write(&values), "{\n  \"nan\": null\n}\n");
    assert_eq!(read(&write(&values)), Ok(BTreeMap::new()));
  }

  #[test]
  fn refuses_what_isnt_an_object_of_values() {
    for bad in [
      "",
      "[]",
      "{",
      "{\"a\"}",
      "{\"a\": }",
      "{\"a\": 1,}",
      "{\"a\": {\"b\": 1}}",
      "{\"a\": tru}",
      "{\"a\": \"\\x\"}",
      "{\"a\": \"\\ud800\"}",
      "{\"a\": \"line\nbreak\"}",
      "{\"a\": 1e999}",
      "{} {}",
    ] {
      assert!(read(bad).is_err(), "{bad:?}");
    }
  }
}
