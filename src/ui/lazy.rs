// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Columns built in view only ([Ui::lazy_col], SwiftUI's `LazyVStack`): items of any height,
//! their style's gap apart, inside the nearest scroll area, of which only those it shows, and
//! [MARGIN] around, are built, between two spacers that keep the whole column's height. An item
//! is as high as it lays out;
//! one not built yet counts as high as the first measured were on average, so a column of
//! 100k items costs what those on screen do, and the scrollbar, the wheel, paging,
//! [Ui::scroll_to] and [Ui::reveal_item] are those of the whole.
//!
//! ```ignore
//! ui.default_scroll_anchor(UnitPoint::BOTTOM).scroll_area(Style::new().grow(), |ui| {
//!   let col = Style::new().w(grow()).gap(6.0);
//!   ui.id("history").lazy_col(col, self.msgs.len(), |i| self.msgs[i].id, |ui, i| bubble(ui, i));
//! });
//! ```
//!
//! Heights are measured as items show, by the layout, and kept per item key while the column's
//! width holds; a new width measures again those that show. When a measure replaces a guess
//! above what shows, the area's offset moves by the difference, so the content in view stays
//! put (an area held at its end by its anchor stays there instead).
//!
//! The column's place in its scroll area is the last frame's; when the layout shows more of it
//! than was built (the first frame, the viewport grew, measured items came out shorter than
//! guessed) the view runs again at once (`Ui::partial_short`), up to the runtime's passes. The
//! items not measured are guessed from those next to them, so a pass or two fills the viewport;
//! heights the guesses keep missing pass after pass can leave a gap for a frame, which the next
//! fills.
//! `List` is a list that is its own scroll area, of rows of one height, with selection and keys.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash};
use std::ops::Range;

use super::input::{self, ScrollState};
use super::{Align, Flow, Id, Kind, Style, Ui, UnitPoint, grow, px};
use crate::scene::Rect;
use crate::text::FxHasher;

/// How far past the viewport items are built, in points: a wheel step and more.
const MARGIN: f64 = 200.0;

/// The passes a reveal may take to show its item.
const TRIES: u8 = 8;

/// An item's height before any is measured: a row of text.
const GUESS: f64 = 32.0;

/// A column's state in the store: the items' heights as measured or guessed, where each ends,
/// the items built last, and an item to reveal with the frames it may still take.
#[derive(Default)]
struct Lazy {
  /// The space between items, as `ends` counts it.
  gap: f64,
  /// Measured heights by item id, at `width`, of the items the column has now.
  seen: HashMap<Id, f64, BuildHasherDefault<FxHasher>>,
  width: f64,
  /// The height of an item not measured: the mean of the first measured at this width, or of
  /// the last width's until then.
  guess: Option<f64>,
  fresh: bool,
  /// By index: the height measured, NaN where none is; and where each item ends, with the gap
  /// after it.
  heights: Vec<f64>,
  ends: Vec<f64>,
  /// The indices measured in `heights` and their items' ids: another item at one means the
  /// items changed, not only grew.
  measured: Vec<(usize, Id)>,
  /// The items built last pass, and the one at the viewport's top then: its index, id and
  /// top.
  built: Range<usize>,
  anchor: Option<(usize, Id, f64)>,
  /// The area's anchor held it at an end then.
  held: bool,
  /// An item to reveal, the anchor's height on it and the viewport (`None`: the least scroll),
  /// and the passes it may still take.
  reveal: Option<(usize, Option<f32>, u8)>,
}

impl Lazy {
  /// The top of item `i`; for `i == len`, the column's height and a gap.
  fn top(&self, i: usize) -> f64 {
    if i == 0 { 0.0 } else { self.ends[i - 1] }
  }

  /// The end of item `i`, the gap after it not counted.
  fn end(&self, i: usize) -> f64 {
    self.ends[i] - self.gap
  }

  /// The items' height, from the first one's top to the last one's end.
  fn total(&self) -> f64 {
    self.ends.len().checked_sub(1).map_or(0.0, |i| self.end(i))
  }

  /// The item at depth `y`: the first that ends below it, `len` past the end.
  fn at(&self, y: f64) -> usize {
    self.ends.partition_point(|&e| e <= y)
  }

  /// Indexes the heights for the `n` items `item` names: grown at the end, the old indices
  /// hold; else each is looked up by its id. Returns whether they changed, which the measured
  /// ones tell, each still at its item or not: what shows and has shown, not every item.
  fn index(&mut self, n: usize, item: &impl Fn(usize) -> Id) -> bool {
    let old = self.heights.len();
    let held = n >= old && self.measured.iter().all(|&(i, id)| item(i) == id);
    if held && n == old {
      return false;
    }

    // Indexed anew, the heights of the items gone go too.
    let mut gone = HashMap::default();
    if !held {
      self.heights.clear();
      self.measured.clear();
      gone = std::mem::take(&mut self.seen);
    }

    for i in self.heights.len()..n {
      let id = item(i);
      let h = gone.get(&id).or(self.seen.get(&id)).copied();
      if let Some(h) = h {
        self.seen.insert(id, h);
        self.measured.push((i, id));
      }

      self.heights.push(h.unwrap_or(f64::NAN));
    }

    true
  }

