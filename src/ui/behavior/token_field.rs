// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A token field's behaviour ([Ui::token_field_behavior]), as AppKit's `NSTokenField`: the app's
//! tokens before a single-line text field's text, the text typed up to a comma or a semicolon
//! (its tokenizing characters) or Enter made tokens by the app's function, one token selected by
//! a click or the arrows and deleted; [crate::TokenField] draws it.
//!
//! ```ignore
//! let parse = |s: &str| Address::parse(s);
//! let b = ui.token_field_behavior(id, &mut self.to, &mut self.draft, &parse);
//! for i in 0..self.to.len() { /* a chip at b.token_id(i), selected when b.selected == Some(i) */ }
//! ```
//!
//! A comma or a semicolon typed commits the text before it, a paste of several ("a@x.com, B
//! <b@y.com>") commits each of them, Enter commits the text (and goes on to the app only when
//! there is none), and so does the field losing the focus; a separator inside double quotes
//! (`"Doe, Jane" <j@x.com>`) is the text's. Text the app's function turns down stays typed.
//! Backspace in an empty field selects the last token, as ← does at the text's start; a
//! selected token is deleted by Backspace or Delete, ← and → move the selection (→ past the last
//! token back to the text), Escape or typing drops it, and the caret hides while one is selected.

use super::field::{FieldState, Inserted};
use crate::NamedKey;
use crate::app::MouseButton;
use crate::keys::{Command, Delete, Extent, Key, Move};
use crate::text::edit::Sel;
use crate::ui::{Enabled, FieldBehavior, FieldKind, Id, Ui};

/// What commits the text typed before it, as NSTokenField's tokenizing characters.
pub(super) const SEPARATORS: [char; 2] = [',', ';'];

/// What a token field got this frame ([Ui::token_field_behavior]).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct TokenFieldBehavior {
  /// The field's text's behaviour, under the token field's id: its box takes the focus, the
  /// I-beam and the keys ([FieldBehavior::style]); [Ui::field_text] draws its text.
  pub field: FieldBehavior,
  /// The token selected, its chip drawn so.
  pub selected: Option<usize>,
  /// The tokens or the text changed, written back.
  pub changed: bool,
}

impl TokenFieldBehavior {
  /// The id of token `i`'s chip, which a click selects.
  pub fn token_id(&self, i: usize) -> Id {
    self.field.id.key(("token", i))
  }
}

/// A token field between frames, under `id.key("tokens")`.
#[derive(Default)]
struct Tokens {
  selected: Option<usize>,
}

impl Ui<'_> {
  /// A token field over the app's `tokens` and the `text` typed after them (see the module's
  /// docs): [Ui::text_field_behavior] on one line under `id`, with the tokens' selection and
  /// keys before it; `tokenize` turns a piece of text into a token, or turns it down (`None`),
  /// as NSTokenField's `representedObjectForEditingString`. Build
  /// its box under `id` with [FieldBehavior::style], each token's chip under
  /// [TokenFieldBehavior::token_id].
  pub fn token_field_behavior<T>(
    &mut self,
    id: Id,
    tokens: &mut Vec<T>,
    text: &mut String,
    tokenize: &dyn Fn(&str) -> Option<T>,
  ) -> TokenFieldBehavior {
    let off = !self.environment_value::<Enabled>().0;
    let n = tokens.len();
    let mut sel = self.state::<Tokens>(id.key("tokens")).selected.filter(|&i| i < n);
    let token = |i: usize| id.key(("token", i));
    let ed = self
      .st
      .store
      .peek::<FieldState>(id)
      .map(|s| (s.ed.text().is_empty(), s.ed.sel(), s.ed.marked().is_some()));
    let (empty, caret, composing) = ed.unwrap_or((text.is_empty(), Sel::caret(0), false));
    let mut changed = false;

    // A press on a chip, or a click that came and went between frames, selects it and focuses
    // the field; one on the field's text drops the selection.
    let left = |b: MouseButton| b == MouseButton::Left;
    let press = self.press().filter(|p| left(p.button)).map(|p| p.id);
    let on = press.or(self.st.input.click.filter(|c| left(c.button)).map(|c| c.id));
    if let Some(on) = on.filter(|_| !off) {
      match (0..n).find(|&i| token(i) == on) {
        Some(i) => {
          sel = Some(i);
          self.focus(Some(id));
        }
        None if on == id || self.st.last.within(on, id) => sel = None,
        None => {}
      }
    }

    // Escape as a key: the field grabs them while a token is selected.
    if !off
      && sel.is_some()
      && let Some(k) = self.key_down(id)
    {
      match k.key == Key::Named(NamedKey::Escape) && k.mods.is_empty() {
        true => {
          sel = None;
          self.swallow(id);
        }
        false => self.pass(id),
      }
    }

    // Typing drops the selection and types; one character typed commits only up to it.
    if self.typed(id).is_some() {
      sel = None;
      self.pass(id);
    }

    let cmd = if off { None } else { self.command(id) };
    let mut used = true;
    match (cmd, sel) {
      (Some(Command::Delete(_)), Some(i)) => {
        tokens.remove(i);
        (sel, changed) = (None, true);
      }
      (Some(Command::Move(Move::Left, _)), Some(i)) => sel = Some(i.saturating_sub(1)),
      (Some(Command::Move(Move::Right, _)), Some(i)) => sel = (i + 1 < n).then_some(i + 1),
      (Some(Command::Cancel), Some(_)) => sel = None,
      // Tab moves the focus on, which drops the selection.
      (Some(Command::InsertTab | Command::InsertBacktab), Some(_)) => used = false,
      (Some(_), Some(_)) => (sel, used) = (None, false),
      (Some(Command::Delete(Delete::Backward)), None) if n > 0 && empty && !composing => {
        sel = Some(n - 1)
      }
      (Some(Command::Move(Move::Left, Extent::Caret)), None)
        if n > 0 && caret == Sel::caret(0) && !composing =>
      {
        sel = Some(n - 1)
      }
      (Some(Command::InsertNewline), None) if !composing && !text.trim().is_empty() => {
        used = commit(tokens, text, tokenize, true);
        changed |= used;
      }
      _ => used = false,
    }

    match (cmd.is_some(), used) {
      (true, true) => self.swallow(id),
      (true, false) => self.pass(id),
      _ => {}
    }

    let before = text.clone();
    let mut b = self.text_field_behavior(id, text, FieldKind::SingleLine);
    // A separator typed commits what is before it; a paste, all of it; leaving, the rest. A
    // deletion, a cut or an undo commits nothing.
    let pasted = b.inserted == Some(Inserted::Pasted);
    let cut = match b.inserted {
      Some(Inserted::Typed { separator }) => separator,
      Some(Inserted::Pasted) => text.contains(SEPARATORS),
      None => false,
    };

    if b.changed && cut || b.blurred && !text.trim().is_empty() {
      changed |= commit(tokens, text, tokenize, b.blurred || pasted);
    }

    changed |= b.changed || *text != before;
    if !self.focused(id) || off {
      sel = None;
    }

    if sel.is_some() {
      b.edit.caret = false;
      self.grab_keys(id);
    }

    self.state::<Tokens>(id.key("tokens")).selected = sel;
    TokenFieldBehavior { field: b, selected: sel, changed }
  }
}

