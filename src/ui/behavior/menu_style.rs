// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Menus over their behaviour, drawn by the environment's [MenuStyle], as SwiftUI's `Menu` and
//! `.menuStyle`: a button with a chevron after its label that opens a menu of items ([Ui::menu],
//! [Ui::menu_item], [Ui::menu_indicator]), and the context menu of any element from a [Menu]
//! ([Ui::context_menu]), the platform's own in a window and drawn in the harness. The style
//! builds a menu's box and each item from a [MenuItemConfiguration]; [PlainMenuStyle] unless the
//! shell put its own (the theme's).
//!
//! ```ignore
//! ui.id("view").menu("View", |ui| {
//!   if ui.menu_item("Zoom In").clicked { self.zoom += 1 }
//!   ui.disabled(self.zoom == 0).menu_item("Actual Size");
//! });
//!
//! struct Slate;
//!
//! impl MenuStyle for Slate {
//!   fn panel(&self, _: &Ui) -> Style {
//!     Style::new().pad(4.0).radius(6.0).bg(SLATE).border(1.0, EDGE)
//!   }
//!
//!   fn make_item(&self, ui: &mut Ui, c: MenuItemConfiguration) {
//!     let bg = if c.is_highlighted() { ACCENT } else { [0.0; 4] };
//!     let s = Style::new().w(grow()).h(px(24.0)).pad_xy(8.0, 0.0).bg(bg);
//!     ui.row(s, |ui| ui.text(c.label(), TEXT));
//!   }
//! }
//!
//! ui.menu_style(&Slate).id("more").menu("More", |ui| _ = ui.menu_item("Copy"));
//! ```
//!
//! The behaviour is [Ui::menu_popup] (open state, placement, keys, type-select) and
//! [Ui::menu_item_behavior] (an item's place, highlight and run); the menus the OS shows (a
//! window's context menus, the menu bar) are its own, not styled.

use super::Content;
use super::button::{build_label, plain_text};
use crate::icon::Icon;
use crate::menu::{ButtonRole, Item, Menu};
use crate::scene::{Point, alpha};
use crate::ui::behavior::MenuPlacement;
use crate::ui::{
  Align, Behavior, Button, Cursor, Enabled, EnvironmentValue, Id, InnerResponse, NativeMenu,
  Response, Role, State, Style, TextStyle, Ui, Visibility, grow, px,
};

/// How a drawn menu looks: its box ([MenuStyle::panel]) and its items ([MenuStyle::make_item]),
/// the lines between groups of items and the titles of sections. SwiftUI's `MenuStyle` styles a
/// menu's control and leaves its list to the system; nimbo draws the list, so its style is the
/// list's, the control a button in the environment's [crate::ButtonStyle], as SwiftUI's
/// `.button` menu style. Chosen with [Ui::menu_style] as `&'static`, a unit struct's `&MyStyle`.
pub trait MenuStyle: 'static {
  /// The menu's box, a column of its items: padding, ground, border, corners and shadow. The menu
  /// adds its least width (its control's, or 160) and its place; its items scroll inside the
  /// padding when the window is too low for them.
  fn panel(&self, ui: &Ui<'_>) -> Style;

  /// Builds the item `config` describes: its root first, which takes the item's id and, while
  /// it is enabled, the pointing hand, then what it shows in it.
  fn make_item(&self, ui: &mut Ui<'_>, config: MenuItemConfiguration<'_>);

  /// A line between two groups of items, under the labels when `checks` (the menu has a column
  /// of check marks), else across; by default a hairline of the colour scheme's ink.
  fn make_divider(&self, ui: &mut Ui<'_>, checks: bool) {
    let line = alpha(plain_text(ui, 1.0).color, 0.12);
    let pads = if checks { [4.0, 8.0, 4.0, 28.0] } else { [4.0, 8.0, 4.0, 8.0] };
    ui.row(Style::new().w(grow()).pads(pads), |ui| {
      ui.el(Style::new().w(grow()).h(px(1.0)).bg(line));
    });
  }

  /// A section's title (a submenu's label over its items), under the labels when `checks`; by
  /// default in the colour scheme's secondary ink.
  fn make_header(&self, ui: &mut Ui<'_>, title: &str, checks: bool) {
    let s =
      Style::new().w(grow()).h(px(24.0)).pads([0.0, 8.0, 0.0, if checks { 28.0 } else { 8.0 }]);
    let text = plain_text(ui, 0.5).line_limit(1);
    ui.row(s.align(Align::Start, Align::Center), |ui| ui.text(title, text));
  }
}

/// What a [MenuStyle] draws of an item: its state this frame, its label, its shortcut, its check
/// mark and its icon.
#[non_exhaustive]
#[derive(Debug)]
pub struct MenuItemConfiguration<'s> {
  b: Behavior,
  label: &'s str,
  subtitle: &'s str,
  shortcut: &'s str,
  role: Option<ButtonRole>,
  checks: bool,
  checked: bool,
  icons: bool,
  icon: Option<Icon>,
}