  /// The item `room` points from item `i`'s top: down, the first past it; up, the last within
  /// it. Those not measured are as high as the nearest measured before them, `near` till one is.
  fn reach(&self, mut i: usize, down: bool, mut room: f64, mut near: f64) -> usize {
    let n = self.heights.len();
    while room > 0.0 && (if down { i < n } else { i > 0 }) {
      let j = if down { i } else { i - 1 };
      near = if self.heights[j].is_nan() { near } else { self.heights[j] };
      (room, i) = (room - near - self.gap, if down { i + 1 } else { j });
    }

    i
  }

  /// Where each item ends, with the gap after it, by the heights measured and the guess for
  /// the rest.
  fn sum(&mut self) {
    let (guess, gap) = (self.guess.unwrap_or(GUESS), self.gap);
    let mut end = 0.0;
    self.ends.clear();
    self.ends.extend(self.heights.iter().map(|&h| {
      end += if h.is_nan() { guess } else { h } + gap;
      end
    }));
  }
}

impl<'a> Ui<'a> {
  /// A column of `count` items in a box of `style`, as SwiftUI's `LazyVStack(spacing:)`, each
  /// as high as `item(ui, i)` lays it out and `style.gap` apart, as [Ui::col] puts them; built
  /// only for those the nearest vertically scrolling area shows and `MARGIN` around (all outside
  /// one); returns the items built. An item's box is keyed by `key(i)`, unique and stable while
  /// it is the same thing: it keeps its ids, hover, focus and measured height as the column
  /// scrolls and items come and go before it. The column's id is the one set ([Ui::id],
  /// [Ui::key]) or its place among its siblings, not taking input.
  pub fn lazy_col<K: Hash>(
    &mut self,
    style: Style,
    count: usize,
    key: impl Fn(usize) -> K,
    mut item: impl FnMut(&mut Ui<'a>, usize),
  ) -> Range<usize> {
    let id = self.take_id();
    let item_id = |i: usize| id.key(key(i));
    let mut lz = std::mem::take(self.state::<Lazy>(id));
    let mut changed = lz.index(count, &item_id);
    // The items are placed from the box's padding, which the box's height adds to theirs.
    let (gap, pad) = (f64::from(style.gap), [f64::from(style.pad[0]), f64::from(style.pad[2])]);
    if lz.gap != gap {
      (lz.gap, changed) = (gap, true);
    }

    // The scroll area around it.
    let t = &self.st.tree;
    let area =
      self.st.stack.iter().rev().map(|&(i, _)| i).find(|&i| t.nodes[i as usize].style.scroll.at(1));
    let area_id = area.map(|i| t.nodes[i as usize].id);

    // The item at the viewport's top: where the last pass meant it to be, or where it lay when
    // the anchor held the area at an end (the layout put the offset there, not the view).
    let last = &self.st.last;
    let keep = match (lz.anchor.take(), area_id.and_then(|a| last.get(a)), last.get(id)) {
      (Some(k), ..) if !lz.held => Some(k),
      (_, Some(a), Some(c)) if lz.held => (lz.built.start..lz.built.end.min(count)).find_map(|i| {
        let r = last.get(item_id(i))?;
        (r.pos[1] + r.size[1] > a.pos[1]).then_some((i, r.id, r.pos[1] - c.pos[1] - pad[0]))
      }),
      _ => None,
    };

    // Measures what the last layout laid out: a new width forgets what it measured before.
    if let Some(c) = last.get(id).filter(|c| c.size[0] != lz.width) {
      lz.width = c.size[0];
      lz.seen.clear();
      lz.heights.fill(f64::NAN);
      lz.measured.clear();
      (lz.fresh, changed) = (true, true);
    }

    let (mut sum, mut k) = (0.0, 0);
    for i in lz.built.start..lz.built.end.min(count) {
      let Some(r) = last.get(item_id(i)) else { continue };
      let h = r.size[1];
      (sum, k) = (sum + h, k + 1);
      if lz.heights[i].is_nan() {
        lz.measured.push((i, r.id));
      }

      if lz.heights[i] != h {
        lz.heights[i] = h;
        lz.seen.insert(r.id, h);
        changed = true;
      }
    }

    if k > 0 && (lz.guess.is_none() || lz.fresh) {
      (lz.guess, lz.fresh, changed) = (Some(sum / f64::from(k)), false, true);
    }

    if changed {
      lz.sum();
    }

    // The item at the viewport's top moved by what changed above it: the offset follows, so
    // what shows stays put. Not while the anchor holds the area at its end, nor past an offset
    // asked for since, which is in the content as it is now.
    let held = |ui: &Ui| {
      let st = area_id.and_then(|a| ui.st.store.peek::<ScrollState>(a));
      st.is_some_and(ScrollState::held)
    };
    let asked = area_id.and_then(|a| self.st.store.peek::<ScrollState>(a)).is_some_and(|s| s.asked);
    if let (Some((i, at, was)), Some(a)) = (keep, area_id)
      && i < count
      && item_id(i) == at
      && !held(self)
      && !asked
    {
      let by = lz.top(i) - was;
      if by != 0.0 {
        self.st.store.raw::<ScrollState>(a).offset[1] += by;
      }
    }

    // In `f64` throughout: a column of a million rows passes `f32`'s whole numbers.
    let sc = area_id.and_then(|a| self.st.scroll_exact(a));
    // Placed by the offset it was laid out at, seen through the offset the input set since.
    let laid = area_id.and_then(|a| self.st.last.get(a));
    let top = match (laid, self.st.last.get(id)) {
      (Some(a), Some(c)) => c.pos[1] + pad[0] - a.pos[1] + a.scroll[1],
      _ => pad[0],
    };

    // An item to reveal is scrolled to until a layout shows it where the scroll puts it (a tall
    // one from its top; anchored, at the anchor or as near as the ends let it): the column may
    // move under it meanwhile, its items be measured, or it not be laid out yet.
    let n = count;
    if let Some((i, anchor, tries)) = lz.reveal.filter(|&(i, _, t)| i < n && t > 0) {
      let max = area_id.and_then(|a| self.st.last.get(a)).map_or(0.0, |a| input::max_scroll(a)[1]);
      let placed = |vp: Rect, r: Rect, off: f64| match anchor {
        None => r.y >= vp.y - 0.5 && (r.y + r.h <= vp.y + vp.h + 0.5 || r.y <= vp.y + 0.5),
        Some(a) => {
          let d = r.y - (vp.y + a * (vp.h - r.h));
          d.abs() <= 0.5 || d > 0.0 && off <= 0.5 || d < 0.0 && off >= max - 0.5
        }
      };
      let shows = tries < TRIES
        && sc.zip(self.rect(item_id(i))).is_some_and(|((off, vp), r)| placed(vp, r, off[1]));
      lz.reveal = (!shows).then_some((i, anchor, tries - 1));
      if let (false, Some((off, _)), Some(a)) = (shows, sc, area_id) {
        let (from, to) = (lz.top(i), lz.end(i));
        self.reveal_exact(a, [off[0], top + from, 1.0, to - from], [None, anchor]);
      }

      self.st.animating |= !shows;
    }

    // The offset the layout will take: the one asked within the last frame's content, grown or
    // shrunk by the column, or the end the anchor holds it at. Before the area is laid out, a
    // window's height where it was asked to scroll, or else where its anchor opens it; outside
    // one, everything.
    let total = lz.total();
    let sc = area_id.and_then(|a| self.st.scroll_exact(a));
    let st = area_id.and_then(|a| self.st.store.peek::<ScrollState>(a));
    let (off, view) = match (sc, area_id.and_then(|a| self.st.last.get(a)), st) {
      (Some((_, vp)), Some(a), Some(s)) => {
        let col = self.st.last.get(id).map_or(total, |c| c.size[1] - pad[0] - pad[1]);
        let max = (input::max_scroll(a)[1] + total - col).max(0.0);
        let off = if s.held() { max } else { s.offset[1].clamp(0.0, max) };
        (off, f64::from(vp.h))
      }
      (Some((off, vp)), ..) => (off[1], f64::from(vp.h)),
      (None, _, Some(s)) if area.is_some() && s.laid => (s.offset[1], f64::from(self.size().h)),
      (None, _, st) if area.is_some() => {
        let view = f64::from(self.size().h);
        let y = st.and_then(|s| s.anchor).map_or(0.0, |a| f64::from(a.y));
        (y * (total + pad[0] + pad[1] - view).max(0.0), view)
      }
      _ => (0.0, f64::INFINITY),
    };

    // Around the viewport by the heights from its top item on, one not measured yet as high
    // as the nearest measured toward it, or the ones built last on average (items near each
    // other alike, unlike a guess from far off), so a pass builds enough to fill it and those
    // it adds above are measured together.
    let y = off - top;
    let near = if k > 0 { sum / f64::from(k) } else { lz.guess.unwrap_or(GUESS) };
    let at = lz.at(y).min(n);
    let top_at = lz.top(at) - y;
    let above = |room: f64| lz.reach(at, false, room + top_at, near);

    // Items above the viewport come a margin's worth at a time, when under half a margin is
    // built: each new one moves what is below it by its height's error, until the next pass.
    let first = match lz.built.start.min(n) {
      s if s <= above(MARGIN / 2.0) && s >= above(2.0 * MARGIN) => s,
      _ => above(MARGIN),
    };

    let last = lz.reach(at, true, view + MARGIN - top_at, near);
    let end = (lz.at(y + view + MARGIN) + 1).max(last).min(n);
    let shown = first..end.max(first);
    // Past the end, the last item's gap is not the column's.
    let from = lz.top(shown.start).min(total);
    let to = if shown.is_empty() { from } else { lz.end(shown.end - 1) };

    // The item at the viewport's top, kept there as what is above it is measured.
    let anchor = area.is_some().then(|| lz.at(y)).filter(|&i| i < n);
    (lz.anchor, lz.held) = (anchor.map(|i| (i, item_id(i), lz.top(i))), held(self));
    let anchor = anchor.filter(|_| !lz.held);

    self.next_id = Some((id, false));
    self.col(Style { gap: 0.0, ..style }, |ui| {
      spacer(ui, from);
      // The built items' edges and the kept item: the view runs again if the layout shows past
      // the edges (open where the column's are) or moved the kept item (new ones above it).
      let (head, _) = ui.push(Kind::Box, Style::new(), Flow::Row);
      let mut kept = None;
      ui.col(Style::new().w(grow()).gap(gap as f32), |ui| {
        for i in shown.clone() {
          if anchor == Some(i) {
            kept = Some(ui.st.tree.nodes.len() as u32);
          }

          // Each in a box across the column, placed in it as the column's style aligns.
          ui.next_id = Some((item_id(i), false));
          let row = Style { align: [style.align[0], Align::Start], ..Style::new().w(grow()) };
          ui.col(row, |ui| item(ui, i));
        }
      });

      let (tail, _) = ui.push(Kind::Box, Style::new(), Flow::Row);
      spacer(ui, (total - to).max(0.0));

      let Some(area) = area else { return };
      let lo = if shown.start == 0 { f64::NEG_INFINITY } else { 0.0 };
      let hi = if shown.end == n { f64::INFINITY } else { 0.0 };
      let partial = &mut ui.st.tree.partial;
      partial.push((area, head, lo, f64::INFINITY));
      partial.push((area, tail, f64::NEG_INFINITY, hi));
      // Short when the kept item's top is half a point off its place in the viewport.
      if let (Some(node), Some(i)) = (kept, anchor) {
        let s = top + lz.top(i) - off;
        partial.push((area, node, -s, view - s));
      }
    });

    // Items built for the first time are measured in the next frame, if no pass comes first.
    self.st.animating |= shown.clone().any(|i| lz.heights[i].is_nan());
    lz.built = shown.clone();
    *self.state::<Lazy>(id) = lz;
    shown
  }

  /// Scrolls item `i` of lazy column `id` into view from its next build, as SwiftUI's
  /// `ScrollViewProxy.scrollTo(_:anchor:)`: with no `anchor`, the least; with one, the item's
  /// point at the anchor's height on the viewport's (`UnitPoint::TOP`: its top at the area's
  /// top), as far as the area's ends let it.
  pub fn reveal_item(&mut self, id: Id, i: usize, anchor: Option<UnitPoint>) {
    self.state::<Lazy>(id).reveal = Some((i, anchor.map(|a| a.y), TRIES));
  }
}

/// Space `h` high, if any: in two boxes, whole multiples of 4096 points and the rest, each held
/// exactly by an `f32` height, which the layout adds in `f64`.
fn spacer(ui: &mut Ui, h: f64) {
  let coarse = (h / 4096.0).floor() * 4096.0;
  for part in [coarse, h - coarse] {
    if part > 0.0 {
      ui.el(Style::new().h(px(part as f32)));
    }
  }
}

#[cfg(test)]
mod tests {
  use super::Lazy;
  use crate::app::{App, Event, Phase};
  use crate::scene::{Point, Size};
  use crate::ui::{Align, Id, Style, TextStyle, Theme, Ui, UnitPoint, grow, px};
  use crate::{Harness, Modifiers};

