// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Headless controls: what a widget does (hover, press, click, focus, keys, the value it edits)
//! without how it looks, for an app that draws its own. Every styled widget and container
//! ([super::widgets], [super::containers]) is one of these plus drawing from the theme; the rule
//! for a new one is the same: its input in a `*_behavior` here, its look over what that returns
//! (a [Behavior] for most) beside the other looks.
//!
//! ```ignore
//! let b = ui.button_behavior(Id::of("play"));
//! let fill = if b.pressed { DOWN } else if b.hovered { OVER } else { REST };
//! ui.control(&b).canvas(Style::new().w(px(32.0)).h(px(32.0)), move |f, r| {
//!   f.quad(Quad::new(r, fill).radius(16.0));
//! });
//! if b.clicked { self.play() }
//! ```
//!
//! A behaviour reads the input for its id before the element is built, as of the last frame and
//! the input since ([super::Ui::hovered] and the like), applies it and returns a [Behavior]. The
//! app then builds the element as the control's root with [Ui::control]: under its id, taking
//! focus by Tab while enabled, as AppKit's controls do, and showing the pointing hand over it.
//! [super::Ui::disabled] before the call disables it: no input is read, no hand. Hover fades are
//! the look's (`Ui::hot`). What each one covers, each in a module of its own here:
//!
//! - [Ui::button_behavior]: click, Space while focused (flashes it pressed), Enter too on Windows
//!   and Linux; the [Button] over it, drawn by a [ButtonStyle] ([Ui::button_style]);
//! - [Ui::toggle_behavior]: a button that flips a `bool`; [Ui::toggle] over it, drawn by a
//!   [ToggleStyle] ([Ui::toggle_style]);
//! - [Ui::disclosure_behavior]: a button that shows or hides content; the [DisclosureGroup] over
//!   it, drawn by a [DisclosureGroupStyle] ([Ui::disclosure_group_style]);
//! - [Ui::slider_behavior]: a drag along the element onto the nearest step if it has one, the
//!   arrows move a step or a twentieth, Page Up and Page Down a tenth, Home and End to the ends;
//!   the [Slider] over it, drawn by a [SliderStyle] ([Ui::slider_style]);
//! - [Ui::pick_behavior] (tabs, segmented control, toolbar tabs): one of `n` items by a click, the
//!   arrows step;
//! - [Ui::hotkey_recorder_behavior]: a recorder of a global hotkey ([crate::Hotkey]);
//! - [Ui::dialog_behavior]: a modal dialog's keys, focus trap and fade ([super::dialog]);
//! - [Ui::date_picker_behavior]: a date in segments, one selected and edited by its digits or the
//!   arrows, within a range; the [DatePicker] over it, drawn by a [DatePickerStyle]
//!   ([Ui::date_picker_style]);
//! - [Ui::split_behavior]: a divider's drag within both panes' minimums; the `Split` over it draws
//!   its divider by a [SplitStyle] ([Ui::split_style]);
//! - [Ui::scroll_behavior]: a scroll area's bars, a thumb dragged and a track clicked, shown while
//!   the content moves or the pointer comes in ([ScrollBehavior]); [Ui::scroll_area] draws them
//!   here, as the environment says ([ScrollerKnob]), since menus and lists scroll in it;
//! - [Ui::menu_popup] and [Ui::menu_item_behavior]: a menu's open state, placement, keys and items;
//!   [Ui::menu] and the context menus over them, drawn by a [MenuStyle] ([Ui::menu_style]);
//! - [Ui::pop_up_behavior]: a pop-up button, opened by a click, Space, Enter or the arrows, letters
//!   typed choosing an option ([TypeSelect]);
//! - the [Picker] over one of them, drawn by a [PickerStyle] ([Ui::picker_style]) that chooses its
//!   input: the pop-up's and its menu, or the segments' ([PickerConfiguration]);
//! - [Ui::list_behavior] and [Ui::list_rows]: a virtualized list's selection by the app's own row
//!   keys ([Selection]), keys and presses, and its rows in view, which the app draws; the [List]
//!   over them, drawn by a [ListStyle] ([Ui::list_style]);
//! - [Ui::help]'s tooltip: when it shows and where, drawn by a [HelpStyle] ([Ui::help_style]);
//! - [Ui::text_field_behavior] and [Ui::selectable_behavior]: text editing on the editing model
//!   (`Editor`), drawn by [Ui::field_text] ([FieldBehavior] has the details), with the edit menu
//!   ([Ui::edit_menu]); the [TextField] over it, drawn by a [TextFieldStyle]
//!   ([Ui::text_field_style]);
//! - [Ui::search_behavior]: a single-line field's, its text cleared by a ⊗ or Escape;
//! - [Ui::suggestions_behavior]: a list of suggestions under a field as the person types, its
//!   highlight moved by ↑ and ↓, a row picked by Enter, Tab or a click; drawn by
//!   [Ui::suggestion_list] in the environment's [MenuStyle];
//! - [Ui::token_field_behavior]: a single-line field's after the app's tokens, the text typed up to
//!   a comma or Enter made one by the app, a token selected by a click or the arrows and deleted;
//!   the [crate::TokenField] over it.
//!
//! The looks over them are the widgets' and the containers' ([super::widgets],
//! [super::containers]), which build on what is public here and in the core; but the scroll
//! area's, which is here.

