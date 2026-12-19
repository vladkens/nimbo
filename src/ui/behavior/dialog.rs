// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A modal dialog's behaviour ([Ui::dialog_behavior]): its keys, its focus kept among its
//! field and buttons and its fade; `Dialog` draws one, `Ui::modal` is its backdrop and card.

use super::field::FieldState;
use crate::app::Event;
use crate::keys::{Command, Key, Os};
use crate::ui::{Id, Transition, Ui};
use crate::{Modifiers, NamedKey};

/// How fast a dialog fades in: 0 to 1 in 120 ms.
const DIALOG_IN: Transition = Transition::smooth(1000.0 / 120.0);

/// A modal dialog ([Ui::dialog_behavior]): how far it has faded in, the button chosen this
/// frame (it closed then) and the one with focus.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct DialogBehavior {
  pub id: Id,
  /// 0 to 1 as it opens, on the runtime's clock.
  pub shown: f32,
  /// Clicked, Space on the focused button, Return (the default; on Windows and Linux the
  /// focused button's) or Escape (the cancel).
  pub chosen: Option<usize>,
  pub focus: Option<usize>,
}

impl Ui<'_> {
  /// A modal dialog `id` over the window while `open`, with a text `field` over its buttons if it
  /// has one, and its buttons `buttons` (the app builds each on [Ui::control], for the Tab focus
  /// and its ring): opening, it takes focus to the field, its text selected, or else to its
  /// backdrop, which draws no ring (assistive technology sees the default button focused then),
  /// and keeps it there and among the buttons: Tab and Shift-Tab move from the field or the
  /// `default` button, ringing the one they reach, and cycle them; nothing else gets focus.
  /// Return chooses the default, Escape the `cancel` one (in the field too, but not while an
  /// input method composes there), Space the focused button (Enter too on Windows and Linux,
  /// as their dialogs), a click any; choosing closes it
  /// (`open` false) and gives focus back where it was. The field types as any; nothing under the
  /// dialog hears its keys while it is open. The backdrop (`Ui::modal`) takes the pointer and
  /// does nothing with a click, as a macOS alert. `shown` fades in from 0 as it opens. A button
  /// `off` (built disabled by [Ui::disabled] in this pass, the same as here, so an input that
  /// comes before the next frame meets the state the app just gave it) is out of the Tab order,
  /// and Return, Space and a click choose nothing while it would be theirs; Escape still cancels.
  #[expect(clippy::too_many_arguments, reason = "the dialog's parts as the app builds them")]
  pub fn dialog_behavior(
    &mut self,
    id: Id,
    open: &mut bool,
    field: Option<Id>,
    buttons: &[Id],
    off: &[bool],
    default: usize,
    cancel: usize,
  ) -> DialogBehavior {
    /// Open last frame, and the focus before it opened.
    #[derive(Default)]
    struct Modal {
      open: bool,
      prev: Option<Id>,
    }

    let backdrop = id.key("backdrop");
    // Tab's order: the field, then the buttons not disabled.
    let is_off = |i: usize| off.get(i).copied().unwrap_or(false);
    let on = |i: usize| (!is_off(i)).then_some(i);
    let enabled = buttons.iter().enumerate().filter(|b| !is_off(b.0)).map(|b| *b.1);
    let order: Vec<Id> = field.into_iter().chain(enabled).collect();
    let inside = |f: Option<Id>| f.is_some_and(|f| f == backdrop || order.contains(&f));
    let mut m = std::mem::take(self.state::<Modal>(id));
    let mut b = DialogBehavior { id, ..DialogBehavior::default() };
    if !*open || buttons.is_empty() {
      // Closed by the app: focus goes back.
      if m.open && inside(self.focus_id()) {
        self.focus(m.prev);
      }

      return b;
    }

    let shown = id.key("shown");
    let first = field.unwrap_or(backdrop);
    if !m.open {
      m = Modal { open: true, prev: self.focus_id().filter(|&f| !inside(Some(f))) };
      self.focus(Some(first));
      if let Some(f) = field {
        self.field_command(f, Command::SelectAll);
      }

      // What scrolls under it stops: a trackpad's gesture, a wheel's momentum.
      self.st.halt_scrolling();
      // From nothing, whatever an earlier opening left.
      self.animate(shown, 0.0, Transition::linear(0.0));
    }

    if !inside(self.focus_id()) {
      self.focus(Some(first));
    }

    let n = buttons.len();
    let at = self.focus_id().and_then(|f| buttons.iter().position(|&b| b == f));
    let typing = field.filter(|&f| self.focused(f));
    // An input method composing in the field: its Return and Escape end the composition.
    let marked =
      |f: Id| self.st.store.peek::<FieldState>(f).is_some_and(|s| s.ed.marked().is_some());
    let composing = typing.is_some_and(marked);
    let mac = self.st.os == Os::Mac;

    if let Some(f) = self.focus_id()
      && let Some(k) = self.key_down(f)
    {
      match k.key {
        Key::Named(NamedKey::Tab) if !order.is_empty() => {
          let at = |id: Option<Id>| order.iter().position(|&o| Some(o) == id);
          let from = at(self.focus_id()).or(at(Some(buttons[default.min(n - 1)])));
          let from = from.unwrap_or(order.len() - 1);
          let step = if k.mods.contains(Modifiers::SHIFT) { order.len() - 1 } else { 1 };
          self.focus(Some(order[(from + step) % order.len()]));
        }
        // From the keyboard, or alone from assistive technology (its cancel).
        Key::Named(NamedKey::Escape) if !composing => b.chosen = Some(cancel),
        // The field's: it types, moves and edits; Return comes back as its command.
        _ if typing.is_some() => self.pass(f),
        // macOS's Return is the default's; Windows' and GTK's Enter the focused button's, as Space.
        Key::Named(NamedKey::Enter) if at.is_none() || mac => b.chosen = on(default.min(n - 1)),
        // Alt-Space opens the window menu on Windows.
        Key::Char(' ') if k.mods.contains(Modifiers::ALT) => self.pass(f),
        Key::Char(' ') | Key::Named(NamedKey::Enter)
          if at.is_some() && (k.mods - Modifiers::SHIFT).is_empty() =>
        {
          self.flash(f);
          b.chosen = at.and_then(on);
        }
        // The rest stops here: nothing under the dialog hears it.
        _ => {}
      }
    }

    match typing {
      // Return in the field and its cancel command, unless they end a composition there.
      Some(f) if !composing => {
        // Return taken, choosing nothing while the default is disabled.
        let answer = |e: &Event| match e {
          Event::Command(Command::InsertNewline) => Some(on(default.min(n - 1))),
          Event::Command(Command::Cancel) => Some(Some(cancel)),
          _ => None,
        };
        b.chosen = b.chosen.or(self.st.take(f, answer).flatten());
      }
      Some(_) => {}
      // So do commands and text for the focused element (a menu's, an input method's).
      None => {
        if let Some(f) = self.focus_id() {
          _ = (self.command(f), self.typed(f));
        }
      }
    }

    if let Some(i) = buttons.iter().position(|&id| self.clicked(id)).and_then(on) {
      b.chosen = Some(i);
    }

    if let Some(i) = b.chosen {
      b.chosen = Some(i.min(n - 1));
      *open = false;
      if inside(self.focus_id()) {
        self.focus(m.prev);
      }

      *self.state::<Modal>(id) = Modal::default();
      return b;
    }

    // Keys go to the dialog before the app's bindings: nothing under it hears them.
    if let Some(f) = self.focus_id() {
      self.grab_modal(f);
    }

    // The backdrop holds the keys; a screen reader is led to the default button, else the last
    // one enabled.
    let led = on(default.min(n - 1)).or((0..n).rev().find(|&i| !is_off(i)));
    self.a11y_focus(backdrop, buttons[led.unwrap_or(default.min(n - 1))]);

    b.focus = self.focus_id().and_then(|f| buttons.iter().position(|&b| b == f));
    b.shown = self.animate(shown, 1.0, DIALOG_IN);
    *self.state::<Modal>(id) = m;
    b
  }
}
