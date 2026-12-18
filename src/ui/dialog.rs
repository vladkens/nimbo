// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A modal dialog inside the window, a macOS 26 alert: a dimmed backdrop over all of it and a
//! compact card in the middle with an optional icon on top, a title, a message, an optional text
//! field and two capsule buttons of equal width, Cancel and the action, a primary one or a
//! destructive one in red; they stack full width, the action on top, when a label doesn't fit
//! half the row. It asks before something that can't be undone, or for a name ("Rename…").
//! Given no action, it tells: one OK across the card.
//!
//! ```ignore
//! if ui.icon_button(Icon::TRASH).clicked { self.ask = true }
//! let ask = Dialog::new("Delete the file?").message("It frees 740 MB.");
//! let ask = ask.button("Delete", ButtonRole::Destructive);
//! if ask.icon(Icon::TRASH).show(ui.id("delete"), &mut self.ask) == Some(Answer::Action) {
//!   self.delete();
//! }
//! ```
//!
//! Its keys, focus and fade are [Ui::dialog_behavior]: Return chooses the default button (the
//! action, or Cancel when the action is destructive; on Windows and Linux the focused button once
//! Tab reached one), Escape cancels, Tab and Shift-Tab move
//! between the field and the buttons, ringing the one focused (no ring on a button until then),
//! and focus stays in the dialog; it opens on the field, its text selected. The backdrop takes
//! the pointer, and a click on it does nothing, as on a macOS alert. While the field's input is
//! invalid ([Ui::invalid]), its message shows under it, and the action may be disabled
//! ([Dialog::disabled]): Return does nothing then, Cancel and Escape still answer.
//! It fades in, rising 8 points, over 120 ms of the runtime's clock. [Ui::modal] is the
//! backdrop and the card alone, for a dialog of the app's own over the same behaviour.

use super::a11y::LabeledPairRole;
use super::icon::Icon;
use super::widgets::{ButtonLook, Face, Variant, draw, look};
use super::{
  Button, ButtonConfiguration, ButtonStyle, ControlSize, Enabled, Float, Id, InnerResponse,
  Invalid, Role, State, Style, TextStyle, Theme, Ui, grow, pct, px,
};
use crate::menu::ButtonRole;
use crate::scene::alpha;
use crate::t;
use crate::text::Weight;
use crate::ui::UnitPoint;

/// Paint order of a dialog among overlays: over menus, under tooltips.
const MODAL_Z: i32 = 1500;
/// The button a dialog closed with ([Dialog::show]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Answer {
  /// Cancel, Escape, or Return in a destructive dialog.
  Cancel,
  /// The action: clicked, Space on it, or Return in a dialog that isn't destructive.
  Action,
}

/// A modal dialog in the theme's look ([super::Theme::dialog]); see the module's docs.
#[derive(Debug)]
pub struct Dialog<'s> {
  title: &'s str,
  message: &'s str,
  icon: Option<Icon>,
  /// The text a field edits, and its prompt.
  field: Option<(&'s mut String, &'s str)>,
  /// The buttons given: none is one OK, a cancel alone that one, an action Cancel beside it.
  action: Option<&'s str>,
  cancel: Option<&'s str>,
  /// The action's: [ButtonRole::Confirm] or [ButtonRole::Destructive].
  role: ButtonRole,
  /// The action disabled ([Dialog::disabled]).
  off: bool,
  width: f32,
}

impl<'s> Dialog<'s> {
  /// A dialog titled `title` with one "OK", as SwiftUI's `.alert(title)` with no actions; an
  /// action ([Dialog::button]) puts Cancel beside it.
  pub fn new(title: &'s str) -> Self {
    let (icon, role) = (None, ButtonRole::Confirm);
    let (action, cancel, field) = (None, None, None);
    Self { title, message: "", icon, field, action, cancel, role, off: false, width: 260.0 }
  }

  /// Text under the title, wrapping.
  pub fn message(self, message: &'s str) -> Self {
    Self { message, ..self }
  }

  /// An icon over the title, 64 points: the accent's, or red in a destructive dialog.
  pub fn icon(self, icon: Icon) -> Self {
    Self { icon: Some(icon), ..self }
  }