  /// Item `i`'s height in [Mixed]: 20 to 119, in no order.
  fn height(i: usize) -> f32 {
    20.0 + (i * 37 % 100) as f32
  }

  /// A scroll area 300 high over a prefix `pre` high and a column of `n` items keyed `order`, of
  /// mixed heights (`wide`: half as high), in a box of `col`, the item `reveal` asked for in the
  /// next view, at `anchor`; at the bottom anchor when `bottom`. Counts the items it builds.
  struct Mixed {
    n: usize,
    order: Vec<usize>,
    pre: f32,
    col: Style,
    bottom: bool,
    wide: bool,
    reveal: Option<usize>,
    anchor: Option<UnitPoint>,
    built: usize,
  }

  impl Mixed {
    fn new(n: usize) -> Self {
      let col = Style::new().w(grow());
      let order = (0..n).collect();
      let (pre, reveal, anchor) = (0.0, None, None);
      Self { n, order, pre, col, bottom: false, wide: false, reveal, anchor, built: 0 }
    }

    /// Items 10 apart in a box padded 12 above and 20 below.
    fn spaced(self) -> Self {
      Self { col: self.col.gap(10.0).pads([12.0, 0.0, 20.0, 0.0]), ..self }
    }
  }

  impl App for Mixed {
    fn view(&mut self, ui: &mut Ui) {
      if let Some(i) = self.reveal.take() {
        ui.reveal_item(Id::of("col"), i, self.anchor);
      }

      let (wide, order) = (self.wide, &self.order);
      let area = Style::new().w(grow()).h(px(300.0));
      let ui = if self.bottom { ui.default_scroll_anchor(UnitPoint::BOTTOM) } else { ui };
      let built = &mut self.built;
      ui.id("area").scroll_area(area, |ui| {
        ui.el(Style::new().h(px(self.pre)));
        ui.id("col").lazy_col(
          self.col,
          self.n,
          |i| order[i],
          |ui, i| {
            *built += 1;
            let h = height(order[i]);
            let h = if wide { h / 2.0 } else { h };
            ui.el(Style::new().h(px(h)));
          },
        );
      });
    }
  }

