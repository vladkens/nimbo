// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The list over its behaviour, drawn by the environment's [ListStyle], as SwiftUI's `List` and
//! `.listStyle`: virtualized, only the rows in view, and a few around them, built each frame
//! between two spacers that give the scroll area the whole content height, so a list of 100k
//! rows costs what the forty on screen do and its scrollbar is right. The style builds the list's
//! box and each row's from a [ListConfiguration], the app what a row and a section header show;
//! [PlainListStyle], the rows with no fill, unless the shell put its own.
//!
//! [List] is nimbo's take on SwiftUI's `List` (with its `Section`s, selection, context menus and
//! keyboard): its behaviour is the target to move towards, not a 1:1 copy. The list does the
//! selection, the clicks, the keys and the virtualization; the style the highlight.
//!
//! ```ignore
//! ui.list(Id::of("rows"), self.rows.len(), 22.0, |ui, i| ui.label(&self.rows[i]));
//! // `self.sel: Selection<FileId>`, the files' own ids.
//! let r = List::new(self.files.len(), 22.0)
//!   .key(&|i| self.files[i].id)
//!   .multi()
//!   .selection(&mut self.sel)
//!   .show(ui.id("files"), |ui, row| ui.label(&self.files[row.index].name));
//! // By a click, the keys or the app: the detail follows the one selected.
//! if r.changed { self.detail = self.sel.selected().map(|id| self.load(id)) }
//! if let Some(i) = r.activated { self.open(i) }
//! if r.delete { self.ask_delete() } // the app's confirmation, then `self.sel.retain(..)`
//!
//! // Rows grouped by day: `starts` the first row of each day, its header 32 high.
//! let head = |ui: &mut Ui, g: usize| {
//!   ui.text(&self.days[g].title, t.label());
//!   ui.spacer();
//!   ui.text(&self.days[g].note, t.muted());
//! };
//! let list = List::new(self.entries.len(), 44.0).sections(&self.starts, 32.0, &head);
//! let ui = ui.list_style(&InsetGroupedListStyle);
//! list.show(ui.id("days"), |ui, row| ui.label(&self.entries[row.index]));
//! ```
//!
//! Sections, as SwiftUI's `Section(header:)`: the rows stay one run of indices, `starts` says
//! where each section begins and a header is built with `head(ui, section)` above its first row.
//! Headers are not rows: they take no selection, focus or keys, Shift and Cmd-A cover the rows
//! only, and all are one height, so where a row lies is still arithmetic (a binary search of
//! `starts`) and a list of 100k rows in a thousand sections costs what one without them does. A
//! header's box has the rows' side padding, its content at the bottom.
//!
//! The rows to build come from the scroll offset as of the last frame and the input since,
//! clamped to the new content; when the layout shows more than was built (the viewport grew,
//! the offset was clamped) the view runs again at once, so a frame never shows a gap.
//!
//! Selection is by row key, the app's own id for a row ([List::key], the index by default), never
//! by visible element: it stays right when rows scroll out, are inserted above or the list is
//! re-sorted. It lives in the app ([List::selection], a [Selection] of its key type, read as
//! SwiftUI's binding is: [Selection::selected] the one selected) or the list's own state, and
//! [ListResponse::changed] tells each change, the app's own too, as SwiftUI's
//! `onChange(of: selection)`. A press selects, on a row's text too,
//! but one on a control in it (a button) is the control's, as in SwiftUI; with [List::multi],
//! Cmd-click (Ctrl-click on Windows and Linux) toggles a row and Shift-click selects from the
//! anchor; a secondary click selects the row alone unless it is selected, for the app's context
//! menu ([Ui::context_menu]), which one off the rows (the scrollbar, a header) doesn't open; with
//! [List::clicked_row] it leaves the selection and targets the row, outlined while its menu is. A
//! plain press on the list's ground (the padding, the room under the rows; not a control there
//! nor a scrollbar) clears the selection, as a table view's on macOS; one on a header keeps it,
//! as a source list's group row does. Keys,
//! while the list has focus (a press gives it), come as the platform's commands: Up and Down (Shift
//! extends), Page Up and Page Down, Home and End or Cmd-Up and Cmd-Down, Cmd-A, and Enter, which
//! activates the row, as a double click does. Delete or Backspace (Cmd-Backspace too on a Mac) ask
//! to delete the selection ([ListResponse::delete], SwiftUI's `onDeleteCommand`); Escape clears it.
//! Either, with nothing selected, goes on to the app. The row the keys moved to scrolls into view;
//! so does [Ui::reveal_row]. Disabled ([Ui::disabled]), it takes no input or focus, and the style
//! dims it.