  /// A text field editing `text` under the message, `prompt` shown while it is empty, as a
  /// `TextField(prompt, text:)` among SwiftUI's alert's actions: the dialog opens on it, its text
  /// selected, and Return in it chooses the default button, Escape Cancel. The app reads `text`
  /// when the action answers ("Rename"). [Ui::invalid] on the dialog marks it invalid: its
  /// message under it (`id.key("field").key("error")`), in red after a warning mark, read as its
  /// error.
  ///
  /// ```ignore
  /// let error = name.contains('/').then_some("A name can't contain a slash.");
  /// Dialog::new("Rename").text_field(&mut name, "Name").show(ui.invalid(error), &mut open);
  /// ```
  pub fn text_field(self, text: &'s mut String, prompt: &'s str) -> Self {
    Self { field: Some((text, prompt)), ..self }
  }

  /// A button by its role, as SwiftUI's alert's `Button(label, role:)`: [ButtonRole::Cancel]
  /// keeps things (alone if it is all); any other is the action beside Cancel, Return's in the
  /// accent ([ButtonRole::Confirm]) or red with Return keeping things ([ButtonRole::Destructive]).
  pub fn button(self, label: &'s str, role: ButtonRole) -> Self {
    match role {
      ButtonRole::Cancel => Self { cancel: Some(label), ..self },
      role => Self { action: Some(label), role, ..self },
    }
  }

  /// Disables the action beside Cancel when `yes`, as SwiftUI's `.disabled` on an alert's
  /// button: while the field's input is invalid, or empty. Dimmed, it takes no click and no
  /// focus, and Return chooses nothing while it is the default; Cancel and Escape still answer.
  /// A lone button stays enabled.
  ///
  /// ```ignore
  /// let d = Dialog::new("Rename").text_field(&mut name, "Name").button("Rename", ButtonRole::Confirm);
  /// d.disabled(name.trim().is_empty()).show(ui, &mut open);
  /// ```
  pub fn disabled(self, yes: bool) -> Self {
    Self { off: yes, ..self }
  }

  /// The card's width, 260 by default, a macOS alert's; at most the window's less 32.
  pub fn width(self, w: f32) -> Self {
    Self { width: w, ..self }
  }

  /// Shows it while `open`, as SwiftUI's `isPresented`: the answer once a button closed it
  /// (`open` is then false). Its buttons are `id.key("cancel")` and `id.key("action")`, its
  /// field `id.key("field")`; a lone button answers as itself, Escape and Return alike.
  pub fn show(self, ui: &mut Ui, open: &mut bool) -> Option<Answer> {
    // The values put for it reach its card, and end with it when it is closed.
    ui.group(|ui| self.build(ui, open))
  }