  fn shown(h: &Harness<Mixed>, i: usize) -> Option<(f32, f32)> {
    let (vp, r) = (h.rect(Id::of("area"))?, h.rect(Id::of("col").key(i))?);
    Some((r.y - vp.y, r.y + r.h - vp.y))
  }

  /// The first item whose box shows at the viewport's top, and where.
  fn at_top(h: &Harness<Mixed>) -> (usize, f32) {
    (0..h.app().n).find_map(|i| shown(h, i).filter(|s| s.1 > 0.0).map(|s| (i, s.0))).unwrap()
  }

  fn settle<A: App>(h: &mut Harness<A>) {
    for _ in 0..6 {
      h.frame();
    }
  }

  fn swipe(h: &mut Harness<Mixed>, dy: f32) {
    let (pos, delta, mods) = (Point::new(100.0, 150.0), Point::new(0.0, dy), Modifiers::empty());
    let (phase, momentum) = (Phase::Changed, Phase::None);
    h.event(Event::Scroll { pos, delta, precise: true, phase, momentum, mods });
    h.frame();
  }

  /// 100k items of mixed heights build what shows, each as high as it lays out, and no more.
  #[test]
  fn a_long_column_builds_what_shows_at_its_heights() {
    let mut h = Harness::new(Mixed::new(100_000), Size::new(200.0, 300.0), 1.0);
    h.frame();
    assert!(h.app().built < 60, "{} built", h.app().built);
    for i in 0..4 {
      let (top, end) = shown(&h, i).unwrap();
      assert_eq!(end - top, height(i), "item {i}");
    }

    assert!(shown(&h, 60).is_none());
  }