use std::hash::Hash;
use std::ops::Range;

#[cfg(doc)]
use super::ListBehavior;
use super::list::RowAt;
use super::{ListRows, Selection};
use crate::ui::{Align, Cursor, EnvironmentValue, Id, Style, Ui, grow, px};

/// What builds a section's header: `head(ui, section)`.
type Head<'s> = &'s dyn Fn(&mut Ui<'_>, usize);

/// What builds a row's content: the app's `row(ui, row)`, which adds the row's key.
type RowContent<'c, 'a> = &'c mut dyn FnMut(&mut Ui<'a>, Row<()>);

/// How a list looks, as SwiftUI's `ListStyle`: [ListStyle::make_body] builds the list's root, a
/// scroll area under its id in [ListConfiguration::frame], and each row's box in it
/// ([ListConfiguration::rows]), the app's content in the row. Chosen with [Ui::list_style] as
/// `&'static`, a unit struct's `&MyStyle`.
pub trait ListStyle: 'static {
  /// Where the rows lie, which the behaviour reads before the list is built (the row a page down
  /// goes to, one scrolled into view), and the boxes the style builds them in: the default's
  /// ([ListLayout::default]) unless the style says otherwise.
  fn layout(&self, ui: &Ui<'_>) -> ListLayout {
    _ = ui;
    ListLayout::default()
  }

  /// Builds the list `config` describes.
  fn make_body<'a>(&self, ui: &mut Ui<'a>, config: ListConfiguration<'_, 'a>);
}

/// Where a list's rows lie and the boxes a [ListStyle] builds them in ([ListStyle::layout]); the
/// app's [List::style] and [List::row_style] take the place of `frame` and `row`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct ListLayout {
  /// The list's box, a scroll area: its size and padding, the rows under the top's.
  pub frame: Style,
  /// Each row's box: width, padding, gap and alignment; the list sets its height. A header's box
  /// has its side padding.
  pub row: Style,
  /// The space above each section's header but one at the top: between grouped plates.
  pub section_spacing: f32,
  /// The space under a header's content, at its bottom.
  pub header_padding: f32,
}

/// Growing to fill its parent, rows edge to edge padded 10 and 14 at their sides with gaps of 8,
/// their content centred on their height; headers with 4 under their content, nothing between
/// sections.
impl Default for ListLayout {
  fn default() -> Self {
    let row = Style::new().w(grow()).align(Align::Start, Align::Center);
    let row = row.pads([0.0, 16.0, 0.0, 12.0]).gap(8.0);
    Self { frame: Style::new().w(grow()).h(grow()), row, section_spacing: 0.0, header_padding: 4.0 }
  }
}

/// What a [ListStyle] draws: the list's state this frame, its box, and its rows in view, built
/// with [ListConfiguration::rows], whatever the app's keys.
#[non_exhaustive]
pub struct ListConfiguration<'c, 'a> {
  id: Id,
  disabled: bool,
  focused: bool,
  rows: ListRows<'c>,
  /// Row `i`'s ids and whether it is selected.
  at: &'c dyn Fn(usize) -> RowAt,
  n: usize,
  height: f32,
  frame: Style,
  row: Style,
  header_padding: f32,
  head: Head<'c>,
  content: RowContent<'c, 'a>,
  shown: &'c mut Range<usize>,
}

