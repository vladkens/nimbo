// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Tests through the harness of the app below: the 100k-row list builds only the rows in view and
//! scrolls by the wheel and the keys, selects by click, Shift-click, Cmd-click and the arrows,
//! opens a row by Enter; the menu opens, moves over its enabled items and runs one, closes by
//! Escape or a click outside; a right-click keeps a selection it is inside or selects its row, and
//! opens the row menu (drawn, or asked of the platform) on the press or, on Windows, the release,
//! never off the rows; the pop-up button chooses by letters typed, closed and open; the tabs switch
//! and keep the hidden page's scroll; the split's divider drags. Assistive technology reads the
//! rows, the selection and the cursor, the menu's highlight, the tabs, presses a tab and scrolls a
//! cut row into view.

#[expect(dead_code, reason = "what the tests don't read")]
mod app {

  //! Lists and containers: a virtualized list of 100,000 rows (several selected by Cmd- and
  //! Shift-click or Shift-arrows, Enter opens one, a right-click shows their menu) beside tabs, in
  //! a split to drag; a toolbar with a menu button and a pop-up button (letters typed choose its
  //! option), and a page of notes in a scroll area whose text fades under its edges.

  use nimbo::{
    Align, App, Axis, ButtonRole, Id, Item, List, Menu, Selection, Shortcut, Split, Style, Tabs,
    Tag, TextStyle, Ui, grow,
  };

  pub const ROWS: usize = 100_000;
  pub const ROW_H: f32 = 24.0;

  pub const LIST: &str = "rows";
  pub const SPLIT: &str = "split";
  pub const TABS: &str = "tabs";
  pub const MENU: &str = "actions";
  pub const SORT: &str = "sort";
  pub const NOTES: &str = "notes";

  pub const TITLES: [&str; 2] = ["Details", "Notes"];
  pub const SORTS: [&str; 4] = ["Name", "Size", "Kind", "Date Modified"];
  /// The menu's items; the last one is disabled while nothing is selected.
  pub const ACTIONS: [&str; 4] = ["Go to First", "Go to Last", "Select None", "Open"];

  #[derive(Default)]
  pub struct Lists {
    pub sel: Selection,
    /// The row opened last (Enter or a double click).
    pub opened: Option<usize>,
    pub tab: usize,
    pub sort: usize,
    /// The list's share of the split.
    pub side: f32,
    /// The menu's items run, by index.
    pub ran: Vec<usize>,
    /// The rows show their sizes (the row menu's check).
    pub sizes: bool,
    /// The row menu's items chosen, each with the rows selected then.
    pub chosen: Vec<(RowAction, Vec<u64>)>,
    /// The row menu was open as the view last ran: closed with nothing chosen, it says so.
    menu_open: bool,
  }

  /// What the row menu does.
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum RowAction {
    Open,
    Sizes,
    Rename,
    Sort(usize),
    Delete,
  }

  impl Lists {
    pub fn new() -> Self {
      Self { side: 0.45, sizes: true, ..Self::default() }
    }

    /// The selected rows' context menu.
    pub fn row_menu(&self) -> Menu<RowAction> {
      let n = self.sel.len();
      let title = match self.sel.cursor() {
        Some(k) if n == 1 => format!("Item {:06}", k + 1),
        _ => format!("{n} Items"),
      };

      let sort = |(i, s): (usize, &&str)| Item::toggle(RowAction::Sort(i), s, i == self.sort);
      Menu::new(vec![
        Item::section(&title),
        Item::button(RowAction::Open, "Open").key(Shortcut::char('o').cmd()),
        Item::toggle(RowAction::Sizes, "Show Sizes", self.sizes),
        Item::button(RowAction::Rename, "Rename…").enabled(n == 1),
        Item::submenu("Sort By", Menu::new(SORTS.iter().enumerate().map(sort).collect())),
        Item::Divider,
        Item::button(RowAction::Delete, "Delete").role(ButtonRole::Destructive),
      ])
    }

    /// Runs the row menu's item `item` on the selected rows.
    fn choose(&mut self, item: RowAction) {
      let mut rows: Vec<u64> = self.sel.keys().collect();
      rows.sort();
      match item {
        RowAction::Open => self.opened = self.sel.cursor().map(|k| k as usize),
        RowAction::Sizes => self.sizes = !self.sizes,
        RowAction::Sort(i) => self.sort = i,
        RowAction::Rename | RowAction::Delete => {}
      }

      // What a check outside the harness reads.
      eprintln!("menu: {item:?} {rows:?}");
      self.chosen.push((item, rows));
    }

