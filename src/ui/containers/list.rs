// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The System Settings lists over the headless [List]: the selected rows on a rounded fill inset
//! from the sides ([InsetListStyle], the window's default, which the shell puts; the row a menu
//! is open on outside the selection outlined in the accent), or each
//! section's rows on a rounded plate as a grouped form's ([InsetGroupedListStyle]). No hover fill,
//! as SwiftUI's on macOS; [Row::hovered] is there for an app that draws its own.

use crate::scene::{Color, Frame, Rect, alpha};
use crate::ui::form::Piece;
use crate::ui::{Clip, FormStyle, ListConfiguration, ListLayout, ListStyle, Style, Theme, Ui, pct};
#[cfg(doc)]
use crate::ui::{List, Row};

/// The selected rows' fill: the accent while the list has focus in the key window, else grey.
fn selection(t: &Theme, focused: bool) -> Color {
  match focused {
    true => t.selection,
    false => alpha(t.text, if t.scheme.is_dark() { 0.10 } else { 0.08 }),
  }
}

/// As SwiftUI's `.inset` on macOS: rows padded 16 at their sides, the selection rounded 10 in
/// from them, one over adjacent rows; in the accent while the list has focus, else grey; dimmed
/// when disabled. The window's default, which the shell puts.
#[derive(Clone, Copy, Debug, Default)]
pub struct InsetListStyle;

impl ListStyle for InsetListStyle {
  fn layout(&self, _: &Ui<'_>) -> ListLayout {
    let d = ListLayout::default();
    ListLayout { row: d.row.pad_xy(16.0, 0.0), ..d }
  }

  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: ListConfiguration<'_, 'a>) {
    const INSET: f32 = 10.0;
    const RADIUS: f32 = 5.0;
    let t = ui.theme();
    let (fill, accent) = (selection(&t, c.is_focused()), t.accent);
    let frame = if c.is_enabled() { c.frame() } else { c.frame().opacity(t.disabled) };
    ui.scroll_area(frame, |ui| {
      c.rows(ui, |ui, mut r| {
        // Square where a selected row above or below joins it.
        let bg = if r.is_selected() { fill } else { [0.0; 4] };
        let top = if r.is_after_selected() && !r.is_first() { 0.0 } else { RADIUS };
        let end = if r.is_before_selected() { 0.0 } else { RADIUS };

        // The fill, an element of its own in the row so that it fades with it, takes the row's
        // whole box, whatever its content.
        let frame = r.frame();
        let [t, right, b, left] = frame.pad;
        let (ir, il) = (INSET.min(right), INSET.min(left));

        // A clip inside the padding goes with the padding, onto the fill.
        let (clip, inside) = match frame.clip {
          Clip::Content => (Clip::None, Clip::Content),
          c => (c, Clip::None),
        };

        let (gap, align) = (frame.gap, frame.align);
        let inner = Style { size: [pct(100.0); 2], gap, align, clip: inside, ..Style::new() };
        let inner = inner.pads([t, right - ir, b, left - il]).bg(bg).radii([top, top, end, end]);
        // The row a menu is open on outside the selection, outlined in the accent.
        let inner = match r.is_clicked() && !r.is_selected() {
          true => inner.radii([RADIUS; 4]).border(2.0, accent),
          false => inner,
        };

        let outer = Style { clip, ..frame.pads([0.0, ir, 0.0, il]) };
        ui.row(outer, |ui| ui.row(inner, |ui| r.content(ui)));
      })
    });
  }
}

/// Each section's rows on a rounded plate, as a grouped form's ([FormStyle::plates]): the header
/// above it, a hairline between rows (inside the row's height, at its top; none beside a
/// selected row), the selection filling a row's piece of the plate. The box is padded as a form
/// page and the rows as a form's, unless [List::style] or [List::row_style] say otherwise; a
/// header but one at the top has the gap between plates above it. SwiftUI's
/// `InsetGroupedListStyle` is this on iOS only; on macOS it has none.
#[derive(Clone, Copy, Debug, Default)]
pub struct InsetGroupedListStyle;

impl ListStyle for InsetGroupedListStyle {
  fn layout(&self, ui: &Ui<'_>) -> ListLayout {
    let (fs, d) = (FormStyle::plates(&ui.theme()), ListLayout::default());
    ListLayout {
      frame: d.frame.pads(fs.page.pad),
      row: d.row.pad_xy(fs.row.pad[1], 0.0).gap(fs.gap),
      section_spacing: fs.page.gap + fs.head_pad[0],
      header_padding: fs.head_pad[2],
    }
  }

  fn make_body<'a>(&self, ui: &mut Ui<'a>, mut c: ListConfiguration<'_, 'a>) {
    let t = ui.theme();
    let (fs, fill) = (FormStyle::plates(&t), selection(&t, c.is_focused()));
    let dim = if c.is_enabled() { 1.0 } else { t.disabled };
    let frame = if c.is_enabled() { c.frame() } else { c.frame().opacity(dim) };
    ui.scroll_area(frame, |ui| {
      c.rows(ui, |ui, mut r| {
        // A piece of its section's plate, rounded at the section's ends; the fill and the
        // hairline painted over it.
        let bg = if r.is_selected() { fill } else { [0.0; 4] };
        let corner = fs.group.radii[0];
        let (top, end) = (r.is_first() as u8 as f32 * corner, r.is_last() as u8 as f32 * corner);
        let radii = [top, top, end, end];
        let lined = (!r.is_first() && !r.is_selected() && !r.is_after_selected()) as u8 as f32;
        let line = alpha(fs.divider, fs.divider[3] * dim * lined);

        let (dimmed, inset, hair) = (alpha(bg, bg[3] * dim), fs.inset, fs.hairline);
        let piece = Piece { fill: dimmed, radii, line, inset, hair };
        let paint = move |f: &mut Frame, at: Rect| piece.paint(f, at);
        let s = Style { radii, ..r.frame().bg(fs.group.bg) };
        ui.canvas_row(s, paint, |ui| r.content(ui));
      })
    });
  }
}

#[cfg(test)]
mod tests {
  use std::time::Duration;

  use super::*;
  use crate::Modifiers;
  use crate::app::Event;
  use crate::keys::{CMD, Os};
  use crate::scene::{Point, Size};
  use crate::ui::input::ScrollState;
  use crate::ui::layout::tests::Fake;
  use crate::ui::{Id, List, PlainListStyle, Selection, UiState, UnitPoint, grow, px};

