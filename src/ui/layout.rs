// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The element tree and its flex layout, after Clay (github.com/nicbarker/clay): fit widths
//! bottom-up, distribute them top-down (percent, grow by weight, shrink on overflow), wrap
//! text at the final widths, then the same two passes for heights, then positions. Pure logic:
//! text and image sizes come through [Measure].

use std::cell::Cell;
use std::collections::HashMap;
use std::hash::BuildHasherDefault;
use std::num::NonZeroU8;
use std::sync::atomic::{AtomicBool, Ordering};

mod wrap;

pub(crate) use self::wrap::{Kept, wrapped_size};
use self::wrap::{Span, text_width, wrap};
use super::a11y::Records;
use super::attributed::Run;
use super::textlayout::{Edit, Stop, reveal};
use super::{Align, Axes, Clip, Dim, Float, Id, Style, TextLines, TextStyle, TruncationMode};
use crate::diag::say;
use crate::keys::Binding;
use crate::scene::{Color, ImageId, Images, Rect, Size};
use crate::text::edit::next_grapheme;
use crate::text::{Font, FxHasher, Ink, LONG, Metrics, Pieces, TextSystem, whole};
use crate::transfer::Transfer;
use crate::ui::CoordinateSpace;

/// Slack for float sums when comparing sizes, in points.
const EPS: f32 = 0.01;

/// A grid of pixels `scale` to the point (none at 0), which every size, gap and offset the
/// layout works out lands on: a box draws the same wherever it is, whatever the values an app
/// or theme gives, as no edge is left between two pixels to round either way.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Px(f64);

impl Px {
  pub(crate) fn at(scale: f32) -> Self {
    Self(scale.into())
  }

  /// Up to the next pixel: a box holds all of its content.
  pub(crate) fn up(self, v: f64) -> f64 {
    if self.0 > 0.0 { (v * self.0 - 1e-6).ceil() / self.0 } else { v }
  }

  /// Down to a pixel: an offset never pushes content past its box.
  fn down(self, v: f64) -> f64 {
    if self.0 > 0.0 { (v * self.0 + 1e-6).floor() / self.0 } else { v }
  }

  /// The nearest pixel, halves up, at any sign.
  pub(crate) fn near(self, v: f64) -> f64 {
    if self.0 > 0.0 { (v * self.0 + 0.5).floor() / self.0 } else { v }
  }
}

/// Ends a single line of text cut to fit ([TextStyle::ellipsis]).
pub const ELLIPSIS: &str = "…";

/// Text and image sizes for the layout; the runtime's measures with CoreText, tests fake it.
pub(crate) trait Measure {
  /// Advance width of `s` in points.
  fn width(&mut self, s: &str, font: Font) -> f32;
  /// The advance width of `s` as a line and how far its ink reaches, which the paint pass culls
  /// by; none past its pen and baseline unless told.
  fn line(&mut self, s: &str, font: Font) -> (f32, Ink) {
    (self.width(s, font), Ink::default())
  }

  fn metrics(&mut self, font: Font) -> Metrics;
  /// An image's natural size in points.
  fn image(&mut self, id: ImageId) -> Size;
  /// Pushes a caret stop for every grapheme boundary of `s`, the start and end included, with
  /// `base` added to its offset. By default from the widths of the prefixes.
  fn stops(&mut self, s: &str, font: Font, base: u32, out: &mut Vec<Stop>) {
    let mut i = 0;
    loop {
      out.push(Stop { at: base + i as u32, x: self.width(&s[..i], font) });
      if i >= s.len() {
        return;
      }

      i = next_grapheme(s, i);
    }
  }

  /// The pieces a long line is measured in, side by side ([TextSystem::pieces]): its stops are
  /// kept per piece, so an edit finds those of the piece it is in again. By default one.
  fn pieces(&mut self, s: &str) -> Pieces {
    whole(s.len())
  }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Kind {
  Box,
  /// `range` is the text in [Tree::text]; the layout fills the rest.
  Text {
    range: (u32, u32),
    style: TextStyle,
    /// Wrapped lines in [Tree::lines].
    lines: (u32, u32),
    /// From the top of a line to its baseline.
    baseline: f32,
    line_h: f32,
  },
  /// An image and how it fills its box ([super::Ui::aspect_ratio]; stretched without one).
  Image(ImageId, Option<ContentMode>),
  /// The index of its paint callback.
  Canvas(u32),
  /// Over a scroll container ([super::Ui::fade_edges]): its content fading into `color` under
  /// the top and bottom edges, over `len` points, as far as it is scrolled away from them.
  Fade {
    color: Color,
    len: f32,
  },
}

/// A wrapped line of a text element: a byte range of [Tree::text], its width and its ink. The
/// lines of an editable text cover it all: a soft-wrapped line keeps the spaces it broke at, and
/// its caret stops start at `stop` in [Tree::stops].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Line {
  pub start: u32,
  pub end: u32,
  pub width: f32,
  pub ink: Ink,
  pub stop: u32,
  /// What of it is cut to fit, drawn as "…" ([super::TextLines::Limit]).
  pub elide: Elide,
  /// Where it starts from the element's left edge, as its alignment puts it
  /// ([super::TextStyle::alignment]); its caret stops' x count from there too.
  pub x: f32,
}

/// Where a line cut to fit shows "…": not cut; after or before its text; or between offsets
/// `.0` and `.1` of it, the text between them left out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum Elide {
  #[default]
  None,
  Tail,
  Head,
  Middle(u32, u32),
}

/// How a container lays out its children: along x ([super::Ui::row]), along y
/// ([super::Ui::col]), or in equal columns ([super::Ui::grid]), left to right and wrapping.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flow {
  Row,
  Column,
  Grid(NonZeroU8),
}

impl Flow {
  /// The axis its children go along, as an index: a grid's rows go along x.
  pub fn axis(self) -> usize {
    match self {
      Flow::Column => 1,
      _ => 0,
    }
  }

  /// A grid's columns; 1 for anything else.
  pub fn cols(self) -> u32 {
    if let Flow::Grid(n) = self { n.get().into() } else { 1 }
  }

  pub fn grid(self) -> bool {
    matches!(self, Flow::Grid(_))
  }
}

#[derive(Clone, Debug)]
pub(crate) struct Node {
  pub id: Id,
  pub kind: Kind,
  pub style: Style,
  /// How its children are laid out: a row, a column or a grid.
  pub flow: Flow,
  pub float: Option<Float>,
  pub parent: u32,
  /// One past the last node of the subtree. Nodes are in pre-order: the first child of `i` is
  /// `i + 1` and each next one starts at the previous one's `end`.
  pub end: u32,
  /// Columns it takes in a grid ([super::Ui::span]), at least 1.
  pub span: u8,
  /// Moves the children back by this much (scroll containers): `f64`, as content may run past
  /// `f32`'s whole numbers (a virtual list of a million rows).
  pub scroll: [f64; 2],
  /// The laid-out box, edges snapped to pixels.
  pub rect: Rect,
  /// Width and height of the content (children, gaps and padding, or text lines); more than
  /// the box when it overflows.
  pub content: [f64; 2],
  pub(super) size: [f64; 2],
  /// The least the box can shrink to: the content's minimum (the longest word of a text).
  min: [f64; 2],
  pub(super) pos: [f64; 2],
  /// Grow distribution: the size is final.
  frozen: bool,
}

impl Node {
  pub(super) fn new(
    id: Id,
    kind: Kind,
    style: Style,
    flow: Flow,
    float: Option<Float>,
    parent: u32,
    end: u32,
  ) -> Self {
    Self {
      id,
      kind,
      style,
      flow,
      float,
      parent,
      end,
      span: 1,
      scroll: [0.0; 2],
      rect: Rect::default(),
      content: [0.0; 2],
      size: [0.0; 2],
      min: [0.0; 2],
      pos: [0.0; 2],
      frozen: false,
    }
  }
}

/// A box and its content's size, as a view saw them ([Tree::settle]).
pub type Seen = (Rect, [f64; 2]);

/// One frame's elements; node 0 is the root, the window.
#[derive(Default)]
pub(crate) struct Tree {
  pub nodes: Vec<Node>,
  /// The text of every text element, back to back.
  pub text: String,
  pub lines: Vec<Line>,
  /// Overlays, in paint order once laid out.
  pub floats: Vec<u32>,
  /// Interactive nodes ([Style::hit]), in tree order: what hit testing looks at.
  pub hits: Vec<u32>,
  /// Scroll containers, in tree order.
  pub scrolls: Vec<u32>,
  /// Scroll containers whose offset goes, along an axis, to a fraction of the overflow instead
  /// ([super::Ui::layout]): a scroll anchor's.
  pub pins: Vec<(u32, [Option<f32>; 2])>,
  /// Elements that move the window when pressed ([super::Ui::drags_window]), in tree order.
  pub drags: Vec<u32>,
  /// Elements dragged out of the window ([super::Ui::draggable]) and what each carries.
  pub transfers: Vec<(Id, Transfer)>,
  /// Elements hit for their tip alone ([super::Ui::help]), in tree order: hovered, but a press
  /// goes on to the interactive element around them.
  pub tips: Vec<u32>,
  /// Elements with key bindings, in tree order.
  pub keymaps: Vec<(u32, &'static [Binding])>,
  /// Elements with a context menu ([super::Ui::context_press]).
  pub menus: Vec<Id>,
  /// Content built only in part (a virtual list's rows in view): its scroll container, the block
  /// built in part (the container itself, or a column inside it) and the span built, from the
  /// block's top ([super::Ui::partial_short]).
  pub partial: Vec<(u32, u32, f64, f64)>,
  /// Elements whose last-frame box and content the view drew from, as it saw them
  /// ([super::Ui::settle]).
  pub settle: Vec<(Id, Option<Seen>)>,
  /// The runs of styled texts ([super::AttributedString]), their ends from their text's start.
  pub runs: Vec<Run>,
  /// The styled texts, in tree order: each one's node and its runs in `runs`.
  pub styled: Vec<(u32, u32, u32)>,
  /// The selections of editable and selectable text elements, in tree order.
  pub edits: Vec<Edit>,
  /// Caret stops of the editable texts' lines.
  pub stops: Vec<Stop>,
  /// The misspelled words of the editable texts, as byte ranges of each one's text, in order.
  pub misspelled: Vec<(u32, u32)>,
  /// What the elements are to assistive technology, by id ([super::Ui::a11y]).
  pub a11y: Records,
  index: HashMap<Id, u32, BuildHasherDefault<FxHasher>>,
  /// A grid's row heights while it is laid out.
  rows: Vec<f64>,
  /// The pixel grid the layout runs on ([layout]'s scale).
  pub px: Px,
}

impl Tree {
  /// Empties the tree down to the root for a window of `size`; buffers keep their capacity.
  pub fn clear(&mut self, size: Size) {
    self.nodes.clear();
    self.text.clear();
    self.lines.clear();

    self.floats.clear();
    self.hits.clear();
    self.scrolls.clear();
    self.pins.clear();
    self.drags.clear();
    self.transfers.clear();
    self.tips.clear();
    self.keymaps.clear();
    self.menus.clear();

    self.partial.clear();
    self.settle.clear();
    self.runs.clear();
    self.styled.clear();
    self.edits.clear();
    self.stops.clear();
    self.misspelled.clear();
    self.a11y.clear();
    self.index.clear();

    let root = Style::new().w(Dim::Px(size.w)).h(Dim::Px(size.h));
    self.nodes.push(Node::new(Id::ROOT, Kind::Box, root, Flow::Column, None, 0, 1));
  }

