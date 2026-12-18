// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A language's plural formula evaluated for a count as C evaluates it: the expression gettext's
//! `Plural-Forms` has after `plural=`, which `locales.toml`'s `[plural]` holds
//! ([Plural forms](https://www.gnu.org/software/gettext/manual/html_node/Plural-forms.html)).

/// The form `formula` (`n%10==1 && n%100!=11 ? 0 : 1`) picks for `n`; `None` when it doesn't read
/// as C. Both sides of `?:`, `&&` and `||` are evaluated, so a division by zero is 0 rather than
/// an error: `n == 0 ? 0 : 1 / n` reads at 0.
pub(crate) fn plural_form(formula: &str, n: u64) -> Option<usize> {
  let mut e = Eval { s: formula.as_bytes(), at: 0, n: n as i64 };
  let v = e.ternary()?;
  e.skip();
  if e.at < e.s.len() {
    return None;
  }

  usize::try_from(v).ok()
}

/// C's binary operators by precedence, the loosest first; a longer one before its prefix.
const LEVELS: [&[&str]; 6] =
  [&["||"], &["&&"], &["==", "!="], &["<=", ">=", "<", ">"], &["+", "-"], &["*", "/", "%"]];

/// A formula evaluated as it is read, by recursive descent.
struct Eval<'a> {
  s: &'a [u8],
  at: usize,
  n: i64,
}

impl Eval<'_> {
  fn skip(&mut self) {
    while self.s.get(self.at).is_some_and(u8::is_ascii_whitespace) {
      self.at += 1;
    }
  }

  /// Takes `tok` if it is next.
  fn eat(&mut self, tok: &str) -> bool {
    self.skip();
    let next = self.s[self.at..].starts_with(tok.as_bytes());
    self.at += if next { tok.len() } else { 0 };
    next
  }

  fn ternary(&mut self) -> Option<i64> {
    let cond = self.binary(0)?;
    if !self.eat("?") {
      return Some(cond);
    }

    let yes = self.ternary()?;
    self.eat(":").then_some(())?;
    let no = self.ternary()?;
    Some(if cond != 0 { yes } else { no })
  }

  /// Operators of `LEVELS[level]` and tighter, left to right.
  fn binary(&mut self, level: usize) -> Option<i64> {
    let Some(ops) = LEVELS.get(level) else { return self.unary() };
    let mut a = self.binary(level + 1)?;
    while let Some(op) = ops.iter().copied().find(|op| self.eat(op)) {
      let b = self.binary(level + 1)?;
      a = match op {
        "||" => (a != 0 || b != 0) as i64,
        "&&" => (a != 0 && b != 0) as i64,
        "==" => (a == b) as i64,
        "!=" => (a != b) as i64,
        "<=" => (a <= b) as i64,
        ">=" => (a >= b) as i64,
        "<" => (a < b) as i64,
        ">" => (a > b) as i64,
        "+" => a.wrapping_add(b),
        "-" => a.wrapping_sub(b),
        "*" => a.wrapping_mul(b),
        "/" => a.checked_div(b).unwrap_or(0),
        _ => a.checked_rem(b).unwrap_or(0),
      };
    }

    Some(a)
  }

  fn unary(&mut self) -> Option<i64> {
    if self.eat("!") {
      return Some((self.unary()? == 0) as i64);
    }

    if self.eat("(") {
      let v = self.ternary()?;
      return self.eat(")").then_some(v);
    }

    if self.eat("n") {
      return Some(self.n);
    }

    let start = self.at;
    while self.s.get(self.at).is_some_and(u8::is_ascii_digit) {
      self.at += 1;
    }

    std::str::from_utf8(&self.s[start..self.at]).ok()?.parse().ok()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const RU: &str =
    "n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2";

  #[test]
  fn russian_plurals() {
    let forms = [1, 2, 5, 11, 21, 111, 0, 14, 22].map(|n| plural_form(RU, n));
    assert_eq!(forms, [0, 1, 2, 2, 0, 2, 2, 2, 1].map(Some));
  }

  #[test]
  fn formulas() {
    assert_eq!(plural_form("(n != 1)", 1), Some(0));
    assert_eq!(plural_form("n != 1", 3), Some(1));
    assert_eq!(plural_form("0", 7), Some(0));
    assert_eq!(plural_form("n>1", 0), Some(0));
    // Arabic's six, 3..10 and 11..99 by the hundreds.
    let ar = "n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 ? 4 : 5";
    let forms = [0, 1, 2, 3, 11, 100, 102].map(|n| plural_form(ar, n));
    assert_eq!(forms, [0, 1, 2, 3, 4, 5, 5].map(Some));
    assert_eq!(plural_form("!(n - 1) + 2 * 3 / 2 - 1", 1), Some(3));
    assert_eq!(plural_form("n == 0 ? 0 : 1 / n", 0), Some(0));
    for bad in ["n %", "(n", "n ? 1", "", "n x", "nplurals=2; plural=n != 1;"] {
      assert_eq!(plural_form(bad, 1), None, "{bad}");
    }
  }
}