impl<'a> ListConfiguration<'_, 'a> {
  /// The list's id, its root's.
  pub fn id(&self) -> Id {
    self.id
  }

  /// Not disabled ([Ui::disabled]): it reads input, and is drawn so.
  pub fn is_enabled(&self) -> bool {
    !self.disabled
  }

  /// Focused in the key window: a style shows the selected rows as focused then (the shell's
  /// [crate::InsetListStyle] in the theme's selection colour, a pale accent under the text as
  /// it is).
  pub fn is_focused(&self) -> bool {
    self.focused
  }

  /// The list's box, a scroll area to build first, as its root: the app's ([List::style]) or the
  /// layout's, with no gap, taking focus by a press while enabled, with no ring (its selection
  /// shows it).
  pub fn frame(&self) -> Style {
    self.frame
  }

  /// Builds the rows in view in the list's box, each with `row(ui, config)`, which builds the
  /// row's element first ([ListRowConfiguration::frame] or one of its own) and the app's content
  /// in it; a section's header above its first row, in the layout's box.
  pub fn rows(
    &mut self,
    ui: &mut Ui<'a>,
    mut row: impl FnMut(&mut Ui<'a>, ListRowConfiguration<'_, 'a>),
  ) {
    let Self { rows, at, n, height, row: rs, header_padding, head, content, shown, .. } = self;
    let (id, disabled, focused, at) = (self.id, self.disabled, self.focused, *at);
    let [_, pad_r, _, pad_l] = rs.pad;
    let hs = Style { pad: [0.0, pad_r, *header_padding, pad_l], ..*rs }.bg([0.0; 4]);
    let hs = hs.align(Align::Start, Align::End);
    let mut above = false;
    **shown = ui.rows_of(id, *rows, at, &mut |ui, i, r| {
      // A header and a disabled row keyed in the list, taking no input of their own.
      let header = rows.header(i);
      if let Some(h) = header {
        ui.next_id = Some((r.head, false));
        ui.row(hs.h(px(h.height)), |ui| head(ui, h.section));
      }

      let RowAt { id: rid, selected, clicked, .. } = r;
      let hovered = !disabled && ui.hovered(rid);
      let r = Row { index: i, key: (), id: rid, selected, hovered, focused, clicked };
      let (first, last) = (i == 0 || header.is_some(), i + 1 == *n || rows.header(i + 1).is_some());
      let before = !last && at(i + 1).selected;
      let frame = rs.h(px(*height));
      let content = &mut **content;
      let enabled = !disabled;
      let config =
        ListRowConfiguration { r, enabled, first, last, after: above, before, frame, content };
      above = selected;
      match disabled {
        true => ui.next_id = Some((rid, false)),
        false => _ = ui.with_id(rid).pointer_style(Cursor::Pointer),
      }

      row(ui, config);
    });
  }
}

/// What a [ListStyle] draws for a row ([ListConfiguration::rows]): its state this frame, its box
/// and its content, built once with [ListRowConfiguration::content].
#[non_exhaustive]
pub struct ListRowConfiguration<'r, 'a> {
  r: Row<()>,
  enabled: bool,
  first: bool,
  last: bool,
  after: bool,
  before: bool,
  frame: Style,
  content: RowContent<'r, 'a>,
}