impl<'s> MenuItemConfiguration<'s> {
  /// Item `b` showing `label`, with no shortcut, role, check mark or icon.
  pub(crate) fn new(b: Behavior, label: &'s str) -> Self {
    let (checks, checked, icons) = (false, false, false);
    let (subtitle, shortcut) = ("", "");
    Self { b, label, subtitle, shortcut, role: None, checks, checked, icons, icon: None }
  }

  /// With `subtitle` under its label: a suggestion's second line ([Ui::suggestion_list]).
  pub(crate) fn with_subtitle(self, subtitle: &'s str) -> Self {
    Self { subtitle, ..self }
  }

  /// In a menu with a check column, checked or not.
  pub(crate) fn check(self, checked: bool) -> Self {
    Self { checks: true, checked, ..self }
  }

  /// In a menu with an icon column, showing `icon` in it or none.
  pub(crate) fn image(self, icon: Option<Icon>) -> Self {
    Self { icons: true, icon, ..self }
  }

  pub(crate) fn with_key(self, shortcut: &'s str, role: Option<ButtonRole>) -> Self {
    Self { shortcut, role, ..self }
  }

  /// The item's id, its root's: for the style's own fades.
  pub fn id(&self) -> Id {
    self.b.id
  }

  /// Under the pointer, or reached by the menu's keys or by letters typed: what Enter runs.
  pub fn is_highlighted(&self) -> bool {
    self.b.on
  }

  /// Not disabled ([Ui::disabled]): it can be chosen, and is drawn so.
  pub fn is_enabled(&self) -> bool {
    !self.b.disabled
  }

  pub fn label(&self) -> &'s str {
    self.label
  }

  /// A second line under the label, in secondary text, as SwiftUI's second `Text` in a menu's
  /// button: a suggestion's address under its name ([Ui::suggestion_list]); empty for none.
  pub fn subtitle(&self) -> &'s str {
    self.subtitle
  }

  /// Its keyboard shortcut as the menu bar shows it (`⌘C`), empty for none.
  pub fn shortcut(&self) -> &'s str {
    self.shortcut
  }

  /// What it does ([crate::Item::role]): the theme draws a destructive one red.
  pub fn role(&self) -> Option<ButtonRole> {
    self.role
  }

  /// The menu has a column of check marks before the labels: one of its items can be on (a
  /// toggle, the picker's selected option).
  pub fn has_check_column(&self) -> bool {
    self.checks
  }

  /// Its check mark shows.
  pub fn is_checked(&self) -> bool {
    self.checked
  }

  /// The menu has a column of icons before the labels, after the check marks: one of its items
  /// shows one ([crate::Item::icon]).
  pub fn has_icon_column(&self) -> bool {
    self.icons
  }

  /// The item's icon, for the icon column; `None` leaves its place empty.
  pub fn icon(&self) -> Option<Icon> {
    self.icon
  }
}

/// A box on the colour scheme's ground with a hairline edge, the highlighted item on a grey of
/// its ink, a check mark as ✓: the default under the shell's.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlainMenuStyle;

impl MenuStyle for PlainMenuStyle {
  fn panel(&self, ui: &Ui<'_>) -> Style {
    let ink = plain_text(ui, 1.0).color;
    let ground = if ui.color_scheme().is_dark() { [0.0, 0.0, 0.0, 1.0] } else { [1.0; 4] };
    Style::new().pad(4.0).radius(6.0).bg(ground).border(1.0, alpha(ink, 0.15))
  }

  fn make_item(&self, ui: &mut Ui<'_>, c: MenuItemConfiguration<'_>) {
    let text = plain_text(ui, if c.is_enabled() { 0.85 } else { 0.25 }).line_limit(1);
    let bg = if c.is_highlighted() { alpha(text.color, 0.1) } else { [0.0; 4] };
    let s = Style::new().w(grow()).pad_xy(8.0, 0.0).gap(4.0).radius(4.0).bg(bg);
    let s = if c.subtitle().is_empty() { s.h(px(24.0)) } else { s.min_h(24.0).pad_xy(8.0, 4.0) };
    let (checked, icon) = (if c.is_checked() { "✓" } else { "" }, c.icon());
    ui.row(s.align(Align::Start, Align::Center), |ui| {
      if c.has_check_column() {
        ui.row(Style::new().w(px(16.0)), |ui| ui.text(checked, text));
      }

      if c.has_icon_column() {
        ui.canvas(Style::new().w(px(16.0)).h(px(16.0)), move |f, r| {
          if let Some(icon) = icon {
            icon.default_stroke(1.6).draw(f, r, text.color);
          }
        });
      }

      let faint = text.color(alpha(text.color, text.color[3] * 0.6));
      match c.subtitle() {
        "" => ui.text(c.label(), text),
        sub => {
          _ = ui.col(Style::new().w(grow()), |ui| {
            ui.text(c.label(), text);
            ui.text(sub, faint);
          })
        }
      }

      if !c.shortcut().is_empty() {
        ui.el(Style::new().w(grow()).min_w(20.0));
        ui.text(c.shortcut(), faint);
      }
    });
  }
}

/// [PlainMenuStyle] where neither a container nor the window nor the shell put one.
impl EnvironmentValue for &'static dyn MenuStyle {
  fn default_value(_: &Ui) -> Self {
    &PlainMenuStyle
  }
}