mod button;
mod content;
mod date_picker;
mod dialog;
mod disclosure;
mod field;
mod help;
mod hotkey_recorder;
mod list;
mod list_style;
mod menu;
mod menu_style;
mod pick;
mod picker;
mod pop_up;
mod scroll;
mod search;
mod slider;
mod spell;
mod split;
mod suggestions;
mod text_field;
mod toggle;
mod token_field;

pub use button::{Button, ButtonConfiguration, ButtonStyle, PlainButtonStyle};
pub use content::Content;
pub use date_picker::{
  DatePicker, DatePickerBehavior, DatePickerConfiguration, DatePickerStyle, DateSegment, GridDay,
  MonthGrid, PlainDatePickerStyle,
};
pub use dialog::DialogBehavior;
pub use disclosure::{
  DisclosureGroup, DisclosureGroupConfiguration, DisclosureGroupStyle, PlainDisclosureGroupStyle,
};
pub(crate) use field::DrawnEditMenu;
pub use field::{EditMenu, Editing, FieldBehavior, FieldKind, FieldStyle};
pub use help::{HelpConfiguration, HelpStyle, PlainHelpStyle};
pub use list::{ListBehavior, ListRows, SectionHeader, Selection};
pub use list_style::{
  List, ListConfiguration, ListLayout, ListResponse, ListRowConfiguration, ListStyle,
  PlainListStyle, Row,
};
pub use menu::{MenuPlacement, TypeSelect};
pub use menu_style::{MenuItemConfiguration, MenuStyle, PlainMenuStyle};
pub use picker::{InlinePickerStyle, Picker, PickerConfiguration, PickerStyle, Tag};
pub use scroll::{ContentMarginPlacement, ScrollBar, ScrollBehavior, ScrollerKnob};
pub use slider::{PlainSliderStyle, Slider, SliderConfiguration, SliderStyle};
pub use split::{SplitBehavior, SplitConfiguration, SplitStyle};
pub use suggestions::{Suggestion, SuggestionsBehavior};
pub use text_field::{PlainTextFieldStyle, TextField, TextFieldConfiguration, TextFieldStyle};
pub use toggle::{PlainToggleStyle, ToggleConfiguration, ToggleStyle};
pub use token_field::TokenFieldBehavior;

use super::{Cursor, Enabled, Id, Response, Role, State, Style, Ui};
use crate::keys::{Command, Key, KeyEvent, Move, Os};
use crate::{Modifiers, NamedKey};

/// What a control got this frame, read before it is built; see the module's docs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Behavior {
  pub id: Id,
  /// Disabled by [Ui::disabled]: no input was read and the rest is false.
  pub disabled: bool,
  pub hovered: bool,
  /// A button held on it with the pointer over it, or the key that activated it flashing it.
  pub pressed: bool,
  /// A button went down on it and is held, wherever the pointer is (drags).
  pub held: bool,
  /// Focused in the key window: when to draw a focus ring of its own.
  pub focused: bool,
  /// Clicked with the left button, or activated by Space (a push button by Enter too on Windows
  /// and Linux).
  pub clicked: bool,
  /// The value it edits changed, written back already.
  pub changed: bool,
  /// Chosen or highlighted: the selected tab, a menu's highlighted item.
  pub on: bool,
}