/// Makes tokens of `text` with `tokenize`: its pieces up to its last separator, or all of them
/// when `whole`. What `tokenize` turns down stays in the text, the rest after it; whether a token
/// was added.
fn commit<T>(
  tokens: &mut Vec<T>,
  text: &mut String,
  tokenize: &dyn Fn(&str) -> Option<T>,
  whole: bool,
) -> bool {
  let (pieces, rest) = split(text);
  let rest = if whole { rest.trim() } else { rest };
  let last = whole.then_some(rest).filter(|r| !r.is_empty());
  let (mut added, mut kept) = (false, Vec::new());
  for piece in pieces.into_iter().chain(last) {
    match tokenize(piece) {
      Some(t) => {
        tokens.push(t);
        added = true;
      }
      None => kept.push(piece),
    }
  }

  if !added {
    return false;
  }

  let tail = if whole { "" } else { rest.trim_start() };
  let mut s = kept.join(", ");
  if !s.is_empty() && !tail.is_empty() {
    s.push_str(", ");
  }

  s.push_str(tail);
  *text = s;
  true
}

/// `s`'s pieces up to its last separator outside double quotes, trimmed, the empty ones left out,
/// and the text after it.
fn split(s: &str) -> (Vec<&str>, &str) {
  let (mut pieces, mut from, mut quoted) = (Vec::new(), 0, false);
  for (i, c) in s.char_indices() {
    match c {
      '"' => quoted = !quoted,
      c if SEPARATORS.contains(&c) && !quoted => {
        pieces.push(s[from..i].trim());
        from = i + c.len_utf8();
      }
      _ => {}
    }
  }

  pieces.retain(|p| !p.is_empty());
  (pieces, &s[from..])
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn split_cuts_at_separators_outside_quotes() {
    assert_eq!(split("a@x.com, B <b@y.com>"), (vec!["a@x.com"], " B <b@y.com>"));
    assert_eq!(split("a;b,,c"), (vec!["a", "b"], "c"));
    assert_eq!(split("\"Doe, Jane\" <j@x.com>, k"), (vec!["\"Doe, Jane\" <j@x.com>"], " k"));
    assert_eq!(split("plain"), (vec![], "plain"));
    assert_eq!(split(" , "), (vec![], " "));
  }

  /// Text with an `@` becomes a token, anything else is turned down.
  fn address(s: &str) -> Option<String> {
    s.contains('@').then(|| s.to_owned())
  }

  #[test]
  fn commit_keeps_what_is_turned_down() {
    let (mut tokens, mut text) = (Vec::new(), "a@x.com, B <b@y.com>".to_owned());
    assert!(commit(&mut tokens, &mut text, &address, true));
    assert_eq!((tokens, text.as_str()), (vec!["a@x.com".to_owned(), "B <b@y.com>".into()], ""));

    // Up to the last separator: the rest stays typed, what is turned down before it too.
    let (mut tokens, mut text) = (Vec::new(), "junk, c@z.com, dra".to_owned());
    assert!(commit(&mut tokens, &mut text, &address, false));
    assert_eq!((tokens, text.as_str()), (vec!["c@z.com".to_owned()], "junk, dra"));

    // Nothing taken: the text as it was, its comma too.
    let (mut tokens, mut text) = (Vec::<String>::new(), "junk,".to_owned());
    assert!(!commit(&mut tokens, &mut text, &address, false));
    assert_eq!(text, "junk,");
  }
}