/// Whether a menu's button shows its indicator ([Ui::menu_indicator]).
#[derive(Clone, Copy)]
struct MenuIndicator(Visibility);

/// [Visibility::Automatic] outside a [Ui::menu_indicator].
impl EnvironmentValue for MenuIndicator {
  fn default_value(_: &Ui) -> Self {
    Self(Visibility::Automatic)
  }
}

impl Ui<'_> {
  /// Draws the menus of the next control, or of every control built in the next container, in
  /// `style`, as SwiftUI's `.menuStyle`: `ui.menu_style(&Slate).menu("More", |ui| …)`.
  pub fn menu_style(&mut self, style: &'static dyn MenuStyle) -> &mut Self {
    self.environment(style)
  }

  /// Shows or hides the chevron after the label of the next menu, or of every menu in the next
  /// container, as SwiftUI's `.menuIndicator`: [Visibility::Automatic] shows it, as macOS does,
  /// in a toolbar too; [Visibility::Hidden] leaves the plain button (an overflow `⋯`).
  pub fn menu_indicator(&mut self, visibility: Visibility) -> &mut Self {
    self.environment(MenuIndicator(visibility))
  }

  /// Item `c` in the environment's [MenuStyle]: its root under its id, the pointing hand on it
  /// while enabled.
  pub(crate) fn menu_item_body(&mut self, c: MenuItemConfiguration) {
    let style = self.environment_value::<&dyn MenuStyle>();
    let id = c.id();
    if c.is_enabled() {
      self.pointer_style(Cursor::Pointer);
    }

    self.root_first(id, |ui| style.make_item(ui.with_id(id), c));
  }
}

impl Ui<'_> {
  /// A button that opens a menu of `items` ([Ui::menu_item]) under it, as SwiftUI's `Menu`: in
  /// the environment's [crate::ButtonStyle], a chevron after its label ([Ui::menu_indicator]),
  /// the menu in its [MenuStyle]. Its response, and what `items` returned while the menu is open.
  pub fn menu<'s, R>(
    &mut self,
    label: impl Into<Content<'s>>,
    items: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<Option<R>> {
    let label = label.into();
    // The values put for it reach its items too.
    self.group(|ui| {
      let id = ui.take_id();
      let off = !ui.environment_value::<Enabled>().0;
      let r = match ui.environment_value::<MenuIndicator>().0 {
        Visibility::Hidden => Button::new(label).show(ui.with_id(id)),
        Visibility::Automatic | Visibility::Visible => {
          // An icon alone names it, as it names a button.
          let name = if let Content::Icon(i) = label { i.name() } else { None };
          let r = Button::new(move |ui: &mut Ui, s| indicated(ui, label, s)).show(ui.with_id(id));
          if let Some((a, n)) = ui.a11y_of(id).zip(name) {
            a.name_or(n);
          }

          r
        }
      };

      // Disabled while open, it closes.
      let toggle = r.clicked || off && ui.menu_open(id);
      let panel = ui.environment_value::<&dyn MenuStyle>().panel(ui).min_w(160.0);
      let mut inner = None;
      ui.menu_popup(id, toggle, MenuPlacement::Below, panel, |ui| inner = Some(items(ui)));
      InnerResponse { response: r, inner }
    })
  }

  /// An item of a menu ([Ui::menu_item_behavior]), drawn by the environment's [MenuStyle]: in
  /// the theme's, highlighted in the accent under the pointer or by the menu's keys, dimmed when
  /// disabled.
  pub fn menu_item(&mut self, label: &str) -> Response {
    let id = self.take_id();
    let b = self.menu_item_behavior(id, label);
    self.menu_item_body(MenuItemConfiguration::new(b, label));
    let mut r = self.st.response(id);
    r.clicked = b.clicked;
    r
  }
}

/// `label` then a chevron pointing down in `s`, macOS 27's at 13 points: ink 7.5 by 4.5 stroked
/// 1.4, half a point under the middle, at the end of a room 20 wide (SwiftUI's `Menu("Actions")`
/// is 24 wider than its `Button`); AppKit's ends 10.5 from the button's end, this one 12.
fn indicated(ui: &mut Ui, label: Content, s: TextStyle) {
  build_label(ui, None, label, s);
  let (k, c) = (s.font.size / 13.0, s.color);
  let size = Style::new().w(px((20.0 * k).round())).h(px((6.0 * k).round()));
  ui.canvas(size, move |f, r| {
    let (cx, cy) = (r.x + r.w - 3.7 * k, r.y + r.h / 2.0 + 0.5 * k);
    let p = |x: f32, y: f32| Point::new(cx + x * k, cy + y * k);
    f.polyline(&[p(-3.0, -1.5), p(0.0, 1.5), p(3.0, -1.5)], 1.4 * k, c);
  });
}