impl Behavior {
  /// A part of a control that doesn't take focus itself (a tab, a menu's item): the pointing
  /// hand while enabled.
  pub const fn pointer(&self, s: Style) -> Style {
    if self.disabled { s } else { s.cursor(Cursor::Pointer) }
  }
}

impl Ui<'_> {
  /// Makes the next element control `b`'s root: under its id ([Ui::with_id]), taking focus by Tab
  /// ([Ui::focusable]) and showing the pointing hand ([Ui::pointer_style]) while enabled, unless
  /// the app set its own on the control; disabled, neither, whatever its style or the app asks, so
  /// Tab passes it by.
  pub fn control(&mut self, b: &Behavior) -> &mut Self {
    self.control_root(b.id, b.disabled, Cursor::Pointer)
  }

  /// [Ui::control] for control `id`, `cursor` over it while enabled (a text field's I-beam).
  fn control_root(&mut self, id: Id, disabled: bool, cursor: Cursor) -> &mut Self {
    let mods = self.take_kept_modifiers(id);
    let (focus, pointer) = match disabled {
      true => (Some(false), Some(Cursor::Inherit)),
      false => (self.next_focus.or(mods.focus), self.next_cursor.or(mods.cursor)),
    };

    self.next_focus = focus.or(Some(true));
    self.next_cursor = pointer.or(Some(cursor));
    self.next_frame = self.next_frame.or(mods.frame);
    self.with_id(id)
  }

  /// Whether Space was pressed on `id` (focused), or Enter alone when `enter`, which flashes it
  /// pressed; another key goes on unused, Space with Cmd, Ctrl or Alt too (Alt-Space opens the
  /// window menu on Windows). A key something built before used (a dialog around it) stays used.
  fn activated(&mut self, id: Id, enter: bool) -> bool {
    let space = |k: KeyEvent| k.key == Key::Char(' ') && (k.mods - Modifiers::SHIFT).is_empty();
    let enter = |k: KeyEvent| enter && k.key == Key::Named(NamedKey::Enter) && k.mods.is_empty();
    match self.key_unused(id) {
      Some(k) if space(k) || enter(k) => {
        self.flash(id);
        true
      }
      Some(_) => {
        self.pass(id);
        false
      }
      None => false,
    }
  }

  /// The disabled flag and autofocus for `id`, recorded for assistive technology as `role`
  /// ([Ui::a11y]), and the focus and pointer the app set for its root ([Ui::focusable]); a
  /// disabled behaviour, or `None` to read input. Disabled or not focusable while focused, it
  /// gives focus up: its keys no longer route through it.
  fn begin(&mut self, id: Id, role: Role) -> Option<Behavior> {
    // Autofocus reads the disabled and focusable flags, so before they are taken.
    self.take_autofocus(id);
    let off = !self.environment_value::<Enabled>().0;
    let focusable = self.take_control_modifiers(id, off);
    self.a11y(id, role).state(State::Disabled, off);
    if (off || !focusable) && self.focused(id) {
      self.focus(None);
    }

    off.then_some(Behavior { id, disabled: true, ..Behavior::default() })
  }

  /// Builds the body of control `id` with `f`, which builds the control's root first: a style
  /// handed [Ui::control]'s `ui` builds its root with it. Checked in a debug build.
  pub(crate) fn root_first<R>(&mut self, id: Id, f: impl FnOnce(&mut Self) -> R) -> R {
    let root = self.st.tree.nodes.len();
    let r = f(self);
    let n = self.st.tree.nodes.get(root);
    debug_assert!(n.is_some_and(|n| n.id == id), "a style builds its control's root first");
    r
  }

  /// Builds the body of control `id` with `f` in a [Ui::group], its root anywhere in it: what is
  /// built around the root never takes its id by its place. Checked in a debug build.
  pub(crate) fn control_body<R>(&mut self, id: Id, f: impl FnOnce(&mut Self) -> R) -> R {
    let root = self.st.tree.nodes.len();
    self.st.roots.push(id);
    let r = self.group(f);
    self.st.roots.retain(|&k| k != id);
    let built = self.st.tree.nodes[root..].iter().any(|n| n.id == id);
    debug_assert!(built, "a style builds its control's root");
    r
  }

  /// Control `b`'s response once built: its click and change this frame; disabled, neither
  /// hovered, pressed nor focused, as it read no input, though the tree's hit is under it.
  pub(crate) fn control_response(&self, b: &Behavior) -> Response {
    let mut r = self.st.response(b.id);
    (r.clicked, r.changed) = (b.clicked, b.changed);
    if b.disabled {
      (r.hovered, r.pressed, r.focused) = (false, false, false);
    }

    r
  }

  /// Pointer state of `id`, without keys.
  fn pointer_state(&self, id: Id) -> Behavior {
    Behavior {
      id,
      hovered: self.hovered(id),
      pressed: self.pressed(id),
      held: self.held(id),
      focused: self.focus_visible(id),
      clicked: self.clicked(id),
      ..Behavior::default()
    }
  }

  /// Gives `id` the key presses while it has focus before any binding of its own, of its
  /// ancestors or of the app (the crate's doc has the order), this frame: a hotkey recorder
  /// recording, a modal dialog. A key it doesn't use goes on as usual.
  pub fn grab_keys(&mut self, id: Id) {
    self.st.grab = Some(id);
  }

  /// Keeps Tab and Shift-Tab among the elements inside `id` (not `id` itself) this frame: a
  /// popover's box, whose cover keeps the pointer off what is under it.
  pub fn keep_focus_in(&mut self, id: Id) {
    self.st.focus_in = Some(id);
  }

  /// Grabs the keys for `id` as [Ui::grab_keys] does, and keeps to it what it doesn't use: its
  /// own bindings and the text input get that, nothing above it or under it nor the app (a modal
  /// dialog's focus: its field types, nothing under it hears).
  pub(crate) fn grab_modal(&mut self, id: Id) {
    (self.st.grab, self.st.modal) = (Some(id), true);
  }

  /// A button: hover, press, and a click or Space while focused; Enter too on Windows and
  /// Linux, as their push buttons take it (on macOS Return is the default button's).
  pub fn button_behavior(&mut self, id: Id) -> Behavior {
    let enter = self.st.os != Os::Mac;
    self.press_behavior(id, enter)
  }

  /// [Ui::button_behavior], activated by Enter only where `enter`: a check box or a disclosure
  /// takes Space alone, as on every platform but GTK.
  fn press_behavior(&mut self, id: Id, enter: bool) -> Behavior {
    if let Some(b) = self.begin(id, Role::Button) {
      return b;
    }

    let mut b = self.pointer_state(id);
    b.clicked |= self.activated(id, enter);
    b
  }

  /// A step from the arrows while `id` has focus, as the platform's commands, along x and y on
  /// the screen: `[-1, 0]` for Left, `[1, 0]` Right, `[0, -1]` Up, `[0, 1]` Down; each caller
  /// says which way is forward (a tab list's Down). Other commands go on unused.
  fn arrows(&mut self, id: Id) -> [i32; 2] {
    match self.command(id) {
      Some(Command::Move(Move::Left, _)) => [-1, 0],
      Some(Command::Move(Move::Right, _)) => [1, 0],
      Some(Command::Move(Move::Up, _)) => [0, -1],
      Some(Command::Move(Move::Down, _)) => [0, 1],
      Some(_) => {
        self.pass(id);
        [0, 0]
      }
      None => [0, 0],
    }
  }
}