  fn sorted(s: &Selection) -> Vec<usize> {
    let mut v: Vec<_> = s.keys().copied().collect();
    v.sort();
    v
  }

  /// A frame of a 200 x 100 window with a list of `n` rows 10 high, scrolled to `off` first
  /// unless it is negative: the state, the rows built, and whether they fall short.
  fn frame(st: UiState, n: usize, off: f32) -> (UiState, usize, bool) {
    let mut ui = Ui::new(st, Size::new(200.0, 100.0), None, Duration::ZERO);
    let id = Id::of("list");
    if off >= 0.0 {
      ui.scroll_to(id, Point::new(0.0, off));
    }

    let mut shown = 0;
    ui.col(Style::new().size(px(200.0), px(100.0)), |ui| {
      let r = ui.list(id, n, 10.0, |ui, _| _ = ui.el(Style::new().size(px(5.0), px(4.0))));
      shown = r.shown.len();
    });
    ui.layout(&mut Fake, 1.0);
    let short = ui.partial_short();
    (ui.finish(), shown, short)
  }

  /// A list of 1000 rows 20 high, the app holding the selection, then a button; the list
  /// can be disabled, and asks for row 500 before its first frame.
  #[derive(Default)]
  struct Rows {
    sel: Selection,
    off: bool,
    asked: bool,
    clicks: usize,
  }

  impl crate::App for Rows {
    fn view(&mut self, ui: &mut Ui) {
      if !std::mem::replace(&mut self.asked, true) {
        ui.reveal_row(Id::of("list"), 500, None);
      }

      ui.col(Style::new().size(px(200.0), px(200.0)), |ui| {
        let list = List::new(1000, 20.0)
          .multi()
          .selection(&mut self.sel)
          .style(Style::new().size(grow(), grow()));
        list.show(ui.disabled(self.off).id("list"), |ui, _| ui.label("row"));
      });
      if ui.id("b").button("B").clicked {
        self.clicks += 1;
      }
    }
  }

  #[test]
  fn a_row_revealed_early_a_cancelled_press_and_a_disabled_list() {
    use crate::Harness;
    let mut h = Harness::new(Rows::default(), Size::new(300.0, 300.0), 1.0);
    let row = |k: u64| Id::of("list").key(("row", k));

    // Asked before the list had a viewport: shown once it has one.
    h.frame();
    h.frame();
    assert!(h.rect(row(500)).is_some(), "row 500 revealed");

    // A press seen by a frame, released off the list (no click), then a quick click on another
    // row before the next frame: that click selects.
    let (a, b) = (h.rect(row(500)).unwrap(), h.rect(row(497)).unwrap());
    h.press(a.x + 5.0, a.y + 5.0);
    h.frame();
    h.move_to(250.0, 250.0);
    h.release(250.0, 250.0);
    h.click(b.x + 5.0, b.y + 5.0);
    assert_eq!(h.app().sel.cursor().copied(), Some(497));

    // The window losing the keys: the selection turns from the accent to grey.
    let px = |h: &mut Harness<Rows>| h.render().pixel(b.x + 150.0, b.y + 10.0);
    let active = px(&mut h);
    h.event(Event::Focus(false));
    let inactive = px(&mut h);
    assert_ne!(active, inactive);
    h.event(Event::Focus(true));

    // The same again on one row: its press selects it, then the quick Cmd-click's toggles it.
    h.press(b.x + 5.0, b.y + 5.0);
    h.frame();
    h.move_to(250.0, 250.0);
    h.release(250.0, 250.0);
    h.move_to(b.x + 5.0, b.y + 5.0);
    h.modifiers(CMD).press(b.x + 5.0, b.y + 5.0);
    h.release(b.x + 5.0, b.y + 5.0);
    assert!(h.app().sel.is_empty());
    h.click(b.x + 5.0, b.y + 5.0);

    // Disabled: no selection by click, no focus, and the button after it still works.
    h.frame();
    h.app_mut().off = true;
    h.frame();
    assert_eq!(h.focus_id(), None);
    let c = h.rect(row(498)).unwrap();
    h.click(c.x + 5.0, c.y + 5.0);
    h.frame();
    assert_eq!((h.app().sel.cursor().copied(), h.focus_id()), (Some(497), None));
    assert!(h.click_id(Id::of("b")));
    assert_eq!(h.app().clicks, 1);
  }

  /// 30 rows 20 high in three sections of ten under headers 30 high, the app holding the
  /// selection and counting the deletes the list asked for.
  #[derive(Default)]
  struct Days {
    sel: Selection,
    deletes: usize,
  }

  impl crate::App for Days {
    fn view(&mut self, ui: &mut Ui) {
      let head = |ui: &mut Ui, _: usize| ui.label("head");
      ui.col(Style::new().size(px(200.0), px(200.0)), |ui| {
        let list = List::new(30, 20.0).sections(&[0, 10, 20], 30.0, &head);
        let r = list.multi().selection(&mut self.sel).show(ui.id("list"), |ui, _| ui.label("row"));
        self.deletes += r.delete as usize;
      });
    }
  }

  #[test]
  fn headers_take_no_selection_keys_or_cmd_a() {
    use crate::{Harness, NamedKey as K};
    let mut h = Harness::new(Days::default(), Size::new(300.0, 300.0), 1.0);
    let id = Id::of("list");
    let (row, head) = (|k: u64| id.key(("row", k)), |k: u64| id.key(("head", k)));
    h.frame();

    // Each section's first row under its header.
    let (top, r0) = (h.rect(id).unwrap().y, h.rect(row(0)).unwrap());
    assert_eq!((h.rect(head(0)).unwrap().h, r0.y - top), (30.0, 30.0));

    // A click on a header selects nothing.
    h.click_id(head(0));
    assert!(h.app().sel.is_empty());

    // Down from a section's last row goes to the next one's first, Up back over its header;
    // Shift extends over the rows only, Cmd-A selects the 30 rows.
    h.click_id(row(7));
    for _ in 0..3 {
      h.key(K::ArrowDown, Modifiers::empty());
    }

    assert_eq!(h.app().sel.cursor().copied(), Some(10));
    h.frame();
    let (r9, r10) = (h.rect(row(9)).unwrap(), h.rect(row(10)).unwrap());
    assert_eq!(r10.y - (r9.y + r9.h), 30.0);
    h.key(K::ArrowUp, Modifiers::SHIFT);
    h.key(K::ArrowUp, Modifiers::SHIFT);
    assert_eq!(sorted(&h.app().sel), [8, 9, 10]);
    h.key(crate::Key::Char('a'), CMD);
    assert_eq!(h.app().sel.len(), 30);

    // End: the last row in view, under its section's header, the first rows no longer built.
    h.key(K::End, Modifiers::empty());
    h.frame();
    let (v, last) = (h.rect(id).unwrap(), h.rect(row(29)).unwrap());
    assert!(last.y + last.h <= v.y + v.h + 0.5, "{last:?} in {v:?}");
    assert!(h.rect(head(20)).is_some() && h.rect(row(0)).is_none());
  }