  /// Opened at the bottom, the last item ends at the viewport's end in the first frame.
  #[test]
  fn at_the_bottom_anchor_it_opens_on_its_last_item() {
    let mut h =
      Harness::new(Mixed { bottom: true, ..Mixed::new(3000) }, Size::new(200.0, 300.0), 1.0);
    h.frame();
    assert_eq!(shown(&h, 2999).map(|s| s.1), Some(300.0));
    assert!(h.app().built < 60, "{} built", h.app().built);
  }

  /// Scrolled up from the bottom through items never measured, each step moves what shows by
  /// just that step, though the guesses above it are replaced as they are measured.
  #[test]
  fn what_shows_moves_by_the_scroll_alone_as_items_are_measured() {
    let mut h =
      Harness::new(Mixed { bottom: true, ..Mixed::new(3000) }, Size::new(200.0, 300.0), 1.0);
    h.frame();
    for _ in 0..200 {
      let (i, y) = at_top(&h);
      swipe(&mut h, 37.0);
      let now = shown(&h, i).expect("still built").0;
      assert_eq!(now, y + 37.0, "item {i}");
    }
  }

  /// A new width measures again what shows, not every item; the item at the viewport's top is
  /// there again in the frame after (the first lays out at the new width what it built for the
  /// old).
  #[test]
  fn a_new_width_measures_what_shows() {
    let mut h = Harness::new(Mixed::new(3000), Size::new(200.0, 300.0), 1.0);
    h.frame();
    h.app_mut().reveal = Some(1500);
    settle(&mut h);
    swipe(&mut h, -10.0);
    let (i, y) = at_top(&h);
    (h.app_mut().wide, h.app_mut().built) = (true, 0);
    h.resize(Size::new(300.0, 300.0), 1.0);
    h.frame();
    assert!(h.app().built < 120, "{} built", h.app().built);
    assert_eq!(shown(&h, i).map(|s| s.0), Some(y));
    assert_eq!(shown(&h, i).map(|s| s.1 - s.0), Some(height(i) / 2.0));
  }