impl Ui<'_> {
  /// The context menu of the element `id`, built before or after it: a secondary press on it or
  /// inside it ([Ui::context_press]) opens `menu()` at the pointer (the closure runs only then,
  /// and while a drawn one is open); returns the id of the item chosen. In a window the
  /// platform shows its own menu ([Ui::native_menu]), free to go past the window's edges, and
  /// the answer comes in a later pass as [crate::Event::Menu]; in the harness it is drawn
  /// ([Ui::menu_popup] of `id` at the point) in the environment's [MenuStyle]: a check column,
  /// headers, shortcuts at the right, destructive items red, a submenu's items under its label;
  /// each item `id.key(item.id)`.
  pub fn context_menu<A: Clone + 'static>(
    &mut self,
    id: Id,
    menu: impl FnOnce() -> Menu<A>,
  ) -> Option<A> {
    let at = self.context_press(id);
    self.context_menu_at(id, at, menu)
  }

  /// [Ui::context_menu] opened at `at` by a behaviour that saw the press itself (a field's edit
  /// menu, [crate::EditMenu]).
  pub fn context_menu_at<A: Clone + 'static>(
    &mut self,
    id: Id,
    at: Option<Point>,
    menu: impl FnOnce() -> Menu<A>,
  ) -> Option<A> {
    // Run once, by the platform's menu or the drawn one.
    let mut menu = Some(menu);
    let mut build = || menu.take().map_or_else(Menu::default, |m| m());
    self.group(|ui| match ui.native_menu(id, at, &mut build) {
      NativeMenu::Unavailable => ui.drawn_context_menu(id, at, build),
      NativeMenu::Unanswered => None,
      NativeMenu::Answered(a) => a,
    })
  }

  /// [Ui::context_menu_at] drawn: where the platform shows none ([NativeMenu::Unavailable]).
  pub(crate) fn drawn_context_menu<A: Clone + 'static>(
    &mut self,
    id: Id,
    at: Option<Point>,
    menu: impl FnOnce() -> Menu<A>,
  ) -> Option<A> {
    let menu = (at.is_some() || self.menu_open(id)).then(|| menu().tagged());
    let has = |f: fn(&Item<usize>) -> bool| menu.as_ref().is_some_and(|m| any(&m.0.items, f));
    let cols = (has(|it| matches!(it, Item::Toggle { .. })), has(|it| it.image().is_some()));
    let (place, mut chosen) = (MenuPlacement::At(at.unwrap_or_default()), None);
    let panel = self.environment_value::<&dyn MenuStyle>().panel(self).min_w(160.0);
    self.menu_popup(id, at.is_some(), place, panel, |ui| {
      for it in menu.iter().flat_map(|m| &m.0.items) {
        ui.model_item(id, it, cols, true, &mut chosen);
      }
    });
    chosen.and_then(|i| menu.and_then(|m| m.1.get(i).cloned()))
  }

  /// An item of a drawn context menu from its model: a divider, a section's title, a submenu's
  /// label with its items under it, or a button or toggle `id.key(("item", n))` of action
  /// number `n` with its check and icon columns where the menu has them (`cols`), its label (red
  /// when destructive) and its shortcut; `chosen` takes its number when clicked. Under a disabled
  /// submenu (`on` false) none is.
  fn model_item(
    &mut self,
    id: Id,
    it: &Item<usize>,
    cols: (bool, bool),
    on: bool,
    chosen: &mut Option<usize>,
  ) {
    let (check, icons) = cols;
    let style = self.environment_value::<&dyn MenuStyle>();
    if let Item::Divider = it {
      return style.make_divider(self, check);
    }

    // Under the check column, the item's text.
    let Some(&n) = it.action() else {
      style.make_header(self, it.label(), check);
      if let Item::Submenu { menu, enabled, .. } = it {
        for sub in &menu.items {
          self.model_item(id, sub, cols, on && *enabled, chosen);
        }
      }

      return;
    };

    // Named by its label alone, its shortcut apart as in the OS's menus.
    let (item, label) = (id.key(("item", n)), it.label());
    let off = !(on && it.is_enabled());
    let b = self.a11y_label(label).disabled(off).menu_item_behavior(item, label);
    self.a11y(item, Role::MenuItem).state(State::Selected, it.is_on());
    let (key, role) = (it.key_label(), it.is_destructive().then_some(ButtonRole::Destructive));
    let c = MenuItemConfiguration::new(b, label).with_key(&key, role);
    let c = if check { c.check(it.is_on()) } else { c };
    self.menu_item_body(if icons { c.image(it.image()) } else { c });
    if b.clicked {
      *chosen = Some(n);
    }
  }
}

/// Whether any of `items` is one `f` says, in a submenu too: the menu has a column for check
/// marks then, or for icons.
fn any(items: &[Item<usize>], f: fn(&Item<usize>) -> bool) -> bool {
  items.iter().any(|it| match it {
    Item::Submenu { menu, .. } => f(it) || any(&menu.items, f),
    _ => f(it),
  })
}

#[cfg(test)]
mod tests {
  use std::time::Duration;

  use super::*;
  use crate::app::{App, Event, MouseButton, Phase};
  use crate::harness::Image;
  use crate::scene::{Color, Rect, Size};
  use crate::ui::{ControlSize, Cursor, Style, Tag, TextStyle, px};
  use crate::{Harness, Modifiers, NamedKey};