  /// Two lists of 5 rows, multi-select or not as `.0` says: the app holds the first's
  /// selection, the second keeps its own.
  #[derive(Default)]
  struct Modes(bool, Selection);

  impl crate::App for Modes {
    fn view(&mut self, ui: &mut Ui) {
      ui.row(Style::new().size(px(300.0), px(100.0)), |ui| {
        for name in ["held", "own"] {
          let list = List::new(5, 20.0).style(Style::new().size(px(100.0), px(100.0)));
          let list = if self.0 { list.multi() } else { list };
          let list = if name == "held" { list.selection(&mut self.1) } else { list };
          list.show(ui.id(name), |ui, _| ui.label("row"));
        }
      });
    }
  }

  /// The mode is the build's: a list built again without `.multi()` selects one row at a time.
  #[test]
  fn a_list_selects_one_row_again_without_multi() {
    use crate::{Harness, NamedKey as K};
    let mut h = Harness::new(Modes(true, Selection::default()), Size::new(300.0, 100.0), 1.0);
    h.app_mut().0 = false;
    h.frame();
    for name in ["held", "own"] {
      h.click_id(Id::of(name).key(("row", 0u64)));
      h.key(K::ArrowDown, Modifiers::SHIFT);
      h.key(K::ArrowDown, Modifiers::SHIFT);
      h.frame();
    }

    assert_eq!(sorted(&h.app().1), [2]);
    let tree = h.a11y();
    assert_eq!(tree.matches("selected").count(), 2, "{tree}");
  }

  /// 30 rows 20 high in sections of three under headers 30 high, the app holding the selection.
  #[derive(Default)]
  struct Threes {
    sel: Selection,
  }

  impl crate::App for Threes {
    fn view(&mut self, ui: &mut Ui) {
      let head = |ui: &mut Ui, _: usize| ui.label("head");
      let starts: Vec<usize> = (0..30).step_by(3).collect();
      ui.col(Style::new().size(px(200.0), px(200.0)), |ui| {
        let list = List::new(30, 20.0).sections(&starts, 30.0, &head).selection(&mut self.sel);
        list.show(ui.id("list"), |ui, _| ui.label("row"));
      });
    }
  }

  #[test]
  fn a_page_is_a_viewport_over_the_headers() {
    use crate::{Harness, NamedKey as K};
    let mut h = Harness::new(Threes::default(), Size::new(300.0, 300.0), 1.0);
    let id = Id::of("list");
    let row = |k: u64| id.key(("row", k));
    h.frame();
    h.click_id(row(0));

    // Rows 0 to 6 span the 200 of the viewport over three headers: a page down goes to row 6,
    // not the nine rows the height alone would give, and back up the same way; in view after.
    let none = Modifiers::empty();
    let mut at = Vec::new();
    for k in [K::PageDown, K::PageDown, K::PageUp, K::PageUp] {
      h.key(k, none);
      h.frame();
      at.push(h.app().sel.cursor().copied());
    }

    assert_eq!(at, [Some(6), Some(12), Some(6), Some(0)]);
    h.key(K::PageDown, none);
    h.frame();
    let (v, r6) = (h.rect(id).unwrap(), h.rect(row(6)).unwrap());
    assert!(r6.y >= v.y && r6.y + r6.h <= v.y + v.h + 0.5, "{r6:?} in {v:?}");
  }

  /// A press on a header keeps the selection when a wheel moved the rows after the frame it hit.
  #[test]
  fn a_header_pressed_as_the_wheel_moves_keeps_the_selection() {
    use crate::app::{Event, Phase};
    use crate::{Harness, Point};
    let mut h = Harness::new(Threes::default(), Size::new(300.0, 300.0), 1.0);
    let id = Id::of("list");
    h.frame();
    h.click_id(id.key(("row", 0u64)));
    h.frame();

    // The second header is 90 to 120 down; the wheel takes the rows 30 up before it shows.
    let list = h.rect(id).unwrap();
    let (x, y) = (list.x + 50.0, list.y + 100.0);
    let (pos, delta, mods) = (Point::new(x, y), Point::new(0.0, -30.0), Modifiers::empty());
    let (phase, momentum) = (Phase::None, Phase::None);
    h.event(Event::Scroll { pos, delta, precise: true, phase, momentum, mods });
    h.press(x, y);
    h.release(x, y);
    h.frame();
    assert_eq!(h.app().sel.cursor().copied(), Some(0));
  }

  /// A quick click that went down on a header keeps the selection wherever it was released.
  #[test]
  fn a_quick_click_down_on_a_header_keeps_the_selection() {
    use crate::Harness;
    let mut h = Harness::new(Threes::default(), Size::new(300.0, 300.0), 1.0);
    let id = Id::of("list");
    h.frame();
    h.click_id(id.key(("row", 0u64)));
    h.frame();

    // Down at the second header's foot (90 to 120), up on the row under it.
    let list = h.rect(id).unwrap();
    let x = list.x + 50.0;
    h.press(x, list.y + 118.0);
    h.release(x, list.y + 122.0);
    h.frame();
    assert_eq!(h.app().sel.cursor().copied(), Some(0));
  }

