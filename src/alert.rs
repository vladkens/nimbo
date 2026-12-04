// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The system's alert, as SwiftUI's `.alert` with its actions and `.dialogSuppressionToggle`: a
//! title, a message, the app's buttons by role, each with an action of the app's own type, and a
//! "don't ask again" check box. A window asks for one over it ([Alert::show]), the app for
//! one with no window ([crate::Main::alert]); the answer comes later, the loop running meanwhile,
//! and the harness answers it as a test says ([crate::Harness::alert]).
//!
//! The drawn [crate::Dialog] is the other alert: a view in the window, in the theme's look, with
//! two buttons; this one is the OS's own panel, over a window or with none.
//!
//! Per OS: macOS `NSAlert`, a sheet over the window or app-modal; Windows `TaskDialogIndirect`
//! (comctl32 6), owned by the window or by none; Linux a `GtkMessageDialog`, transient for the
//! window or on its own.

use crate::menu::ButtonRole;
use crate::t;

/// A system alert, plain data: `Alert::new("Delete the file?").message("It frees 740 MB.")`,
/// `.button("Delete", ButtonRole::Destructive, Act::Delete)`,
/// `.button("Cancel", ButtonRole::Cancel, Act::Keep)`, `.suppression_toggle("Don't ask again")`.
#[derive(Clone, Debug, PartialEq)]
pub struct Alert<A> {
  pub(crate) title: String,
  pub(crate) message: String,
  pub(crate) buttons: Vec<AlertButton<A>>,
  /// The check box's label; none when `None`.
  pub(crate) suppression: Option<String>,
}

/// An alert's button: its label, its role and the action it answers with.
#[derive(Clone, Debug, PartialEq)]
pub struct AlertButton<A> {
  pub(crate) label: String,
  pub(crate) role: ButtonRole,
  pub(crate) action: A,
}

impl<A> AlertButton<A> {
  pub fn label(&self) -> &str {
    &self.label
  }

  pub fn role(&self) -> ButtonRole {
    self.role
  }

  pub fn action(&self) -> &A {
    &self.action
  }
}

/// How an alert closed: the action of the button chosen and whether the check box was on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertAnswer<A> {
  /// The button's action. Closed without one (Escape, the window gone, an alert that couldn't
  /// show) it is the Cancel button's; `None` with no Cancel, or for the one OK of an alert
  /// given no buttons.
  pub action: Option<A>,
  /// The suppression check box ([Alert::suppression_toggle]) was on; false without one.
  pub suppressed: bool,
}

impl<A> Alert<A> {
  /// An alert titled `title` with one OK, as SwiftUI's `.alert(title)` with no actions; the
  /// buttons given ([Alert::button]) replace it.
  pub fn new(title: &str) -> Self {
    Self { title: title.into(), message: String::new(), buttons: Vec::new(), suppression: None }
  }

  /// Text under the title, as SwiftUI's `message:`.
  pub fn message(self, message: &str) -> Self {
    Self { message: message.into(), ..self }
  }

  /// A button answering `action`, as SwiftUI's `Button(label, role:)` in the alert's actions.
  /// Return chooses the first [ButtonRole::Confirm] one, else the Cancel one (the first of that
  /// role), which Escape chooses. Return's takes the primary place (the right, or the top), the
  /// Cancel one the OS's place for it (beside it on macOS, last on Windows, first on GTK), the
  /// rest follow in the order given. A [ButtonRole::Destructive] one shows red where the OS has
  /// the style (macOS, GTK).
  pub fn button(mut self, label: &str, role: ButtonRole, action: A) -> Self {
    self.buttons.push(AlertButton { label: label.into(), role, action });
    self
  }

  /// A check box under the message labelled `label` ("Don't ask again"), off as it opens, as
  /// SwiftUI's `.dialogSuppressionToggle(_:isSuppressed:)`; the answer says whether it was on.
  pub fn suppression_toggle(self, label: &str) -> Self {
    Self { suppression: Some(label.into()), ..self }
  }

  pub fn title(&self) -> &str {
    &self.title
  }

  pub fn get_message(&self) -> &str {
    &self.message
  }

  /// The buttons given, in that order; none is one OK.
  pub fn buttons(&self) -> &[AlertButton<A>] {
    &self.buttons
  }

  pub fn get_suppression_toggle(&self) -> Option<&str> {
    self.suppression.as_deref()
  }