#[cfg(test)]
mod tests {
  use std::time::Duration;

  use super::*;
  use crate::app::{App, Cx, Event};
  use crate::scene::{Color, Quad, Size};
  use crate::ui::px;
  use crate::{Harness, NamedKey};

  const REST: Color = [0.2, 0.2, 0.2, 1.0];
  const OVER: Color = [0.0, 0.0, 1.0, 1.0];
  const DOWN: Color = [1.0, 0.0, 0.0, 1.0];

  /// A round button the app draws itself, on the button's behaviour.
  #[derive(Default)]
  struct Round {
    plays: usize,
    off: bool,
  }

  impl App for Round {
    fn view(&mut self, ui: &mut Ui) {
      let b = ui.disabled(self.off).button_behavior(Id::of("play"));
      let fill = match (b.pressed, b.hovered) {
        (true, _) => DOWN,
        (_, true) => OVER,
        _ => REST,
      };

      let s = Style::new().w(px(40.0)).h(px(40.0));
      ui.control(&b).canvas(s, move |f, r| f.quad(Quad::new(r, fill).radius(20.0)));
      if b.clicked {
        self.plays += 1;
      }
    }
  }

  #[test]
  fn a_custom_drawn_button_on_the_behaviour() {
    let mut h = Harness::new(Round::default(), Size::new(100.0, 100.0), 1.0);
    let px = |h: &mut Harness<Round>| h.render().pixel(20.0, 20.0);
    assert_eq!(px(&mut h), [51, 51, 51, 255]);

    // Hovered, held, clicked: the app's colours under the pointing hand, one play.
    h.move_to(20.0, 20.0);
    assert_eq!(px(&mut h), [0, 0, 255, 255]);
    assert_eq!(h.cursor(), Cursor::Pointer);
    h.press(20.0, 20.0);
    assert_eq!(px(&mut h), [255, 0, 0, 255]);
    h.release(20.0, 20.0);
    assert_eq!(h.app().plays, 1);

    // Tab focuses it, Space plays and flashes it pressed.
    h.leave();
    h.key(NamedKey::Tab, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(Id::of("play")));
    h.key(Key::Char(' '), Modifiers::empty());
    assert_eq!(h.app().plays, 2);
    assert_eq!(px(&mut h), [255, 0, 0, 255]);

    // Space again before the flash ends: pressed until the second one ends, then at rest.
    h.wait(Duration::from_millis(80));
    h.key(Key::Char(' '), Modifiers::empty());
    h.wait(Duration::from_millis(60));
    assert_eq!(px(&mut h), [255, 0, 0, 255]);
    h.wait(Duration::from_millis(100));
    assert_eq!((px(&mut h), h.app().plays), ([51, 51, 51, 255], 3));

    // Alt-Space is the window menu's on Windows: it goes on unused.
    assert!(!h.key(Key::Char(' '), Modifiers::ALT));
    assert_eq!(h.app().plays, 3);

    // Disabled while focused: focus goes, no input, no hand, and Tab passes it by.
    h.app_mut().off = true;
    h.redraw();
    h.frame();
    assert_eq!(h.focus_id(), None);
    h.move_to(21.0, 20.0);
    assert_eq!(h.cursor(), Cursor::Arrow);
    h.click(20.0, 20.0);
    assert_eq!(h.app().plays, 3);
    h.key(NamedKey::Tab, Modifiers::empty());
    assert_eq!(h.focus_id(), None);
  }