  const PANEL: Color = [0.0, 0.0, 1.0, 1.0];
  const REST: Color = [0.0, 1.0, 0.0, 1.0];
  const HOT: Color = [1.0, 0.0, 0.0, 1.0];
  const OFF: Color = [1.0, 1.0, 0.0, 1.0];
  const LINE: Color = [1.0, 0.0, 1.0, 1.0];

  /// A menu inside a scroll area over tall content; its items count their runs.
  #[derive(Default)]
  struct Menus {
    runs: [usize; 3],
    off: bool,
  }

  impl App for Menus {
    fn view(&mut self, ui: &mut Ui) {
      ui.id("area").scroll_area(Style::new().w(grow()).h(grow()), |ui| {
        ui.el(Style::new().w(px(10.0)).h(px(150.0)));
        ui.disabled(self.off).id("menu").menu("Menu", |ui| {
          for (i, name) in ["one", "two", "three"].into_iter().enumerate() {
            if ui.disabled(i == 1).id(name).menu_item(name).clicked {
              self.runs[i] += 1;
            }
          }
        });
        ui.el(Style::new().w(px(10.0)).h(px(2000.0)));
      });
    }
  }

  #[test]
  fn the_wheel_scrolls_nothing_under_an_open_menu() {
    let mut h = Harness::new(Menus::default(), Size::new(400.0, 300.0), 1.0);
    let (menu, area) = (Id::of("menu"), Id::of("area"));
    let wheel = |h: &mut Harness<Menus>, x: f32, y: f32| {
      let (pos, delta, mods) = (Point::new(x, y), Point::new(0.0, -100.0), Modifiers::empty());
      h.event(Event::Scroll {
        pos,
        delta,
        precise: false,
        phase: Phase::None,
        momentum: Phase::None,
        mods,
      });
      h.wait(Duration::from_millis(500));
    };

    // A wheel's momentum still running as it opens stops.
    wheel(&mut h, 350.0, 250.0);
    let at = h.scroll(area).unwrap().offset.y;
    assert!(at > 0.0);
    h.click_id(menu);
    h.frame();
    h.frame();
    assert_eq!(h.focus_id(), Some(menu.key("menu")));

    // Over the open menu, or the cover around it: nothing under them scrolls.
    let r = h.rect(Id::of("one")).unwrap();
    wheel(&mut h, r.x + 5.0, r.y + 5.0);
    wheel(&mut h, 350.0, 250.0);
    assert_eq!(h.scroll(area).unwrap().offset.y, at);

    // The pointer highlights an item; Down skips the disabled one; Enter runs it.
    h.move_to(r.x + 5.0, r.y + 5.0);
    h.frame();
    h.key(NamedKey::ArrowDown, Modifiers::empty());
    h.key(NamedKey::Enter, Modifiers::empty());
    h.frame();
    assert_eq!(h.app().runs, [0, 0, 1]);
    assert!(h.rect(menu.key("menu")).is_none() && h.focus_id().is_none());

    // Its button disabled while it is open, it closes.
    h.click_id(menu);
    h.frame();
    h.frame();
    h.app_mut().off = true;
    h.frame();
    h.frame();
    assert!(h.rect(menu.key("menu")).is_none());
  }

  /// A menu with a label longer than its window is wide.
  struct Wide;

  impl App for Wide {
    fn view(&mut self, ui: &mut Ui) {
      ui.id("m").menu("Menu", |ui| {
        ui.menu_item(
          "A label far longer than this narrow window is wide, which ends in an ellipsis",
        );
      });
    }
  }

  #[test]
  fn a_menu_is_no_wider_than_its_window() {
    let mut h = Harness::new(Wide, Size::new(200.0, 200.0), 1.0);
    h.click_id(Id::of("m"));
    h.frame();
    h.frame();
    let m = h.rect(Id::of("m").key("menu")).unwrap();
    assert!(m.x >= 0.0 && m.x + m.w <= 200.0, "{m:?}");
  }

  /// Menus named by a text, by a gear and by what a closure builds, their indicators hidden
  /// while `hidden`; the gear's item counts its runs.
  #[derive(Default)]
  struct Labels {
    hidden: bool,
    runs: usize,
  }

  impl App for Labels {
    fn view(&mut self, ui: &mut Ui) {
      let shown = if self.hidden { Visibility::Hidden } else { Visibility::Automatic };
      ui.menu_indicator(shown).row(Style::new().gap(20.0).pad(10.0), |ui| {
        ui.id("text").menu("Actions", |ui| _ = ui.menu_item("Copy"));
        ui.id("gear").menu(Icon::GEAR, |ui| {
          if ui.id("copy").menu_item("Copy").clicked {
            self.runs += 1;
          }
        });
        let sort = |ui: &mut Ui, s: TextStyle| ui.text("Sort", s);
        ui.id("built").menu(sort, |ui| _ = ui.menu_item("Name"));
      });
      // Outside the container: its own.
      ui.id("after").menu("After", |ui| _ = ui.menu_item("Copy"));
    }
  }

  /// The ink around `x` points into `r`, from 6 over its middle to 6 under: far from its fill.
  fn band(img: &Image, r: Rect, x: f32) -> bool {
    let at = |x: f32, dy: f32| img.pixel(r.x + x, r.y + r.h / 2.0 + dy)[0];
    (-12..12).any(|dy| at(x, dy as f32 / 2.0).abs_diff(at(4.0, 0.0)) > 60)
  }