    fn toolbar(&mut self, ui: &mut Ui) {
      let t = ui.theme();
      let bar =
        Style::new().w(grow()).pad_xy(12.0, 8.0).gap(10.0).align(Align::Start, Align::Center);
      ui.row(bar.bg(t.panel()).borders([0.0, 0.0, 1.0, 0.0], t.line()), |ui| {
        let none = self.sel.is_empty();
        let mut run = None;
        ui.id(MENU).menu("Actions", |ui| {
          for (i, name) in ACTIONS.iter().enumerate() {
            if ui.disabled(i == 3 && none).key(i).menu_item(name).clicked {
              run = Some(i);
            }
          }
        });
        if let Some(i) = run {
          self.act(ui, i);
        }

        ui.text("Sort by", t.muted().nowrap());
        let sorts: Vec<Tag<usize>> =
          SORTS.iter().enumerate().map(|(i, s)| Tag::new(i, s)).collect();
        ui.id(SORT).picker(&mut self.sort, &sorts);
        ui.spacer();
        let n = self.sel.len();
        ui.text(format_args!("{n} of {ROWS} selected"), t.muted().nowrap());
      });
    }

    /// Runs the menu's item `i`.
    fn act(&mut self, ui: &mut Ui, i: usize) {
      self.ran.push(i);
      let list = Id::of(LIST);
      match i {
        0 | 1 => {
          let at = if i == 0 { 0 } else { ROWS - 1 };
          self.sel.select(at as u64, at);
          ui.reveal_row(list, at, None);
        }
        2 => self.sel.clear(),
        _ => self.opened = self.sel.cursor().map(|k| k as usize),
      }
    }

    fn list(&mut self, ui: &mut Ui) {
      let t = ui.theme();
      let name = t.label();
      // In the name's font, as Finder's columns: a smaller one would sit off its baseline.
      let (size, sizes) = (t.muted(), self.sizes);
      let r = List::new(ROWS, ROW_H)
        .multi()
        .selection(&mut self.sel)
        .style(Style::new().grow().pad_xy(0.0, 4.0))
        .show(ui.id(LIST), |ui, row| {
          ui.text(format_args!("Item {:06}", row.index + 1), name);
          ui.spacer();
          if sizes {
            ui.text(format_args!("{} KB", (row.index * 37) % 900 + 12), size.nowrap());
          }
        });
      if r.activated.is_some() {
        self.opened = r.activated;
      }

      match ui.context_menu(r.id, || self.row_menu()) {
        Some(item) => self.choose(item),
        None if self.menu_open && !ui.menu_open(r.id) => eprintln!("menu: none"),
        None => {}
      }

      self.menu_open = ui.menu_open(r.id);
    }

    fn details(&self, ui: &mut Ui) {
      let t = ui.theme();
      let text = TextStyle::new(t.font(), t.text());
      // Each title over its value, the pairs further apart than a title from its value.
      let pair = Style::new().w(grow()).gap(6.0);
      ui.col(Style::new().grow().pad(16.0).gap(16.0), |ui| {
        ui.col(pair, |ui| {
          ui.text("SELECTION", t.section());
          match self.sel.cursor() {
            Some(k) => {
              ui.text(format_args!("Item {:06}, {} selected", k + 1, self.sel.len()), text)
            }
            None => ui.text("Nothing selected", t.muted()),
          }
        });

        ui.col(pair, |ui| {
          ui.text("OPENED", t.section());
          match self.opened {
            Some(i) => ui.text(format_args!("Item {:06}", i + 1), text),
            None => ui.text("Press Enter or double-click a row", t.muted()),
          }
        });

        ui.col(pair, |ui| {
          ui.text("SORTED BY", t.section());
          ui.text(SORTS[self.sort], text);
        });
      });
    }

    fn notes(&self, ui: &mut Ui) {
      let t = ui.theme();
      let text = TextStyle::new(t.font(), t.text()).line_h(19.0);
      let area = Style::new().grow().pad(16.0).gap(12.0);
      ui.id(NOTES).fade_edges(t.bg(), 28.0).scroll_area(area, |ui| {
        for (i, p) in NOTE.iter().cycle().take(12).enumerate() {
          ui.text(format_args!("{}. {p}", i + 1), text);
        }
      });
    }
  }