  /// A node by id, once laid out.
  pub fn get(&self, id: Id) -> Option<&Node> {
    self.index.get(&id).map(|&i| &self.nodes[i as usize])
  }

  /// Node `i`'s pin ([Self::pins]).
  pub fn pin(&self, i: u32) -> [Option<f32>; 2] {
    self.pins.iter().find(|p| p.0 == i).map_or([None; 2], |p| p.1)
  }

  pub fn rect(&self, id: Id) -> Option<Rect> {
    self.get(id).map(|n| n.rect)
  }

  /// A node's index by id, once laid out.
  pub fn find(&self, id: Id) -> Option<u32> {
    self.index.get(&id).copied()
  }

  /// Whether the node `on` is `id` or inside it.
  pub fn within(&self, on: Id, id: Id) -> bool {
    let Some(mut i) = self.find(on) else { return false };
    while self.nodes[i as usize].id != id {
      if i == 0 {
        return false;
      }

      i = self.nodes[i as usize].parent;
    }

    true
  }

  /// The index in [Tree::edits] of node `i`'s selection, when it is an editable text.
  pub fn edit(&self, i: u32) -> Option<usize> {
    if self.edits.is_empty() {
      return None;
    }

    self.edits.binary_search_by_key(&i, |e| e.node).ok()
  }

  /// Marks text node `i` styled by the runs pushed since `first`, if any.
  pub fn styled(&mut self, i: u32, first: u32) {
    let last = self.runs.len() as u32;
    if last > first {
      self.styled.push((i, first, last));
    }
  }

  /// The runs of text node `i`; none when it is plain.
  pub fn runs(&self, i: u32) -> &[Run] {
    match self.styled.binary_search_by_key(&i, |s| s.0) {
      Ok(k) => &self.runs[self.styled[k].1 as usize..self.styled[k].2 as usize],
      Err(_) => &[],
    }
  }

  /// The key bindings of node `i`.
  pub fn keymap(&self, i: u32) -> Option<&'static [Binding]> {
    self.keymaps.iter().find(|(k, _)| *k == i).map(|(_, m)| *m)
  }

  /// The direct children of node `i`, overlays included.
  pub fn children(&self, i: u32) -> impl Iterator<Item = u32> + '_ {
    let end = self.nodes[i as usize].end;
    let mut c = i + 1;
    std::iter::from_fn(move || {
      (c < end).then(|| {
        let k = c;
        c = self.nodes[k as usize].end;
        k
      })
    })
  }

  pub fn str(&self, start: u32, end: u32) -> &str {
    &self.text[start as usize..end as usize]
  }

  /// The clip of overlay `i` when it keeps its ancestors' ([Float::clip]): theirs intersected,
  /// up to the window or an ancestor overlay that doesn't keep them.
  pub fn float_clip(&self, i: u32) -> Option<Rect> {
    let n = &self.nodes[i as usize];
    if !n.float.is_some_and(|f| f.clip) {
      return None;
    }

    let (mut clip, mut k) = (None::<Rect>, n.parent);
    loop {
      let a = &self.nodes[k as usize];
      if let Some(r) = a.style.clip_rect(a.rect) {
        clip = Some(clip.map_or(r, |c| c.intersect(r)));
      }

      if k == 0 || a.float.is_some_and(|f| !f.clip) {
        return clip;
      }

      k = a.parent;
    }
  }
}

/// Lays out `t` in a window of `win`, snapping edges to pixels at `scale` (0 doesn't snap),
/// sorts the overlays by z and indexes the nodes by id. Returns the height the root's content
/// takes at its fit size, scroll areas at their content's ([super::Ui::fit_window_height]).
/// A text's least width and wrapped lines come from `kept` when it has them for its font and
/// text: `m` measures them the same each time.
pub fn layout(t: &mut Tree, win: Size, scale: f32, m: &mut dyn Measure, kept: &mut Kept) -> f32 {
  let n = t.nodes.len() as u32;
  let root = &mut t.nodes[0];
  root.end = n;
  root.style.size = [Dim::Px(win.w), Dim::Px(win.h)];
  t.px = Px::at(scale);
  // Padding and gaps on the grid, so what they push is too.
  let near = |v: f32| t.px.near(v.into()) as f32;
  for n in &mut t.nodes {
    (n.style.pad, n.style.gap) = (n.style.pad.map(near), near(n.style.gap));
  }

  fit(t, 0, m, kept);
  grow(t, 0, win);
  wrap(t, m, kept);
  fit(t, 1, m, kept);
  let fit_h = t.nodes[0].content[1] as f32;
  grow(t, 1, win);
  place(t, win, scale);
  reveal(t);
  if STRICT.get() {
    off_grid(t);
  }

  let nodes = &t.nodes;
  t.floats.sort_unstable_by_key(|&i| (float_z(nodes, i), i));
  kept.least.end();
  kept.lines.end();
  kept.stops.end();
  t.index.clear();
  for (i, n) in t.nodes.iter().enumerate() {
    if t.index.insert(n.id, i as u32).is_some() {
      duplicate(n.id);
    }
  }

  fit_h
}

/// The paint order of the overlay at node `i`: its own z, raised to that of every overlay it
/// is inside, so a menu's own overlays (its scrollbar) paint over it, not under.
fn float_z(nodes: &[Node], i: u32) -> i32 {
  let mut z = nodes[i as usize].float.map_or(0, |f| f.z);
  let mut k = i;
  while k != 0 {
    k = nodes[k as usize].parent;
    if let Some(f) = nodes[k as usize].float {
      z = z.max(f.z);
    }
  }

  z
}

thread_local! {
  /// A duplicate id panics on this thread ([strict_ids]).
  static STRICT: Cell<bool> = const { Cell::new(false) };
}

/// From now on a duplicate id, and a box off the pixel grid ([off_grid]), panics on this thread:
/// the harness's, so that a test catches one in every build profile alike.
pub(crate) fn strict_ids() {
  STRICT.set(true);
}

/// Panics on a box laid out between two pixels, in a window of whole pixels: under the harness,
/// every test of nimbo and of the apps on it checks the grid on every frame it lays out.
fn off_grid(t: &Tree) {
  let (s, root) = (t.px.0, &t.nodes[0]);
  let on = |v: f64| s <= 0.0 || (v * s - (v * s).round()).abs() < 1e-3;
  if !root.size.into_iter().all(on) {
    return;
  }

  for n in &t.nodes {
    let all = n.pos.into_iter().chain(n.size);
    assert!(all.into_iter().all(on), "{:?} off the pixel grid: {:?}, {:?}", n.id, n.pos, n.size);
  }
}

/// Two elements with one id: input and state go to one of them, a bug in the view. The harness
/// panics ([strict_ids]); an app says so once, in every build profile alike.
#[cold]
fn duplicate(id: Id) {
  if STRICT.get() {
    panic!("duplicate element id {id:?}");
  }

  static WARNED: AtomicBool = AtomicBool::new(false);
  if !WARNED.swap(true, Ordering::Relaxed) {
    say!(Warn, "duplicate element id {id:?} (reported once)");
  }
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
  v.min(hi).max(lo)
}

/// Padding before and after the content along an axis.
fn pads(s: &Style, ax: usize) -> (f64, f64) {
  match ax {
    0 => (s.pad[3].into(), s.pad[1].into()),
    _ => (s.pad[0].into(), s.pad[2].into()),
  }
}

/// Calls `f` with each direct child of node `i`.
fn each(t: &mut Tree, i: usize, mut f: impl FnMut(&mut Node)) {
  let end = t.nodes[i].end as usize;
  let mut c = i + 1;
  while c < end {
    let ch = &mut t.nodes[c];
    f(ch);
    c = ch.end as usize;
  }
}

// MARK: Sizes

/// Bottom-up: each box's size from its content, clamped to its min and max.
fn fit(t: &mut Tree, ax: usize, m: &mut dyn Measure, kept: &mut Kept) {
  for i in (0..t.nodes.len()).rev() {
    let (content, least) = match t.nodes[i].kind {
      Kind::Text { range, style, .. } if ax == 0 => {
        let s = &t.text[range.0 as usize..range.1 as usize];
        let (w, least) = text_width(Span::new(s, style, t.runs(i as u32)), m, kept);
        (w.into(), least.into())
      }
      Kind::Text { lines, line_h, .. } => {
        let h = (lines.1 - lines.0) as f64 * f64::from(line_h);
        (h, h)
      }
      Kind::Image(id, mode) => {
        let (s, n) = (m.image(id), &t.nodes[i]);
        // In its aspect ([super::Ui::aspect_ratio]): the width from a height set, the height from
        // the width laid out (heights fit after widths); with both set they win.
        let v = match (mode, ax, n.style.size[1]) {
          (Some(_), 0, Dim::Px(h)) if s.h > 0.0 => f64::from(h * s.w / s.h),
          (Some(_), 1, _) if s.w > 0.0 => n.size[0] * f64::from(s.h / s.w),
          _ => f64::from(if ax == 0 { s.w } else { s.h }),
        };

        (v, v)
      }
      Kind::Box | Kind::Canvas(_) | Kind::Fade { .. } if t.nodes[i].flow.grid() => {
        grid_fit(t, i, ax)
      }
      Kind::Box | Kind::Canvas(_) | Kind::Fade { .. } => children_fit(t, i, ax),
    };

    let px = t.px;
    let n = &mut t.nodes[i];
    let s = &n.style;
    let (lo, hi) = (f64::from(s.min[ax]), f64::from(s.max[ax]));
    n.content[ax] = content;
    // Content up to the next pixel, so it fits; a size or minimum set stays as set, for
    // [distribute] to put on the grid with its neighbours.
    let (content, least) = (px.up(content), px.up(least));
    (n.size[ax], n.min[ax]) = match s.size[ax] {
      Dim::Px(v) => (clamp(v.into(), lo, hi), clamp(v.into(), lo, hi)),
      Dim::Rigid => (clamp(content, lo, hi), clamp(content, lo, hi)),
      _ if s.clip != Clip::None => (clamp(content, lo, hi), lo),
      _ => (clamp(content, lo, hi), clamp(least, lo, hi)),
    };
  }
}