  /// Rows under content margins: End shows the last one whole.
  #[test]
  fn rows_under_content_margins_show_the_last_one() {
    use crate::ui::ContentMarginPlacement;
    use crate::{Harness, NamedKey};
    #[derive(Default)]
    struct Margined(Selection);
    impl crate::App for Margined {
      fn view(&mut self, ui: &mut Ui) {
        ui.col(Style::new().size(px(200.0), px(200.0)), |ui| {
          let list =
            List::new(30, 20.0).selection(&mut self.0).style(Style::new().size(grow(), grow()));
          let m = ContentMarginPlacement::ScrollContent;
          list.show(ui.content_margins([28.0, 0.0, 12.0, 0.0], m).id("list"), |ui, _| {
            ui.label("row");
          });
        });
      }
    }

    let mut h = Harness::new(Margined::default(), Size::new(300.0, 300.0), 1.0);
    let id = Id::of("list");
    h.frame();
    let first = h.rect(id.key(("row", 0u64))).unwrap();
    assert_eq!(first.y - h.rect(id).unwrap().y, 28.0);

    h.click_id(id.key(("row", 0u64)));
    h.key(NamedKey::End, Modifiers::empty());
    h.frame();
    h.frame();
    let (v, last) = (h.rect(id).unwrap(), h.rect(id.key(("row", 29u64))).unwrap());
    assert!(last.y >= v.y && last.y + last.h <= v.y + v.h - 12.0 + 0.5, "{last:?} in {v:?}");
  }

  /// In a short list at the bottom anchor, a press on a header keeps the selection and one on
  /// the room above the rows clears it.
  #[test]
  fn headers_at_the_anchor_keep_the_selection() {
    use crate::Harness;
    use crate::ui::UnitPoint;
    #[derive(Default)]
    struct Low(Selection);
    impl crate::App for Low {
      fn view(&mut self, ui: &mut Ui) {
        let head = |ui: &mut Ui, _: usize| ui.label("head");
        ui.col(Style::new().size(px(200.0), px(200.0)), |ui| {
          let list = List::new(4, 20.0).sections(&[0, 2], 20.0, &head).selection(&mut self.0);
          let list = list.style(Style::new().size(grow(), grow()));
          list.show(ui.default_scroll_anchor(UnitPoint::BOTTOM).id("list"), |ui, _| {
            ui.label("row");
          });
        });
      }
    }

    let mut h = Harness::new(Low::default(), Size::new(300.0, 300.0), 1.0);
    let id = Id::of("list");
    h.frame();
    h.click_id(id.key(("row", 1u64)));
    h.frame();
    let head = h.rect(id.key(("head", 0u64))).unwrap();
    assert!(head.y > 50.0, "at the bottom: {head:?}");

    h.click(head.x + 50.0, head.y + head.h / 2.0);
    h.frame();
    assert_eq!(h.app().0.cursor().copied(), Some(1), "a header keeps it");
    h.click(head.x + 50.0, 10.0);
    h.frame();
    assert!(h.app().0.is_empty(), "the room above clears it");
  }

  #[test]
  fn delete_asks_and_escape_clears() {
    use crate::{Harness, NamedKey as K};
    let mut h = Harness::new(Days::default(), Size::new(300.0, 300.0), 1.0);
    let none = Modifiers::empty();
    h.set_os(Os::Mac);
    h.frame();
    h.click_id(Id::of("list").key(("row", 2u64)));

    // Backspace, Delete and Cmd-Backspace ask to delete the selection, which stays.
    h.key(K::Backspace, none);
    h.key(K::Delete, none);
    h.key(K::Backspace, Os::Mac.cmd());
    assert_eq!((h.app().deletes, h.app().sel.len()), (3, 1));

    // Escape clears it; with nothing selected, neither key is the list's.
    h.key(K::Escape, none);
    assert!(h.app().sel.is_empty());
    assert!(!h.key(K::Backspace, none) && !h.key(K::Escape, none));
    assert_eq!(h.app().deletes, 3);
  }

  /// Two sections of three rows 20 high, inset grouped, under headers 20 high.
  #[derive(Default)]
  struct Plates {
    sel: Selection,
  }

  impl crate::App for Plates {
    fn view(&mut self, ui: &mut Ui) {
      let head = |ui: &mut Ui, _: usize| ui.label("head");
      let list = List::new(6, 20.0).sections(&[0, 3], 20.0, &head).selection(&mut self.sel);
      list.show(ui.list_style(&InsetGroupedListStyle).id("list"), |_, _| {});
    }
  }

  #[test]
  fn inset_grouped_rows_lie_on_a_plate_per_section() {
    use crate::Harness;
    let mut h = Harness::new(Plates::default(), Size::new(300.0, 300.0), 1.0);
    let id = Id::of("list");
    let (row, head) = (|k: u64| id.key(("row", k)), |k: u64| id.key(("head", k)));
    h.frame();

    // Inset as a form page; the second header the gap between plates under the first plate.
    let list = h.rect(id).unwrap();
    let r: Vec<Rect> = (0..6).map(|k| h.rect(row(k)).unwrap()).collect();
    assert_eq!((r[0].x - list.x, list.x + list.w - r[0].x - r[0].w), (20.0, 20.0));
    let (h0, h3) = (h.rect(head(0)).unwrap(), h.rect(head(3)).unwrap());
    assert_eq!((h0.y - list.y, r[0].y, h3.y, h3.h), (12.0, h0.y + 20.0, r[2].y + 20.0, 50.0));
    assert_eq!(r[3].y, h3.y + h3.h);

    // The plate under each section's rows, the ground between; rounded at a section's ends.
    let img = h.render();
    let at = |r: Rect, dy: f32| img.pixel(r.x + r.w - 30.0, r.y + dy);
    let (plate, ground) = (at(r[1], 10.0), img.pixel(r[2].x + 50.0, h3.y + 10.0));
    assert_ne!(plate, ground);
    assert_eq!((at(r[4], 10.0), at(r[2], 19.0)), (plate, plate));
    assert_eq!(img.pixel(r[0].x + 0.5, r[0].y + 0.5), ground);
    assert_eq!(img.pixel(r[1].x + 0.5, r[1].y + 0.5), plate);

    // A hairline at the top of every row but a section's first, none beside a selected row.
    assert_ne!(at(r[1], 0.5), plate);
    assert_eq!((at(r[0], 0.5), at(r[3], 0.5)), (plate, plate));
    h.click_id(row(1));
    let img = h.render();
    let at = |r: Rect, dy: f32| img.pixel(r.x + r.w - 30.0, r.y + dy);
    assert_ne!(at(r[1], 10.0), plate);
    assert_eq!(at(r[2], 0.5), plate);
  }

  /// 100k rows keyed by a function that counts its calls.
  #[derive(Default)]
  struct Counted {
    calls: std::cell::Cell<usize>,
  }