  const NOTE: [&str; 3] = [
    "The list builds only the rows in view and two more past each edge, between two spacers \
     that give it the height of all its rows, so its scrollbar is right.",
    "Selection is by row key, not by element: it stays when rows scroll out of view.",
    "This page scrolls under fades at its top and bottom edges, each showing as the text moves \
     away from it.",
  ];

  impl App for Lists {
    fn view(&mut self, ui: &mut Ui) {
      let t = ui.theme();
      ui.col(Style::new().grow().bg(t.bg()), |ui| {
        self.toolbar(ui);

        // The split and the tabs edit copies: their panes borrow the app.
        let (mut side, mut tab) = (self.side, self.tab);
        Split::new(Axis::Horizontal).ratio(&mut side).min(200.0, 220.0).show(
          ui.id(SPLIT),
          |ui, pane| match pane {
            0 => self.list(ui),
            _ => {
              _ = Tabs::new(&mut tab, &TITLES).show(ui.id(TABS), |ui, i| match i {
                0 => self.details(ui),
                _ => self.notes(ui),
              })
            }
          },
        );
        (self.side, self.tab) = (side, tab);
      });
    }
  }
}

use app::*;
#[expect(dead_code, reason = "this file uses a part of the helpers")]
mod common;

use std::time::Duration;

use common::{mid, reads};
use nimbo::a11y::{Action, Role};
use nimbo::{
  CMD, Event, Harness, Id, Key, Modifiers, MouseButton, NamedKey, Os, Phase, Point, Size,
};

type H = Harness<Lists>;

const NONE: Modifiers = Modifiers::empty();

/// The example, its first frame built.
fn lists() -> H {
  let mut h = Harness::new(Lists::new(), Size::new(760.0, 480.0), 2.0);
  h.render();
  h
}

/// The example with its list scrolled down to row 100.
fn scrolled() -> H {
  let mut h = lists();
  let at = mid(h.rect(Id::of(LIST)).unwrap());
  assert!(swipe(&mut h, at, -2400.0));
  h.frame();
  h
}

fn row(k: u64) -> Id {
  Id::of(LIST).key(("row", k))
}

/// A trackpad's scroll of `dy` points at `at`.
fn swipe(h: &mut H, at: (f32, f32), dy: f32) -> bool {
  let (pos, delta) = (Point::new(at.0, at.1), Point::new(0.0, dy));
  let (phase, momentum, mods) = (Phase::Changed, Phase::None, NONE);
  h.event(Event::Scroll { pos, delta, precise: true, phase, momentum, mods })
}

fn offset(h: &H, id: Id) -> f32 {
  h.scroll(id).unwrap().offset.y
}

fn click_with(h: &mut H, id: Id, mods: Modifiers) {
  let (x, y) = mid(h.rect(id).unwrap());
  h.move_to(x, y);
  h.modifiers(mods).press(x, y);
  h.release(x, y);
}

fn selected(h: &H) -> Vec<u64> {
  let mut v: Vec<_> = h.app().sel.keys().collect();
  v.sort();
  v
}

/// Rows 101, 103 and 104 selected by a click, a Shift-click and a Cmd-click.
fn select_some(h: &mut H) {
  h.click_id(row(101));
  assert_eq!(selected(h), [101]);
  click_with(h, row(104), Modifiers::SHIFT);
  assert_eq!(selected(h), [101, 102, 103, 104]);
  click_with(h, row(102), CMD);
  assert_eq!(selected(h), [101, 103, 104]);
}

/// Opens the menu or pop-up button `id` by a click; it has the focus.
fn open(h: &mut H, id: Id) {
  h.click_id(id);
  h.frame();
  h.frame();
  assert!(h.rect(id.key("menu")).is_some(), "{id:?} open");
}

/// Only the rows in view are built, under the whole content's height.
#[test]
fn only_the_rows_in_view_are_built() {
  let h = lists();
  let built = h.built();
  assert!(h.rect(row(0)).is_some() && h.rect(row(30)).is_none());
  let sc = h.scroll(Id::of(LIST)).unwrap();
  assert_eq!(sc.content.h, ROWS as f32 * ROW_H + 8.0);
  assert!(built < 149, "{built} nodes");
}