impl<'a> ListRowConfiguration<'_, 'a> {
  /// The row's id, its element's: `list.key(("row", key))`.
  pub fn id(&self) -> Id {
    self.r.id
  }

  /// Its place among the list's rows.
  pub fn index(&self) -> usize {
    self.r.index
  }

  pub fn is_selected(&self) -> bool {
    self.r.selected
  }

  pub fn is_hovered(&self) -> bool {
    self.r.hovered
  }

  /// The list is focused in the key window: a selected row is shown as focused then
  /// ([ListConfiguration::is_focused]).
  pub fn is_focused(&self) -> bool {
    self.r.focused
  }

  /// A secondary click targeted it, outside the selection, and its menu is open: a style
  /// outlines it, as AppKit's clicked row ([List::clicked_row]).
  pub fn is_clicked(&self) -> bool {
    self.r.clicked
  }

  /// The list is not disabled.
  pub fn is_enabled(&self) -> bool {
    self.enabled
  }

  /// The first row of its section, or of the list.
  pub fn is_first(&self) -> bool {
    self.first
  }

  /// The last row of its section, or of the list.
  pub fn is_last(&self) -> bool {
    self.last
  }

  /// The row above it, built this frame, is selected: no hairline between them.
  pub fn is_after_selected(&self) -> bool {
    self.after
  }

  /// The row below it, in its section, is selected: one selection over both.
  pub fn is_before_selected(&self) -> bool {
    self.before
  }

  /// The row's box: the app's ([List::row_style]) or the layout's, the list's rows' height.
  pub fn frame(&self) -> Style {
    self.frame
  }

  /// Builds the app's content of the row, once.
  pub fn content(&mut self, ui: &mut Ui<'a>) {
    (self.content)(ui, self.r)
  }
}

/// A row being built, as its content sees it: where it is, its key and how it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Row<K = usize> {
  pub index: usize,
  /// The app's key for it ([List::key]), its index by default.
  pub key: K,
  /// The row's element: `list.key(("row", key))`.
  pub id: Id,
  pub selected: bool,
  /// Under the pointer, the list enabled.
  pub hovered: bool,
  /// The list has focus in the key window ([ListConfiguration::is_focused]). Text on the shell's
  /// pale selection keeps its colour; `on_accent` is for a style that fills in the accent.
  pub focused: bool,
  /// Its context menu is open on it alone, outside the selection ([List::clicked_row]).
  pub clicked: bool,
}

impl Row<()> {
  /// The row with its key.
  fn keyed<K>(self, key: K) -> Row<K> {
    let Row { index, id, selected, hovered, focused, clicked, .. } = self;
    Row { index, key, id, selected, hovered, focused, clicked }
  }
}

/// What a list got this frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct ListResponse {
  pub id: Id,
  /// The selection changed since the list's last build, by its input, the app or another list,
  /// as SwiftUI's `onChange(of: selection)` hears it ([ListBehavior::changed]).
  pub changed: bool,
  /// A row was pressed (and selected as the press asked).
  pub pressed: Option<usize>,
  /// A row was double-clicked, or Enter pressed on the cursor row.
  pub activated: Option<usize>,
  /// Delete or Backspace with rows selected: the app asks to delete them.
  pub delete: bool,
  /// The row a secondary click targeted outside the selection, which stays as it was, while
  /// its context menu is open, the frame of its answer included: the menu is that row's alone
  /// ([List::clicked_row]).
  pub clicked: Option<usize>,
  /// The rows built.
  pub shown: Range<usize>,
  pub focused: bool,
}

/// A virtualized list ([Ui::list] for the simple case), drawn by the environment's [ListStyle],
/// its rows keyed by `K` ([List::key]); see the module's docs.
pub struct List<'s, K = usize> {
  n: usize,
  h: f32,
  key: &'s dyn Fn(usize) -> K,
  sel: Option<&'s mut Selection<K>>,
  multi: bool,
  /// A secondary click outside the selection targets its row and leaves the selection.
  clicked: bool,
  /// Where each section starts, its header's height and what builds it.
  sections: Option<(&'s [usize], f32, Head<'s>)>,
  /// The box and the rows' as the app set them, else the style's.
  style: Option<Style>,
  row: Option<Style>,
}

/// A row's index, the key of a list given none.
fn index(i: usize) -> usize {
  i
}

impl List<'_> {
  /// `count` rows `row_h` high, keyed by their index, growing to fill its parent.
  pub fn new(count: usize, row_h: f32) -> Self {
    Self {
      n: count,
      h: row_h,
      key: &index,
      sel: None,
      multi: false,
      clicked: false,
      sections: None,
      style: None,
      row: None,
    }
  }
}