  /// An item far off, not measured, is revealed where it lays out once measured.
  #[test]
  fn a_far_item_is_revealed_once_measured() {
    let mut h = Harness::new(Mixed::new(3000), Size::new(200.0, 300.0), 1.0);
    h.frame();
    h.app_mut().reveal = Some(2000);
    settle(&mut h);
    let (top, end) = shown(&h, 2000).expect("built");
    assert!(top >= 0.0 && end <= 300.0, "{top}..{end}");
  }

  /// Anchored, an item not measured lies at the anchor's place once measured: its top on the
  /// viewport's top, its middle on the middle, its end on the end; near the column's ends, as
  /// far as they go. Spaced and padded, the box's padding is the content's.
  #[test]
  fn an_item_is_revealed_at_its_anchor() {
    let (top, center, bottom) = (UnitPoint::TOP, UnitPoint::CENTER, UnitPoint::BOTTOM);
    // The item, its anchor, the point down the item measured (0 its top, 1 its end) and where.
    let cases = [
      (2000, top, 0.0, 0.0),
      (1500, center, 0.5, 150.0),
      (2500, bottom, 1.0, 300.0),
      (2999, top, 1.0, 300.0),
      (1, bottom, 0.0, height(0)),
    ];
    for (i, anchor, k, want) in cases {
      for spaced in [false, true] {
        let app = Mixed { anchor: Some(anchor), ..Mixed::new(3000) };
        let app = if spaced { app.spaced() } else { app };
        let mut h = Harness::new(app, Size::new(200.0, 300.0), 1.0);
        h.frame();
        h.app_mut().reveal = Some(i);
        settle(&mut h);
        let s = shown(&h, i).expect("built");
        // The padding: 20 under the last item, 12 over the first.
        let pad = match (spaced, i) {
          (true, 2999) => -20.0,
          (true, 1) => 12.0 + 10.0,
          _ => 0.0,
        };

        let at = s.0 + k * (s.1 - s.0);
        assert_eq!(at, want + pad, "item {i} at {anchor:?}, spaced {spaced}: {s:?}");
      }
    }
  }

  /// An item in view when it is asked for, pushed out by content growing above the column in
  /// the same frame: it still shows.
  #[test]
  fn a_reveal_follows_the_column_as_content_above_it_moves() {
    let mut h = Harness::new(Mixed::new(50), Size::new(200.0, 300.0), 1.0);
    h.frame();
    assert!(shown(&h, 2).is_some_and(|(_, end)| end <= 300.0), "in view before");
    (h.app_mut().pre, h.app_mut().reveal) = (1000.0, Some(2));
    settle(&mut h);
    let (top, end) = shown(&h, 2).expect("built");
    assert!(top >= 0.0 && end <= 300.0, "{top}..{end}");
  }

  /// Taller than the viewport, an item is revealed from its top.
  #[test]
  fn a_tall_item_is_revealed_from_its_top() {
    struct Tall(Option<usize>);
    impl App for Tall {
      fn view(&mut self, ui: &mut Ui) {
        if let Some(i) = self.0.take() {
          ui.reveal_item(Id::of("col"), i, None);
        }

        ui.id("area").scroll_area(Style::new().w(grow()).h(px(300.0)), |ui| {
          let (col, item) =
            (Style::new().w(grow()), |ui: &mut Ui, _| _ = ui.el(Style::new().h(px(400.0))));
          ui.id("col").lazy_col(col, 50, |i| i, item);
        });
      }
    }

    let mut h = Harness::new(Tall(None), Size::new(200.0, 300.0), 1.0);
    h.frame();
    h.app_mut().0 = Some(1);
    settle(&mut h);
    let (vp, r) = (h.rect(Id::of("area")).unwrap(), h.rect(Id::of("col").key(1usize)).unwrap());
    assert_eq!(r.y, vp.y);
  }

  /// Items `gap` apart from the box's padding, opened at the bottom: the last ends the padding's
  /// height above the viewport's end; scrolled up through items never measured, what shows moves
  /// by the scroll alone, the items still the gap apart; and a far one is revealed.
  #[test]
  fn items_are_their_gap_apart_from_the_padding() {
    let app = Mixed { bottom: true, ..Mixed::new(3000).spaced() };
    let mut h = Harness::new(app, Size::new(200.0, 300.0), 1.0);
    h.frame();
    assert_eq!(shown(&h, 2999).map(|s| s.1), Some(280.0), "the bottom padding under it");
    for _ in 0..100 {
      let (i, y) = at_top(&h);
      swipe(&mut h, 37.0);
      assert_eq!(shown(&h, i).expect("still built").0, y + 37.0, "item {i}");
      let (a, b) = (shown(&h, i).unwrap(), shown(&h, i + 1).unwrap());
      assert_eq!(b.0 - a.1, 10.0, "items {i} and {}", i + 1);
    }

    h.app_mut().reveal = Some(5);
    settle(&mut h);
    let (top, end) = shown(&h, 5).expect("built");
    assert!(top >= 0.0 && end <= 300.0, "{top}..{end}");
  }