  /// Whether `r` ends in the indicator: a chevron pointing down, its middle 15.7 from the end
  /// (the style's 12, then half its ink), and nothing after it.
  fn chevron_ends(img: &Image, r: Rect) -> bool {
    let ink = |x: f32, dy: f32| {
      let at = |x: f32, dy: f32| img.pixel(r.x + x, r.y + r.h / 2.0 + dy)[0];
      at(x, dy).abs_diff(at(4.0, 0.0)) > 60
    };
    let cx = r.w - 15.7;
    let down = ink(cx, 2.0) && !ink(cx, -1.5) && ink(cx - 3.0, -1.0) && ink(cx + 3.0, -1.0);
    down && !band(img, r, r.w - 11.0)
  }

  /// Each menu's label, a text, an icon or a closure's, then the chevron of macOS's pull-down,
  /// 24 points wider than the plain button the hidden indicator leaves; named by its label
  /// either way. The gear's: the icon, nothing, then the chevron, 63 wide; it opens on a click.
  #[test]
  fn every_menu_label_shows_the_indicator_unless_hidden() {
    let mut h = Harness::new(Labels::default(), Size::new(400.0, 200.0), 2.0);
    h.frame();
    let ids = ["text", "gear", "built"].map(Id::of);
    let names = |h: &Harness<Labels>| {
      ["Actions", "Settings", "Sort"].map(|n| h.find(Role::Button, n).map(|e| e.id))
    };
    let shown = ids.map(|id| h.rect(id).unwrap());
    let img = h.render();
    assert!(shown.iter().all(|&r| chevron_ends(&img, r)), "{shown:?}");
    assert!(chevron_ends(&img, h.rect(Id::of("after")).unwrap()), "outside the container too");
    assert_eq!(names(&h), ids.map(Some), "{}", h.a11y());

    // The gear's: its icon, the gap and the room, then the chevron.
    let g = shown[1];
    assert_eq!((g.h, g.w), (shown[0].h, 63.0));
    assert!((15..27).any(|x| band(&img, g, x as f32)), "the icon");
    assert!(!(28..42).any(|x| band(&img, g, x as f32)), "nothing between");

    h.app_mut().hidden = true;
    h.frame();
    let hidden = ids.map(|id| h.rect(id).unwrap());
    let img = h.render();
    for i in [0, 2] {
      let r = hidden[i];
      assert!(!(1..12).any(|x| band(&img, r, r.w - x as f32)), "no chevron: {r:?}");
      assert_eq!(shown[i].w - r.w, 24.0);
    }

    assert_eq!(hidden[1].w, hidden[1].h, "an icon alone, a square button");
    assert_eq!(names(&h), ids.map(Some), "{}", h.a11y());
    assert!(chevron_ends(&img, h.rect(Id::of("after")).unwrap()), "hidden in the container only");

    h.click_id(Id::of("gear"));
    h.frame();
    h.frame();
    h.click_id(Id::of("copy"));
    h.frame();
    assert_eq!(h.app().runs, 1);
  }

  /// An element whose context menu has a disabled submenu, its items "a" and "b".
  #[derive(Default)]
  struct Sub {
    chosen: Option<String>,
  }

  impl App for Sub {
    fn view(&mut self, ui: &mut Ui) {
      let el = ui.id("el").el(Style::new().w(px(100.0)).h(px(40.0)));
      let items = vec![Item::button("a", "A"), Item::button("b", "B")];
      let sub = Item::submenu("Sub", Menu::new(items)).enabled(false);
      if let Some(item) = ui.context_menu(el.id, || Menu::new(vec![Item::button("x", "X"), sub])) {
        self.chosen = Some(item.to_owned());
      }
    }
  }

  #[test]
  fn a_disabled_submenus_items_are_disabled_when_drawn() {
    let mut h = Harness::new(Sub::default(), Size::new(300.0, 300.0), 1.0);
    h.right_click(50.0, 20.0);
    h.frame();
    h.frame();
    let dump = h.a11y();
    assert!(dump.contains("menu item \"A\" disabled"), "{dump}");
    assert!(dump.contains("menu item \"X\"") && !dump.contains("\"X\" disabled"), "{dump}");
    h.click_menu_item("A");
    h.frame();
    assert_eq!(h.app().chosen, None);
  }

  /// A button inside an element with a menu; its clicks counted.
  #[derive(Default)]
  struct Boxed {
    clicks: usize,
  }

  impl App for Boxed {
    fn view(&mut self, ui: &mut Ui) {
      let r = ui.id("box").row(Style::new().w(px(200.0)).h(px(60.0)).pad(10.0), |ui| {
        if ui.id("b").button("B").clicked {
          self.clicks += 1;
        }
      });
      ui.context_menu(r.response.id, || Menu::new(vec![Item::button("x", "X")]));
    }
  }