impl<'s, K> List<'s, K> {
  /// Row keys of the app's own type, its rows' ids, as SwiftUI's `ForEach(items, id: \.id)`:
  /// unique and stable while the row is the same thing; the index by default. Given before
  /// [Self::selection], whose keys they are: after it, it panics, as it would drop the app's
  /// selection for one of another key type.
  pub fn key<J>(self, key: &'s dyn Fn(usize) -> J) -> List<'s, J> {
    assert!(self.sel.is_none(), "List::key comes before List::selection");
    let List { n, h, multi, sections, style, row, clicked, .. } = self;
    List { n, h, key, sel: None, multi, sections, style, row, clicked }
  }

  /// The selection, held by the app; without it the list keeps its own.
  pub fn selection(self, sel: &'s mut Selection<K>) -> Self {
    Self { sel: Some(sel), ..self }
  }

  /// Several rows at a time: Cmd-click toggles, Shift-click and Shift-arrows extend, Cmd-A
  /// selects all. The list sets its selection's mode ([Selection::multiple]) as each build says:
  /// one built without it selects one row at a time.
  pub fn multi(self) -> Self {
    Self { multi: true, ..self }
  }

  /// A secondary click on a row outside the selection leaves the selection and targets that row
  /// alone ([ListResponse::clicked]), outlined while its menu is open
  /// ([ListRowConfiguration::is_clicked]), as AppKit's clicked row in Finder and Mail; without
  /// it, the click selects the row alone first.
  pub fn clicked_row(self) -> Self {
    Self { clicked: true, ..self }
  }

  /// Rows in sections, as SwiftUI's `Section(header:)`: section `g` starts at row `starts[g]`
  /// (ascending, none empty), under a header `head_h` high built with `head(ui, g)`, which
  /// takes no selection, focus or keys (see the module's docs). Rows before the first start have
  /// none; a header but one at the top has the style's space between sections above it
  /// ([ListLayout::section_spacing]), on top of `head_h`. One slice and one callback rather than a
  /// section per value: the app keeps the starts it has, the list finds a row's place by a binary
  /// search of them, and it builds only the headers in view, as it does the rows.
  pub fn sections(self, starts: &'s [usize], head_h: f32, head: Head<'s>) -> Self {
    Self { sections: Some((starts, head_h, head)), ..self }
  }

  /// The list's box (a scroll area): its size and padding; its gap is 0. In place of the
  /// layout's whole box, which grows both ways ([ListLayout::frame]): padding alone restates
  /// `.w(grow()).h(grow())`.
  pub fn style(self, style: Style) -> Self {
    Self { style: Some(style), ..self }
  }

  /// Each row's box: width, padding, gap and alignment; the list sets its height, the style its
  /// fill.
  pub fn row_style(self, row: Style) -> Self {
    Self { row: Some(row), ..self }
  }
}

impl<K: Hash + Eq + Clone + 'static> List<'_, K> {
  /// Builds the rows in view with `row(ui, row)` inside the list's scroll area, after applying
  /// the input since the last frame; the style builds the boxes ([ListStyle::make_body]).
  pub fn show<'a>(self, ui: &mut Ui<'a>, mut f: impl FnMut(&mut Ui<'a>, Row<K>)) -> ListResponse {
    /// The selection, when the app doesn't hold it.
    struct Own<K>(Selection<K>);

    impl<K> Default for Own<K> {
      fn default() -> Self {
        Self(Selection::default())
      }
    }

    let style = ui.environment_value::<&dyn ListStyle>();
    let id = ui.take_id();
    let layout = style.layout(ui);
    let List { n, h, multi, .. } = self;
    let (frame, row) = (self.style.unwrap_or(layout.frame), self.row.unwrap_or(layout.row));
    let (starts, head_h, head) = self.sections.unwrap_or((&[], 0.0, &|_, _| {}));
    let rows = ListRows::new(n, h).sections(starts, head_h);

    // The rows under the scroll area's own padding and its content margins.
    let m = ui.next_content_margins();
    let rows = rows.section_spacing(layout.section_spacing);
    let rows = rows.padding(frame.pad[0] + m[0], frame.pad[2] + m[2]);
    let key = self.key;
    let mut own = None;
    let sel = match self.sel {
      Some(s) => s,
      None => own.insert(std::mem::take(&mut ui.state::<Own<K>>(id).0)),
    };

    // The mode is this build's, whatever the selection had.
    if sel.is_multiple() != multi {
      *sel = std::mem::take(sel).multiple(multi);
    }

    let b = ui.list_behavior_in(id, rows, sel, key, self.clicked);
    let mut shown = 0..0;
    let (frame, header_padding) = (b.style(frame.gap(0.0)), layout.header_padding);
    let (disabled, focused) = (b.disabled, b.focused);
    let content = &mut |ui: &mut Ui<'a>, r: Row<()>| f(ui, r.keyed(key(r.index)));
    let config = ListConfiguration {
      id,
      disabled,
      focused,
      rows,
      at: &|i| b.row(i),
      n,
      height: h,
      frame,
      row,
      header_padding,
      head,
      content,
      shown: &mut shown,
    };
    ui.root_first(id, |ui| style.make_body(ui.with_id(id), config));

    let (changed, pressed, activated, delete) = (b.changed, b.pressed, b.activated, b.delete);
    let clicked = b.clicked;
    if let Some(own) = own {
      ui.state::<Own<K>>(id).0 = own;
    }

    ListResponse { id, changed, pressed, activated, delete, clicked, shown, focused }
  }
}

/// The rows edge to edge with no fill, dimmed when disabled: the app draws a selection of its own
/// from [Row]. The default under the shell's.
#[derive(Clone, Copy, Debug, Default)]
pub struct PlainListStyle;

impl ListStyle for PlainListStyle {
  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: ListConfiguration<'_, 'a>) {
    // As the theme's disabled controls.
    let frame = if c.is_enabled() { c.frame() } else { c.frame().opacity(0.4) };
    ui.scroll_area(frame, |ui| c.rows(ui, |ui, mut r| _ = ui.row(r.frame(), |ui| r.content(ui))));
  }
}