/// The content size and minimum of a box from its children in the flow.
fn children_fit(t: &Tree, i: usize, ax: usize) -> (f64, f64) {
  let n = &t.nodes[i];
  let along = n.flow.axis() == ax;
  let (mut size, mut least, mut count) = (0.0f64, 0.0f64, 0);
  let mut c = i + 1;
  while c < n.end as usize {
    let ch = &t.nodes[c];
    if ch.float.is_none() {
      count += 1;
      match along {
        true => (size, least) = (size + ch.size[ax], least + ch.min[ax]),
        false => (size, least) = (size.max(ch.size[ax]), least.max(ch.min[ax])),
      }
    }

    c = ch.end as usize;
  }

  let gaps = if along && count > 1 { f64::from(n.style.gap) * (count - 1) as f64 } else { 0.0 };
  let (a, b) = pads(&n.style, ax);
  (size + gaps + a + b, least + gaps + a + b)
}

/// Top-down: sizes children from their parent's final size, along the parent's axis
/// ([distribute]) and across it (fill or shrink to the inner size); overlays from their target.
fn grow(t: &mut Tree, ax: usize, win: Size) {
  let (win, px) = ([win.w.into(), win.h.into()], t.px);
  for i in 0..t.nodes.len() {
    let n = &t.nodes[i];
    if n.end as usize == i + 1 {
      continue;
    }

    let (along, size, gap) = (n.flow.axis() == ax, n.size[ax], f64::from(n.style.gap));
    let (a, b) = pads(&n.style, ax);
    let inner = size - a - b;
    let scrolls = n.style.scroll.at(ax);
    if n.flow.grid() {
      grid_grow(t, i, ax, inner, win);
      continue;
    }

    let mut count = 0;
    each(t, i, |c| match c.float {
      Some(f) => {
        let space = if f.space == CoordinateSpace::Global { win[ax] } else { size };
        c.size[ax] = match c.style.size[ax] {
          Dim::Fit | Dim::Rigid => px.up(c.size[ax]),
          _ => fill(c, ax, space, px),
        };
      }
      None if along => count += 1,
      // Across a scroll axis children keep their content's size, growing ones at least fill.
      None if scrolls => {
        c.size[ax] = match c.style.size[ax] {
          Dim::Fit | Dim::Rigid | Dim::Px(_) => px.near(c.size[ax]),
          Dim::Grow(_) => px.near(inner.max(c.size[ax]).min(c.style.max[ax].into())),
          Dim::Pct(_) => fill(c, ax, inner, px),
        }
      }
      None => c.size[ax] = fill(c, ax, inner, px),
    });
    if count > 0 {
      distribute(t, i, ax, inner - gap * (count - 1) as f64);
    }
  }
}

/// A child's size across its parent's axis, or an overlay's, given the space it has.
fn fill(n: &Node, ax: usize, space: f64, px: Px) -> f64 {
  let s = &n.style;
  px.near(match s.size[ax] {
    Dim::Grow(_) => clamp(space, n.min[ax], s.max[ax].into()),
    Dim::Pct(p) => clamp(space * f64::from(p) / 100.0, s.min[ax].into(), s.max[ax].into()),
    Dim::Px(_) => n.size[ax],
    Dim::Fit | Dim::Rigid => n.size[ax].min(space).max(n.min[ax]),
  })
}

/// The sizes of node `i`'s children along `ax` on the pixel grid, each from where the ones
/// before it end, rounded: shares of a width split unevenly by a pixel, not off it.
fn on_grid(t: &mut Tree, i: usize, ax: usize) {
  let (px, mut sum, mut end) = (t.px, 0.0, 0.0);
  each(t, i, |c| {
    if c.float.is_none() {
      sum += c.size[ax];
      let at = px.near(sum);
      (c.size[ax], end) = (at - end, at);
    }
  });
}

/// Sizes the children of node `i` along its axis in `avail` (the inner size less the gaps):
/// percent ones from it, growing ones share what the others leave by weight within their min
/// and max; on overflow the widest fit or growing ones shrink first, down to their minimum.
fn distribute(t: &mut Tree, i: usize, ax: usize, avail: f64) {
  let mut fixed = 0.0;
  each(t, i, |c| {
    if c.float.is_some() {
      return;
    }

    match c.style.size[ax] {
      Dim::Pct(p) => {
        let (lo, hi) = (c.style.min[ax].into(), c.style.max[ax].into());
        c.size[ax] = clamp(avail * f64::from(p) / 100.0, lo, hi);
      }
      Dim::Grow(_) => {
        c.frozen = false;
        return;
      }
      _ => {}
    }

    fixed += c.size[ax];
  });

  // CSS flexbox's flexible lengths: share what is left by weight, clamp each share within its
  // min and max, and freeze by the clamps' total: those raised to their minimum when it grew,
  // those cut to their maximum when it shrank, every one when it is none; again until all are.
  let weight = |c: &Node| match (c.float, c.style.size[ax]) {
    (None, Dim::Grow(w)) if !c.frozen => Some(f64::from(w)),
    _ => None,
  };
  loop {
    let (mut rest, mut wsum) = (avail - fixed, 0.0);
    each(t, i, |c| match (c.float, c.style.size[ax]) {
      (None, Dim::Grow(w)) if !c.frozen => wsum += f64::from(w),
      (None, Dim::Grow(_)) => rest -= c.size[ax],
      _ => {}
    });
    if wsum == 0.0 {
      break;
    }

    let share = rest / wsum;
    let mut violation = 0.0;
    each(t, i, |c| {
      if let Some(w) = weight(c) {
        violation += clamp(share * w, c.min[ax], c.style.max[ax].into()) - share * w;
      }
    });
    each(t, i, |c| {
      let Some(w) = weight(c) else { return };
      let target = clamp(share * w, c.min[ax], c.style.max[ax].into());
      let freeze = match violation {
        v if v > f64::from(EPS) => target > share * w,
        v if v < -f64::from(EPS) => target < share * w,
        _ => true,
      };

      if freeze {
        (c.size[ax], c.frozen) = (target, true);
      }
    });
  }

  let mut total = 0.0;
  each(t, i, |c| {
    if c.float.is_none() {
      total += c.size[ax];
    }
  });
  let over = total - avail;

  // Along a scroll axis the content overflows instead.
  if over <= f64::from(EPS) || t.nodes[i].style.scroll.at(ax) {
    return on_grid(t, i, ax);
  }

  // Water-fill from the top: find the cap where cutting everything above it (but not below
  // each one's minimum) frees `over`.
  let shrinks = |c: &Node| c.float.is_none() && matches!(c.style.size[ax], Dim::Fit | Dim::Grow(_));
  let mut hi = 0.0f64;
  each(t, i, |c| {
    if shrinks(c) {
      hi = hi.max(c.size[ax]);
    }
  });
  let mut lo = 0.0f64;
  for _ in 0..32 {
    let cap = (lo + hi) / 2.0;
    let mut cut = 0.0;
    each(t, i, |c| {
      if shrinks(c) {
        cut += (c.size[ax] - cap.max(c.min[ax])).max(0.0);
      }
    });
    if cut > over { lo = cap } else { hi = cap }
  }

  each(t, i, |c| {
    if shrinks(c) {
      c.size[ax] = c.size[ax].min(hi.max(c.min[ax]));
    }
  });
  on_grid(t, i, ax);
}

/// Text and image sizes from the runtime's text system and images.
pub(crate) struct Sys<'a> {
  pub text: &'a mut TextSystem,
  pub images: &'a Images,
  pub scale: f32,
}

impl Measure for Sys<'_> {
  fn width(&mut self, s: &str, font: Font) -> f32 {
    self.text.measure(s, font)
  }

  fn line(&mut self, s: &str, font: Font) -> (f32, Ink) {
    self.text.extent(s, font)
  }

  fn metrics(&mut self, font: Font) -> Metrics {
    self.text.metrics(font)
  }

  fn image(&mut self, id: ImageId) -> Size {
    let (w, h) = self.images.size(id).unwrap_or((0, 0));
    Size::new(w as f32 / self.scale, h as f32 / self.scale)
  }

  fn stops(&mut self, s: &str, font: Font, base: u32, out: &mut Vec<Stop>) {
    self.text.carets(s, font, |i, x| out.push(Stop { at: base + i as u32, x }));
  }

  fn pieces(&mut self, s: &str) -> Pieces {
    match s.len() > LONG {
      true => self.text.pieces(s),
      false => whole(s.len()),
    }
  }
}

// MARK: Positions

/// Top-down: places the children of each box along its axis with its alignment, overlays at
/// their target, then snaps every box's edges to pixels.
fn place(t: &mut Tree, win: Size, scale: f32) {
  t.nodes[0].pos = [0.0; 2];
  for i in 0..t.nodes.len() {
    let pin = if t.nodes[i].style.scroll.is_empty() { [None; 2] } else { t.pin(i as u32) };
    let n = &mut t.nodes[i];
    if n.end as usize == i + 1 {
      // No children (a list emptied): its offset is clamped to what it has, and kept so.
      let (content, size) = (n.content, n.size);
      n.scroll = clamp_scroll(n.scroll, pin, n.style.scroll, content, size);
      continue;
    }

    if n.flow.grid() {
      grid_place(t, i, win);
      continue;
    }

    let (ax, cr) = (n.flow.axis(), 1 - n.flow.axis());
    let (pos, size, align, style) = (n.pos, n.size, n.style.align, n.style);
    let gap = f64::from(n.style.gap);
    let ((a, b), (ca, cb)) = (pads(&n.style, ax), pads(&n.style, cr));
    let inner = (size[ax] - a - b, size[cr] - ca - cb);

    let (mut used, mut across, mut count) = (0.0, 0.0f64, 0);
    each(t, i, |c| {
      if c.float.is_none() {
        used += c.size[ax];
        across = across.max(c.size[cr]);
        count += 1;
      }
    });
    if count > 1 {
      used += gap * (count - 1) as f64;
    }

    // The content at its final size; a scroll container's offset is clamped to it.
    let n = &mut t.nodes[i];
    (n.content[ax], n.content[cr]) = (used + a + b, across + ca + cb);
    n.scroll = clamp_scroll(n.scroll, pin, style.scroll, n.content, size);
    let (px, scroll) = (t.px, n.scroll.map(|v| t.px.near(v)));
    let mut cur = pos[ax] + a + offset(align[ax], inner.0 - used, px) - scroll[ax];
    each(t, i, |c| {
      if let Some(f) = c.float {
        place_float(c, f, pos, size, win, px);
        return;
      }

      c.pos[ax] = cur;
      cur += c.size[ax] + gap;
      c.pos[cr] = pos[cr] + ca + offset(align[cr], inner.1 - c.size[cr], px) - scroll[cr];
    });
  }

  // Rects in `f32` from here: on screen, or near it, positions are small again.
  let scale = f64::from(scale);
  let snap = |v: f64| if scale > 0.0 { (v * scale).round() / scale } else { v };
  for n in &mut t.nodes {
    let (x, y) = (snap(n.pos[0]), snap(n.pos[1]));
    let (r, b) = (snap(n.pos[0] + n.size[0]), snap(n.pos[1] + n.size[1]));
    n.rect = Rect::new(x as f32, y as f32, (r - x) as f32, (b - y) as f32);
  }
}