  #[test]
  fn a_control_click_on_a_button_is_no_click_on_the_mac() {
    use crate::keys::Os;
    let mut h = Harness::new(Boxed::default(), Size::new(300.0, 300.0), 1.0);
    h.set_os(Os::Mac);
    h.set_native_menus(true);
    h.frame();

    let r = h.rect(Id::of("b")).unwrap();
    let pos = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
    let button = MouseButton::Left;
    h.move_to(pos.x, pos.y);
    for mods in [Modifiers::CONTROL, Modifiers::CONTROL | Modifiers::SHIFT] {
      h.event(Event::MouseDown { pos, button, clicks: 1, mods });
      h.frame();
      h.event(Event::MouseUp { pos, button, mods });
      h.frame();
      assert!(h.context_menu(None).is_some(), "{mods:?}: the box's menu");
      h.frame();
      assert_eq!(h.app().clicks, 0, "{mods:?}");
    }

    h.click(pos.x, pos.y);
    h.frame();
    assert_eq!(h.app().clicks, 1, "a plain click still clicks");
  }

  /// An element with a menu, built only while `shown`, its state kept meanwhile.
  struct Gone {
    shown: bool,
  }

  impl App for Gone {
    fn view(&mut self, ui: &mut Ui) {
      if !self.shown {
        // Kept as a hidden tab keeps its page.
        ui.retain(Id::of("el"));
        return;
      }

      let el = ui.id("el").el(Style::new().w(px(100.0)).h(px(40.0)));
      ui.context_menu(el.id, || Menu::new(vec![Item::button("x", "X")]));
    }
  }

  #[test]
  fn a_native_menu_answered_while_its_element_is_gone_is_closed() {
    let mut h = Harness::new(Gone { shown: true }, Size::new(300.0, 300.0), 1.0);
    h.set_native_menus(true);
    h.frame();
    h.right_click(50.0, 20.0);
    h.frame();
    assert!(h.menu_open(Id::of("el")));

    let (on, ..) = h.rt.take_context_menu().unwrap();
    h.app_mut().shown = false;
    h.frame();
    h.event(Event::Menu { on, item: None });
    h.frame();
    h.app_mut().shown = true;
    h.frame();
    assert!(!h.menu_open(Id::of("el")));
  }

  /// An unnamed tipped row with a menu of its own in a button with one: its id.
  #[derive(Default)]
  struct Tipped(Option<Id>);

  impl App for Tipped {
    fn view(&mut self, ui: &mut Ui) {
      let b = ui.id("b").button(|ui: &mut Ui, _: TextStyle| {
        let row = ui.help("Tip").row(Style::new().w(px(80.0)).h(px(20.0)), |_| {});
        ui.context_menu(row.response.id, || Menu::new(vec![Item::button("in", "In")]));
        self.0 = Some(row.response.id);
      });
      ui.context_menu(b.id, || Menu::new(vec![Item::button("out", "Out")]));
    }
  }

  /// A secondary press on a tipped element opens its own menu, not the one around it.
  #[test]
  fn a_tipped_element_keeps_its_context_menu() {
    let mut h = Harness::new(Tipped::default(), Size::new(300.0, 300.0), 1.0);
    h.set_native_menus(true);
    h.frame();
    let row = h.app().0.unwrap();
    let r = h.rect(row).unwrap();
    h.right_click(r.x + r.w / 2.0, r.y + r.h / 2.0);
    h.frame();
    assert!(h.menu_open(row) && !h.menu_open(Id::of("b")));
  }

  /// A menu enabled in a disabled container, sized: what it was given reaches its items.
  #[derive(Default)]
  struct Given {
    seen: Option<(Enabled, ControlSize)>,
    runs: usize,
  }

  impl App for Given {
    fn view(&mut self, ui: &mut Ui) {
      ui.disabled(true).col(Style::new(), |ui| {
        let ui = ui.environment(Enabled(true)).control_size(ControlSize::Small);
        ui.id("menu").menu("Menu", |ui| {
          self.seen = Some((ui.environment_value(), ui.environment_value()));
          self.runs += ui.id("one").menu_item("One").clicked as usize;
        });
      });
    }
  }

  #[test]
  fn a_menus_values_reach_its_items() {
    let mut h = Harness::new(Given::default(), Size::new(300.0, 300.0), 1.0);
    assert!(h.click_id(Id::of("menu")));
    h.frame();
    h.frame();
    assert_eq!(h.app().seen, Some((Enabled(true), ControlSize::Small)));
    assert!(h.click_id(Id::of("one")));
    assert_eq!(h.app().runs, 1);
  }

  /// Blocks of the app's: a blue box, green items, red highlighted, yellow disabled, magenta
  /// dividers; it sets no pointer.
  struct Blocks;

  impl MenuStyle for Blocks {
    fn panel(&self, _: &Ui) -> Style {
      Style::new().pad(4.0).bg(PANEL)
    }

    fn make_item(&self, ui: &mut Ui, c: MenuItemConfiguration) {
      let bg = match (c.is_enabled(), c.is_highlighted()) {
        (false, _) => OFF,
        (_, true) => HOT,
        _ => REST,
      };

      ui.el(Style::new().w(px(100.0)).h(px(20.0)).bg(bg));
    }