/// [PlainListStyle] where neither a container nor the window nor the shell put one.
impl EnvironmentValue for &'static dyn ListStyle {
  fn default_value(_: &Ui) -> Self {
    &PlainListStyle
  }
}

impl<'a> Ui<'a> {
  /// A list of `count` rows `row_h` high, built with `row(ui, index)` only for the rows in view;
  /// one selected at a time ([List] for the rest).
  pub fn list(
    &mut self,
    id: Id,
    count: usize,
    row_h: f32,
    mut row: impl FnMut(&mut Ui<'a>, usize),
  ) -> ListResponse {
    List::new(count, row_h).show(self.with_id(id), |ui, r| row(ui, r.index))
  }

  /// Draws the next list, or every list built in the next container, in `style`, as SwiftUI's
  /// `.listStyle`: `list.show(ui.list_style(&InsetGroupedListStyle).id("days"), …)`.
  pub fn list_style(&mut self, style: &'static dyn ListStyle) -> &mut Self {
    self.environment(style)
  }
}

#[cfg(test)]
mod tests {
  use std::time::Duration;

  use super::*;
  use crate::Harness;
  use crate::app::{App, Event};
  use crate::scene::{Frame, Quad, Rect, Size};
  use crate::ui::UiState;

  const UP: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
  const OVER: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
  const ON: [f32; 4] = [1.0, 1.0, 0.0, 1.0];
  const AWAY: [f32; 4] = [0.0, 1.0, 1.0, 1.0];
  const OFF: [f32; 4] = [1.0, 0.0, 0.0, 1.0];

  /// Rows of the app's: blue, green hovered, yellow selected (cyan while the list is not
  /// focused), red when disabled; it never sets focus or a pointer.
  struct Tiles;