/// A scroll offset within `content` seen through `size`, 0 along an axis that doesn't scroll;
/// `pin`'s fraction of the overflow along an axis that has one.
fn clamp_scroll(
  off: [f64; 2],
  pin: [Option<f32>; 2],
  scrolls: Axes,
  content: [f64; 2],
  size: [f64; 2],
) -> [f64; 2] {
  let at = |k: usize| {
    let max = (content[k] - size[k]).max(0.0);
    match (scrolls.at(k), pin[k]) {
      (true, Some(f)) => max * f64::from(f),
      (true, None) => off[k].clamp(0.0, max),
      (false, _) => 0.0,
    }
  };
  [at(0), at(1)]
}

/// Places overlay `c` on its target: the parent at `pos` of `size`, or the window.
fn place_float(c: &mut Node, f: Float, pos: [f64; 2], size: [f64; 2], win: Size, px: Px) {
  let global = f.space == CoordinateSpace::Global;
  let (tp, ts) = if global { ([0.0; 2], [win.w.into(), win.h.into()]) } else { (pos, size) };
  let off = [f.offset.x, f.offset.y];
  for k in 0..2 {
    let (attach, anchor) = (f64::from(f.attach.at(k)), f64::from(f.anchor.at(k)));
    c.pos[k] = tp[k] + px.near(ts[k] * attach - c.size[k] * anchor + f64::from(off[k]));
  }
}

// MARK: Grid

/// The next cell of a grid of `cols` columns after one at `col` (the column after it) and `row`,
/// for a child `span` columns wide: on this row if it fits, else at the start of the next.
fn cell(col: u32, row: u32, span: u8, cols: u32) -> (u32, u32, u32) {
  let s = (span as u32).clamp(1, cols);
  match col + s > cols {
    true => (0, row + 1, s),
    false => (col, row, s),
  }
}

/// Calls `f(child, col, row, span)` for each child of grid `i` in the flow, left to right,
/// wrapping to the next row when a child's span doesn't fit what is left of one.
fn each_cell(t: &mut Tree, i: usize, mut f: impl FnMut(&mut Node, u32, u32, u32)) {
  let cols = t.nodes[i].flow.cols();
  let (mut col, mut row) = (0, 0);
  each(t, i, |c| {
    if c.float.is_none() {
      let (at, r, s) = cell(col, row, c.span, cols);
      f(c, at, r, s);
      (col, row) = (at + s, r);
    }
  });
}

/// A grid's content size and minimum: equal columns as wide as the widest child per column it
/// spans, rows as high as their highest child.
fn grid_fit(t: &mut Tree, i: usize, ax: usize) -> (f64, f64) {
  let (cols, gap, px) = (t.nodes[i].flow.cols(), f64::from(t.nodes[i].style.gap), t.px);
  let (mut size, mut least) = (0.0f64, 0.0f64);
  if ax == 0 {
    each_cell(t, i, |c, _, _, s| {
      // Each column up to the next pixel, so a cell holds its child.
      let per = |v: f64| px.up((v - gap * (s - 1) as f64) / s as f64);
      (size, least) = (size.max(per(c.size[0])), least.max(per(c.min[0])));
    });
    let gaps = gap * (cols - 1) as f64;
    (size, least) = (size * cols as f64 + gaps, least * cols as f64 + gaps);
  } else {
    // Sums of the rows' highest, the last row's still open.
    let (mut row, mut hi, mut lo, mut rows) = (0, 0.0f64, 0.0f64, 0);
    each_cell(t, i, |c, _, r, _| {
      if r != row {
        (size, least, hi, lo, row) = (size + hi, least + lo, 0.0, 0.0, r);
      }

      // Each row on the grid, as [grid_grow] lays it out.
      (hi, lo, rows) = (hi.max(px.up(c.size[1])), lo.max(px.up(c.min[1])), r + 1);
    });
    let gaps = gap * rows.saturating_sub(1) as f64;
    (size, least) = (size + hi + gaps, least + lo + gaps);
  }

  let (a, b) = pads(&t.nodes[i].style, ax);
  (size + a + b, least + a + b)
}

/// Sizes a grid's children to their cells in `inner`: across, equal columns; down, rows as high
/// as their highest child plus an equal share of the height left. Overlays from their target.
/// A child's row height and top are kept in its `pos` for [grid_place].
fn grid_grow(t: &mut Tree, i: usize, ax: usize, inner: f64, win: [f64; 2]) {
  let (cols, size, px) = (t.nodes[i].flow.cols(), t.nodes[i].size[ax], t.px);
  let gap = f64::from(t.nodes[i].style.gap);
  each(t, i, |c| {
    if let Some(f) = c.float
      && !matches!(c.style.size[ax], Dim::Fit | Dim::Rigid)
    {
      let space = if f.space == CoordinateSpace::Global { win[ax] } else { size };
      c.size[ax] = fill(c, ax, space, px);
    }
  });
  if ax == 0 {
    let cw = (inner - gap * (cols - 1) as f64) / cols as f64;
    let cell = |col: u32, s: u32| cell_x(cw, gap, col, s, px);
    each_cell(t, i, |c, col, _, s| c.size[0] = fill(c, 0, cell(col, s).1, px));
    return;
  }

  let mut rows = std::mem::take(&mut t.rows);
  rows.clear();
  each_cell(t, i, |c, _, r, _| match rows.get_mut(r as usize) {
    Some(h) => *h = h.max(px.up(c.size[1])),
    None => rows.push(px.up(c.size[1])),
  });
  let n = rows.len().max(1) as f64;
  let free = inner - rows.iter().sum::<f64>() - gap * (n - 1.0);
  let extra = px.down((free / n).max(0.0));
  let (mut top, mut at) = (0.0, 0);
  each_cell(t, i, |c, _, r, _| {
    while at < r {
      (top, at) = (top + rows[at as usize] + extra + gap, at + 1);
    }

    let h = rows[r as usize] + extra;
    c.size[1] = fill(c, 1, h, px);
    c.pos = [h, top];
  });
  t.rows = rows;
}

/// Places a grid's children in their cells, aligned in them by the grid's alignment, and its
/// overlays; sets its content size.
fn grid_place(t: &mut Tree, i: usize, win: Size) {
  let (n, px) = (&t.nodes[i], t.px);
  let (pos, size, align, cols) = (n.pos, n.size, n.style.align, n.flow.cols());
  let gap = f64::from(n.style.gap);
  let ((a, b), (ca, cb)) = (pads(&n.style, 0), pads(&n.style, 1));
  let cw = (size[0] - a - b - gap * (cols - 1) as f64) / cols as f64;
  let mut bottom = 0.0f64;
  each(t, i, |c| {
    if let Some(f) = c.float {
      place_float(c, f, pos, size, win, px);
    }
  });

  // Each cell holds its row's height and top until placed. The columns fit the width, but a
  // child wider than its cell (a fixed one) goes past it.
  let x = |c: &Node, col: u32, s: u32| {
    let (at, w) = cell_x(cw, gap, col, s, px);
    at + offset(align[0], w - c.size[0], px)
  };
  let mut right = size[0] - a - b;
  each_cell(t, i, |c, col, _, s| {
    bottom = bottom.max(c.pos[1] + c.pos[0]);
    right = right.max(x(c, col, s) + c.size[0]);
  });

  // The offset is clamped to the content.
  let pin = t.pin(i as u32);
  let n = &mut t.nodes[i];
  n.content = [right + a + b, bottom + ca + cb];
  n.scroll = clamp_scroll(n.scroll, pin, n.style.scroll, n.content, size);
  let [dx, dy] = n.scroll.map(|v| px.near(v));
  each_cell(t, i, |c, col, _, s| {
    let (h, top) = (c.pos[0], c.pos[1]);
    c.pos[0] = pos[0] + a + x(c, col, s) - dx;
    c.pos[1] = pos[1] + ca + top + offset(align[1], h - c.size[1], px) - dy;
  });
}

/// Where a cell `s` columns wide from column `col` starts in its grid, and how wide, on the
/// pixel grid: columns `cw` wide, `gap` apart.
fn cell_x(cw: f64, gap: f64, col: u32, s: u32, px: Px) -> (f64, f64) {
  let at = px.near((cw + gap) * col as f64);
  (at, px.near((cw + gap) * col as f64 + cw * s as f64 + gap * (s - 1) as f64) - at)
}

/// How far into `free` space a child goes, aligned: on the pixel grid, a centred one half a
/// pixel nearer the end when the space is odd, as text sits a little low.
fn offset(align: Align, free: f64, px: Px) -> f64 {
  let free = free.max(0.0);
  match align {
    Align::Start => 0.0,
    Align::Center => px.near(free / 2.0),
    Align::End => free,
  }
}

/// How an image fills the box it is given ([super::Ui::aspect_ratio]), as SwiftUI's `ContentMode`;
/// without one it is stretched to the box.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContentMode {
  /// Whole and in its own aspect, centred: letterboxed where the box has another (`scaledToFit`).
  Fit,
  /// Covering the box in its own aspect, centred, the overflow cut off (`scaledToFill`).
  Fill,
}

#[cfg(test)]
pub(crate) mod tests {
  use std::time::Duration;

  use super::wrap::{elide, wrap_text};
  use super::*;
  use crate::text::Memo;
  use crate::text::edit::graphemes;
  use crate::ui::{Align, Float, Ui, UiState, UnitPoint, grow, pct, px, rigid};

  /// Every character is 0.6 of the font size wide; ascent 0.8, descent 0.2.
  pub(crate) struct Fake;

  /// Positions and extents in `f64` took it from 320 to 360 bytes, with no time measured at a
  /// million rows, and a text's typed line limit and optional line height to 368; this keeps it
  /// from growing unnoticed.
  #[test]
  fn node_size_is_known() {
    assert_eq!(size_of::<Node>(), 368);
  }

  impl Measure for Fake {
    fn width(&mut self, s: &str, font: Font) -> f32 {
      s.chars().count() as f32 * font.size * 3.0 / 5.0
    }

    fn metrics(&mut self, font: Font) -> Metrics {
      let (ascent, descent, leading) = (font.size * 4.0 / 5.0, font.size / 5.0, 0.0);
      let (cap_height, x_height) = (font.size * 0.7, font.size / 2.0);
      Metrics { ascent, descent, leading, cap_height, x_height }
    }