/// The trackpad scrolls it; the rows follow; left alone, it goes idle.
#[test]
fn the_trackpad_scrolls_the_rows() {
  let mut h = scrolled();
  assert_eq!(offset(&h, Id::of(LIST)), 2400.0);
  assert!(h.rect(row(0)).is_none() && h.rect(row(105)).is_some());
  h.leave();
  h.wait(Duration::from_millis(2000));
  assert!(!h.frame(), "idle");
}

#[test]
fn click_shift_click_and_cmd_click_select() {
  let mut h = scrolled();
  select_some(&mut h);
  assert_eq!(h.focus_id(), Some(Id::of(LIST)));
}

/// Down moves the cursor from the last row clicked; Shift-Down extends; Enter opens.
#[test]
fn arrows_move_and_extend_and_enter_opens() {
  let mut h = scrolled();
  select_some(&mut h);
  h.key(NamedKey::ArrowDown, NONE);
  assert_eq!((selected(&h), h.app().sel.cursor()), (vec![103], Some(103)));
  h.key(NamedKey::ArrowDown, Modifiers::SHIFT);
  h.key(NamedKey::ArrowDown, Modifiers::SHIFT);
  assert_eq!(selected(&h), [103, 104, 105]);
  h.key(NamedKey::Enter, NONE);
  assert_eq!(h.app().opened, Some(105));
}

/// End goes to the last row, scrolled into view; Cmd-Up back to the first; Cmd-A selects all.
#[test]
fn keys_go_to_the_ends_and_select_all() {
  let mut h = scrolled();
  // macOS's keys, whatever the host: ⌘-Up is the top there.
  h.set_os(Os::Mac);
  let list = Id::of(LIST);
  h.click_id(row(101));

  h.key(NamedKey::End, NONE);
  h.frame();
  assert_eq!(selected(&h), [ROWS as u64 - 1]);
  let (v, last) = (h.scroll(list).unwrap().viewport, h.rect(row(ROWS as u64 - 1)).unwrap());
  assert!(last.y >= v.y && last.y + last.h <= v.y + v.h + 0.5, "{last:?} in {v:?}");

  h.key(NamedKey::ArrowUp, Os::Mac.cmd());
  h.frame();
  assert_eq!((selected(&h), offset(&h, list)), (vec![0], 0.0));

  h.key(Key::Char('a'), Os::Mac.cmd());
  assert_eq!(h.app().sel.len(), ROWS);
}

/// The menu: opened by a click, focused, Down skips nothing while rows are selected, Enter runs
/// the highlighted item and closes it.
#[test]
fn the_menu_runs_the_highlighted_item() {
  let mut h = lists();
  let (menu, popup) = (Id::of(MENU), Id::of(MENU).key("menu"));
  h.click_id(row(1));
  h.key(Key::Char('a'), CMD);
  open(&mut h, menu);
  assert_eq!(h.focus_id(), Some(popup));

  h.key(NamedKey::ArrowDown, NONE);
  h.key(NamedKey::ArrowDown, NONE);
  h.key(NamedKey::ArrowDown, NONE);
  h.key(NamedKey::Enter, NONE);
  h.frame();
  assert_eq!(h.app().ran, [2]);
  assert!(h.rect(popup).is_none() && h.app().sel.is_empty());
}

/// Nothing selected: Up from nothing wraps past the disabled "Open" to "Select None", which
/// Space runs.
#[test]
fn the_menu_skips_disabled_items() {
  let mut h = lists();
  open(&mut h, Id::of(MENU));
  h.key(NamedKey::ArrowUp, NONE);
  h.key(Key::Char(' '), NONE);
  h.frame();
  assert_eq!(h.app().ran, [2]);
}

/// Escape closes the menu, a click outside too, running nothing.
#[test]
fn escape_or_a_click_outside_closes_the_menu() {
  let mut h = lists();
  let (menu, popup) = (Id::of(MENU), Id::of(MENU).key("menu"));
  open(&mut h, menu);
  h.key(NamedKey::Escape, NONE);
  h.frame();
  assert!(h.rect(popup).is_none());
  open(&mut h, menu);
  h.click(700.0, 400.0);
  h.frame();
  assert!(h.rect(popup).is_none() && h.app().ran.is_empty());
}