  impl ListStyle for Tiles {
    fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: ListConfiguration<'_, 'a>) {
      let on = c.is_focused();
      ui.scroll_area(c.frame(), |ui| {
        c.rows(ui, |ui, mut r| {
          let fill = match (r.is_enabled(), r.is_selected(), r.is_hovered()) {
            (false, ..) => OFF,
            (_, true, _) => {
              if on {
                ON
              } else {
                AWAY
              }
            }
            (_, _, true) => OVER,
            _ => UP,
          };

          let paint = move |f: &mut Frame, at: Rect| f.quad(Quad::new(at, fill));
          ui.canvas_row(r.frame(), paint, |ui| r.content(ui));
        })
      });
    }
  }

  #[derive(Default)]
  struct Tiled {
    sel: Selection,
    off: bool,
  }

  impl App for Tiled {
    fn view(&mut self, ui: &mut Ui) {
      ui.col(Style::new().w(px(100.0)).h(px(100.0)), |ui| {
        let list = List::new(5, 20.0).selection(&mut self.sel);
        list.show(ui.list_style(&Tiles).disabled(self.off).id("list"), |_, _| {});
      });
    }
  }

  #[test]
  fn a_style_draws_over_the_behaviour() {
    let mut h = Harness::new(Tiled::default(), Size::new(100.0, 100.0), 1.0);
    let px = |h: &mut Harness<Tiled>, y: f32| h.render().pixel(50.0, y);
    let rgb = |c: [f32; 4]| c.map(|v| (v * 255.0) as u8);
    assert_eq!(px(&mut h, 30.0), rgb(UP));

    // Hovered under the hand the list gave it, selected by a click, which focuses the list.
    h.move_to(50.0, 30.0);
    assert_eq!((px(&mut h, 30.0), h.cursor()), (rgb(OVER), Cursor::Pointer));
    h.click(50.0, 30.0);
    assert_eq!((px(&mut h, 30.0), h.focus_id()), (rgb(ON), Some(Id::of("list"))));
    h.event(Event::Focus(false));
    assert_eq!(px(&mut h, 30.0), rgb(AWAY));
    h.event(Event::Focus(true));
    let a = h.a11y();
    assert!(a.contains("list") && a.contains("selected"), "{a}");

    // Disabled: its own red, no hand, no focus, no selection by a click.
    h.app_mut().off = true;
    h.redraw();
    assert_eq!(px(&mut h, 50.0), rgb(OFF));
    assert_eq!(h.focus_id(), None);
    h.move_to(50.0, 51.0);
    assert_eq!(h.cursor(), Cursor::Arrow);
    h.click(50.0, 50.0);
    assert_eq!(h.app().sel.cursor().copied(), Some(1));
  }

  /// Lists in a container given the tiles, and one after it.
  struct Cascade;

  impl App for Cascade {
    fn view(&mut self, ui: &mut Ui) {
      let list = |ui: &mut Ui, name: &str| {
        List::new(2, 20.0).style(Style::new().w(px(60.0)).h(px(40.0))).show(ui.id(name), |_, _| {})
      };
      ui.list_style(&Tiles).row(Style::new(), |ui| {
        list(ui, "a");
        ui.col(Style::new(), |ui| _ = list(ui, "b"));
      });
      list(ui, "c");
    }
  }

  #[test]
  fn a_containers_style_reaches_its_lists_only() {
    let mut h = Harness::new(Cascade, Size::new(200.0, 100.0), 1.0);
    let img = h.render();
    let at = |n: &str| h.rect(Id::of(n)).map(|r| img.pixel(r.x + 30.0, r.y + 10.0)).unwrap();
    let blue = UP.map(|v| (v * 255.0) as u8);
    assert_eq!((at("a"), at("b")), (blue, blue));
    assert_ne!(at("c"), blue);
  }

  /// With no shell, plain: a selected row unfilled.
  #[test]
  fn plain_is_the_default_without_the_shell() {
    let mut ui = Ui::new(UiState::default(), Size::new(100.0, 100.0), None, Duration::ZERO);
    let mut sel = Selection::default();
    sel.select(1);
    List::new(3, 20.0).selection(&mut sel).show(ui.id("list"), |_, _| {});
    let row = Id::of("list").key(("row", 1u64));
    let n = ui.st.tree.nodes.iter().find(|n| n.id == row).unwrap();
    assert_eq!(n.style.bg, [0.0; 4]);
  }