    fn image(&mut self, _: ImageId) -> Size {
      Size::new(32.0, 16.0)
    }
  }

  /// 6 points per character, 10 per line.
  const T: TextStyle = TextStyle::new(Font::ui(10.0), [1.0; 4]);

  fn run(w: f32, h: f32, scale: f32, f: impl FnOnce(&mut Ui)) -> Tree {
    let mut ui = Ui::new(UiState::default(), Size::new(w, h), None, Duration::ZERO);
    f(&mut ui);
    ui.layout(&mut Fake, scale);
    ui.finish().last
  }

  fn rect(t: &Tree, name: &str) -> (f32, f32, f32, f32) {
    let r = t.rect(Id::of(name)).unwrap_or_else(|| panic!("no {name}"));
    (r.x, r.y, r.w, r.h)
  }

  fn el(ui: &mut Ui, name: &str, style: Style) {
    ui.id(name).el(style);
  }

  #[test]
  fn grid_cells_spans_and_rows() {
    let key = Style::new().w(grow()).h(grow()).min_h(20.0);
    let t = run(400.0, 300.0, 1.0, |ui| {
      let s = Style::new().w(px(330.0)).h(px(150.0)).gap(10.0).center();
      ui.id("grid").grid(4, s, |ui| {
        for k in 0..4 {
          el(ui, &format!("k{k}"), key);
        }

        ui.id("wide").span(2).el(key);
        el(ui, "k5", key);

        // Fixed: centred in its cell.
        el(ui, "small", Style::new().w(px(20.0)).h(px(10.0)));

        // No room left on the row: the next one.
        ui.id("next").span(3).el(key.min_h(0.0));
      });

      // A fit grid: columns as wide as the widest cell, rows as high as their highest.
      ui.id("fit").grid(2, Style::new().gap(4.0), |ui| {
        el(ui, "a", Style::new().w(px(30.0)).h(px(10.0)));
        el(ui, "b", Style::new().w(px(10.0)).h(px(15.0)));
        ui.id("c").span(2).el(Style::new().w(px(80.0)).h(px(5.0)));
      });
    });

    // Columns (330 - 3 × 10) / 4 = 75; rows 20, 20 and 0 high, and 150 - 40 - 20 of gaps
    // leaves 90: 30 more each.
    assert_eq!(rect(&t, "k0"), (0.0, 0.0, 75.0, 50.0));
    assert_eq!(rect(&t, "k3"), (255.0, 0.0, 75.0, 50.0));
    assert_eq!(rect(&t, "wide"), (0.0, 60.0, 160.0, 50.0));
    assert_eq!(rect(&t, "k5"), (170.0, 60.0, 75.0, 50.0));
    assert_eq!(rect(&t, "small"), (283.0, 80.0, 20.0, 10.0));
    assert_eq!(rect(&t, "next"), (0.0, 120.0, 245.0, 30.0));
    let g = t.get(Id::of("grid")).unwrap();
    assert_eq!(g.content, [330.0, 150.0]);

    // 80 over two columns and a gap: 38 each; rows 15 and 5.
    assert_eq!(rect(&t, "fit"), (0.0, 150.0, 80.0, 24.0));
    assert_eq!(rect(&t, "b"), (42.0, 150.0, 10.0, 15.0));
    assert_eq!(rect(&t, "c"), (0.0, 169.0, 80.0, 5.0));
  }