  impl crate::App for Counted {
    fn view(&mut self, ui: &mut Ui) {
      let calls = &self.calls;
      let key = move |i: usize| {
        calls.set(calls.get() + 1);
        i as u64 * 7
      };
      List::new(100_000, 20.0).key(&key).show(ui.id("list"), |ui, _| ui.label("row"));
    }
  }

  #[test]
  fn a_press_near_the_end_finds_its_row_without_a_scan() {
    use crate::Harness;
    let mut h = Harness::new(Counted::default(), Size::new(200.0, 200.0), 1.0);
    h.rt.ui.store.raw::<ScrollState>(Id::of("list")).offset[1] = 1_999_000.0;
    h.redraw();
    h.frame();
    let row = Id::of("list").key(("row", 99_955u64 * 7));
    let r = h.rect(row).expect("row 99955 built");

    h.app().calls.set(0);
    h.click(r.x + 5.0, r.y + 5.0);
    let calls = h.app().calls.get();
    assert_eq!(h.focus_id(), Some(Id::of("list")));
    assert!(calls < 100, "{calls} key calls for one press");
  }

  #[test]
  fn builds_only_the_rows_in_view() {
    let id = Id::of("list");
    let (st, shown, short) = frame(UiState::default(), 100_000, -1.0);

    // The window's height before the list has a viewport: 11 rows and the overscan.
    assert_eq!((shown, short), (13, false));
    let sc = st.scroll(id).unwrap();
    assert_eq!((sc.content.h, sc.viewport.h), (1_000_000.0, 100.0));

    // Scrolled to the end: the last rows, nothing past them.
    let (st, shown, short) = frame(st, 100_000, 2_000_000.0);
    assert_eq!((shown, short), (12, false));
    assert_eq!(st.scroll(id).unwrap().offset.y, 999_900.0);
    assert!(st.last.rect(id.key(("row", 99_999u64))).is_some());
    assert!(st.last.rect(id.key(("row", 99_988u64))).is_some());
    assert!(st.last.rect(id.key(("row", 99_987u64))).is_none());

    // The count drops under the offset: clamped in the view too, rows shown from the top; the
    // scrollbar, showing since the offset moved, drew from the old content: the view runs again.
    let (st, shown, short) = frame(st, 5, -1.0);
    assert_eq!((shown, short), (5, true));
    assert_eq!(st.scroll(id).unwrap().offset.y, 0.0);
  }

  /// Rows with a button each, an odd row's with a menu of its own, under the list's row menu,
  /// and a text with an id of its own (a tooltip's); the buttons' clicks.
  #[derive(Default)]
  struct Buttons {
    sel: Selection,
    clicks: usize,
    focused: bool,
  }

  impl crate::App for Buttons {
    fn view(&mut self, ui: &mut Ui) {
      let list = List::new(10, 20.0)
        .multi()
        .selection(&mut self.sel)
        .style(Style::new().size(grow(), grow()));
      let mut clicks = 0;
      let r = list.show(ui.id("list"), |ui, row| {
        ui.id(("t", row.index)).label("Tip");
        let b = ui.id(("b", row.index)).button("B");
        clicks += b.clicked as usize;
        if row.index % 2 == 1 {
          ui.context_menu(b.id, || crate::Menu::new(vec![crate::Item::button("own", "Own")]));
        }
      });
      ui.context_menu(r.id, || crate::Menu::new(vec![crate::Item::button("row", "Row")]));
      self.clicks += clicks;
      self.focused = r.focused;
    }
  }

  /// As in SwiftUI: a click on a button in a row is the button's, the selection as it was; one
  /// on a row's text, named for a tooltip, selects the row, Cmd-click adding it.
  #[test]
  fn a_click_on_a_rows_button_is_the_buttons_on_its_text_the_rows() {
    use crate::Harness;
    let mut h = Harness::new(Buttons::default(), Size::new(200.0, 200.0), 1.0);
    h.click_id(Id::of(("t", 1)));
    h.frame();
    assert_eq!((h.app().sel.cursor().copied(), h.app().clicks), (Some(1), 0));

    h.click_id(Id::of(("b", 3)));
    h.frame();
    assert_eq!((sorted(&h.app().sel), h.app().clicks), (vec![1], 1));

    let r = h.rect(Id::of(("t", 4))).unwrap();
    let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    h.modifiers(crate::CMD).press(x, y);
    h.release(x, y);
    h.frame();
    assert_eq!(sorted(&h.app().sel), [1, 4]);
  }

  #[test]
  fn a_right_click_on_a_rows_element_is_the_rows_unless_it_has_a_menu() {
    use crate::Harness;
    let mut h = Harness::new(Buttons::default(), Size::new(200.0, 200.0), 1.0);
    h.set_native_menus(true);
    h.frame();
    let at = |h: &Harness<Buttons>, i: usize| {
      let r = h.rect(Id::of(("b", i))).unwrap();
      (r.x + r.w / 2.0, r.y + r.h / 2.0)
    };
    let asked =
      |h: &mut Harness<Buttons>| h.context_menu(None).map(|(_, m)| m.items[0].label().to_owned());

    // A button with no menu: its row's menu, that row selected.
    let (x, y) = at(&h, 2);
    h.right_click(x, y);
    h.frame();
    assert_eq!(asked(&mut h).as_deref(), Some("Row"));
    assert_eq!(h.app().sel.cursor().copied(), Some(2));

    // One with its own: that menu, the selection as it was.
    let (x, y) = at(&h, 3);
    h.right_click(x, y);
    h.frame();
    assert_eq!(asked(&mut h).as_deref(), Some("Own"));
    assert_eq!(h.app().sel.cursor().copied(), Some(2));
  }

  /// Rows whose secondary click targets the row outside the selection ([List::clicked_row]):
  /// the row its menu is open on, and the menu's answer with that row.
  #[derive(Default)]
  struct Clicked {
    sel: Selection,
    on: Option<usize>,
    outlined: Vec<usize>,
    answered: Option<(usize, &'static str)>,
  }

  impl crate::App for Clicked {
    fn view(&mut self, ui: &mut Ui) {
      let list = List::new(6, 20.0).multi().clicked_row().selection(&mut self.sel);
      let mut outlined = Vec::new();
      let ui2 = ui.list_style(&InsetListStyle).id("list");
      let r = list.style(Style::new().size(grow(), grow())).show(ui2, |ui, row| {
        if row.clicked {
          outlined.push(row.index);
        }

        ui.label("Row");
      });
      let menu = || crate::Menu::new(vec![crate::Item::button("open", "Open")]);
      if let Some(a) = ui.context_menu(r.id, menu) {
        self.answered = r.clicked.map(|i| (i, a));
      }

      (self.on, self.outlined) = (r.clicked, outlined);
    }
  }