  /// A round button and a check box the app draws, each a 20-point square.
  #[derive(Default)]
  struct PlayCheck {
    plays: usize,
    on: bool,
  }

  impl App for PlayCheck {
    fn view(&mut self, ui: &mut Ui) {
      let sq = Style::new().w(px(20.0)).h(px(20.0));
      let b = ui.button_behavior(Id::of("play"));
      let fill = if b.pressed { DOWN } else { REST };
      ui.control(&b).canvas(sq, move |f, r| f.quad(Quad::new(r, fill)));
      self.plays += b.clicked as usize;
      let t = ui.toggle_behavior(Id::of("check"), &mut self.on);
      ui.control(&t).el(sq);
    }
  }

  /// Enter activates a focused push button on Windows and Linux, flashing it pressed, as their
  /// buttons take it; on macOS it goes on unused (Return is the default button's). A check box
  /// takes Space alone everywhere.
  #[test]
  fn enter_activates_a_push_button_on_windows_and_linux() {
    for os in [Os::Mac, Os::Windows, Os::Linux] {
      let mut h = Harness::new(PlayCheck::default(), Size::new(100.0, 100.0), 1.0);
      h.set_os(os);
      h.frame();
      h.key(NamedKey::Tab, Modifiers::empty());
      assert_eq!(h.focus_id(), Some(Id::of("play")));
      let pc = os != Os::Mac;
      assert_eq!(h.key(NamedKey::Enter, Modifiers::empty()), pc, "{os:?}");
      assert_eq!(h.app().plays, pc as usize, "{os:?}");
      let down = if pc { [255, 0, 0, 255] } else { [51, 51, 51, 255] };
      assert_eq!(h.render().pixel(10.0, 10.0), down, "{os:?}: flashed pressed");

      // With a modifier it goes on; the check box keeps Space alone.
      h.key(NamedKey::Enter, Modifiers::SHIFT);
      h.key(NamedKey::Tab, Modifiers::empty());
      h.key(NamedKey::Enter, Modifiers::empty());
      assert_eq!((h.app().plays, h.app().on), (pc as usize, false), "{os:?}");
      h.key(Key::Char(' '), Modifiers::empty());
      assert!(h.app().on, "{os:?}");
    }
  }