    fn make_divider(&self, ui: &mut Ui, _: bool) {
      ui.el(Style::new().w(grow()).h(px(6.0)).bg(LINE));
    }
  }

  /// Menus in the block style and one after it, a picker and a context menu in it; the items
  /// run.
  #[derive(Default)]
  struct Styled {
    ran: Vec<&'static str>,
    pick: usize,
  }

  impl App for Styled {
    fn view(&mut self, ui: &mut Ui) {
      ui.menu_style(&Blocks).row(Style::new().gap(8.0), |ui| {
        ui.id("a").menu("A", |ui| {
          for (name, off) in [("one", false), ("two", true), ("three", false)] {
            if ui.disabled(off).id(name).menu_item(name).clicked {
              self.ran.push(name);
            }
          }
        });
        let tags = [Tag::new(0, "Red"), Tag::new(1, "Blue")];
        ui.id("p").picker(&mut self.pick, &tags);
        ui.id("ctx").el(Style::new().w(px(40.0)).h(px(20.0)));
        let menu = || {
          Menu::new(vec![Item::button("cut", "Cut"), Item::Divider, Item::button("copy", "Copy")])
        };
        if let Some(a) = ui.context_menu(Id::of("ctx"), menu) {
          self.ran.push(a);
        }
      });
      ui.id("b").menu("B", |ui| _ = ui.id("theme").menu_item("Theme"));
    }
  }

  fn styled() -> Harness<Styled> {
    Harness::new(Styled::default(), Size::new(500.0, 300.0), 1.0)
  }

  fn open(h: &mut Harness<Styled>, id: &str) {
    h.click_id(Id::of(id));
    h.frame();
    h.frame();
  }

  /// The pixel at the middle of `id`'s left quarter, and that of the menu's padding.
  fn at(h: &mut Harness<Styled>, id: Id) -> [u8; 4] {
    let r = h.rect(id).unwrap();
    h.render().pixel(r.x + r.w / 4.0, r.y + r.h / 2.0)
  }

  fn rgb(c: Color) -> [u8; 4] {
    c.map(|v| (v * 255.0) as u8)
  }

  #[test]
  fn a_style_draws_the_box_and_the_items_over_the_behaviour() {
    let mut h = styled();
    open(&mut h, "a");
    let menu = h.rect(Id::of("a").key("menu")).unwrap();
    assert_eq!(h.render().pixel(menu.x + 2.0, menu.y + 2.0), rgb(PANEL));
    assert_eq!((at(&mut h, Id::of("one")), at(&mut h, Id::of("two"))), (rgb(REST), rgb(OFF)));
    assert_eq!(h.rect(Id::of("one")).map(|r| (r.w, r.h)), Some((100.0, 20.0)));

    // Under the pointer, then by the keys, past the disabled one; Enter runs it.
    let one = h.rect(Id::of("one")).unwrap();
    h.move_to(one.x + 10.0, one.y + 10.0);
    h.frame();
    assert_eq!(at(&mut h, Id::of("one")), rgb(HOT));
    assert_eq!(h.cursor(), Cursor::Pointer, "the item's hand, not the style's");
    h.key(NamedKey::ArrowDown, Modifiers::empty());
    h.frame();
    assert_eq!((at(&mut h, Id::of("one")), at(&mut h, Id::of("three"))), (rgb(REST), rgb(HOT)));
    h.key(NamedKey::Enter, Modifiers::empty());
    h.frame();
    assert_eq!(h.app().ran, ["three"]);
    assert!(h.rect(Id::of("a").key("menu")).is_none());
  }

  /// The picker's menu and a context menu drawn in the harness take the container's style; the
  /// menu after it the theme's.
  #[test]
  fn a_containers_style_reaches_its_menus_only() {
    let mut h = styled();
    open(&mut h, "p");
    let item = Id::of("p").key(("item", 1usize));
    assert_eq!(h.rect(item).map(|r| (r.w, r.h)), Some((100.0, 20.0)));
    h.click_id(item);
    h.frame();
    assert_eq!(h.app().pick, 1);

    let ctx = h.rect(Id::of("ctx")).unwrap();
    h.right_click(ctx.x + 5.0, ctx.y + 5.0);
    h.frame();
    h.frame();
    let (cut, copy) = (Id::of("ctx").key(("item", 0usize)), Id::of("ctx").key(("item", 1usize)));
    assert_eq!(at(&mut h, cut), rgb(REST));
    let (a, b) = (h.rect(cut).unwrap(), h.rect(copy).unwrap());
    assert_eq!(b.y - (a.y + a.h), 6.0, "the style's divider between");
    assert_eq!(h.render().pixel(a.x + 10.0, a.y + a.h + 3.0), rgb(LINE));
    h.click_id(copy);
    h.frame();
    assert_eq!(h.app().ran, ["copy"]);

    open(&mut h, "b");
    assert_ne!(h.rect(Id::of("theme")).map(|r| (r.w, r.h)), Some((100.0, 20.0)));
    let menu = h.rect(Id::of("b").key("menu")).unwrap();
    assert_ne!(h.render().pixel(menu.x + menu.w / 2.0, menu.y + 3.0), rgb(PANEL));
  }
}