  const NAMES: [&str; 5] = ["Ada", "Grace", "Linus", "Margaret", "Rob"];

  /// People keyed by their names, several at a time, Grace selected at first, deleted as the list
  /// asks: each change the list told kept with the one selected then; a second list over the
  /// selection when `twin`, its changes counted.
  struct Named {
    sel: Selection<&'static str>,
    gone: Vec<&'static str>,
    heard: Vec<Option<&'static str>>,
    twin: bool,
    twin_heard: usize,
  }

  impl Default for Named {
    fn default() -> Self {
      let mut sel = Selection::default();
      sel.select("Grace");
      Self { sel, gone: Vec::new(), heard: Vec::new(), twin: false, twin_heard: 0 }
    }
  }

  /// List `name` of `names` over `sel`, each row its name.
  fn named(
    ui: &mut Ui,
    name: &str,
    names: &[&'static str],
    sel: &mut Selection<&'static str>,
  ) -> ListResponse {
    let key = |i: usize| names[i];
    let list = List::new(names.len(), 20.0).key(&key).multi().selection(sel);
    let list = list.style(Style::new().w(px(200.0)).h(px(100.0)));
    list.show(ui.id(name), |ui, row| ui.label(row.key))
  }

  impl App for Named {
    fn view(&mut self, ui: &mut Ui) {
      let names: Vec<&str> = NAMES.into_iter().filter(|n| !self.gone.contains(n)).collect();
      let r = named(ui, "list", &names, &mut self.sel);
      if r.changed {
        self.heard.push(self.sel.selected().copied());
      }

      if r.delete {
        self.gone.extend(self.sel.keys());
        self.sel.retain(|k| !self.gone.contains(k));
      }

      if self.twin {
        self.twin_heard += named(ui, "twin", &names, &mut self.sel).changed as usize;
      }
    }
  }

  /// The selection by the app's own keys, read as the one selected, and a change told the same
  /// way however it came: a click, the keys, Cmd-A, Escape, the app setting it or deleting its
  /// rows, another list; not on the first build, nor for a click that changes nothing.
  #[test]
  fn every_change_of_the_selection_is_told() {
    use crate::{Key, Modifiers, NamedKey as K};
    let mut h = Harness::new(Named::default(), Size::new(300.0, 300.0), 1.0);
    let row = |name: &str| Id::of("list").key(("row", name));
    let none = Modifiers::empty();
    h.frame();
    assert!(h.app().heard.is_empty(), "the first build");
    assert!(h.a11y().contains("row \"Grace\" selected"), "{}", h.a11y());

    h.click_id(row("Ada"));
    h.click_id(row("Ada"));
    h.key(K::ArrowDown, none);
    h.key(K::ArrowDown, Modifiers::SHIFT);
    h.key(Key::Char('a'), crate::CMD);
    h.key(K::Escape, none);
    assert_eq!(h.app().heard, [Some("Ada"), Some("Grace"), None, None, None]);
    assert_eq!(h.app().sel.len(), 0);

    // The app's own, told at the list's next build.
    h.app_mut().sel.select("Rob");
    h.redraw();
    h.frame();
    assert_eq!(h.app().heard.last(), Some(&Some("Rob")));
    h.key(K::Backspace, none);
    h.frame();
    assert_eq!((h.app().gone.as_slice(), h.app().heard.last()), (&["Rob"][..], Some(&None)));
    assert_eq!(h.app().heard.len(), 7);

    // Another list over the selection hears the first one's change.
    h.app_mut().twin = true;
    h.redraw();
    h.frame();
    h.click_id(row("Linus"));
    h.frame();
    assert_eq!((h.app().heard.last(), h.app().twin_heard), (Some(&Some("Linus")), 1));
    assert!(h.a11y().contains("row \"Linus\" selected"), "{}", h.a11y());
  }
}