  /// As AppKit's: a secondary click on a row outside the selection leaves it, the menu that
  /// row's alone, the row outlined while it is open and still its in the answer's frame; one on a
  /// selected row is the selection's.
  #[test]
  fn a_menu_on_a_row_outside_the_selection_targets_it_alone() {
    use crate::Harness;
    let mut h = Harness::new(Clicked::default(), Size::new(200.0, 200.0), 1.0);
    h.frame();
    let row = |h: &Harness<Clicked>, k: u64| {
      let r = h.rect(Id::of("list").key(("row", k))).unwrap();
      (r.x + r.w / 2.0, r.y + r.h / 2.0)
    };
    let (x, y) = row(&h, 1);
    h.click(x, y);
    h.frame();

    let (x, y) = row(&h, 3);
    h.right_click(x, y);
    h.frame();
    assert_eq!(sorted(&h.app().sel), [1]);
    assert_eq!((h.app().on, h.app().outlined.clone()), (Some(3), vec![3]));

    h.click_menu_item("Open");
    h.frame();
    assert_eq!(h.app().answered, Some((3, "open")));
    assert_eq!((h.app().on, sorted(&h.app().sel)), (None, vec![1]));

    // On the selected row: the selection's, none outlined.
    let (x, y) = row(&h, 1);
    h.right_click(x, y);
    h.frame();
    assert_eq!((h.app().on, h.app().outlined.clone()), (None, vec![]));
    assert!(h.menu_open(Id::of("list")));
  }

  /// The platform's own menu answers with the menu closed already: the row is still the one the
  /// answer is for.
  #[test]
  fn a_native_menus_answer_targets_the_clicked_row() {
    use crate::Harness;
    let mut h = Harness::new(Clicked::default(), Size::new(200.0, 200.0), 1.0);
    h.set_native_menus(true);
    h.frame();
    let r = h.rect(Id::of("list").key(("row", 3))).unwrap();
    h.right_click(r.x + r.w / 2.0, r.y + r.h / 2.0);
    h.frame();
    assert_eq!(h.app().on, Some(3));
    assert!(h.context_menu(Some("Open")).is_some());
    assert_eq!(h.app().answered, Some((3, "open")));
    h.frame();
    assert_eq!(h.app().on, None);
  }

  /// A list looks focused under the drawn menu it opened, as under a native one, while the menu
  /// has the keys; closed, the focus is back.
  #[test]
  fn a_list_looks_focused_under_its_drawn_menu() {
    use crate::Harness;
    let mut h = Harness::new(Buttons::default(), Size::new(200.0, 200.0), 1.0);
    h.frame();
    let r = h.rect(Id::of(("t", 2))).unwrap();
    h.right_click(r.x + r.w / 2.0, r.y + r.h / 2.0);
    h.frame();
    assert!(h.menu_open(Id::of("list")) && h.app().focused);
    assert_ne!(h.focus_id(), Some(Id::of("list")), "the menu has the keys");
    h.key(crate::NamedKey::Escape, crate::Modifiers::empty());
    h.frame();
    assert_eq!((h.focus_id(), h.app().focused), (Some(Id::of("list")), true));
  }

  /// Six rows 20 high in two sections under headers 30 high, each with a text, a button and a
  /// disabled one; a box after the list. Scrolls in its 100 high; `tall`, 300 high, room under
  /// the rows.
  #[derive(Default)]
  struct Ground {
    sel: Selection,
    clicks: usize,
    tall: bool,
  }

  impl crate::App for Ground {
    fn view(&mut self, ui: &mut Ui) {
      let clicks = std::cell::Cell::new(0);
      let head = |ui: &mut Ui, g: usize| {
        ui.id(("t", g)).label("head");
        ui.spacer();
        clicks.set(clicks.get() + ui.id(("b", g)).button("B").clicked as usize);
        ui.disabled(true).id(("off", g)).button("Off");
      };
      ui.col(Style::new().size(px(200.0), px(if self.tall { 300.0 } else { 100.0 })), |ui| {
        let list = List::new(6, 20.0).sections(&[0, 3], 30.0, &head).multi();
        let list = list.selection(&mut self.sel).style(Style::new().size(grow(), grow()));
        list.show(ui.id("list"), |ui, _| ui.label("row"));
      });
      ui.id("after").el(Style::new().size(px(200.0), px(50.0)));
      self.clicks += clicks.get();
    }
  }

  /// As a table view on macOS: a plain press on the room under the rows clears the selection;
  /// one on a header (its text, the room beside it, its button, enabled or not), with Cmd or
  /// Shift, on the scrollbar or off the list keeps it, as a source list's group row does.
  #[test]
  fn a_press_on_the_lists_ground_clears_the_selection() {
    use crate::Harness;
    let mut h = Harness::new(Ground::default(), Size::new(300.0, 300.0), 1.0);
    let id = Id::of("list");
    let row = |k: u64| id.key(("row", k));
    h.frame();
    let pick = |h: &mut Harness<Ground>| {
      h.click_id(row(1));
      h.frame();
      assert_eq!(sorted(&h.app().sel), [1]);
    };

    pick(&mut h);
    let (t, b) = (h.rect(Id::of(("t", 0))).unwrap(), h.rect(Id::of(("b", 0))).unwrap());
    let (x, y) = ((t.x + t.w + b.x) / 2.0, t.y + t.h / 2.0);
    for mods in [CMD, Modifiers::SHIFT] {
      h.modifiers(mods).press(x, y);
      h.release(x, y);
      h.frame();
    }

    h.click_id(Id::of(("b", 0)));
    h.click_id(Id::of(("off", 0)));
    h.click_id(Id::of("after"));
    h.frame();
    assert_eq!((sorted(&h.app().sel), h.app().clicks), (vec![1], 1));

    // The scrollbar, shown with the pointer in its strip: its thumb keeps the selection.
    let v = h.rect(id).unwrap();
    h.move_to(v.x + v.w - 3.0, v.y + 20.0);
    h.frame();
    let thumb = h.rect(id.key(("thumb", 1usize))).expect("a thumb");
    h.click(thumb.x + thumb.w / 2.0, thumb.y + thumb.h / 2.0);
    h.frame();
    assert_eq!(sorted(&h.app().sel), [1]);

    // The room beside the header's text keeps it; its text too.
    h.click(x, y);
    h.click_id(Id::of(("t", 0)));
    h.frame();
    assert_eq!(sorted(&h.app().sel), [1]);

    // The room under the rows clears it.
    h.app_mut().tall = true;
    h.frame();
    let v = h.rect(id).unwrap();
    h.click(v.x + 50.0, v.y + v.h - 10.0);
    h.frame();
    assert!(h.app().sel.is_empty());
  }