/// The secondary button at the middle of `id`, going down or (`up`) being let go, and the
/// frames that place what it opened.
fn right(h: &mut H, id: Id, up: bool) {
  let (x, y) = mid(h.rect(id).unwrap());
  let (pos, button, mods) = (Point::new(x, y), MouseButton::Right, NONE);
  h.move_to(x, y);
  h.event(match up {
    true => Event::MouseUp { pos, button, mods },
    false => Event::MouseDown { pos, button, clicks: 1, mods },
  });
  h.frame();
  h.frame();
}

/// A right-click on a row inside a multi-selection keeps it, on one outside selects that row
/// alone; the row menu opens on the press on macOS, on the release on Windows, and the item
/// chosen reaches the app with the selection, from the drawn menu and from the platform's.
#[test]
fn a_right_click_opens_the_row_menu_over_the_selection() {
  for os in [Os::Mac, Os::Windows] {
    let h = &mut scrolled();
    // Selected first: a list's Cmd-click is the host's, Ctrl off the Mac, a right-click on it.
    select_some(h);
    h.set_os(os);
    let popup = Id::of(LIST).key("menu");

    right(h, row(103), false);
    // macOS opens it as the button goes down, Windows as it is let go.
    assert_eq!(h.rect(popup).is_some(), os == Os::Mac, "{os:?}");
    right(h, row(103), true);
    assert_eq!(selected(h), [101, 103, 104], "{os:?}: inside, kept");
    assert!(h.rect(popup).is_some() && h.focus_id() == Some(popup));

    h.click_menu_item("Open");
    h.frame();
    assert_eq!(h.app().chosen, [(RowAction::Open, vec![101, 103, 104])], "{os:?}");
    assert!(h.rect(popup).is_none());

    right(h, row(105), false);
    let pressed = if os == Os::Mac { vec![105] } else { vec![101, 103, 104] };
    assert_eq!(selected(h), pressed, "{os:?}");
    right(h, row(105), true);
    assert_eq!(selected(h), [105], "{os:?}: outside, that row alone");
    h.key(NamedKey::Escape, NONE);
    h.frame();
    assert!(h.rect(popup).is_none());

    // The platform's menu: asked for, not drawn, with the selection's items.
    h.set_native_menus(true);
    right(h, row(102), false);
    right(h, row(102), true);
    assert!(h.rect(popup).is_none(), "{os:?}");
    let (_, menu) = h.context_menu(Some("Delete")).expect("a menu asked for");
    let section = matches!(menu.items()[0], nimbo::Item::Section(_));
    assert_eq!((menu.items()[0].label(), section), ("Item 000103", true));
    assert_eq!(h.app().chosen.last(), Some(&(RowAction::Delete, vec![102])), "{os:?}");
  }
}

/// A right-click on the list's scrollbar, inside the list but on no row, opens no menu, drawn
/// or the platform's, and keeps the selection; a row's still opens it after.
#[test]
fn a_right_click_off_the_rows_opens_no_menu() {
  for os in [Os::Mac, Os::Windows] {
    let h = &mut scrolled();
    select_some(h);
    h.set_os(os);
    let (popup, thumb) = (Id::of(LIST).key("menu"), Id::of(LIST).key(("thumb", 1usize)));
    right(h, thumb, false);
    right(h, thumb, true);
    assert!(h.rect(popup).is_none(), "{os:?}: drawn");
    assert_eq!(selected(h), [101, 103, 104], "{os:?}");

    h.set_native_menus(true);
    right(h, thumb, false);
    right(h, thumb, true);
    assert!(h.context_menu(None).is_none(), "{os:?}: asked of the platform");
    right(h, row(103), false);
    right(h, row(103), true);
    assert!(h.context_menu(None).is_some(), "{os:?}: a row's");
  }
}

/// On the Mac a control-click opens the row menu as a right-click does; elsewhere it doesn't.
#[test]
fn a_control_click_is_the_macs_right_click() {
  for os in [Os::Mac, Os::Linux] {
    let h = &mut scrolled();
    h.set_os(os);
    let (x, y) = mid(h.rect(row(102)).unwrap());
    let (pos, button, mods) = (Point::new(x, y), MouseButton::Left, Modifiers::CONTROL);
    h.move_to(x, y);
    h.event(Event::MouseDown { pos, button, clicks: 1, mods });
    h.frame();
    h.frame();
    assert_eq!(h.rect(Id::of(LIST).key("menu")).is_some(), os == Os::Mac, "{os:?}");
  }
}