  /// Two measured items of other heights swapped inside the column, the first and last kept: the
  /// one out of view takes the other's height, and the column's stays.
  #[test]
  fn items_swapped_inside_keep_their_heights() {
    let mut h = Harness::new(Mixed::new(3000), Size::new(200.0, 300.0), 1.0);
    h.frame();
    h.app_mut().reveal = Some(1500);
    settle(&mut h);
    assert_ne!(height(2), height(1500));
    let was = h.rect(Id::of("col")).unwrap().h;
    h.app_mut().order.swap(2, 1500);
    settle(&mut h);
    assert_eq!(shown(&h, 2).map(|s| s.1 - s.0), Some(height(2)), "item 2, at 1500");
    assert_eq!(h.rect(Id::of("col")).unwrap().h, was);
  }

  /// At the top, the first item is under the padding; the column is as high as its items, the
  /// gaps between them and its padding.
  #[test]
  fn a_spaced_column_is_its_items_gaps_and_padding_high() {
    let mut h = Harness::new(Mixed::new(5).spaced(), Size::new(200.0, 300.0), 1.0);
    settle(&mut h);
    assert_eq!(shown(&h, 0).map(|s| s.0), Some(12.0));
    let items: f32 = (0..5).map(height).sum();
    assert_eq!(h.rect(Id::of("col")).unwrap().h, 12.0 + items + 4.0 * 10.0 + 20.0);
  }

  /// Paragraphs of 1 to 8 sentences, the last two lines at most, in a column 120 wide; and a
  /// text in a box narrower than its widest character, with the heights [Ui::measure_wrapped]
  /// gives them.
  struct Paragraphs {
    heights: Vec<f32>,
    narrow: f32,
  }

  const NARROW: &str = "iiiiiiii W";

  const SENTENCE: &str = "The quick brown fox jumps over the lazy dog. ";

  fn paragraph(i: usize) -> (String, TextStyle, Theme) {
    let t = Theme::PLATES_LIGHT;
    let style = TextStyle::new(t.font, t.text);
    let style = if i == 7 { style.line_limit(2) } else { style };
    (SENTENCE.repeat(i + 1).trim_end().to_owned(), style, t)
  }

  impl App for Paragraphs {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(paragraph(0).2);
      self.heights = (0..8)
        .map(|i| {
          let (text, style, _) = paragraph(i);
          ui.measure_wrapped(&text, style, 120.0).h
        })
        .collect();
      let style = paragraph(0).1;
      self.narrow = ui.measure_wrapped(NARROW, style, 5.0).h;
      ui.col(Style::new().w(px(5.0)), |ui| ui.id("narrow").text(NARROW, style));
      ui.col(Style::new().w(px(120.0)), |ui| {
        for i in 0..8 {
          let (text, style, _) = paragraph(i);
          ui.id(("text", i)).text(&text, style);
        }
      });
    }
  }

  /// Measured wrapped, a paragraph is as high as the layout lays it out, and a limited one
  /// counts only the lines it shows. Narrower than a character, it is as wide as that, as laid
  /// out.
  #[test]
  fn wrapped_paragraphs_measure_as_they_lay_out() {
    let mut h =
      Harness::new(Paragraphs { heights: Vec::new(), narrow: 0.0 }, Size::new(200.0, 2000.0), 2.0);
    settle(&mut h);
    let line_h = h.metrics(paragraph(7).1.font).line_height();
    let text = |i: usize| h.rect(Id::of(("text", i))).unwrap();
    for i in 0..8 {
      assert_eq!(text(i).h, h.app().heights[i], "paragraph {i}");
    }

    assert!(text(6).h > text(0).h * 5.0, "it wraps: {:?}", text(6));
    assert_eq!(text(7).h, 2.0 * line_h, "two lines");
    let narrow = h.rect(Id::of("narrow")).unwrap();
    assert_eq!(narrow.h, h.app().narrow, "{narrow:?}");
  }

  /// A scroll area 300 high over a column of `n` items, `gap` apart: the first `tall` as high
  /// as `high[0]`, the rest as `high[1]`; a box 2000 high after it; scrolled to `to` in the
  /// next view; anchored at the `bottom` or the top. Each item is a box 20 wide, `("cell", i)`,
  /// aligned across as `align` says.
  #[derive(Default)]
  struct Heights {
    n: usize,
    tall: usize,
    high: [f32; 2],
    gap: f32,
    to: Option<f32>,
    bottom: bool,
    align: Align,
  }