  /// A button, and a timer a second away that the app sets on T.
  struct Alarm;

  impl App for Alarm {
    fn event(&mut self, cx: &mut Cx, ev: &Event) -> bool {
      let Event::KeyDown(k) = ev else { return false };
      if k.key != Key::Char('t') {
        return false;
      }

      cx.after(Duration::from_secs(1));
      true
    }

    fn view(&mut self, ui: &mut Ui) {
      let b = ui.button_behavior(Id::of("ok"));
      ui.control(&b).el(Style::new().w(px(20.0)).h(px(20.0)));
    }
  }

  #[test]
  fn a_flash_keeps_the_apps_timer() {
    let mut h = Harness::new(Alarm, Size::new(100.0, 100.0), 1.0);
    h.key(NamedKey::Tab, Modifiers::empty());
    h.key(Key::Char('t'), Modifiers::empty());
    h.key(Key::Char(' '), Modifiers::empty());
    // The flash's frame comes first, then the timer's, which it did not replace.
    assert_eq!(h.due_in(), Some(Duration::from_millis(120)));
    h.wait(Duration::from_millis(200));
    assert_eq!(h.due_in(), Some(Duration::from_millis(800)));
    assert!(h.wait(Duration::from_millis(800)) > 0);
    assert!(!h.needs_frame() && h.due_in().is_none());
  }

  /// A disabled control whose own style asks for focus, then an enabled one.
  struct Pair;

  impl App for Pair {
    fn view(&mut self, ui: &mut Ui) {
      let sq = Style::new().w(px(20.0)).h(px(20.0));
      let a = ui.disabled(true).button_behavior(Id::of("a"));
      ui.control(&a).el(sq.tab_focusable().cursor(Cursor::Pointer));
      // Built under its id without [Ui::control]: disabled all the same.
      let d = ui.disabled(true).button_behavior(Id::of("d"));
      ui.with_id(d.id).el(sq.tab_focusable().cursor(Cursor::Pointer));
      let c = ui.button_behavior(Id::of("c"));
      ui.control(&c).el(sq);
    }
  }

  /// Two controls whose behaviours both run before their roots are built, as a split's divider
  /// after a button in its first pane: each root keeps what the app set on it.
  struct Ahead;

  impl App for Ahead {
    fn view(&mut self, ui: &mut Ui) {
      let sq = Style::new().w(px(20.0)).h(px(20.0));
      let a = ui.focusable(false).button_behavior(Id::of("a"));
      let b = ui.pointer_style(Cursor::Crosshair).button_behavior(Id::of("b"));
      ui.row(Style::new(), |ui| {
        ui.control(&a).el(sq);
        ui.control(&b).el(sq);
      });
    }
  }

  #[test]
  fn controls_built_after_their_behaviours_keep_their_modifiers() {
    let mut h = Harness::new(Ahead, Size::new(100.0, 100.0), 1.0);
    h.move_to(10.0, 10.0);
    assert_eq!(h.cursor(), Cursor::Pointer);
    h.move_to(30.0, 10.0);
    assert_eq!(h.cursor(), Cursor::Crosshair);
    h.key(NamedKey::Tab, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(Id::of("b")));
    h.key(NamedKey::Tab, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(Id::of("b")), "a is not in Tab order");
  }

  #[test]
  fn tab_passes_a_disabled_control_by_whatever_its_style() {
    let mut h = Harness::new(Pair, Size::new(100.0, 100.0), 1.0);
    h.move_to(10.0, 10.0);
    assert_eq!(h.cursor(), Cursor::Arrow);
    h.move_to(10.0, 30.0);
    assert_eq!(h.cursor(), Cursor::Arrow);
    h.key(NamedKey::Tab, Modifiers::empty());
    assert_eq!(h.focus_id(), Some(Id::of("c")));
  }
}