/// The row menu as the harness draws it: its header, the check column, a shortcut, a disabled
/// item, the submenu's items under its label and the destructive item red.
#[test]
fn the_row_menu_draws_its_model() {
  let h = &mut scrolled();
  select_some(h);
  right(h, row(103), false);
  right(h, row(103), true);
  let dump = h.a11y();
  for line in
    ["menu item \"Open\"", "menu item \"Rename…\" disabled", "menu item \"Name\" selected"]
  {
    assert!(dump.contains(line), "{line}: {dump}");
  }

  let (r, img) = (h.find(Role::MenuItem, "Delete").unwrap().rect, h.render());
  let red = (0..r.w as usize).map(|x| img.pixel(r.x + x as f32, r.y + r.h / 2.0));
  assert!(red.into_iter().any(|p| p[0] > p[1] + 80), "red text");
}

/// Letters typed highlight the item they start: "go" the first, which Space runs, the first row
/// selected and shown.
#[test]
fn letters_typed_highlight_a_menu_item() {
  let mut h = scrolled();
  open(&mut h, Id::of(MENU));
  h.key(Key::Char('g'), NONE);
  h.advance(Duration::from_millis(300));
  h.key(Key::Char('o'), NONE);
  h.key(Key::Char(' '), NONE);
  h.frame();
  assert_eq!((h.app().ran.as_slice(), selected(&h)), ([0].as_slice(), vec![0]));
  assert_eq!(offset(&h, Id::of(LIST)), 0.0);
}

/// The pop-up button, focused and closed: letters typed choose an option at once.
#[test]
fn the_pop_up_button_chooses_by_letters_typed() {
  let mut h = lists();
  h.set_focus(Some(Id::of(SORT)));
  h.key(Key::Char('k'), NONE);
  assert_eq!(h.app().sort, 2, "k: Kind");
  h.advance(Duration::from_millis(1100));
  h.key(Key::Char('S'), Modifiers::SHIFT);
  assert_eq!(h.app().sort, 1, "s: Size, whatever the case");
}

/// The pop-up button opens on Space over itself, as near as the window lets it; "d" highlights
/// Date Modified, Enter picks it and gives the focus back.
#[test]
fn the_pop_up_button_opens_over_itself() {
  let mut h = lists();
  let sort = Id::of(SORT);
  h.set_focus(Some(sort));
  h.key(Key::Char(' '), NONE);
  h.frame();
  h.frame();
  assert_eq!(h.focus_id(), Some(sort.key("menu")));

  // The button sits by the window's top.
  let (b, m) = (h.rect(sort).unwrap(), h.rect(sort.key("menu")).unwrap());
  assert!(m.x < b.x && m.y < b.y + b.h && m.y >= 6.0, "{m:?} over {b:?}");

  h.key(Key::Char('d'), NONE);
  h.key(NamedKey::Enter, NONE);
  h.frame();
  assert_eq!((h.app().sort, h.focus_id()), (3, Some(sort)));
}

/// A click on Notes shows its page; scrolled, then back and forth, it keeps its offset. Focused,
/// the strip switches by the arrows.
#[test]
fn tabs_switch_and_keep_the_hidden_page_scroll() {
  let mut h = lists();
  let tabs = Id::of(TABS);
  h.click_id(tabs.key(("tab", "Notes")));
  h.frame();
  assert_eq!(h.app().tab, 1);

  let notes = Id::of(NOTES);
  let at = mid(h.rect(notes).unwrap());
  swipe(&mut h, at, -60.0);
  h.frame();
  assert_eq!(offset(&h, notes), 60.0);

  h.click_id(tabs.key(("tab", "Details")));
  h.frame();
  assert!(h.rect(notes).is_none());

  h.set_focus(Some(tabs));
  h.key(NamedKey::ArrowRight, NONE);
  h.frame();
  assert_eq!((h.app().tab, offset(&h, notes)), (1, 60.0));
}