  /// Two rows in a list with no menu, inside an element with one.
  struct Inside;

  impl crate::App for Inside {
    fn view(&mut self, ui: &mut Ui) {
      let r = ui.id("outer").col(Style::new().size(px(200.0), px(200.0)), |ui| {
        let list = List::new(2, 20.0).style(Style::new().size(grow(), grow()));
        list.show(ui.id("list"), |ui, _| ui.label("row"));
      });
      ui.context_menu(r.response.id, || {
        crate::Menu::new(vec![crate::Item::button("outer", "Outer")])
      });
    }
  }

  #[test]
  fn a_list_with_no_menu_leaves_the_press_off_its_rows_to_its_parent() {
    use crate::Harness;
    let mut h = Harness::new(Inside, Size::new(300.0, 300.0), 1.0);
    h.set_native_menus(true);
    h.frame();
    h.right_click(100.0, 150.0);
    h.frame();
    let asked = h.context_menu(None).map(|(_, m)| m.items[0].label().to_owned());
    assert_eq!(asked.as_deref(), Some("Outer"));
  }
  #[derive(Default)]
  struct Bare {
    sel: Selection,
    bare: bool,
  }

  impl crate::App for Bare {
    fn view(&mut self, ui: &mut Ui) {
      ui.col(Style::new().size(px(200.0), px(100.0)), |ui| {
        let list =
          List::new(3, 20.0).selection(&mut self.sel).style(Style::new().size(grow(), grow()));
        let list = list.row_style(Style::new().w(grow()).pad(8.0));
        let ui = if self.bare { ui.list_style(&PlainListStyle) } else { ui };
        let inner = Style::new().size(px(10.0), px(4.0));
        list.show(ui.id("list"), |ui, row| _ = ui.id(("in", row.index)).el(inner));
      });
    }
  }

  /// A row style's padding moves the row's content in.
  #[test]
  fn a_row_styles_padding_moves_the_content_in() {
    use crate::Harness;
    let h = Harness::new(Bare::default(), Size::new(300.0, 300.0), 1.0);
    let row = h.rect(Id::of("list").key(("row", 1u64))).unwrap();
    let inner = h.rect(Id::of(("in", 1))).unwrap();
    assert_eq!((inner.x - row.x, inner.y - row.y), (8.0, 8.0));
  }

  /// Plain, a selected row keeps the list's ground for the app to paint.
  #[test]
  fn plain_rows_leave_the_selection_to_the_app() {
    use crate::Harness;
    let mut h = Harness::new(Bare::default(), Size::new(300.0, 300.0), 1.0);
    let row = h.rect(Id::of("list").key(("row", 1u64))).unwrap();
    // Inset, the selection fills the row; plain, the row shows the ground as a row below.
    h.click_id(Id::of("list").key(("row", 1u64)));
    h.frame();
    let filled = h.render().pixel(row.x + 150.0, row.y + 10.0);

    h.app_mut().bare = true;
    h.frame();
    let img = h.render();
    let (bare, other) =
      (img.pixel(row.x + 150.0, row.y + 10.0), img.pixel(row.x + 150.0, row.y + 30.0));
    assert_eq!(h.app().sel.cursor().copied(), Some(1));
    assert_ne!(bare, filled);
    assert_eq!(bare, other);
  }

  /// Inset, as SwiftUI's on macOS: the selection 10 in from the row's sides, rounded, one fill
  /// over two adjacent rows; the content 16 in.
  #[test]
  fn the_inset_selection_is_rounded_and_one_over_adjacent_rows() {
    use crate::Harness;
    struct Two(Selection);
    impl crate::App for Two {
      fn view(&mut self, ui: &mut Ui) {
        ui.col(Style::new().size(px(200.0), px(100.0)).bg([1.0; 4]), |ui| {
          let list = List::new(3, 20.0)
            .multi()
            .selection(&mut self.0)
            .style(Style::new().size(grow(), grow()));
          let inner = Style::new().size(px(10.0), px(4.0));
          list.show(ui.id("list"), |ui, row| _ = ui.id(("in", row.index)).el(inner));
        });
      }
    }

    let mut sel = Selection::default().multiple(true);
    sel.select(0);
    sel.toggle(1);
    let mut h = Harness::new(Two(sel), Size::new(200.0, 100.0), 1.0);
    let (row, inner) =
      (h.rect(Id::of("list").key(("row", 0u64))).unwrap(), h.rect(Id::of(("in", 0))));
    assert_eq!(inner.unwrap().x - row.x, 16.0);

    let img = h.render();
    let white = [255; 4];
    let px = |x: f32, y: f32| img.pixel(row.x + x, row.y + y);
    assert_eq!(px(5.0, 10.0), white, "outside the inset");
    assert_ne!(px(12.0, 10.0), white, "filled");
    assert_eq!(px(10.5, 0.5), white, "a rounded corner at the top");
    assert_ne!(px(10.5, 20.0), white, "none where the two meet");
    assert_eq!(px(10.5, 39.5), white, "one again at the bottom");
  }

  /// Content taller than its row overflows the inset fill, which keeps to the row.
  #[test]
  fn the_inset_selection_keeps_to_its_row() {
    use crate::Harness;
    struct Tall(Selection);
    impl crate::App for Tall {
      fn view(&mut self, ui: &mut Ui) {
        ui.col(Style::new().size(px(200.0), px(100.0)).bg([1.0; 4]), |ui| {
          let list =
            List::new(3, 20.0).selection(&mut self.0).style(Style::new().size(grow(), grow()));
          let tall = Style::new().size(px(10.0), px(30.0));
          list.show(ui.id("list"), |ui, row| _ = ui.id(("in", row.index)).el(tall));
        });
      }
    }

    let mut sel = Selection::default();
    sel.select(0);
    let mut h = Harness::new(Tall(sel), Size::new(200.0, 100.0), 1.0);
    let row = |k: u64| h.rect(Id::of("list").key(("row", k))).unwrap();
    let (r0, r1) = (row(0), row(1));
    assert_eq!((r0.h, r1.y), (20.0, r0.y + 20.0));
    assert_eq!(h.render().pixel(r1.x + 12.0, r1.y + 5.0), [255; 4], "no fill under row 1");
  }