  #[test]
  fn fit_wraps_children_padding_and_gap() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.id("row").row(Style::new().pad(10.0).gap(5.0), |ui| {
        el(ui, "a", Style::new().w(px(20.0)).h(px(10.0)));
        el(ui, "b", Style::new().w(px(30.0)).h(px(40.0)));
      });
    });
    assert_eq!(rect(&t, "row"), (0.0, 0.0, 75.0, 60.0));
    assert_eq!(rect(&t, "a"), (10.0, 10.0, 20.0, 10.0));
    assert_eq!(rect(&t, "b"), (35.0, 10.0, 30.0, 40.0));
    assert_eq!(t.get(Id::of("row")).unwrap().content, [75.0, 60.0]);
  }

  #[test]
  fn grow_shares_by_weight() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.row(Style::new().w(px(300.0)).h(px(50.0)), |ui| {
        el(ui, "a", Style::new().w(grow()));
        el(ui, "b", Style::new().w(Dim::Grow(2.0)).h(grow()));
        el(ui, "c", Style::new().w(px(60.0)).h(px(10.0)));
      });
    });
    assert_eq!(rect(&t, "a"), (0.0, 0.0, 80.0, 0.0));
    assert_eq!(rect(&t, "b"), (80.0, 0.0, 160.0, 50.0));
    assert_eq!(rect(&t, "c"), (240.0, 0.0, 60.0, 10.0));
  }

  #[test]
  fn percent_of_inner_size_less_gaps() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.row(Style::new().w(px(240.0)).pad_xy(10.0, 0.0).gap(10.0), |ui| {
        el(ui, "a", Style::new().w(pct(50.0)).h(pct(100.0)));
        el(ui, "b", Style::new().w(pct(25.0)));
        el(ui, "c", Style::new().w(px(10.0)).h(px(20.0)));
      });
    });
    // 240 - 20 padding - 20 gaps = 200; across, 100% of the row's fit height.
    assert_eq!(rect(&t, "a"), (10.0, 0.0, 100.0, 20.0));
    assert_eq!(rect(&t, "b"), (120.0, 0.0, 50.0, 0.0));
  }

  #[test]
  fn min_and_max_clamp() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.col(Style::new().w(px(300.0)), |ui| {
        ui.row(Style::new().w(grow()), |ui| {
          el(ui, "a", Style::new().w(grow()).max_w(50.0));
          el(ui, "b", Style::new().w(grow()));
        });
        ui.row(Style::new().w(grow()), |ui| {
          el(ui, "c", Style::new().w(grow()).min_w(200.0));
          el(ui, "d", Style::new().w(grow()));
          el(ui, "e", Style::new().w(grow()));
        });
        el(ui, "f", Style::new().w(px(500.0)).max_w(120.0).min_h(7.0));
        el(ui, "g", Style::new().w(grow()).max_w(100.0));
      });
    });

    assert_eq!(rect(&t, "a").2, 50.0);
    assert_eq!(rect(&t, "b"), (50.0, 0.0, 250.0, 0.0));
    assert_eq!((rect(&t, "c").2, rect(&t, "d").2, rect(&t, "e").2), (200.0, 50.0, 50.0));
    assert_eq!(rect(&t, "f"), (0.0, 0.0, 120.0, 7.0));
    assert_eq!(rect(&t, "g").2, 100.0);
  }

  /// A maximum that frees space gives it to a sibling held at its minimum.
  #[test]
  fn a_max_frees_space_for_a_min() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.row(Style::new().w(px(100.0)), |ui| {
        el(ui, "a", Style::new().w(grow()).min_w(80.0));
        el(ui, "b", Style::new().w(grow()).max_w(10.0));
      });
    });
    assert_eq!((rect(&t, "a").2, rect(&t, "b").2), (90.0, 10.0));
  }

  #[test]
  fn alignment() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      let boxed = Style::new().w(px(200.0)).h(px(100.0));
      let child = Style::new().w(px(50.0)).h(px(20.0));
      ui.row(boxed.center(), |ui| el(ui, "a", child));
      ui.row(boxed.align(Align::End, Align::End).pad(10.0), |ui| el(ui, "b", child));
      ui.col(boxed.align(Align::End, Align::Center).gap(10.0), |ui| {
        el(ui, "c", child);
        el(ui, "d", child);
      });
    });
    assert_eq!(rect(&t, "a"), (75.0, 40.0, 50.0, 20.0));
    assert_eq!(rect(&t, "b"), (140.0, 170.0, 50.0, 20.0));
    // Column: 2 x 20 + 10 gap = 50 of 100, centred vertically, at the right.
    assert_eq!(rect(&t, "c"), (150.0, 225.0, 50.0, 20.0));
    assert_eq!(rect(&t, "d"), (150.0, 255.0, 50.0, 20.0));
  }

  #[test]
  fn nested_rows_and_columns() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.id("app").col(Style::new().w(grow()).h(grow()), |ui| {
        ui.id("bar").row(Style::new().w(grow()).h(px(40.0)).pad(5.0), |ui| {
          el(ui, "l", Style::new().w(px(30.0)).h(grow()));
          ui.spacer();
          el(ui, "r", Style::new().w(px(30.0)).h(grow()));
        });
        ui.id("body").row(Style::new().w(grow()).h(grow()), |ui| {
          el(ui, "side", Style::new().w(px(100.0)).h(grow()));
          ui.id("main").col(Style::new().w(grow()).h(grow()).pad(10.0).gap(10.0), |ui| {
            el(ui, "m1", Style::new().w(grow()).h(px(50.0)));
            el(ui, "m2", Style::new().w(grow()).h(grow()));
          });
        });
      });
    });

    assert_eq!(rect(&t, "app"), (0.0, 0.0, 400.0, 300.0));
    assert_eq!(rect(&t, "l"), (5.0, 5.0, 30.0, 30.0));
    assert_eq!(rect(&t, "r"), (365.0, 5.0, 30.0, 30.0));
    assert_eq!(rect(&t, "body"), (0.0, 40.0, 400.0, 260.0));
    assert_eq!(rect(&t, "side"), (0.0, 40.0, 100.0, 260.0));
    assert_eq!(rect(&t, "main"), (100.0, 40.0, 300.0, 260.0));
    assert_eq!(rect(&t, "m1"), (110.0, 50.0, 280.0, 50.0));
    assert_eq!(rect(&t, "m2"), (110.0, 110.0, 280.0, 180.0));
  }

  #[test]
  fn text_wraps_and_sets_height() {
    fn lines<'t>(t: &'t Tree, name: &str) -> Vec<&'t str> {
      let Kind::Text { lines: (a, b), .. } = t.get(Id::of(name)).unwrap().kind else { panic!() };
      t.lines[a as usize..b as usize].iter().map(|l| t.str(l.start, l.end)).collect()
    }
    let build = |w: f32| {
      run(400.0, 300.0, 1.0, move |ui| {
        ui.id("col").col(Style::new().w(px(w)).pad(2.0), |ui| {
          ui.id("t").text("aaaa bbbb  cccc\ndd", T);
        });
      })
    };

    // 15 characters, 90 points: fits in 100 - 4 padding.
    let t = build(100.0);
    assert_eq!(lines(&t, "t"), ["aaaa bbbb  cccc", "dd"]);
    assert_eq!(rect(&t, "t"), (2.0, 2.0, 90.0, 20.0));
    assert_eq!(rect(&t, "col").3, 24.0);

    // 60 - 4 = 56 wide: "aaaa bbbb" is 54, then two spaces and "cccc" go to the next line.
    let t = build(60.0);
    assert_eq!(lines(&t, "t"), ["aaaa bbbb", "cccc", "dd"]);
    assert_eq!(rect(&t, "t"), (2.0, 2.0, 56.0, 30.0));
    assert_eq!(rect(&t, "col").3, 34.0);
    assert_eq!(t.lines[0].width, 54.0);

    // Narrower than a word: each word starts a line and breaks between characters.
    let t = build(20.0);
    assert_eq!(lines(&t, "t"), ["aa", "aa", "bb", "bb", "cc", "cc", "dd"]);
    assert_eq!(rect(&t, "t").2, 16.0);

    // Narrower than a character: one a line, overflowing.
    let t = build(7.0);
    assert_eq!(lines(&t, "t")[..3], ["a", "a", "a"]);
    assert_eq!(rect(&t, "t").2, 6.0);
  }

  #[test]
  fn words_wrap_after_hyphens_and_slashes() {
    let lines = |s: &str, chars: f32, cover: bool| -> Vec<String> {
      let (mut out, kept) = (Vec::new(), &mut Memo::default());
      wrap_text(Span::plain(s, T), 0, chars * 6.0, cover, &mut Fake, kept, &mut out);
      out.iter().map(|l| s[l.start as usize..l.end as usize].to_owned()).collect()
    };
    let wrapped = |s: &str, chars: f32| lines(s, chars, false);

    // As AppKit wraps it at 320 points of 14-point system font.
    let url = "- https://github.com/beghou-core/beghou-pricing-web-app/pull/35";
    assert_eq!(
      wrapped(url, 40.0),
      ["- https://github.com/beghou-core/beghou-", "pricing-web-app/pull/35"]
    );
    // Not before a digit, nor before a word's first letter or digit.
    assert_eq!(
      wrapped("ab pull/35 -flag --verbose (--out) ./running", 6.0),
      ["ab", "pull/3", "5", "-flag", "--verb", "ose", "(--out", ")", "./runn", "ing"]
    );
    assert_eq!(wrapped("сине-зелёный", 6.0), ["сине-", "зелёны", "й"]);
    // After a closing bracket, a percent sign or a combining mark too (decomposed `ё`).
    let after = ["(ab)-", "cd", "50%-", "off", "е\u{308}-", "abcd"];
    assert_eq!(wrapped("(ab)-cd 50%-off е\u{308}-abcd", 6.0), after);
    // An editable text's lines cover it, the spaces with the line they end.
    assert_eq!(lines("a b-cd ef", 3.0, true), ["a ", "b-", "cd ", "ef"]);
  }

  /// [Fake], counting the characters it measures.
  struct Counted(usize);

  impl Measure for Counted {
    fn width(&mut self, s: &str, font: Font) -> f32 {
      self.0 += s.chars().count();
      Fake.width(s, font)
    }

    fn metrics(&mut self, font: Font) -> Metrics {
      Fake.metrics(font)
    }

    fn image(&mut self, id: ImageId) -> Size {
      Fake.image(id)
    }
  }

  #[test]
  fn a_long_word_wraps_in_linear_work() {
    // 10 characters a line: each line measures about its own, not the rest of the word.
    let measured = |n: usize| {
      let text = "a".repeat(n);
      let (mut m, mut out) = (Counted(0), Vec::new());
      let kept = &mut Memo::default();
      wrap_text(Span::plain(&text, T), 0, 60.0, false, &mut m, kept, &mut out);
      assert_eq!(out.len(), n.div_ceil(10));
      assert!(out.iter().all(|l| l.end - l.start == 10 || l.end == n as u32));
      m.0
    };
    let (a, b) = (measured(1000), measured(4000));
    assert!(b < 30 * 4000, "{b} characters measured for 4000");
    assert!(b < 5 * a, "{a} for 1000, {b} for 4000");
  }

  /// 'W' is 12 points wide, 'i' 2, the rest 6.
  struct Narrow;

  impl Measure for Narrow {
    fn width(&mut self, s: &str, _: Font) -> f32 {
      s.chars()
        .map(|c| {
          if c == 'W' {
            12.0
          } else if c == 'i' {
            2.0
          } else {
            6.0
          }
        })
        .sum()
    }

    fn metrics(&mut self, font: Font) -> Metrics {
      Fake.metrics(font)
    }

    fn image(&mut self, id: ImageId) -> Size {
      Fake.image(id)
    }
  }

  #[test]
  fn wrapped_text_is_never_narrower_than_its_widest_character() {
    // The widest word is "iiiiiiii" (16), its widest character 2; "W" is 12.
    assert_eq!(
      text_width(Span::plain("iiiiiiii W", T), &mut Narrow, &mut Kept::default()),
      (34.0, 12.0)
    );
  }

  /// Texts with what the wrap and the least width look at: long words, runs of spaces, line
  /// breaks, empty lines, graphemes of several characters.
  const TEXTS: [&str; 6] = [
    "iiiiiiii W",
    "a quick brown fox jumps over the lazy dog",
    "  lead  and   trail  ",
    "abcdefghijklmnopqrstuvwxyz and more\n\nW iii WWWW\n",
    "e\u{301}te\u{301} \u{1F44D}\u{1F3FD}\u{1F1FA}\u{1F1F8} ok",
    "",
  ];

  #[test]
  fn kept_least_widths_are_those_measured() {
    // The loop the least width ran on every layout before it was kept.
    fn measured(s: &str, m: &mut dyn Measure) -> f32 {
      let mut least = 0.0f32;
      for line in s.split('\n') {
        for word in line.split(' ') {
          for g in graphemes(word) {
            least = least.max(m.width(&word[g], T.font));
          }
        }
      }

      least
    }

    let kept = &mut Kept::default();
    for s in TEXTS {
      let first = text_width(Span::plain(s, T), &mut Narrow, kept);
      assert_eq!(first, text_width(Span::plain(s, T), &mut Narrow, &mut Kept::default()), "{s:?}");
      assert_eq!(first.1, measured(s, &mut Narrow), "{s:?}");
      // Kept: the same, measuring only the lines' widths.
      let mut m = Counted(0);
      assert_eq!(text_width(Span::plain(s, T), &mut m, kept).1, first.1, "{s:?}");
      assert_eq!(m.0, s.chars().filter(|&c| c != '\n').count(), "{s:?}");
    }
  }

  #[test]
  fn kept_lines_are_those_wrapped() {
    let wrapped = |s: &str, w: f32, cover: bool, m: &mut dyn Measure, kept: &mut _| {
      let mut out = Vec::new();
      wrap_text(Span::plain(s, T), 0, w, cover, m, kept, &mut out);
      out
    };

    // One memo through every width and back, against a fresh one each time.
    let kept = &mut Memo::default();
    for round in 0..2 {
      for w in [5.0, 7.0, 20.0, 33.0, 60.0, 61.0, 200.0, 7.0] {
        for cover in [false, true] {
          for s in TEXTS {
            let want = wrapped(s, w, cover, &mut Fake, &mut Memo::default());
            let mut m = Counted(0);
            assert_eq!(wrapped(s, w, cover, &mut m, kept), want, "{s:?} at {w}, {cover}");
            if round == 1 {
              assert_eq!(m.0, 0, "{s:?} at {w}, {cover}: measured again");
            }
          }
        }
      }

      kept.end();
    }
  }

  /// With the platform's shaper: kept lines and least widths are those of a fresh layout,
  /// widths not seen before included.
  #[test]
  fn kept_text_measures_as_the_system_does() {
    let (mut text, images) = (TextSystem::new(2.0), Images::default());
    let mut m = Sys { text: &mut text, images: &images, scale: 2.0 };
    let para = "Wrapping text is measured once: its least width (the widest grapheme, \
      \u{1F44D}\u{1F3FD} or W), and its lines at each width it wraps at, kept with their ink.";
    let style = TextStyle::new(Font::ui(13.0), [1.0; 4]);
    let kept = &mut Kept::default();
    for w in [400.0, 120.0, 37.5, 9.0, 120.0, 400.0, 121.0] {
      let at = |m: &mut Sys, kept: &mut Kept| {
        let mut out = Vec::new();
        wrap_text(Span::plain(para, style), 0, w, false, m, &mut kept.lines, &mut out);
        (text_width(Span::plain(para, style), m, kept), out)
      };
      assert_eq!(at(&mut m, kept), at(&mut m, &mut Kept::default()), "at {w}");
    }
  }

  /// Each layout ends the memos' turn: once they are past their cap, what the last layout
  /// didn't use goes, and a text shown again is measured again in full.
  #[test]
  fn layouts_drop_kept_text_they_no_longer_use() {
    let frame = |st: UiState, s: &str| {
      let mut ui = Ui::new(st, Size::new(400.0, 300.0), None, Duration::ZERO);
      ui.col(Style::new().w(px(60.0)), |ui| ui.text(s, T));
      let mut m = Counted(0);
      ui.layout(&mut m, 1.0);
      (ui.finish(), m.0)
    };
    let first = "a text that wraps at sixty points";
    let (mut st, fresh) = frame(UiState::default(), first);
    for i in 0..5000 {
      st = frame(st, &format!("text {i} that wraps at sixty points")).0;
    }

    // Its least width and its lines both measured again, as the first time.
    assert_eq!(frame(st, first).1, fresh);
  }

  #[test]
  fn a_steady_layout_measures_only_the_lines_widths() {
    let text = "a quick brown fox jumps over the lazy dog\nand a second line of it";
    let mut st = UiState::default();
    let frame = |st: UiState| {
      let mut ui = Ui::new(st, Size::new(400.0, 300.0), None, Duration::ZERO);
      ui.col(Style::new().w(px(60.0)), |ui| ui.id("t").text(text, T));
      let mut m = Counted(0);
      ui.layout(&mut m, 1.0);
      let st = ui.finish();
      let n = st.last.get(Id::of("t")).unwrap();
      let Kind::Text { lines: (a, b), .. } = n.kind else { panic!() };
      (st.last.lines[a as usize..b as usize].to_vec(), n.rect, m.0, st)
    };

    let (lines, rect, first, next) = frame(st);
    st = next;
    let (again, at, steady, _) = frame(st);
    assert_eq!((again, at), (lines, rect));
    assert!(first > 3 * steady, "{first} characters measured first, {steady} then");

    // The preferred width's: the text's lines, once.
    assert_eq!(steady, text.len() - 1);
  }

  /// Selectable text's caret stops are kept too: a steady layout measures what plain text's
  /// does, and the stops are those measured first.
  #[test]
  fn a_steady_layout_keeps_the_caret_stops() {
    let text = "a quick brown fox jumps over the lazy dog\nand a second line of it";
    let frame = |st: UiState| {
      let mut ui = Ui::new(st, Size::new(400.0, 300.0), None, Duration::ZERO);
      ui.col(Style::new().w(px(60.0)), |ui| ui.id("t").selectable_text(text, T));
      let mut m = Counted(0);
      ui.layout(&mut m, 1.0);
      let st = ui.finish();
      (st.last.stops.clone(), m.0, st)
    };

    let (stops, first, st) = frame(UiState::default());
    let (again, steady, _) = frame(st);
    assert_eq!(again, stops);
    // The lines' widths, as plain text's, and the field's own measure of a character.
    assert!(stops.len() > text.len() / 2, "{stops:?}");
    assert!(steady <= text.len() && first > 5 * steady, "{first} then {steady}");
  }

  #[test]
  fn an_ellipsis_keeps_graphemes_whole() {
    // "ae" and the ellipsis fit 18, but the accent belongs to the "e": only "a" stays.
    let tail = |w: f32| {
      let l = elide(Span::plain("ae\u{301}bc", T), (0, 6), w, TruncationMode::Tail, &mut Fake);
      (l.end as usize, l.width)
    };
    assert_eq!(tail(18.0), (1, 12.0));
    assert_eq!(tail(24.0), (4, 24.0));
  }

  #[test]
  fn a_long_word_breaks_and_the_rest_follows_it() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.col(Style::new().w(px(60.0)), |ui| ui.id("t").text("ab cdefghijklmn op q", T));
    });
    let Kind::Text { lines: (a, b), .. } = t.get(Id::of("t")).unwrap().kind else { panic!() };
    let lines: Vec<&str> =
      t.lines[a as usize..b as usize].iter().map(|l| t.str(l.start, l.end)).collect();
    // 10 characters a line: the long word on a line of its own, its end then "op q".
    assert_eq!(lines, ["ab", "cdefghijkl", "mn op q"]);
  }

  /// A wrapped text's lines lie across its box as its alignment says: in the middle of what is
  /// left of the box, or at its end.
  #[test]
  fn lines_lie_where_the_alignment_puts_them() {
    let xs = |align: crate::TextAlignment| {
      let t = run(400.0, 300.0, 1.0, |ui| {
        ui.col(Style::new().w(px(60.0)), |ui| ui.id("t").text("ab cdefghij", T.alignment(align)));
      });
      let Kind::Text { lines: (a, b), .. } = t.get(Id::of("t")).unwrap().kind else { panic!() };
      t.lines[a as usize..b as usize].iter().map(|l| (l.x, l.width)).collect::<Vec<_>>()
    };
    assert_eq!(xs(crate::TextAlignment::Leading), [(0.0, 12.0), (0.0, 48.0)]);
    assert_eq!(xs(crate::TextAlignment::Center), [(24.0, 12.0), (6.0, 48.0)]);
    assert_eq!(xs(crate::TextAlignment::Trailing), [(48.0, 12.0), (12.0, 48.0)]);
  }

  #[test]
  fn nowrap_and_line_height() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.col(Style::new().w(px(30.0)), |ui| {
        ui.id("a").text("aa bb cc", T.nowrap());
        ui.id("b").text("x", T.line_h(16.0));
      });
    });
    assert_eq!(rect(&t, "a"), (0.0, 0.0, 48.0, 10.0));
    assert_eq!(rect(&t, "b"), (0.0, 10.0, 6.0, 16.0));
    // Baseline: half the extra line height above the ascent.
    let Kind::Text { baseline, .. } = t.get(Id::of("b")).unwrap().kind else { panic!() };
    assert_eq!(baseline, 3.0 + 8.0);
  }

  /// Cut at the head the line keeps its end, in the middle both ends; a limit of two lines
  /// wraps onto two and cuts the second's end; NoWrap keeps one line its whole width.
  #[test]
  fn truncation_modes_and_line_limits() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      let path = "/a/bcdefgh/ij";
      ui.row(Style::new().w(px(48.0)), |ui| {
        ui.id("head").text(path, T.truncation(TruncationMode::Head))
      });
      ui.row(Style::new().w(px(48.0)), |ui| {
        ui.id("mid").text(path, T.truncation(TruncationMode::Middle))
      });
      ui.row(Style::new().w(px(60.0)), |ui| {
        ui.id("two").text("ab cd ef gh ij kl mn op", T.line_limit(2))
      });
      ui.row(Style::new().w(px(30.0)), |ui| ui.id("fixed").text("ab cd ef", T.nowrap()));
    });
    let shown = |name: &str| {
      let Kind::Text { lines, .. } = t.get(Id::of(name)).unwrap().kind else { panic!() };
      let ls = &t.lines[lines.0 as usize..lines.1 as usize];
      let one = |l: &Line| match l.elide {
        Elide::None => t.str(l.start, l.end).to_owned(),
        Elide::Tail => format!("{}…", t.str(l.start, l.end)),
        Elide::Head => format!("…{}", t.str(l.start, l.end)),
        Elide::Middle(a, b) => format!("{}…{}", t.str(l.start, a), t.str(b, l.end)),
      };
      ls.iter().map(one).collect::<Vec<_>>()
    };

    // 8 characters fit 48: seven and the ellipsis; 10 fit 60.
    assert_eq!(shown("head"), ["…efgh/ij"]);
    assert_eq!(shown("mid"), ["/a/b…/ij"]);
    assert_eq!(shown("two"), ["ab cd ef", "gh ij kl…"]);
    assert_eq!((shown("fixed"), rect(&t, "fixed").2), (vec!["ab cd ef".to_owned()], 48.0));
  }

  #[test]
  fn ellipsis_cuts_a_line_that_does_not_fit() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.row(Style::new().w(px(40.0)), |ui| ui.id("a").text("abc defghij", T.line_limit(1)));
      ui.row(Style::new().w(px(100.0)), |ui| ui.id("b").text("abc", T.line_limit(1)));
      ui.row(Style::new().w(px(40.0)), |ui| {
        el(ui, "fixed", Style::new().w(px(36.0)));
        ui.id("c").text("abc", T.line_limit(1));
      });
    });
    let line = |name: &str| {
      let Kind::Text { lines, .. } = t.get(Id::of(name)).unwrap().kind else { panic!() };
      let l = t.lines[lines.0 as usize];
      (t.str(l.start, l.end), l.width)
    };

    // 66 wide in 40: "abc d" with "…" is 36; the space before a cut goes.
    assert_eq!(rect(&t, "a").2, 40.0);
    assert_eq!(line("a"), ("abc d", 36.0));
    assert_eq!(line("b"), ("abc", 18.0));

    // Shrinks down to the ellipsis alone, then overflows.
    assert_eq!(rect(&t, "c").2, 6.0);
    assert_eq!(line("c"), ("", 6.0));
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.row(Style::new().w(px(32.0)), |ui| ui.id("a").text("abc defghij", T.line_limit(1)));
    });
    let Kind::Text { lines, .. } = t.get(Id::of("a")).unwrap().kind else { panic!() };
    let l = t.lines[lines.0 as usize];
    assert_eq!((t.str(l.start, l.end), l.width), ("abc", 24.0));
  }

  #[test]
  fn overflow_shrinks_the_widest_first() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.id("row").row(Style::new().w(px(100.0)), |ui| {
        // 78 wide, at least 60; 30 wide, at least 12; 108 > 100.
        ui.id("a").text("aaaaaaaaaa bb", T);
        ui.id("b").text("cc dd", T);
      });
      ui.row(Style::new().w(px(100.0)), |ui| {
        el(ui, "c", Style::new().w(px(80.0)));
        ui.id("d").text("dddddd eeeeee", T);
      });
    });
    assert_eq!(rect(&t, "a"), (0.0, 0.0, 70.0, 20.0));
    assert_eq!(rect(&t, "b"), (70.0, 0.0, 30.0, 10.0));
    assert_eq!(rect(&t, "row").3, 20.0);
    // Fixed sizes don't shrink; text takes the rest, breaking its words: "ddd", "ddd", "eee",
    // "eee".
    assert_eq!(rect(&t, "c").2, 80.0);
    assert_eq!(rect(&t, "d"), (80.0, 20.0, 20.0, 40.0));
  }

  #[test]
  fn rigid_keeps_its_content_and_the_others_give_way() {
    let build = |caption: &'static str| {
      run(400.0, 300.0, 1.0, move |ui| {
        ui.id("row").row(Style::new().w(px(120.0)), |ui| {
          ui.id("label").col(Style::new().w(grow()), |ui| ui.id("t").text(caption, T));
          // 60 wide, its text could end in "…" at 6.
          ui.id("ctl").row(Style::new().w(rigid()), |ui| ui.text("cccccccccc", T.line_limit(1)));
        });
      })
    };

    // 120 - 60 = 60 for the label: its 10 words wrap two to a line, the row grows, the control
    // stays.
    let t = build("aaaa bbbb cccc dddd eeee ffff gggg hhhh iiii jjjj");
    assert_eq!(rect(&t, "ctl"), (60.0, 0.0, 60.0, 10.0));
    assert_eq!(rect(&t, "label"), (0.0, 0.0, 60.0, 50.0));
    assert_eq!(rect(&t, "row").3, 50.0);
    assert_eq!(rect(&build("a"), "ctl"), (60.0, 0.0, 60.0, 10.0));

    // A word longer than the label's 60 (a path without spaces) breaks after its slashes and
    // inside a part too long, in six lines: the label keeps its 60, the control its place in the
    // row.
    let t = build("~/Library/Application/com.example.app/logs b");
    assert_eq!(rect(&t, "label"), (0.0, 0.0, 60.0, 60.0));
    assert_eq!(rect(&t, "ctl"), (60.0, 0.0, 60.0, 10.0));
    let Kind::Text { lines: (a, b), .. } = t.get(Id::of("t")).unwrap().kind else { panic!() };
    assert!(t.lines[a as usize..b as usize].iter().all(|l| l.width <= 60.0));
  }

  #[test]
  fn cross_axis_fit_shrinks_to_parent() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.col(Style::new().w(px(70.0)), |ui| {
        ui.id("card").col(Style::new().pad(5.0), |ui| {
          ui.id("t").text("aaaa bbbb cccc", T);
        });
      });
    });
    assert_eq!(rect(&t, "card"), (0.0, 0.0, 70.0, 30.0));
    assert_eq!(rect(&t, "t"), (5.0, 5.0, 60.0, 20.0));
  }

  #[test]
  fn clip_box_shrinks_below_content() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.row(Style::new().w(px(100.0)), |ui| {
        ui.id("a").row(Style::new().clip(), |ui| el(ui, "x", Style::new().w(px(80.0))));
        el(ui, "b", Style::new().w(px(60.0)));
      });
    });
    assert_eq!(rect(&t, "a").2, 40.0);
    assert_eq!(t.get(Id::of("a")).unwrap().content[0], 80.0);
    assert_eq!(rect(&t, "x").2, 80.0);
  }

  #[test]
  fn images_fit_their_natural_size() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.id("a").image(ImageId(0), Style::new());
      ui.id("b").image(ImageId(0), Style::new().w(px(64.0)).h(px(64.0)));
    });
    assert_eq!(rect(&t, "a"), (0.0, 0.0, 32.0, 16.0));
    assert_eq!(rect(&t, "b"), (0.0, 16.0, 64.0, 64.0));
  }

  #[test]
  fn overlays() {
    let t = run(400.0, 300.0, 1.0, |ui| {
      ui.row(Style::new().pad(10.0).gap(10.0), |ui| {
        el(ui, "x", Style::new().w(px(10.0)).h(px(10.0)));
        ui.id("p").row(Style::new().w(px(100.0)).h(px(20.0)), |ui| {
          // Under the parent, centred, 4 points below; not part of its fit size.
          let tip =
            Float::parent().attach(UnitPoint::BOTTOM).anchor(UnitPoint::TOP).offset(0.0, 4.0).z(1);
          ui.id("tip").float(tip).col(Style::new().pad(5.0), |ui| {
            ui.text("tip", T);

            // An overlay of its own paints over it, though its z is lower.
            ui.id("inner").float(Float::parent()).el(Style::new().w(px(4.0)).h(px(4.0)));
          });

          // Covers the parent.
          ui.id("cover").float(Float::parent()).el(Style::new().w(grow()).h(grow()));
        });

        // At the window's bottom-right corner, sized by percent of the window.
        let corner = Float::window()
          .attach(UnitPoint::BOTTOM_TRAILING)
          .anchor(UnitPoint::BOTTOM_TRAILING)
          .z(-1);
        ui.id("win").float(corner).el(Style::new().w(pct(10.0)).h(px(500.0)).max_h(30.0));
      });
    });
    assert_eq!(rect(&t, "p"), (30.0, 10.0, 100.0, 20.0));
    assert_eq!(rect(&t, "tip"), (66.0, 34.0, 28.0, 20.0));
    assert_eq!(rect(&t, "cover"), (30.0, 10.0, 100.0, 20.0));
    assert_eq!(rect(&t, "win"), (360.0, 270.0, 40.0, 30.0));

    // The row fits only its flow children.
    assert_eq!(t.nodes[1].rect, Rect::new(0.0, 0.0, 140.0, 40.0));

    // Paint order: by z, raised to the outer overlay's, then tree order.
    let order: Vec<_> = t.floats.iter().map(|&i| t.nodes[i as usize].id).collect();
    assert_eq!(order, [Id::of("win"), Id::of("cover"), Id::of("tip"), Id::of("inner")]);
  }

  #[test]
  fn ids_are_stable_and_keyed() {
    let build = |skip: bool| {
      run(400.0, 300.0, 1.0, move |ui| {
        ui.col(Style::new(), |ui| {
          if !skip {
            ui.el(Style::new());
          }

          ui.el(Style::new().w(px(1.0)));
          ui.key("k").el(Style::new().w(px(2.0)));
          ui.key(7).el(Style::new().w(px(3.0)));
        });
      })
    };
    let (a, b) = (build(false), build(true));
    let ids = |t: &Tree| t.nodes.iter().map(|n| n.id).collect::<Vec<_>>();
    // Positional ids follow the position; keyed ones stay.
    let col = Id::ROOT.nth(0);
    assert_eq!(ids(&a), [Id::ROOT, col, col.nth(0), col.nth(1), col.key("k"), col.key(7)]);
    assert_eq!(ids(&b)[2..], [col.nth(0), col.key("k"), col.key(7)]);
    assert_eq!(a.rect(col.key(7)).unwrap().w, 3.0);
    assert_ne!(col.key(0), col.nth(0));
    assert_ne!(Id::of("k"), col.key("k"));
    assert_eq!(a.children(1).collect::<Vec<_>>(), [2, 3, 4, 5]);
  }

  #[test]
  fn last_frame_rects() {
    let size = Size::new(100.0, 100.0);
    let mut ui = Ui::new(UiState::default(), size, None, Duration::ZERO);
    ui.id("a").el(Style::new().w(px(10.0)).h(px(10.0)));
    ui.layout(&mut Fake, 1.0);
    let st = ui.finish();
    let ui = Ui::new(st, size, None, Duration::ZERO);
    assert_eq!(ui.rect(Id::of("a")), Some(Rect::new(0.0, 0.0, 10.0, 10.0)));
    assert_eq!(ui.tree().nodes.len(), 1);
  }

  /// Odd values everywhere (half-point pads and gaps, thirds of a width, percents, centred
  /// boxes in odd room, text, a grid, an overlay, a scroll offset): at every scale each box's
  /// place and size are whole pixels before any snapping, so nothing rounds two ways.
  #[test]
  fn every_box_lands_on_the_pixel_grid() {
    for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 3.0] {
      // A window of whole pixels, as a screen gives.
      let t = run(601.0 / scale, 423.0 / scale, scale, |ui| {
        let s = Style::new().w(grow()).pad(1.5).gap(0.5).align(Align::Center, Align::Center);
        ui.col(s, |ui| {
          ui.row(Style::new().w(grow()).h(px(17.3)).gap(0.75), |ui| {
            for _ in 0..3 {
              el(ui, "third", Style::new().w(grow()).h(px(7.1)));
            }

            el(ui, "pct", Style::new().w(pct(13.0)).h(grow()));
          });
          ui.text("A quick brown fox", TextStyle::new(Font::ui(13.3), [0.0; 4]));
          ui.grid(3, Style::new().w(grow()).gap(1.25), |ui| {
            for _ in 0..5 {
              el(ui, "cell", Style::new().w(px(9.3)).h(px(4.4)));
            }
          });
          let over = Float::parent().attach(UnitPoint::CENTER).anchor(UnitPoint::CENTER);
          ui.float(over).el(Style::new().w(px(10.5)).h(px(3.3)));
        });
      });
      // Within `f32`'s noise: sizes set come in as `f32`.
      let on = |v: f64| ((v * f64::from(scale)) - (v * f64::from(scale)).round()).abs() < 1e-3;
      for n in &t.nodes {
        let ok = on(n.pos[0]) && on(n.pos[1]) && on(n.size[0]) && on(n.size[1]);
        assert!(ok, "at {scale}x: {:?} at {:?}, {:?}", n.kind, n.pos, n.size);
      }
    }
  }

  /// A grid of rows a fraction of a pixel high fits them as laid out: what follows starts
  /// under its last row.
  #[test]
  fn a_grid_fits_its_rows_on_the_grid() {
    let t = run(400.0, 400.0, 1.5, |ui| {
      ui.col(Style::new(), |ui| {
        ui.id("grid").grid(1, Style::new(), |ui| {
          for _ in 0..10 {
            el(ui, "row", Style::new().w(px(10.0)).h(px(15.0)));
          }
        });
        el(ui, "after", Style::new().w(px(10.0)).h(px(5.0)));
      });
    });
    let (grid, after) = (rect(&t, "grid"), rect(&t, "after"));
    let rows = t.nodes.iter().filter(|n| n.id == Id::of("row")).map(|n| n.rect);
    let last = rows.map(|r| r.y + r.h).fold(0.0, f32::max);
    assert!(last <= grid.1 + grid.3 && grid.1 + grid.3 <= after.1, "{grid:?} {last} {after:?}");
  }

  /// A fit grid's columns hold children a fraction of a pixel wide: the last ends in the grid.
  #[test]
  fn a_grid_fits_its_columns_on_the_grid() {
    let t = run(400.0, 400.0, 1.5, |ui| {
      ui.row(Style::new(), |ui| {
        ui.id("grid").grid(2, Style::new(), |ui| {
          for _ in 0..2 {
            el(ui, "cell", Style::new().w(px(15.0)).h(px(10.0)));
          }
        });
        el(ui, "after", Style::new().w(px(10.0)).h(px(5.0)));
      });
    });
    let (grid, after) = (rect(&t, "grid"), rect(&t, "after"));
    let cells = t.nodes.iter().filter(|n| n.id == Id::of("cell")).map(|n| n.rect);
    let last = cells.map(|r| r.x + r.w).fold(0.0, f32::max);
    assert!(last <= grid.0 + grid.2 && grid.0 + grid.2 <= after.0, "{grid:?} {last} {after:?}");
  }

  /// A knob padded 1.5 in a 16-point track, the track a fraction of a point down: at every
  /// scale and offset the knob sits the same in its track, as far from its top as its bottom.
  #[test]
  fn a_box_draws_the_same_wherever_it_sits() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
      let mut seen = None;
      for off in [0.0, 0.25, 0.5, 0.75, 36.5] {
        let t = run(200.0, 100.0, scale, |ui| {
          ui.col(Style::new(), |ui| {
            el(ui, "above", Style::new().w(px(10.0)).h(px(off)));
            let track = Style::new().w(px(36.0)).h(px(16.0)).pad(1.5);
            ui.id("track").row(track, |ui| el(ui, "knob", Style::new().w(px(21.0)).h(px(13.0))));
          });
        });

        let (track, knob) = (rect(&t, "track"), rect(&t, "knob"));
        // In pixels, which `f32` points at 1.25x don't give exactly.
        let px = |v: f32| (v * scale).round();
        let place = [knob.0 - track.0, knob.1 - track.1, knob.2, knob.3, track.3].map(px);
        assert_eq!(*seen.get_or_insert(place), place, "at {scale}x, {off} down");
      }
    }
  }

  #[test]
  fn edges_snap_to_pixels() {
    let t = run(400.0, 300.0, 2.0, |ui| {
      ui.row(Style::new().w(px(100.0)), |ui| {
        for name in ["a", "b", "c"] {
          el(ui, name, Style::new().w(grow()).h(px(1.0)));
        }
      });
    });
    let (a, b, c) = (rect(&t, "a"), rect(&t, "b"), rect(&t, "c"));
    assert_eq!((a.0, a.2), (0.0, 33.5));
    assert_eq!((b.0, b.2), (33.5, 33.0));
    assert_eq!((c.0, c.2), (66.5, 33.5));
  }
  /// A float attached at its parent's leading edge by its trailing one: beside the parent,
  /// centred on it.
  #[test]
  fn a_float_beside_its_parent() {
    let t = run(200.0, 100.0, 1.0, |ui| {
      ui.col(Style::new().pad(50.0), |ui| {
        ui.id("p").row(Style::new().w(px(40.0)).h(px(20.0)), |ui| {
          let beside = Float::parent().attach(UnitPoint::LEADING).anchor(UnitPoint::TRAILING);
          ui.id("f").float(beside).el(Style::new().w(px(10.0)).h(px(10.0)));
        });
      });
    });
    assert_eq!(rect(&t, "p"), (50.0, 50.0, 40.0, 20.0));
    assert_eq!(rect(&t, "f"), (40.0, 55.0, 10.0, 10.0));
  }
}