  /// The alert with each action replaced by its button's number, what the OS's alerts answer
  /// with; given none, one OK as Cancel, whose answer is no action.
  pub(crate) fn tagged(&self) -> Alert<usize> {
    let tag = |(i, b): (usize, &AlertButton<A>)| AlertButton {
      label: b.label.clone(),
      role: b.role,
      action: i,
    };
    let mut buttons: Vec<_> = self.buttons.iter().enumerate().map(tag).collect();
    if buttons.is_empty() {
      buttons.push(AlertButton {
        label: t!("OK").to_string(),
        role: ButtonRole::Cancel,
        action: 0,
      });
    }

    let (title, message, suppression) =
      (self.title.clone(), self.message.clone(), self.suppression.clone());
    Alert { title, message, buttons, suppression }
  }

  /// The answer to an alert closed with button `button` (by its number), or with none
  /// (`None`: the Cancel one's).
  pub(crate) fn answer(mut self, button: Option<usize>, suppressed: bool) -> AlertAnswer<A> {
    let i = button.or_else(|| self.cancel_button());
    let action = i.filter(|&i| i < self.buttons.len()).map(|i| self.buttons.swap_remove(i).action);
    AlertAnswer { action, suppressed: suppressed && self.suppression.is_some() }
  }

  /// The Cancel button's number: the first of that role.
  pub(crate) fn cancel_button(&self) -> Option<usize> {
    self.buttons.iter().position(|b| b.role == ButtonRole::Cancel)
  }

  /// Return's button's number: the first [ButtonRole::Confirm] one, else the Cancel one.
  pub(crate) fn default_button(&self) -> Option<usize> {
    let confirm = self.buttons.iter().position(|b| b.role == ButtonRole::Confirm);
    confirm.or_else(|| self.cancel_button())
  }

  /// The buttons' numbers but the Cancel one's, Return's first, the rest in the order given:
  /// the primary place first.
  pub(crate) fn primary(&self) -> Vec<usize> {
    let (cancel, default) = (self.cancel_button(), self.default_button());
    let rest = (0..self.buttons.len()).filter(|&i| Some(i) != cancel && Some(i) != default);
    default.filter(|&d| Some(d) != cancel).into_iter().chain(rest).collect()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  enum Act {
    Save,
    Discard,
    Keep,
  }

  fn closing() -> Alert<Act> {
    let a = Alert::new("Save the changes?").message("They are lost otherwise.");
    let a = a.button("Don't Save", ButtonRole::Destructive, Act::Discard);
    let a = a.button("Cancel", ButtonRole::Cancel, Act::Keep);
    a.button("Save", ButtonRole::Confirm, Act::Save).suppression_toggle("Don't ask again")
  }

  #[test]
  fn return_is_the_first_confirm_else_cancel_and_cancel_takes_its_own_place() {
    let a = closing();
    assert_eq!(
      (a.default_button(), a.cancel_button(), a.primary()),
      (Some(2), Some(1), vec![2, 0])
    );
    let delete = Alert::new("Delete?").button("Delete", ButtonRole::Destructive, ());
    let delete = delete.button("Cancel", ButtonRole::Cancel, ());
    assert_eq!(delete.default_button(), Some(1), "Return keeps things in a destructive alert");
    assert_eq!(delete.primary(), [0]);
    let lone = Alert::new("Delete?").button("Delete", ButtonRole::Destructive, ());
    assert_eq!((lone.default_button(), lone.cancel_button()), (None, None));
  }

  #[test]
  fn an_answer_is_the_buttons_action_and_a_dismissal_the_cancels() {
    let answer = |b, s| closing().answer(b, s);
    assert_eq!(answer(Some(0), true), AlertAnswer { action: Some(Act::Discard), suppressed: true });
    assert_eq!(answer(None, false), AlertAnswer { action: Some(Act::Keep), suppressed: false });
    let plain = Alert::new("Gone").button("Go", ButtonRole::Confirm, 7);
    assert_eq!(plain.answer(None, true), AlertAnswer { action: None, suppressed: false });
  }

  #[test]
  fn tagged_numbers_the_buttons_and_none_is_one_ok_of_no_action() {
    let t = closing().tagged();
    let tags: Vec<_> = t.buttons.iter().map(|b| (b.label.as_str(), b.action)).collect();
    assert_eq!(tags, [("Don't Save", 0), ("Cancel", 1), ("Save", 2)]);
    assert_eq!(t.get_suppression_toggle(), Some("Don't ask again"));
    let ok = Alert::<Act>::new("Can't start").tagged();
    assert_eq!(
      (ok.buttons.len(), ok.buttons[0].role, ok.default_button()),
      (1, ButtonRole::Cancel, Some(0))
    );
    assert_eq!(Alert::<Act>::new("Can't start").answer(Some(0), false).action, None);
  }
}