  /// A row clipped inside its padding still is, the fill holding the padding.
  #[test]
  fn an_inset_row_clipped_inside_its_padding_still_is() {
    use crate::Harness;
    struct Clipped;
    impl crate::App for Clipped {
      fn view(&mut self, ui: &mut Ui) {
        ui.col(Style::new().size(px(200.0), px(100.0)).bg([1.0; 4]), |ui| {
          let row = Style::new().pad(10.0).clip_content();
          let list = List::new(2, 40.0).row_style(row).style(Style::new().size(grow(), grow()));
          let tall = Style::new().size(px(50.0), px(40.0)).bg([0.0, 0.0, 0.0, 1.0]);
          list.show(ui.id("list"), |ui, _| _ = ui.el(tall));
        });
      }
    }

    let mut h = Harness::new(Clipped, Size::new(200.0, 100.0), 1.0);
    let row = h.rect(Id::of("list").key(("row", 0u64))).unwrap();
    let img = h.render();
    assert_eq!(img.pixel(row.x + 20.0, row.y + 20.0), [0, 0, 0, 255], "the content");
    assert_eq!(img.pixel(row.x + 20.0, row.y + 35.0), [255; 4], "clipped in the padding");
  }

  /// The inset selection dims with a disabled list and fades with what holds it, as its rows do.
  #[test]
  fn the_inset_selection_fades_with_the_list() {
    use crate::Harness;
    struct Faded(Selection, bool, f32);
    impl crate::App for Faded {
      fn view(&mut self, ui: &mut Ui) {
        ui.col(Style::new().size(px(200.0), px(100.0)).bg([1.0; 4]), |ui| {
          ui.col(Style::new().size(grow(), grow()).opacity(self.2), |ui| {
            let list =
              List::new(3, 20.0).selection(&mut self.0).style(Style::new().size(grow(), grow()));
            list.show(ui.disabled(self.1).id("list"), |ui, _| ui.label("row"));
          });
        });
      }
    }

    let fill = |off: bool, opacity: f32| {
      let mut sel = Selection::default();
      sel.select(0);
      let mut h = Harness::new(Faded(sel, off, opacity), Size::new(200.0, 100.0), 1.0);
      let row = h.rect(Id::of("list").key(("row", 0u64))).unwrap();
      h.render().pixel(row.x + 12.0, row.y + 10.0)
    };
    let shown = fill(false, 1.0);
    for faded in [fill(true, 1.0), fill(false, 0.4)] {
      assert!(faded[0] > shown[0] && faded[2] > shown[2], "{faded:?} lighter than {shown:?}");
    }
  }

  /// The selection's row as a text above the list, which reads it before the list changes it.
  #[derive(Default)]
  struct Above {
    sel: Selection,
    shown: Option<usize>,
  }

  impl crate::App for Above {
    fn view(&mut self, ui: &mut Ui) {
      self.shown = self.sel.cursor().copied();
      ui.col(Style::new().size(px(200.0), px(100.0)), |ui| {
        let list =
          List::new(3, 20.0).selection(&mut self.sel).style(Style::new().size(grow(), grow()));
        list.show(ui.id("list"), |ui, _| ui.label("row"));
      });
    }
  }

  /// A press that changes the selection asks for the next frame: what the view built before the
  /// list catches up while the button is still held.
  #[test]
  fn a_changed_selection_shows_in_the_next_frame() {
    use crate::Harness;
    let mut h = Harness::new(Above::default(), Size::new(300.0, 300.0), 1.0);
    // Focused by a first click, so the press changes only the selection.
    h.click_id(Id::of("list").key(("row", 0u64)));
    h.wait(Duration::from_millis(500));
    let row = h.rect(Id::of("list").key(("row", 1u64))).unwrap();
    let (x, y) = (row.x + 20.0, row.y + 10.0);
    h.move_to(x, y);
    h.wait(Duration::from_millis(50));
    h.press(x, y);
    h.wait(Duration::from_millis(50));
    assert_eq!((h.app().sel.cursor().copied(), h.app().shown), (Some(1), Some(1)));
  }

  /// A list of 100 rows 20 high in a box 200 high, asking for row `.0` at anchor `.1` next.
  struct Anchored(Option<(usize, Option<UnitPoint>)>, Selection);

  impl crate::App for Anchored {
    fn view(&mut self, ui: &mut Ui) {
      if let Some((i, anchor)) = self.0.take() {
        ui.reveal_row(Id::of("list"), i, anchor);
      }

      ui.col(Style::new().size(px(200.0), px(200.0)), |ui| {
        let list =
          List::new(100, 20.0).selection(&mut self.1).style(Style::new().size(grow(), grow()));
        list.show(ui.id("list"), |ui, _| ui.label("row"));
      });
    }
  }

  /// A row asked at an anchor lies there: its top at the list's top, its middle on the middle,
  /// its end at the end; with none, the least that shows it; near the ends, as far as they go.
  #[test]
  fn a_row_is_revealed_at_its_anchor() {
    use crate::Harness;
    let (top, center, bottom) = (UnitPoint::TOP, UnitPoint::CENTER, UnitPoint::BOTTOM);
    let cases = [
      (50, Some(top), 0.0),
      (50, Some(center), 90.0),
      (50, Some(bottom), 180.0),
      (50, None, 180.0),
      (99, Some(top), 180.0),
      (1, Some(bottom), 20.0),
    ];
    for (i, anchor, want) in cases {
      let mut h = Harness::new(Anchored(None, Selection::default()), Size::new(300.0, 300.0), 1.0);
      h.app_mut().0 = Some((i, anchor));
      h.redraw();
      h.frame();
      h.frame();

      let list = h.rect(Id::of("list")).unwrap();
      let r = h.rect(Id::of("list").key(("row", i as u64))).expect("built");
      assert_eq!(r.y - list.y, want, "row {i} at {anchor:?}");
    }
  }
}