  fn build(self, ui: &mut Ui, open: &mut bool) -> Option<Answer> {
    let t = ui.theme();
    let id = ui.take_id();
    let (cancel, action, field) = (id.key("cancel"), id.key("action"), id.key("field"));
    let destructive = self.role == ButtonRole::Destructive;
    // The buttons shown, Cancel first, each with its answer.
    let ok = t!("OK").as_str();
    let shown = match (self.action, self.cancel) {
      (None, None) => vec![(action, Answer::Action, ok)],
      (None, Some(c)) => vec![(cancel, Answer::Cancel, c)],
      (Some(a), c) => {
        vec![
          (cancel, Answer::Cancel, c.unwrap_or(t!("Cancel").as_str())),
          (action, Answer::Action, a),
        ]
      }
    };

    let ids: Vec<Id> = shown.iter().map(|b| b.0).collect();
    let default = if destructive { 0 } else { ids.len() - 1 };
    let has_field = self.field.as_ref().map(|_| field);
    // The action disabled beside Cancel; a lone button never is.
    let off = |a: Answer| self.off && a == Answer::Action && shown.len() > 1;
    let offs: Vec<bool> = shown.iter().map(|b| off(b.1)).collect();
    let b = ui.dialog_behavior(id, open, has_field, &ids, &offs, default, 0);
    if let Some(i) = b.chosen {
      return Some(shown[i].1);
    }

    if !*open {
      return None;
    }

    let w = self.width.min(ui.size().w - 32.0).max(160.0);
    let tone = if destructive { t.danger } else { t.accent };
    let card = t.dialog().w(px(w));
    let text = dialog_look(&t, ButtonRole::Cancel).text;
    // Side by side while both labels fit half the row with 16 at each side, as macOS's alerts;
    // else stacked.
    let half = (w - card.pad[1] - card.pad[3] - 8.0) / 2.0;
    let fits = |ui: &mut Ui, label: &str| ui.measure(label, text) + 2.0 * 16.0 <= half;
    let stack = shown.len() > 1 && !shown.iter().all(|b| fits(ui, b.2));
    ui.a11y_label(self.title).modal(id, b.shown, card, |ui| {
      // The icon at the card's padding: the margin in its view box brings its ink in line
      // with the text, 6 further in.
      if let Some(icon) = self.icon {
        ui.col(Style::new().pads([0.0, 0.0, 8.0, 0.0]), |ui| {
          ui.icon(icon.default_stroke(1.3), 64.0, tone)
        });
      }

      ui.col(Style::new().w(grow()).pads([0.0, 6.0, 16.0, 6.0]), |ui| {
        // Bold, as NSAlert's title: heavier than the theme's semibold.
        ui.text(self.title, TextStyle::new(t.bold.weight(Weight::Bold), t.text).line_h(16.0));
        if !self.message.is_empty() {
          ui.el(Style::new().h(px(10.0)));
          ui.text(self.message, t.body().line_h(16.0));
        }
      });

      // Invalid ([Ui::invalid]), its message under it, its error.
      if let Some((text, prompt)) = self.field {
        let error = ui.environment_value::<Invalid>().0.filter(|e| !e.is_empty());
        ui.col(Style::new().w(grow()).pads([0.0, 0.0, 16.0, 0.0]).gap(6.0), |ui| {
          ui.a11y_labeled_pair(LabeledPairRole::Content, field, |ui| {
            ui.with_id(field).text_field(text, prompt)
          });
          if let Some(e) = &error {
            let style = TextStyle::new(t.small, t.danger).line_h(14.0);
            ui.error_message(field, e, Style::new().w(grow()).pad_xy(6.0, 0.0), style);
          }
        });
      }

      let role = |a: Answer| if a == Answer::Cancel { ButtonRole::Cancel } else { self.role };
      let button = |ui: &mut Ui, &(id, a, label): &(Id, Answer, &str)| {
        _ = Button::new(label).role(role(a)).show(ui.with_id(id).disabled(off(a)))
      };
      let s = Style::new().w(grow());
      let ui = ui.button_style(&DialogButton);
      // Stacked, the action on top.
      match stack {
        false => _ = ui.row(s.gap(8.0), |ui| shown.iter().for_each(|b| button(ui, b))),
        true => _ = ui.col(s.gap(6.0), |ui| shown.iter().rev().for_each(|b| button(ui, b))),
      }
    });
    None
  }
}

/// A dialog's button by its role, a macOS 26 alert's ([dialog_look]).
struct DialogButton;

impl ButtonStyle for DialogButton {
  fn make_body(&self, ui: &mut Ui<'_>, mut c: ButtonConfiguration<'_>) {
    let s = dialog_look(&ui.theme(), c.role().unwrap_or(ButtonRole::Confirm));
    let hot = ui.ctl_hot(c.id(), c.is_hovered());
    draw(ui, Face::of(&c), s, hot, false, |ui, s| c.label(ui, s));
  }
}

/// A dialog's button by its role, a macOS 26 alert's: a capsule 28 high filling its share of the
/// row, in the body font, padded 12; Cancel a translucent grey of the text over the card, the
/// action the accent, or red when destructive.
fn dialog_look(t: &Theme, role: ButtonRole) -> ButtonLook {
  let h = 28.0;
  let cancel = role == ButtonRole::Cancel;
  let v = if cancel { Variant::Bordered } else { Variant::Prominent };
  let s = look(t, v, Some(role), ControlSize::Regular);
  let frame = s.frame.border(0.0, [0.0; 4]).h(px(h)).radius(h / 2.0).pad_xy(12.0, 0.0);
  let s = ButtonLook { frame: frame.w(grow()), text: s.text.font(t.font), ..s };
  if !cancel {
    return s;
  }

  let (k, c) = (if t.scheme.is_dark() { 0.09 } else { 0.07 }, t.text);
  ButtonLook { bg: alpha(c, k), hover: alpha(c, k + 0.04), pressed: alpha(c, k + 0.1), ..s }
}