  impl App for Heights {
    fn view(&mut self, ui: &mut Ui) {
      if let Some(y) = self.to.take() {
        ui.scroll_to(Id::of("area"), Point::new(0.0, y));
      }

      let (tall, high) = (self.tall, self.high);
      let col = Style::new().w(grow()).gap(self.gap).align(self.align, Align::Start);
      let ui = if self.bottom { ui.default_scroll_anchor(UnitPoint::BOTTOM) } else { ui };
      ui.id("area").scroll_area(Style::new().w(grow()).h(px(300.0)), |ui| {
        let item = |ui: &mut Ui, i| {
          let cell = Style::new().w(px(20.0)).h(px(high[usize::from(i >= tall)]));
          _ = ui.id(("cell", i)).el(cell);
        };
        ui.id("col").lazy_col(col, self.n, |i| i, item);
        ui.el(Style::new().h(px(2000.0)));
      });
    }
  }

  /// Scrolled past, a spaced column keeps its height: its items and the gaps between them.
  #[test]
  fn a_spaced_column_scrolled_past_keeps_its_height() {
    let app = Heights { n: 5, tall: 5, high: [20.0; 2], gap: 10.0, ..Heights::default() };
    let mut h = Harness::new(app, Size::new(200.0, 300.0), 1.0);
    settle(&mut h);
    h.app_mut().to = Some(1000.0);
    settle(&mut h);
    assert_eq!(h.rect(Id::of("col")).unwrap().h, 140.0);
  }

  /// Items far shorter than those measured first fill the viewport from the frame they show in.
  #[test]
  fn short_items_after_tall_ones_fill_the_viewport() {
    let cases = [(50, [1000.0, 1.0], 50_000.0), (1000, [500.0, 20.0], 510_000.0)];
    let cases = cases.into_iter().chain([(1000, [500.0, 1.0], 510_000.0)]);
    for (tall, high, to) in cases {
      let app = Heights { n: tall + 1000, tall, high, ..Heights::default() };
      let mut h = Harness::new(app, Size::new(200.0, 300.0), 1.0);
      h.frame();
      h.app_mut().to = Some(to);
      for frame in 0..4 {
        h.redraw();
        h.frame();

        // Every frame, the items shown cover it, top to bottom.
        let vp = h.rect(Id::of("area")).unwrap();
        let items = (0..tall + 1000).filter_map(|i| h.rect(Id::of("col").key(i)));
        let (top, end) =
          items.fold((f32::MAX, f32::MIN), |(t, e), r| (t.min(r.y), e.max(r.y + r.h)));
        assert!(top <= vp.y && end >= vp.y + vp.h, "{high:?} at {to}, frame {frame}: {top}..{end}");
      }
    }
  }

  /// Asked to scroll before its first layout, the area opens there, not at its anchor.
  #[test]
  fn a_scroll_asked_first_builds_there() {
    let (to, bottom) = (Some(0.0), true);
    let app = Heights { n: 100, tall: 100, high: [1000.0; 2], to, bottom, ..Heights::default() };
    let mut h = Harness::new(app, Size::new(200.0, 300.0), 1.0);
    settle(&mut h);
    assert_eq!(h.scroll(Id::of("area")).map(|s| s.offset.y), Some(0.0));
    assert!(h.rect(Id::of("col").key(0)).is_some(), "the first item built");
  }

  /// An offset asked for as the items above it change is the one taken, not moved with them.
  #[test]
  fn a_scroll_asked_as_the_gap_changes_is_taken() {
    let mut h = Harness::new(
      Heights { n: 100, tall: 100, high: [20.0; 2], ..Heights::default() },
      Size::new(200.0, 300.0),
      1.0,
    );
    h.app_mut().to = Some(1000.0);
    settle(&mut h);
    (h.app_mut().gap, h.app_mut().to) = (10.0, Some(0.0));
    settle(&mut h);
    assert_eq!(h.scroll(Id::of("area")).map(|s| s.offset.y), Some(0.0));
    assert!(h.rect(Id::of("col").key(0)).is_some(), "the first item built");
  }

  /// Items sit across the column as its style aligns them, as in a plain column.
  #[test]
  fn items_align_as_the_column_does() {
    for (align, x) in [(Align::Start, 0.0), (Align::Center, 90.0), (Align::End, 180.0)] {
      let app = Heights { n: 3, tall: 3, high: [20.0; 2], align, ..Heights::default() };
      let mut h = Harness::new(app, Size::new(200.0, 300.0), 1.0);
      settle(&mut h);
      let area = h.rect(Id::of("area")).unwrap();
      assert_eq!(h.rect(Id::of(("cell", 1))).map(|r| r.x - area.x), Some(x), "{align:?}");
    }
  }

  /// Items indexed anew keep the heights of those still there alone.
  #[test]
  fn the_heights_of_items_gone_go() {
    let mut lz = Lazy::default();
    for k in 0..100 {
      lz.index(1, &|_| Id::of(k));
      lz.heights[0] = 20.0;
      lz.seen.insert(Id::of(k), 20.0);
      lz.measured.push((0, Id::of(k)));
    }

    assert_eq!(lz.seen.len(), 1);
  }
}