/// The split's divider drags: the list grows by as much; left alone after, it goes idle.
#[test]
fn the_split_divider_drags() {
  let mut h = lists();
  let list = Id::of(LIST);
  let handle = Id::of(SPLIT).key("handle");
  let w = h.rect(list).unwrap().w;
  let (x, y) = mid(h.rect(handle).unwrap());

  h.move_to(x, y);
  h.press(x, y);
  h.move_to(x + 80.0, y);
  h.frame();
  h.release(x + 80.0, y);
  h.frame();
  let grown = h.rect(list).unwrap().w;
  assert!((grown - (w + 80.0)).abs() <= 1.0, "{w} → {grown}");
  assert!(h.app().side > 0.45);

  h.leave();
  h.wait(Duration::from_millis(2000));
  assert!(!h.frame(), "idle");
}

/// The list reads its rows by their text, the selected ones selected, the cursor's row as its
/// active one.
#[test]
fn the_list_reads_its_rows_selection_and_cursor() {
  let mut h = lists();
  h.click_id(row(2));
  h.key(NamedKey::ArrowDown, Modifiers::SHIFT);
  h.frame();
  let lines = [
    "list focused multi selectable active \"Item 000004 123 KB\"",
    "row \"Item 000002 49 KB\"",
    "row \"Item 000003 86 KB\" selected",
    "row \"Item 000004 123 KB\" selected",
    "static text \"Item 000004\"",
  ];
  reads(&h.a11y(), &lines);
}

/// A multi-select list says so; a client's Cmd-click on a row adds it to the selection or takes
/// it out, a plain press selects it alone.
#[test]
fn a_client_selects_several_rows() {
  let mut h = lists();
  assert!(h.act(row(2), Action::Press));
  assert!(h.act(row(4), Action::ToggleSelection));
  h.frame();
  let lines = [
    "list multi selectable active \"Item 000005 160 KB\"",
    "row \"Item 000003 86 KB\" selected",
    "row \"Item 000005 160 KB\" selected",
  ];
  reads(&h.a11y(), &lines);

  assert!(h.act(row(2), Action::ToggleSelection));
  h.frame();
  reads(&h.a11y(), &["row \"Item 000003 86 KB\"", "row \"Item 000005 160 KB\" selected"]);
  assert!(h.act(row(1), Action::Press));
  h.frame();
  reads(&h.a11y(), &["row \"Item 000002 49 KB\" selected", "row \"Item 000005 160 KB\""]);
}

/// An open menu reads its items, the highlighted one active, its button expanded.
#[test]
fn the_menu_reads_its_items_and_highlight() {
  let mut h = lists();
  open(&mut h, Id::of(MENU));
  h.key(NamedKey::ArrowDown, NONE);
  h.key(NamedKey::ArrowDown, NONE);
  h.frame();
  let lines = [
    "button \"Actions\" expanded has popup",
    "menu focused active \"Go to Last\"",
    "menu item \"Go to First\"",
    "menu item \"Open\" disabled",
  ];
  reads(&h.a11y(), &lines);
}

/// Tabs read as a tab list, the shown one selected; the split's divider as a splitter with its
/// share.
#[test]
fn the_tabs_and_the_divider_read_their_state() {
  let mut h = lists();
  h.click_id(Id::of(TABS).key(("tab", "Notes")));
  h.frame();
  let lines = [
    "tab list active \"Notes\"",
    "tab \"Details\"",
    "tab \"Notes\" selected",
    "splitter 0.45 in 0..1",
  ];
  reads(&h.a11y(), &lines);
}

/// Assistive technology presses a tab as a click does.
#[test]
fn an_assistive_press_turns_a_tab() {
  let mut h = lists();
  assert!(h.act(Id::of(TABS).key(("tab", "Notes")), Action::Press));
  assert_eq!(h.app().tab, 1);
  reads(&h.a11y(), &["tab \"Notes\" selected"]);
}

/// Assistive technology scrolls a row cut by the list's bottom edge fully into view.
#[test]
fn an_assistive_scroll_shows_a_cut_row() {
  let mut h = lists();
  let list = h.rect(Id::of(LIST)).unwrap();
  let bottom = |h: &H, k| h.rect(row(k)).map_or(0.0, |r| r.y + r.h);
  let k = (0..40).find(|&k| bottom(&h, k) > list.y + list.h + 0.5).unwrap();
  assert!(h.act(row(k), Action::ScrollToVisible));
  assert!(offset(&h, Id::of(LIST)) > 0.0);
  assert!(bottom(&h, k) <= list.y + list.h + 0.5, "row {k} at {:?} in {list:?}", h.rect(row(k)));
}