impl Ui<'_> {
  /// The backdrop of a modal dialog `id` over the whole window (`id.key("backdrop")`: it takes
  /// the pointer, so nothing under it is hovered, clicked or scrolled) and the card in the
  /// middle in `card`, built by `f`; `shown` (0 to 1, [Ui::dialog_behavior]'s) fades both in, the
  /// card rising into place. The card is a modal dialog to assistive technology. Built anywhere in
  /// the view, it is placed on the window and enables its widgets though a disabled scope is
  /// around it. Returns the card's response and what `f` returned.
  pub fn modal<R>(
    &mut self,
    id: Id,
    shown: f32,
    card: Style,
    f: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<R> {
    let scrim = self.theme().scrim();
    let cover = Style::new().size(pct(100.0), pct(100.0)).tab_focusable_quiet();
    let cover = cover.bg(alpha(scrim, scrim[3] * shown));
    self.a11y(id.key("card"), Role::Dialog).state(State::Modal, true);
    let at = Float::window()
      .attach(UnitPoint::CENTER)
      .anchor(UnitPoint::CENTER)
      .offset(0.0, if self.accessibility_reduce_motion() { 0.0 } else { (1.0 - shown) * 8.0 });
    let card = card.opacity(shown);
    // The values put for it reach the card past the backdrop.
    self.group(|ui| {
      ui.with_id(id.key("backdrop")).float(Float::window().z(MODAL_Z)).el(cover);
      ui.with_id(id.key("card")).float(at.z(MODAL_Z + 1)).environment(Enabled(true)).col(card, f)
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::a11y::Action;
  use crate::app::{App, Cx, Event};
  use crate::keys::{Binding, CMD, Command, Os, Shortcut};
  use crate::scene::Size;
  use crate::{Harness, Modifiers, NamedKey};

  /// A dialog over an app that binds Cmd-Z and hears every key and command.
  #[derive(Default)]
  struct Under {
    open: bool,
    heard: usize,
  }

  impl App for Under {
    fn keymap(&self) -> &[Binding] {
      const KEYS: &[Binding] = &[Binding::new(Shortcut::char('z').cmd(), Command::Action("undo"))];
      KEYS
    }

    fn event(&mut self, _: &mut Cx, ev: &Event) -> bool {
      let heard = matches!(ev, Event::Command(_) | Event::KeyDown(_) | Event::Text(_));
      self.heard += heard as usize;
      heard
    }

    fn view(&mut self, ui: &mut Ui) {
      Dialog::new("Sure?").button("OK", ButtonRole::Confirm).show(ui.id("d"), &mut self.open);
    }
  }

  #[test]
  fn nothing_under_a_dialog_hears_its_keys() {
    let mut h = Harness::new(Under { open: true, heard: 0 }, Size::new(400.0, 300.0), 1.0);
    let d = Id::of("d");

    // The app's binding, a command from elsewhere, a letter: none reaches the app.
    h.key('z', CMD);
    h.event(Event::Command(Command::Action("undo")));
    h.key('a', Modifiers::empty());
    assert_eq!(h.app().heard, 0);

    // Tab and Shift-Tab cycle the buttons, one step each, from a button too.
    let tab = |h: &mut Harness<Under>, mods| h.key(NamedKey::Tab, mods);
    tab(&mut h, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(d.key("cancel")));
    tab(&mut h, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(d.key("action")));
    tab(&mut h, Modifiers::SHIFT);
    assert_eq!(h.focus_id(), Some(d.key("cancel")));
    tab(&mut h, Modifiers::SHIFT);
    assert_eq!(h.focus_id(), Some(d.key("action")));
    h.key('a', Modifiers::empty());
    assert_eq!(h.app().heard, 0);

    // Closed, the app has its keys back.
    h.key(NamedKey::Escape, Modifiers::empty());
    h.frame();
    assert!(!h.app().open);
    h.key('z', CMD);
    assert_eq!(h.app().heard, 1);
  }

  /// A dialog renaming a document over an app that binds Cmd-K and hears every key and command.
  struct Rename {
    open: bool,
    name: String,
    answer: Option<Answer>,
    heard: usize,
  }

  impl Rename {
    fn harness() -> Harness<Self> {
      let app = Rename { open: true, name: "Untitled".into(), answer: None, heard: 0 };
      let mut h = Harness::new(app, Size::new(400.0, 300.0), 1.0);
      h.frame();
      h
    }
  }

  impl App for Rename {
    fn keymap(&self) -> &[Binding] {
      const KEYS: &[Binding] = &[Binding::new(Shortcut::char('k').cmd(), Command::Action("k"))];
      KEYS
    }

    fn event(&mut self, _: &mut Cx, ev: &Event) -> bool {
      let heard = matches!(ev, Event::Command(_) | Event::KeyDown(_) | Event::Text(_));
      self.heard += heard as usize;
      heard
    }

    fn view(&mut self, ui: &mut Ui) {
      let d = Dialog::new("Rename").text_field(&mut self.name, "Name");
      let d = d.button("Rename", ButtonRole::Confirm);
      self.answer = d.show(ui.id("d"), &mut self.open).or(self.answer);
    }
  }

  /// The dialog opens on its field, its text selected: typing replaces it, keys type and move in
  /// it, and nothing under the dialog hears them; Tab and Shift-Tab cycle the field and the
  /// buttons, a click in the field stays, and Return in it answers with the action.
  #[test]
  fn a_dialog_field_types_and_answers_with_return() {
    let mut h = Rename::harness();
    let d = Id::of("d");
    assert_eq!(h.focus_id(), Some(d.key("field")));
    h.type_text("Ann");
    h.key('a', Modifiers::empty());
    h.key('k', CMD);
    h.key(NamedKey::ArrowLeft, Modifiers::empty());
    h.key('x', Modifiers::empty());
    assert_eq!((h.app().name.as_str(), h.app().heard), ("Annxa", 0));

    let tab = |h: &mut Harness<Rename>, mods| h.key(NamedKey::Tab, mods);
    for to in ["cancel", "action", "field"] {
      tab(&mut h, Modifiers::empty());
      assert_eq!(h.focus_id(), Some(d.key(to)));
    }

    tab(&mut h, Modifiers::SHIFT);
    assert_eq!(h.focus_id(), Some(d.key("action")));

    h.click_id(d.key("field"));
    h.frame();
    assert_eq!((h.app().open, h.focus_id()), (true, Some(d.key("field"))));
    h.key(NamedKey::Enter, Modifiers::empty());
    h.frame();
    let app = h.app();
    assert_eq!((app.open, app.answer, app.name.as_str()), (false, Some(Answer::Action), "Annxa"));
    assert_eq!(app.heard, 0);
  }

  /// Escape in the field cancels; Return that ends an input method's composition there only
  /// ends it.
  #[test]
  fn a_dialog_field_cancels_with_escape_and_keeps_a_composition_s_return() {
    let mut h = Rename::harness();
    h.ime_mark("に");
    h.key(NamedKey::Enter, Modifiers::empty());
    h.frame();
    assert_eq!((h.app().open, h.app().answer), (true, None), "the composition ended, no more");
    h.key(NamedKey::Escape, Modifiers::empty());
    h.frame();
    assert_eq!((h.app().open, h.app().answer), (false, Some(Answer::Cancel)));
  }

  /// Assistive technology's cancel, which comes as Escape alone, cancels from the field too.
  #[test]
  fn a_client_cancels_a_dialog_from_its_field() {
    let mut h = Rename::harness();
    let dialog = h.find_all(Role::Dialog).first().map(|d| d.id).expect("a dialog");
    assert!(h.act(dialog, Action::Cancel));
    h.frame();
    assert_eq!((h.app().open, h.app().answer), (false, Some(Answer::Cancel)));
  }

  /// A dialog naming a folder, marked invalid ([Ui::invalid]) while the name has a slash, its
  /// action disabled then or while the name is empty.
  struct Folder {
    open: bool,
    name: String,
    answer: Option<Answer>,
  }

  impl App for Folder {
    fn view(&mut self, ui: &mut Ui) {
      let error = self.name.contains('/').then_some("A name can't contain a slash.");
      let off = error.is_some() || self.name.trim().is_empty();
      let d = Dialog::new("New Folder").text_field(&mut self.name, "Name");
      let d = d.button("Create", ButtonRole::Confirm).disabled(off);
      self.answer = d.show(ui.invalid(error).id("d"), &mut self.open).or(self.answer);
    }
  }

  /// Its action disabled, Return in the field, a click on it and Space do nothing, Tab passes it
  /// by; valid again, Return creates. Escape cancels while it is disabled.
  #[test]
  fn a_disabled_action_takes_no_return() {
    let app = Folder { open: true, name: "Untitled".into(), answer: None };
    let mut h = Harness::new(app, Size::new(400.0, 300.0), 1.0);
    h.frame();
    h.frame();
    let (d, enter) =
      (Id::of("d"), |h: &mut Harness<Folder>| h.key(NamedKey::Enter, Modifiers::empty()));
    let (field, cancel, action) = (d.key("field"), d.key("cancel"), d.key("action"));
    h.type_text("a/b");
    h.frame();
    assert!(h.a11y().contains(r#"button "Create" disabled"#), "{}", h.a11y());

    enter(&mut h);
    h.click_id(action);
    h.frame();
    assert_eq!((h.app().open, h.app().answer, h.focus_id()), (true, None, Some(field)));

    // Tab goes from the field to Cancel and back, never to the action.
    for want in [cancel, field, cancel] {
      h.key(NamedKey::Tab, Modifiers::empty());
      assert_eq!(h.focus_id(), Some(want));
    }

    // Valid again, from the field: Return creates.
    h.key(NamedKey::Tab, Modifiers::SHIFT);
    h.key('a', CMD);
    h.type_text("ab");
    h.frame();
    enter(&mut h);
    h.frame();
    assert_eq!(
      (h.app().open, h.app().answer, h.app().name.as_str()),
      (false, Some(Answer::Action), "ab")
    );
  }

  /// A Return right after the key that made the input invalid, before a frame, chooses nothing;
  /// right after the one that made it valid again, it creates.
  #[test]
  fn return_before_a_frame_meets_the_state_just_given() {
    let app = Folder { open: true, name: "Untitled".into(), answer: None };
    let mut h = Harness::new(app, Size::new(400.0, 300.0), 1.0);
    h.frame();
    h.type_text("a/b");
    h.key(NamedKey::Enter, Modifiers::empty());
    assert_eq!((h.app().open, h.app().answer), (true, None));

    h.key('a', CMD);
    h.type_text("ab");
    h.key(NamedKey::Enter, Modifiers::empty());
    h.frame();
    assert_eq!((h.app().open, h.app().answer), (false, Some(Answer::Action)));
  }

  /// Escape and Cancel answer while the action is disabled; an empty name disables it too.
  #[test]
  fn a_disabled_action_still_cancels() {
    for key in [None, Some(NamedKey::Escape)] {
      let app = Folder { open: true, name: "Untitled".into(), answer: None };
      let mut h = Harness::new(app, Size::new(400.0, 300.0), 1.0);
      h.frame();
      h.frame();
      h.key(NamedKey::Backspace, Modifiers::empty());
      h.frame();
      assert!(h.a11y().contains(r#"button "Create" disabled"#), "{}", h.a11y());
      match key {
        Some(k) => _ = h.key(k, Modifiers::empty()),
        None => _ = h.click_id(Id::of("d").key("cancel")),
      }

      h.frame();
      assert_eq!((h.app().open, h.app().answer), (false, Some(Answer::Cancel)), "{key:?}");
    }
  }

  /// Invalid, the message shows under the field, which keeps its place, the buttons going down
  /// for it; the field reads it as its error, the text not again.
  #[test]
  fn an_invalid_dialog_field_has_its_message_under_it() {
    let app = Folder { open: true, name: "Untitled".into(), answer: None };
    let mut h = Harness::new(app, Size::new(400.0, 300.0), 1.0);
    h.frame();
    h.frame();
    let (d, field) = (Id::of("d"), Id::of("d").key("field"));
    let error = field.key("error");
    let (at, action) = (h.rect(field).unwrap(), h.rect(d.key("action")).unwrap());
    assert!(h.rect(error).is_none());
    h.type_text("a/b");
    h.frame();

    let (text, card) = (h.rect(error).unwrap(), h.rect(d.key("card")).unwrap());
    let field_now = h.rect(field).unwrap();
    assert_eq!((field_now.x, field_now.w), (at.x, at.w), "the field keeps its width");
    assert!(text.y >= field_now.y + field_now.h && text.x > at.x, "{at:?} {text:?}");
    assert!(text.x + text.w <= card.x + card.w, "inside the card");
    let below = h.rect(d.key("action")).unwrap();
    assert!(below.y >= text.y + text.h && below.y > action.y, "{action:?} {below:?}");
    let tree = h.a11y();
    let read =
      r#"text field "Name" value "a/b" focused invalid error "A name can't contain a slash.""#;
    assert!(tree.lines().any(|l| l.trim() == read), "{tree}");
    assert!(!tree.contains("static text \"A name"), "read once:\n{tree}");
  }

  /// Labelled by role: Cancel's own label, a destructive action, Return keeping things.
  struct Roles(bool, Option<Answer>);

  impl App for Roles {
    fn view(&mut self, ui: &mut Ui) {
      let d = Dialog::new("Discard?").button("Keep", ButtonRole::Cancel);
      let d = d.button("Discard", ButtonRole::Destructive);
      self.1 = d.show(ui.id("d"), &mut self.0).or(self.1);
    }
  }

  #[test]
  fn dialog_buttons_take_their_labels_by_role() {
    let mut h = Harness::new(Roles(true, None), Size::new(400.0, 300.0), 1.0);
    h.frame();
    let tree = h.a11y();
    assert!(tree.contains(r#"button "Keep""#) && tree.contains(r#"button "Discard""#), "{tree}");
    h.key(NamedKey::Enter, Modifiers::empty());
    h.frame();
    assert_eq!(h.app().1, Some(Answer::Cancel), "Return keeps things");
  }

  /// Return chooses the default button on macOS wherever the focus is; on Windows and Linux
  /// Enter chooses the focused button once Tab reached one, as their dialogs.
  #[test]
  fn enter_chooses_the_focused_button_on_windows_and_linux() {
    for os in [Os::Mac, Os::Windows, Os::Linux] {
      let mut h = Harness::new(Roles(true, None), Size::new(400.0, 300.0), 1.0);
      h.set_os(os);
      h.frame();
      h.frame();
      h.key(NamedKey::Tab, Modifiers::empty());
      assert_eq!(h.focus_id(), Some(Id::of("d").key("action")), "{os:?}");
      h.key(NamedKey::Enter, Modifiers::empty());
      h.frame();
      let answer = if os == Os::Mac { Answer::Cancel } else { Answer::Action };
      assert_eq!((h.app().0, h.app().1), (false, Some(answer)), "{os:?}");
    }
  }

  /// Given no action, one OK, which Escape and Return both answer.
  struct Told(bool, Option<Answer>);

  impl App for Told {
    fn view(&mut self, ui: &mut Ui) {
      self.1 =
        Dialog::new("Booked").message("For tomorrow.").show(ui.id("d"), &mut self.0).or(self.1);
    }
  }

  #[test]
  fn a_dialog_with_no_action_tells_with_one_ok() {
    for key in [NamedKey::Enter, NamedKey::Escape] {
      let mut h = Harness::new(Told(true, None), Size::new(400.0, 300.0), 1.0);
      h.frame();
      let tree = h.a11y();
      assert!(tree.contains(r#"button "OK""#) && !tree.contains("Cancel"), "{tree}");
      let (ok, card) =
        (h.rect(Id::of("d").key("action")).unwrap(), h.rect(Id::of("d").key("card")));
      assert!(ok.w > card.unwrap().w - 40.0, "across the card: {ok:?}");
      h.key(key, Modifiers::empty());
      h.frame();
      assert_eq!((h.app().0, h.app().1), (false, Some(Answer::Action)), "{key:?}");
    }
  }

  /// With motion reduced a dialog's card fades in where it stays; else it rises there.
  #[test]
  fn a_dialog_rises_unless_motion_is_reduced() {
    use crate::app::Appearance;
    for reduce in [false, true] {
      let mut h = Harness::new(Told(true, None), Size::new(400.0, 300.0), 1.0);
      h.event(Event::Appearance(Appearance::LIGHT.with_reduce_motion(reduce)));
      h.frame();
      let top = |h: &Harness<Told>| h.rect(Id::of("d").key("card")).unwrap().y;
      let first = top(&h);
      h.wait(std::time::Duration::from_millis(500));
      assert_eq!(top(&h) == first, reduce, "reduce motion {reduce}: {first}");
    }
  }

  /// The values put for a modal reach its card past the backdrop: its size, and enabled in a
  /// disabled container.
  #[test]
  fn a_modals_values_reach_its_card() {
    use std::time::Duration;

    use crate::ui::{ControlSize, UiState};
    let mut ui = Ui::new(UiState::default(), Size::new(200.0, 200.0), None, Duration::ZERO);
    let mut seen = None;
    ui.disabled(true).col(Style::new(), |ui| {
      ui.control_size(ControlSize::Small).modal(Id::of("d"), 1.0, Style::new(), |ui| {
        seen = Some((ui.environment_value::<ControlSize>(), ui.environment_value::<Enabled>()));
      });
    });
    assert_eq!(seen, Some((ControlSize::Small, Enabled(true))));
  }
}
