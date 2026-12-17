// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Pointer input over the last frame's laid-out tree: hit testing, hover, press, click, focus
//! and scroll containers (offsets, nested chaining, wheel momentum), and the window's key
//! status.
//!
//! Only interactive elements take part: named ones ([super::Ui::id]), scroll containers and
//! those styled [super::Style::hit]; text, decoration and unnamed boxes let the pointer through
//! to what is under them. Hover is the topmost interactive element under the pointer and its
//! interactive ancestors; a press, a click and focus go to the topmost one alone.

use std::cell::Cell;
use std::time::Duration;

use super::layout::{Node, Tree};
use super::{Focus, Id, Ui, UiState};
use crate::Modifiers;
use crate::app::{Event, MouseButton, Phase};
use crate::keys::Os;
use crate::scene::{Point, Rect, Size};
use crate::ui::{Axes, CoordinateSpace, UnitPoint};

/// Time constant of wheel momentum: a wheel step's distance is covered exponentially, 95% of it
/// in three of these.
const WHEEL_TAU: f32 = 0.05;

/// A press and release on the same element.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Click {
  pub id: Id,
  pub button: MouseButton,
  /// 2 for a double click, as the system counts them.
  pub clicks: u32,
  pub pos: Point,
  /// Held when the button went down (Shift-click, Cmd-click).
  pub mods: Modifiers,
  /// Its press's [Press::seq].
  pub seq: u32,
}

/// A button held down since it was pressed on `id`.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Press {
  pub id: Id,
  pub button: MouseButton,
  pub clicks: u32,
  /// Where it went down: drags measure from here.
  pub pos: Point,
  pub mods: Modifiers,
  /// The presses counted so far, this one included: tells one press from the next on the same
  /// element, and a click from the press it ends.
  pub seq: u32,
}

/// A scroll container's position, for scrollbars: `offset` of `content` shown in `viewport`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Scroll {
  pub offset: Point,
  pub content: Size,
  pub viewport: Rect,
}

impl Scroll {
  pub fn max(&self) -> Point {
    let x = (self.content.w - self.viewport.w).max(0.0);
    Point::new(x, (self.content.h - self.viewport.h).max(0.0))
  }
}

/// A scroll container's state in the store.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ScrollState {
  /// `f64`, as [super::layout::Node::scroll].
  pub offset: [f64; 2],
  /// Wheel distance still to cover.
  pub pending: Point,
  /// When `pending` last moved.
  pub t: Duration,
  /// Where the content keeps its place ([Ui::default_scroll_anchor]), as its last build said.
  pub anchor: Option<UnitPoint>,
  /// Laid out once: the anchor's initial offset is behind it.
  pub laid: bool,
  /// `offset` was asked for ([Ui::scroll_to]) since the last layout.
  pub asked: bool,
  /// The offset the last layout left, which input and the view move on from.
  pub at: [f64; 2],
  /// Per axis, the last layout left the offset at the content's end and nothing moved it back:
  /// an anchor at that end keeps it there.
  pub stuck: [bool; 2],
}

impl ScrollState {
  /// Per axis, the fraction of the overflow the layout puts the offset at, if the anchor says:
  /// its own before the first layout; the end while the offset is stuck there and has not
  /// moved or been asked for since, so the content can grow or shrink under it.
  pub fn pin(&self) -> [Option<f32>; 2] {
    let Some(a) = self.anchor else { return [None; 2] };
    [0, 1].map(|ax| match self.laid {
      false => Some(a.at(ax)).filter(|&f| f > 0.0),
      true => {
        let moved = self.asked || self.offset[ax] != self.at[ax];
        let held = a.at(ax) >= 1.0 && self.stuck[ax] && !moved;
        held.then_some(1.0)
      }
    })
  }

  /// Whether the next layout puts the vertical offset where the anchor says ([Self::pin]).
  pub fn held(&self) -> bool {
    self.pin()[1].is_some()
  }

  /// After a layout that left the offset at `off` of at most `max`, from `pin`: it sticks at
  /// the end (within a pixel's snap) pinned, moved down there or kept there, not clamped there
  /// as the content shrank under it (a lazy column's guesses replaced, which moves it back
  /// itself).
  pub fn laid_out(&mut self, off: [f64; 2], max: [f64; 2], pin: [Option<f32>; 2]) {
    for ax in 0..2 {
      let (req, end) = (self.offset[ax], off[ax] >= max[ax] - 1.0);
      let kept = req == self.at[ax] && self.stuck[ax];
      self.stuck[ax] = end && (pin[ax].is_some() || req > self.at[ax] || kept);
    }

    (self.offset, self.at, self.laid, self.asked) = (off, off, true, false);
  }
}

/// A key, text or command being delivered to an element in a view pass.
pub(crate) struct Deliver {
  pub target: Id,
  pub ev: Event,
  pub used: Cell<bool>,
  /// The view read it, even if it gave it back: what it did may show.
  pub seen: Cell<bool>,
}

#[derive(Default)]
pub(crate) struct Input {
  /// Interactive elements under the pointer, innermost first.
  pub hover: Vec<Id>,
  pub press: Option<Press>,
  /// A click not yet seen by the app's view.
  pub click: Option<Click>,
  pub focus: Option<Id>,
  /// The window is not the key window.
  pub blurred: bool,
  pub deliver: Option<Deliver>,
  /// An element shown pressed until then, though no button is down on it ([UiState::flash]).
  pub flash: Option<(Id, Duration)>,
  /// The time of the view being built, for the flash.
  pub now: Duration,
  /// Scroll containers of the trackpad gesture in progress, innermost first.
  latch: Vec<Id>,
  /// Scroll containers with wheel distance left.
  pub moving: Vec<Id>,
  /// Presses so far ([Press::seq]).
  presses: u32,
  /// The press a release ended since a view last ran, and where ([super::Ui::released]).
  pub ended: Option<(Press, Point)>,
  /// The view asked for every pointer move ([super::Ui::track_moves]).
  pub moves: bool,
  /// The pointer is hidden until the mouse moves ([UiState::hide_pointer]): the runtime shows it
  /// again at a move, a press or the pointer leaving.
  pub hidden: bool,
  /// It was hidden since the platform last asked ([crate::Runtime::take_pointer_hidden]).
  pub hid: bool,
  /// Typing into a field leaves the pointer as it is: the OS's setting says so
  /// ([crate::Runtime::set_hide_pointer_while_typing]).
  pub typing_shows: bool,
  /// A Control-click is down on the Mac: the right button's until it is let go.
  control: bool,
  scratch: Vec<Id>,
}

impl Input {
  /// A left click on `id` at `pos` with no press seen before it, counted as one: assistive
  /// technology's press ([crate::Event::A11y]).
  pub(crate) fn click_at(&mut self, id: Id, pos: Point) -> Click {
    self.presses += 1;
    let (button, mods, seq) = (MouseButton::Left, Modifiers::empty(), self.presses);
    Click { id, button, clicks: 1, pos, mods, seq }
  }
}

// MARK: Hit testing

/// The interactive elements under `p`, innermost first: the topmost hit (overlays from the top
/// by z, then the tree back to front, inside every clip on the way) and its interactive
/// ancestors.
pub(crate) fn hit(t: &Tree, p: Point, out: &mut Vec<Id>) {
  out.clear();
  let Some(mut i) = top(t, p) else { return };
  loop {
    let n = &t.nodes[i as usize];
    if n.style.hit {
      out.push(n.id);
    }

    if i == 0 {
      return;
    }

    i = n.parent;
  }
}

/// Whether a press at `p` moves the window ([super::Ui::drags_window]): it is on an element that
/// drags it, shown there, and the pointer reaches nothing else there ([top]): neither an overlay
/// over it nor anything built inside it that doesn't drag the window itself.
pub(crate) fn drags_window(t: &Tree, p: Point) -> bool {
  let own = |i: u32| t.drags.binary_search(&i).is_ok();
  bar_layer(t, p).is_some() && top(t, p).is_none_or(own)
}

/// The highest paint layer of the elements that drag the window shown at `p` ([layer]); `None`
/// where there is none. A bar reaches a point past its sides, so two columns' bars are one over
/// the divider between them.
fn bar_layer(t: &Tree, p: Point) -> Option<Option<usize>> {
  let reach = |r: Rect| Rect::new(r.x - 1.0, r.y, r.w + 2.0, r.h).contains(p);
  let bars = t.drags.iter().filter(|&&d| reach(t.nodes[d as usize].rect) && shown_at(t, d, p));
  bars.map(|&d| layer(t, d)).max()
}

/// The overlay node `i` is in, by its place in the paint order; `None` for the tree under them.
fn layer(t: &Tree, i: u32) -> Option<usize> {
  let mut k = i;
  while k != 0 && t.nodes[k as usize].float.is_none() {
    k = t.nodes[k as usize].parent;
  }

  t.floats.iter().position(|&f| f == k)
}

/// Whether node `a` is `i` or one of its ancestors.
fn holds(t: &Tree, a: u32, i: u32) -> bool {
  let mut k = i;
  loop {
    if k == a {
      return true;
    }

    if k == 0 {
      return false;
    }

    k = t.nodes[k as usize].parent;
  }
}

/// Whether node `i` shows at `p`, a point of its rect: inside every clip around it, up to an
/// overlay that draws outside its ancestors' clips.
fn shown_at(t: &Tree, i: u32, p: Point) -> bool {
  let mut k = i;
  while k != 0 {
    let n = &t.nodes[k as usize];
    if n.float.is_some_and(|f| !f.clip) {
      return true;
    }

    k = n.parent;
    let a = &t.nodes[k as usize];
    if a.style.clip_rect(a.rect).is_some_and(|c| !c.contains(p)) {
      return false;
    }
  }

  true
}

/// The topmost interactive node the pointer reaches at `p`, for its hover, cursor and presses. An
/// element that moves the window ([super::Ui::drags_window]: a unified window's title bar) is a
/// layer over the content, as AppKit's title bar is: where it shows, only what is built inside
/// it (its toolbar's items) and the overlays over it (an open menu's backdrop) are reached; the
/// content under it is not, and a press there moves the window.
fn top(t: &Tree, p: Point) -> Option<u32> {
  let i = under(t, p, false)?;
  let Some(bar) = bar_layer(t, p) else { return Some(i) };
  let inside = t.drags.iter().any(|&d| holds(t, d, i));
  (inside || layer(t, i) > bar).then_some(i)
}

/// The topmost interactive node under `p`, the bars aside: overlays from the top by z, then the
/// tree; none outside the window. For the `wheel`, past the title bar, its items and what lets
/// it through ([super::Style::wheel_through]) to the content under them.
fn under(t: &Tree, p: Point, wheel: bool) -> Option<u32> {
  if t.nodes.len() <= 1 || !t.nodes[0].rect.contains(p) {
    return None;
  }

  let keep = |i: u32| !wheel || !(in_bar(t, i) || lets_wheel_through(t, i));
  t.floats
    .iter()
    .rev()
    .filter(|&&f| t.float_clip(f).is_none_or(|c| c.contains(p)))
    .find_map(|&f| top_in(t, f, p, keep))
    .or_else(|| top_in(t, 0, p, keep))
}

/// Whether node `i` is part of an element that moves the window (a title bar, its items), in its
/// layer: an overlay opened from an item (a menu) is not.
fn in_bar(t: &Tree, i: u32) -> bool {
  t.drags.iter().any(|&d| holds(t, d, i) && layer(t, d) == layer(t, i))
}

/// Whether node `i` or one around it lets the wheel through ([super::Style::wheel_through]).
fn lets_wheel_through(t: &Tree, i: u32) -> bool {
  let mut k = i;
  loop {
    let n = &t.nodes[k as usize];
    if n.style.wheel_through {
      return true;
    }

    if k == 0 {
      return false;
    }

    k = n.parent;
  }
}

/// The scroll containers a wheel at `p` moves, innermost first: those around the topmost
/// interactive node, up to an overlay placed on the window (a menu), whose ancestors are not
/// under it.
fn scroll_chain(t: &Tree, p: Point, out: &mut Vec<Id>) {
  out.clear();
  let Some(mut i) = under(t, p, true) else { return };
  loop {
    let n = &t.nodes[i as usize];
    if scrolls(n) {
      out.push(n.id);
    }

    if i == 0 || n.float.is_some_and(|f| f.space == CoordinateSpace::Global) {
      return;
    }

    i = n.parent;
  }
}

/// The last interactive node in paint order under `p` in the subtree at `root` that `keep` keeps,
/// leaving out overlays nested in it.
fn top_in(t: &Tree, root: u32, p: Point, keep: impl Fn(u32) -> bool) -> Option<u32> {
  let end = t.nodes[root as usize].end;
  let (a, b) = (t.hits.partition_point(|&i| i < root), t.hits.partition_point(|&i| i < end));
  t.hits[a..b]
    .iter()
    .rev()
    .copied()
    .find(|&i| t.nodes[i as usize].rect.contains(p) && reaches(t, i, root, p) && keep(i))
}

/// Whether `p` on node `i` gets through every clip up to `root`, with no overlay between.
fn reaches(t: &Tree, i: u32, root: u32, p: Point) -> bool {
  let mut k = i;
  while k != root {
    let n = &t.nodes[k as usize];
    if n.float.is_some() {
      return false;
    }

    k = n.parent;
    let a = &t.nodes[k as usize];
    if a.style.clip_rect(a.rect).is_some_and(|c| !c.contains(p)) {
      return false;
    }
  }

  true
}

fn scrolls(n: &Node) -> bool {
  !n.style.scroll.is_empty()
}

/// How far a scroll container can scroll on each axis.
pub(super) fn max_scroll(n: &Node) -> [f64; 2] {
  let m = |ax: usize, view: f32| match n.style.scroll.at(ax) {
    true => (n.content[ax] - f64::from(view)).max(0.0),
    false => 0.0,
  };
  [m(0, n.rect.w), m(1, n.rect.h)]
}

// MARK: Drags and settling

impl Ui<'_> {
  /// The press on `id` a release ended since the view last ran, and where it was released: a
  /// drag's last move, which no view saw held.
  pub fn released(&self, id: Id) -> Option<(Press, Point)> {
    self.st.input.ended.filter(|(p, _)| p.id == id)
  }

  /// Builds a frame on every pointer move until the next frame, though the hover doesn't
  /// change: an open menu, whose highlight follows the pointer within an item.
  pub fn track_moves(&mut self) {
    self.st.input.moves = true;
  }

  /// Hides the pointer until the mouse moves, a press or it leaving, as AppKit's
  /// `NSCursor.setHiddenUntilMouseMoves` (a video in full screen after a while with no moves):
  /// over every window on macOS, over this one elsewhere. A text field hides it as a key types
  /// into it, as the OS's fields do (on Windows as "Hide pointer while typing" says).
  pub fn hide_pointer_until_mouse_moves(&mut self) {
    self.st.hide_pointer(false);
  }

  /// Where a secondary press (the right button) on `id` or inside it opens `id`'s context menu,
  /// once a press: as it goes down, or as it is let go when no view saw it down, as AppKit and
  /// GTK open one; on Windows as it is let go (`WM_CONTEXTMENU` follows `WM_RBUTTONUP`, as in
  /// Explorer). The innermost element with a menu, by the last frame's parent chain, takes it;
  /// `id` has one from this call (a context menu built over it).
  pub fn context_press(&mut self, id: Id) -> Option<Point> {
    self.st.tree.menus.push(id);
    let input = &self.st.input;
    let right = MouseButton::Right;
    let up = input.click.filter(|c| c.button == right).map(|c| (c.id, c.pos, c.seq));
    let down = input.press.filter(|p| p.button == right && self.st.os != Os::Windows);
    let down = down.map(|p| (p.id, p.pos, p.seq));
    let (on, at, seq) = down.or(up).filter(|p| p.2 != self.st.menu_seq)?;

    let t = &self.st.last;
    let mut i = t.find(on)?;
    while t.nodes[i as usize].id != id {
      let n = &t.nodes[i as usize];
      if i == 0 || t.menus.contains(&n.id) {
        return None;
      }

      i = n.parent;
    }

    self.st.menu_seq = seq;
    Some(at)
  }

  /// Whether an element around `id` had a context menu in the last frame ([Ui::context_press]).
  pub(crate) fn menu_around(&self, id: Id) -> bool {
    let t = &self.st.last;
    let Some(mut i) = t.find(id) else { return false };
    while i != 0 {
      i = t.nodes[i as usize].parent;
      if t.menus.contains(&t.nodes[i as usize].id) {
        return true;
      }
    }

    false
  }

  /// Runs the view again before this frame is painted if the layout moves or resizes `id` or
  /// its content from what [Ui::rect] and [Ui::scroll] read of the last frame, or `id` wasn't
  /// laid out then: a split's panes fitted to its size, a scrollbar's thumb to its content.
  pub fn settle(&mut self, id: Id) {
    let seen = self.st.last.get(id).map(|n| (n.rect, n.content));
    self.st.tree.settle.push((id, seen));
  }
}

// MARK: Routing

impl UiState {
  /// Hides the pointer until the mouse moves; for a key `typing` into a text field, unless the
  /// OS's setting keeps it then.
  pub(crate) fn hide_pointer(&mut self, typing: bool) {
    if !(typing && self.input.typing_shows) {
      (self.input.hidden, self.input.hid) = (true, true);
    }
  }

  /// Ends the press without a click: the OS took the pointer mid-press, and the release that
  /// follows isn't the user's. Returns whether there was one.
  pub(crate) fn cancel_press(&mut self) -> bool {
    self.input.press.take().is_some()
  }

  /// On the Mac a Control-click (with other modifiers too) is the secondary
  /// click from its press to its release: the right button's, so no left press or release
  /// reaches a field or a button under it.
  pub(crate) fn secondary(&mut self, ev: Event) -> Event {
    let ctrl = |m: Modifiers| self.os == Os::Mac && m.contains(Modifiers::CONTROL);
    match ev {
      Event::MouseDown { pos, button: MouseButton::Left, clicks, mods } if ctrl(mods) => {
        self.input.control = true;
        Event::MouseDown { pos, button: MouseButton::Right, clicks, mods }
      }
      Event::MouseUp { pos, button: MouseButton::Left, mods } if self.input.control => {
        self.input.control = false;
        Event::MouseUp { pos, button: MouseButton::Right, mods }
      }
      ev => ev,
    }
  }

  /// Routes a pointer event through the last frame's tree: hover, press, click, focus and
  /// scrolling. Returns whether anything a view can show changed.
  pub(crate) fn pointer(&mut self, ev: &Event, now: Duration) -> bool {
    match *ev {
      // A move with a button held is a drag, which the view follows, or one out of the window.
      Event::MouseMove { pos, .. } => {
        let out = self.drag_out(pos);
        self.hover_at(Some(pos), false) | self.input.press.is_some() | self.input.moves | out
      }
      Event::Magnify { pos, .. } | Event::DragOver { pos, .. } | Event::Drop { pos, .. } => {
        self.hover_at(Some(pos), false)
      }
      Event::MouseExit | Event::DragExit => self.hover_at(None, false),
      Event::MouseDown { pos, button, clicks, mods } => {
        let mut changed = self.hover_at(Some(pos), false);
        // A tip's element only shows its tip: the left press is the element's around it, its
        // own with none (which hides the tip). Other buttons keep the innermost, where a
        // context menu's owner is found up its parents.
        let tip = |id| self.last.find(id).is_some_and(|i| self.last.tips.binary_search(&i).is_ok());
        let left = button == MouseButton::Left;
        let hover = &self.input.hover;
        let top = hover.iter().copied().find(|&id| !(left && tip(id))).or(hover.first().copied());

        // Another button pressed meanwhile leaves the press to the first one's release.
        if self.input.press.is_none_or(|p| p.button == button) {
          self.input.presses += 1;
          let seq = self.input.presses;
          self.input.press = top.map(|id| Press { id, button, clicks, pos, mods, seq });
        }

        if button == MouseButton::Left {
          // The innermost focusable element under the pointer takes focus, unless it takes it
          // by Tab only; none clears it.
          let last = &self.last;
          let at = self.input.hover.iter().find_map(|&id| {
            last.get(id).filter(|n| n.style.focus != Focus::None).map(|n| (id, n.style.focus))
          });
          let focus = match at {
            Some((_, Focus::Tab | Focus::TabQuiet)) => self.input.focus,
            at => at.map(|(id, _)| id),
          };

          changed |= focus != self.input.focus;
          self.input.focus = focus;
        }

        changed | top.is_some()
      }
      Event::MouseUp { pos, button, .. } => {
        let changed = self.hover_at(Some(pos), false);
        let Some(p) = self.input.press.filter(|p| p.button == button) else { return changed };
        (self.input.press, self.input.ended) = (None, Some((p, pos)));
        if self.input.hover.contains(&p.id) {
          let (clicks, mods, seq) = (p.clicks, p.mods, p.seq);
          self.input.click = Some(Click { id: p.id, button, clicks, pos, mods, seq });
        }

        true
      }
      Event::Scroll { pos, delta, precise, phase, momentum, .. } => {
        let changed = self.hover_at(Some(pos), false);
        self.scroll_by(pos, delta, precise, phase, momentum, now) | changed
      }
      Event::Focus(key) => {
        let changed = self.input.blurred == key;
        self.input.blurred = !key;
        // A press ends with the window's focus: its release may go to another window.
        let dropped = !key && self.input.press.take().is_some();
        changed | dropped
      }
      _ => false,
    }
  }

  /// Hit tests `p` on the last tree, or on the one just laid out (`fresh`); returns whether
  /// the hover changed.
  pub(crate) fn hover_at(&mut self, p: Option<Point>, fresh: bool) -> bool {
    let t = if fresh { &self.tree } else { &self.last };
    let scratch = &mut self.input.scratch;
    match p {
      Some(p) => hit(t, p, scratch),
      None => scratch.clear(),
    }

    if *scratch == self.input.hover {
      return false;
    }

    std::mem::swap(&mut self.input.scratch, &mut self.input.hover);
    true
  }

  /// Scrolls the containers under `pos`, innermost first, each passing on what it can't take.
  /// A trackpad gesture stays with the containers it began over, through its momentum; a mouse
  /// wheel gets momentum of its own, run by [Self::tick].
  fn scroll_by(
    &mut self,
    pos: Point,
    delta: Point,
    precise: bool,
    phase: Phase,
    momentum: Phase,
    now: Duration,
  ) -> bool {
    let gesture = matches!(phase, Phase::Changed | Phase::Ended) || momentum != Phase::None;
    if !(precise && gesture) || self.input.latch.is_empty() {
      scroll_chain(&self.last, pos, &mut self.input.latch);
    }

    // What the offsets should move by: content moving down scrolls back.
    let mut want = [-delta.x, -delta.y];
    let mut changed = false;
    for &id in &self.input.latch {
      let Some(n) = self.last.get(id) else { continue };
      let max = max_scroll(n);

      // A mouse wheel over a horizontal strip scrolls it sideways.
      let sideways = !precise && n.style.scroll == Axes::HORIZONTAL && want[0] == 0.0;
      let src = if sideways { [1, 1] } else { [0, 1] };
      let s = self.store.raw::<ScrollState>(id);
      let (mut off, mut pend) = (s.offset, [s.pending.x, s.pending.y]);
      for ax in 0..2 {
        let w = want[src[ax]];
        if !n.style.scroll.at(ax) || w == 0.0 {
          continue;
        }

        // A trackpad takes over from the wheel's momentum, from where the content is.
        if precise {
          pend[ax] = 0.0;
        }

        // An offset set since the last layout ([Ui::scroll_to]) may be past the content.
        off[ax] = off[ax].clamp(0.0, max[ax]);
        let from = off[ax] + f64::from(pend[ax]);
        let used = ((from + f64::from(w)).clamp(0.0, max[ax]) - from) as f32;
        if used == 0.0 {
          continue;
        }

        match precise {
          true => off[ax] += f64::from(used),
          false => pend[ax] += used,
        }

        want[src[ax]] -= used;
        changed = true;
      }

      if !precise && pend != [s.pending.x, s.pending.y] {
        if s.pending == Point::default() {
          s.t = now;
        }

        if !self.input.moving.contains(&id) {
          self.input.moving.push(id);
        }
      }

      (s.offset, s.pending) = (off, Point::new(pend[0], pend[1]));
    }

    changed
  }

  /// Stops what scrolls now: the trackpad gesture's latch, so its next events go to what is
  /// under the pointer, and wheel momentum. A menu opening calls it, so the content under it
  /// stays put.
  pub(crate) fn halt_scrolling(&mut self) {
    self.input.latch.clear();
    for id in std::mem::take(&mut self.input.moving) {
      self.store.raw::<ScrollState>(id).pending = Point::default();
    }
  }

  /// Moves wheel momentum on to `now`.
  pub(crate) fn tick(&mut self, now: Duration) {
    let mut moving = std::mem::take(&mut self.input.moving);
    moving.retain(|&id| {
      let Some(n) = self.last.get(id) else {
        // Hidden (a retained tab): the momentum stops where the content is, not to run later.
        if let Some(s) = self.store.peek_mut::<ScrollState>(id) {
          s.pending = Point::default();
        }

        return false;
      };
      let max = max_scroll(n);
      let s = self.store.raw::<ScrollState>(id);
      let k = 1.0 - (-now.saturating_sub(s.t).as_secs_f32() / WHEEL_TAU).exp();
      s.t = now;
      let (mut off, mut pend) = (s.offset, [s.pending.x, s.pending.y]);
      for ax in 0..2 {
        // The last half point goes in one step.
        let step = if (pend[ax] * (1.0 - k)).abs() < 0.5 { pend[ax] } else { pend[ax] * k };
        let to = (off[ax] + f64::from(step)).clamp(0.0, max[ax]);
        pend[ax] = if to == off[ax] + f64::from(step) { pend[ax] - step } else { 0.0 };
        off[ax] = to;
      }

      (s.offset, s.pending) = (off, Point::new(pend[0], pend[1]));
      pend != [0.0; 2]
    });
    self.input.moving = moving;
  }

  /// A scroll container's offset, content and viewport, as of the last frame and the input
  /// since.
  pub fn scroll(&self, id: Id) -> Option<Scroll> {
    let ([x, y], viewport) = self.scroll_exact(id)?;
    let n = self.last.get(id)?;
    let content = Size::new(n.content[0] as f32, n.content[1] as f32);
    Some(Scroll { offset: Point::new(x as f32, y as f32), content, viewport })
  }

  /// A scroll container's offset in `f64` ([super::layout::Node::scroll]) and its viewport, as
  /// [UiState::scroll].
  pub(crate) fn scroll_exact(&self, id: Id) -> Option<([f64; 2], Rect)> {
    let n = self.last.get(id).filter(|n| scrolls(n))?;
    let off = self.store.peek::<ScrollState>(id).map_or(n.scroll, |s| s.offset);
    let max = max_scroll(n);
    Some(([off[0].clamp(0.0, max[0]), off[1].clamp(0.0, max[1])], n.rect))
  }

  /// Scrolls every scroll container around `id` the least that shows it, innermost first, by
  /// the last frame's rects, up to an overlay placed on the window, which their offsets don't
  /// move; an overlay on its parent skips that parent's, which doesn't move it either.
  pub(crate) fn reveal_in_scrolls(&mut self, id: Id) {
    let t = &self.last;
    let Some(mut i) = t.find(id) else { return };
    let mut r = t.nodes[i as usize].rect;
    while i != 0 && !t.nodes[i as usize].float.is_some_and(|f| f.space == CoordinateSpace::Global) {
      let float = t.nodes[i as usize].float.is_some();
      i = t.nodes[i as usize].parent;
      let n = &t.nodes[i as usize];
      if float || n.style.scroll.is_empty() {
        continue;
      }

      // In the container's content, then its offset after showing it.
      let (x, y) = (f64::from(r.x - n.rect.x), f64::from(r.y - n.rect.y));
      let c = [x + n.scroll[0], y + n.scroll[1], r.w.into(), r.h.into()];
      let off = reveal_offset(n.scroll, n.rect, c, [None; 2]);
      let s = self.store.raw::<ScrollState>(n.id);
      (s.offset, s.pending) = (off, Point::default());
      let d = [(off[0] - n.scroll[0]) as f32, (off[1] - n.scroll[1]) as f32];
      r = Rect::new(r.x - d[0], r.y - d[1], r.w, r.h);
    }
  }
}

impl UiState {
  /// Scrolls the scroll container `id` by `d` points from where it is, clamped to its content,
  /// stopping wheel momentum: assistive technology's scroll ([crate::a11y::Action::ScrollBy]).
  pub(crate) fn scroll_by_points(&mut self, id: Id, d: [f64; 2]) {
    let Some(((off, _), n)) = self.scroll_exact(id).zip(self.last.get(id)) else { return };
    let max = max_scroll(n);
    let s = self.store.raw::<ScrollState>(id);
    s.offset = [0, 1].map(|ax| (off[ax] + d[ax]).clamp(0.0, max[ax]));
    s.pending = Point::default();
  }
}

// MARK: Scrolling

impl Ui<'_> {
  /// A scroll container's offset, content and viewport as of the last frame and the input
  /// since: what a scrollbar draws.
  pub fn scroll(&self, id: Id) -> Option<Scroll> {
    self.st.scroll(id)
  }

  /// Scrolls `id` to `offset`, clamped by the layout; stops wheel momentum.
  pub fn scroll_to(&mut self, id: Id, offset: Point) {
    self.scroll_exact(id, [offset.x.into(), offset.y.into()]);
  }

  /// [Ui::scroll_to] in `f64`: content past `f32`'s whole numbers (a virtual list of a million
  /// rows) scrolls to the point.
  pub(crate) fn scroll_exact(&mut self, id: Id, offset: [f64; 2]) {
    let s = self.state::<ScrollState>(id);
    // Asked before the first layout, it opens there, not at its anchor.
    (s.offset, s.pending, s.laid, s.asked) = (offset, Point::default(), true, true);
  }

  /// Scrolls `id` to show `r` of its content ((0, 0) its top-left at offset 0) by the last frame's
  /// viewport, as SwiftUI's `ScrollViewProxy.scrollTo(_:anchor:)`: with no `anchor`, the least
  /// (a caret kept in view); with one, that point of `r` on the viewport's (`UnitPoint::TOP`: its
  /// top at the top, centred across), as far as the content lets it.
  pub fn reveal(&mut self, id: Id, r: Rect, anchor: Option<UnitPoint>) {
    let at = [anchor.map(|a| a.x), anchor.map(|a| a.y)];
    self.reveal_exact(id, [r.x.into(), r.y.into(), r.w.into(), r.h.into()], at);
  }

  /// [Ui::reveal] of x, y, width and height in `f64`, as [Ui::scroll_exact], anchored on each
  /// axis on its own: the anchor's fraction along it, `None` for the least scroll.
  pub(crate) fn reveal_exact(&mut self, id: Id, r: [f64; 4], anchor: [Option<f32>; 2]) {
    let Some((off, viewport)) = self.st.scroll_exact(id) else { return };
    self.scroll_exact(id, reveal_offset(off, viewport, r, anchor));
  }
}

/// The offset of a scroll container showing `viewport` at `off` that shows `r` (x, y, width and
/// height of its content): on an axis with no anchor, moving the least; with one, the anchor's
/// fraction of `r` on the viewport's, not before the content's start (the layout clamps its end).
fn reveal_offset(off: [f64; 2], viewport: Rect, r: [f64; 4], anchor: [Option<f32>; 2]) -> [f64; 2] {
  let fit = |ax: usize, view: f32| {
    let (off, lo, len, view) = (off[ax], r[ax], r[ax + 2], f64::from(view));
    match anchor[ax].map(f64::from) {
      Some(a) => (lo + a * (len - view)).max(0.0),
      None if lo < off => lo,
      None if lo + len > off + view => (lo + len - view).min(lo),
      None => off,
    }
  };
  [fit(0, viewport.w), fit(1, viewport.h)]
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::ui::layout::tests::Fake;
  use crate::ui::{Cursor, Float, FocusDirection, Style, Ui, UnitPoint, px};

  /// A frame of a 200 x 100 window built by `f`.
  fn frame(st: UiState, f: impl FnOnce(&mut Ui)) -> UiState {
    let mut ui = Ui::new(st, Size::new(200.0, 100.0), None, Duration::ZERO);
    f(&mut ui);
    ui.layout(&mut Fake, 1.0);
    ui.finish()
  }

  fn at(st: &UiState, x: f32, y: f32) -> Vec<Id> {
    let mut out = Vec::new();
    hit(&st.last, Point::new(x, y), &mut out);
    out
  }

  fn ev(st: &mut UiState, e: Event) -> bool {
    st.pointer(&e, Duration::ZERO)
  }

  fn down(x: f32, y: f32) -> Event {
    Event::MouseDown {
      pos: Point::new(x, y),
      button: MouseButton::Left,
      clicks: 1,
      mods: Modifiers::empty(),
    }
  }

  fn up(x: f32, y: f32) -> Event {
    Event::MouseUp { pos: Point::new(x, y), button: MouseButton::Left, mods: Modifiers::empty() }
  }

  fn wheel(x: f32, y: f32, dx: f32, dy: f32, precise: bool, phase: Phase) -> Event {
    let (pos, delta) = (Point::new(x, y), Point::new(dx, dy));
    Event::Scroll { pos, delta, precise, phase, momentum: Phase::None, mods: Modifiers::empty() }
  }

  #[test]
  fn autofocus_takes_focus_when_an_element_first_shows() {
    let field = Style::new().w(px(50.0)).h(px(20.0)).focusable();
    let (a, b) = (Id::of("a"), Id::of("b"));
    let st = frame(UiState::default(), |ui| _ = ui.id("a").autofocus().el(field));
    assert_eq!(st.focus(), Some(a));

    // Built again it doesn't take focus back; a new one does, and the view sees it at once.
    let mut st = frame(st, |ui| _ = ui.id("a").autofocus().el(field));
    st.set_focus(None);
    let mut seen = false;
    let st = frame(st, |ui| {
      ui.id("a").autofocus().el(field);
      ui.autofocus().take_autofocus(b);
      seen = ui.focused(b);
      ui.with_id(b).el(field);
    });
    assert_eq!((st.focus(), seen), (Some(b), true));

    // The flag goes with the element after it, not further.
    let st = frame(UiState::default(), |ui| {
      ui.autofocus().el(Style::new());
      ui.id("a").el(field);
    });
    assert_eq!(st.focus(), None);

    // A disabled widget doesn't take it, named before its behaviour as a button is, or given
    // its id: the focus stays where it was.
    let mut st = frame(UiState::default(), |ui| _ = ui.id("a").el(field));
    st.set_focus(Some(a));
    let st = frame(st, |ui| {
      ui.id("a").el(field);
      let id = ui.autofocus().disabled(true).id("b").take_id();
      let off = ui.button_behavior(id);
      ui.control(&off).el(field);
    });
    assert_eq!(st.focus(), Some(a));

    let st = frame(st, |ui| {
      ui.id("a").el(field);
      let off = ui.disabled(true).autofocus().button_behavior(Id::of("c"));
      ui.control(&off).el(field);
    });
    assert_eq!(st.focus(), Some(a));
  }

  #[test]
  fn losing_the_window_focus_ends_a_press() {
    let b = Id::of("b");
    let mut st =
      frame(UiState::default(), |ui| _ = ui.id("b").el(Style::new().w(px(50.0)).h(px(20.0))));
    ev(&mut st, down(10.0, 10.0));
    assert!(st.held(b));
    assert!(ev(&mut st, Event::Focus(false)));
    assert!(!st.held(b));
    // Back, a release that comes after is no click.
    ev(&mut st, Event::Focus(true));
    ev(&mut st, up(10.0, 10.0));
    assert!(st.input.click.is_none());
  }

  /// A container that takes no pointer input, though its style asks for it, is not among a
  /// hovered child's interactive ancestors.
  #[test]
  fn no_hit_testing_leaves_a_container_out_of_hover() {
    let box_ = |w: f32, h: f32| Style::new().w(px(w)).h(px(h));
    let st = frame(UiState::default(), |ui| {
      ui.id("panel").row(box_(100.0, 50.0), |ui| {
        ui.id("box").allows_hit_testing(false).row(box_(60.0, 50.0).hit(), |ui| {
          ui.id("child").el(box_(60.0, 50.0));
        });
      });
    });
    assert_eq!(at(&st, 10.0, 10.0), [Id::of("child"), Id::of("panel")]);
  }

  #[test]
  fn hit_respects_order_clips_and_opt_in() {
    let box_ = |w: f32, h: f32| Style::new().w(px(w)).h(px(h));
    let st = frame(UiState::default(), |ui| {
      ui.id("panel").row(box_(100.0, 50.0).clip(), |ui| {
        ui.id("a").el(box_(60.0, 50.0));
        // Overflows the panel's clip; decoration on top of `a` doesn't take the pointer.
        ui.id("b").row(box_(60.0, 50.0), |ui| ui.el(box_(60.0, 50.0).bg([1.0; 4])));
        ui.float(Float::parent().offset(10.0, 10.0)).el(box_(20.0, 20.0).bg([1.0; 4]));
      });
      // An overlay with a hit area, over `a`.
      ui.id("pop").float(Float::window().offset(40.0, 0.0)).el(box_(10.0, 10.0));
    });

    let (panel, a, b, pop) = (Id::of("panel"), Id::of("a"), Id::of("b"), Id::of("pop"));
    assert_eq!(at(&st, 15.0, 15.0), [a, panel]);
    assert_eq!(at(&st, 70.0, 5.0), [b, panel]);
    // `b` reaches 120, the panel clips it at 100.
    assert_eq!(at(&st, 110.0, 5.0), []);
    assert_eq!(at(&st, 45.0, 5.0), [pop]);
    assert_eq!(at(&st, 45.0, 15.0), [a, panel]);
  }

  #[test]
  fn nothing_hits_outside_the_window() {
    // A button and an overlay running past the 200-wide window's right edge.
    let mut st = frame(UiState::default(), |ui| {
      ui.id("b").el(Style::new().w(px(300.0)).h(px(20.0)));
      ui.id("pop")
        .float(Float::window().offset(190.0, 50.0))
        .el(Style::new().w(px(50.0)).h(px(20.0)));
    });
    assert_eq!(st.last.rect(Id::of("b")).unwrap().w, 300.0);
    assert_eq!(
      (at(&st, 195.0, 5.0), at(&st, 195.0, 55.0)),
      (vec![Id::of("b")], vec![Id::of("pop")])
    );
    assert_eq!((at(&st, 220.0, 5.0), at(&st, 220.0, 55.0)), (vec![], vec![]));
    // Pressed inside, released outside (a captured release): no click.
    ev(&mut st, down(195.0, 5.0));
    ev(&mut st, up(220.0, 5.0));
    assert_eq!(st.input.click, None);
  }

  #[test]
  fn press_click_and_focus() {
    let mut st = frame(UiState::default(), |ui| {
      ui.id("row").row(Style::new().w(px(100.0)).h(px(40.0)).focusable(), |ui| {
        ui.id("btn").el(Style::new().w(px(20.0)).h(px(20.0)));
      });
    });
    let (row, btn) = (Id::of("row"), Id::of("btn"));
    assert!(ev(&mut st, Event::MouseMove { pos: Point::new(5.0, 5.0), mods: Modifiers::empty() }));
    assert_eq!(st.input.hover, [btn, row]);
    assert!(ev(&mut st, down(5.0, 5.0)));
    assert!(st.pressed(btn) && !st.pressed(row));
    // The button is focused through its focusable row.
    assert_eq!(st.input.focus, Some(row));

    // Released elsewhere: no click; on it: one, to the innermost.
    ev(&mut st, up(50.0, 5.0));
    assert_eq!(st.input.click, None);
    ev(&mut st, down(5.0, 5.0));
    ev(&mut st, Event::MouseMove { pos: Point::new(50.0, 5.0), mods: Modifiers::empty() });
    assert!(st.held(btn) && !st.pressed(btn));
    ev(&mut st, up(6.0, 6.0));
    assert_eq!(st.input.click.map(|c| (c.id, c.pos)), Some((btn, Point::new(6.0, 6.0))));

    // Outside: hover clears, focus goes.
    ev(&mut st, down(150.0, 80.0));
    assert_eq!((st.input.hover.len(), st.input.focus), (0, None));
  }

  /// Another button pressed and let go while the left one is held leaves its press: the left
  /// one's release still clicks.
  #[test]
  fn a_second_button_keeps_the_first_press() {
    let mut st = frame(UiState::default(), |ui| {
      ui.id("btn").el(Style::new().w(px(20.0)).h(px(20.0)));
    });
    let (pos, mods) = (Point::new(5.0, 5.0), Modifiers::empty());
    ev(&mut st, down(5.0, 5.0));
    ev(&mut st, Event::MouseDown { pos, button: MouseButton::Right, clicks: 1, mods });
    ev(&mut st, Event::MouseUp { pos, button: MouseButton::Right, mods });
    assert!(st.pressed(Id::of("btn")), "still held");
    ev(&mut st, up(5.0, 5.0));
    assert_eq!(st.input.click.map(|c| (c.id, c.button)), Some((Id::of("btn"), MouseButton::Left)));
  }

  #[test]
  fn tab_focusable_keeps_focus_on_click() {
    let mut st = frame(UiState::default(), |ui| {
      ui.id("field").el(Style::new().w(px(50.0)).h(px(20.0)).focusable());
      ui.id("btn").el(Style::new().w(px(50.0)).h(px(20.0)).tab_focusable());
    });
    let (field, btn) = (Id::of("field"), Id::of("btn"));
    ev(&mut st, down(5.0, 5.0));
    assert_eq!(st.focus(), Some(field));
    // A click on the button leaves the field focused; Tab reaches the button.
    ev(&mut st, down(5.0, 25.0));
    assert_eq!(st.focus(), Some(field));
    st.focus_next(FocusDirection::Next);
    assert_eq!(st.focus(), Some(btn));
  }

  /// `focusable(false)` takes the focus a style asks for away, `focusable(true)` gives Tab's to
  /// a plain element; each the next element's only.
  #[test]
  fn focusable_overrides_the_style() {
    let sq = Style::new().w(px(20.0)).h(px(20.0));
    let mut st = frame(UiState::default(), |ui| {
      ui.id("asks").focusable(false).el(sq.focusable());
      ui.id("plain").focusable(true).el(sq);
      ui.id("after").el(sq);
    });
    let plain = Id::of("plain");

    // A click on the one that asked takes no focus, nor on the plain one: Tab's only.
    ev(&mut st, down(5.0, 5.0));
    ev(&mut st, down(25.0, 5.0));
    assert_eq!(st.focus(), None);

    st.focus_next(FocusDirection::Next);
    assert_eq!(st.focus(), Some(plain));
    st.focus_next(FocusDirection::Next);
    assert_eq!(st.focus(), Some(plain), "the only one in Tab order");
  }

  /// A plain element made not focusable while it has the focus gives it up.
  #[test]
  fn focusable_false_takes_the_focus_away() {
    let sq = Style::new().w(px(20.0)).h(px(20.0)).focusable();
    let mut st = frame(UiState::default(), |ui| _ = ui.id("a").el(sq));
    st.set_focus(Some(Id::of("a")));
    let st = frame(st, |ui| _ = ui.id("a").el(sq));
    assert_eq!(st.focus(), Some(Id::of("a")));

    let st = frame(st, |ui| _ = ui.id("a").focusable(false).el(sq));
    assert_eq!(st.focus(), None);
  }

  /// `pointer_style` sets the pointer over the next element over its style's, and makes a plain
  /// one take the pointer to show it.
  #[test]
  fn pointer_style_overrides_the_style() {
    let sq = Style::new().w(px(20.0)).h(px(20.0));
    let mut st = frame(UiState::default(), |ui| {
      ui.row(Style::new().cursor(Cursor::Text), |ui| {
        ui.pointer_style(Cursor::Pointer).el(sq);
        ui.pointer_style(Cursor::Inherit).el(sq.cursor(Cursor::Crosshair));
        ui.el(sq.cursor(Cursor::Grab));
      });
    });
    let mut over = |x: f32| {
      ev(&mut st, Event::MouseMove { pos: Point::new(x, 5.0), mods: Modifiers::empty() });
      st.cursor()
    };
    assert_eq!(over(5.0), Cursor::Pointer);
    assert_eq!(over(25.0), Cursor::Text, "the parent's");
    assert_eq!(over(45.0), Cursor::Grab, "the next element's only");
  }

  /// An area with the pointer hidden hides it over what inherits, and an element inside it that
  /// sets a shape shows that, as CSS's `cursor: none` does.
  #[test]
  fn a_hidden_pointer_is_inherited_and_overridden() {
    let sq = Style::new().w(px(20.0)).h(px(20.0));
    let mut st = frame(UiState::default(), |ui| {
      ui.pointer_style(Cursor::Hidden).row(Style::new(), |ui| {
        ui.id("plain").el(sq);
        ui.pointer_style(Cursor::Pointer).el(sq);
      });
    });
    let mut over = |x: f32| {
      ev(&mut st, Event::MouseMove { pos: Point::new(x, 5.0), mods: Modifiers::empty() });
      st.cursor()
    };
    assert_eq!(over(5.0), Cursor::Hidden);
    assert_eq!(over(25.0), Cursor::Pointer);
    assert_eq!(over(60.0), Cursor::Arrow, "outside");
  }

  #[test]
  fn clipped_overlay_takes_the_pointer_only_inside_the_clips() {
    let st = frame(UiState::default(), |ui| {
      ui.row(Style::new().w(px(50.0)).h(px(50.0)).clip(), |ui| {
        ui.el(Style::new().w(px(100.0)).h(px(100.0)));
        let at = Float::parent().offset(30.0, 0.0);
        ui.id("clipped").float(at.clip()).el(Style::new().w(px(40.0)).h(px(10.0)));
        ui.id("free").float(at.offset(30.0, 20.0)).el(Style::new().w(px(40.0)).h(px(10.0)));
      });
    });
    assert_eq!(at(&st, 40.0, 5.0), [Id::of("clipped")]);
    assert_eq!(at(&st, 60.0, 5.0), []);
    assert_eq!(at(&st, 60.0, 25.0), [Id::of("free")]);
    assert_eq!(st.last.float_clip(st.last.find(Id::of("clipped")).unwrap()).unwrap().w, 50.0);
  }

  /// A bar floating over a scrolled column takes clicks and lets the wheel through, from its
  /// button too, to the column under it.
  #[test]
  fn the_wheel_goes_through_a_bar_over_a_list() {
    let build = |st: UiState| {
      frame(st, |ui| {
        ui.col(Style::new().w(px(100.0)).h(px(100.0)), |ui| {
          ui.id("list").col(Style::new().grow().scroll(Axes::VERTICAL), |ui| {
            for i in 0..10 {
              ui.id(("row", i)).el(Style::new().w(px(100.0)).h(px(30.0)));
            }
          });

          let at = Float::parent().attach(UnitPoint::BOTTOM).anchor(UnitPoint::BOTTOM);
          let bar = Style::new().w(px(80.0)).h(px(20.0)).wheel_through();
          ui.id("bar").float(at).row(bar, |ui| {
            ui.id("button").el(Style::new().w(px(20.0)).h(px(20.0)));
          });
        });
      })
    };
    let mut st = build(UiState::default());
    assert_eq!(at(&st, 50.0, 90.0), [Id::of("bar")], "clicks stop at it");
    assert_eq!(at(&st, 20.0, 90.0), [Id::of("button"), Id::of("bar")]);
    for x in [50.0, 20.0] {
      ev(&mut st, wheel(x, 90.0, 0.0, -10.0, true, Phase::None));
      st = build(st);
    }

    assert_eq!(offset(&st, "list"), 20.0, "the list under it scrolled");
  }

  /// A 100-high column scrolling 10 rows of 30 (300 content), with an inner 50-high one
  /// scrolling 4 rows of 25 (100 content) at its top.
  fn nested(st: UiState) -> UiState {
    frame(st, |ui| {
      ui.id("outer").col(Style::new().w(px(100.0)).h(px(100.0)).scroll(Axes::VERTICAL), |ui| {
        ui.id("inner").col(Style::new().w(px(100.0)).h(px(50.0)).scroll(Axes::VERTICAL), |ui| {
          for _ in 0..4 {
            ui.el(Style::new().w(px(100.0)).h(px(25.0)));
          }
        });
        for _ in 0..8 {
          ui.el(Style::new().w(px(100.0)).h(px(30.0)));
        }
      });
    })
  }

  fn offset(st: &UiState, name: &str) -> f32 {
    st.scroll(Id::of(name)).unwrap().offset.y
  }

  #[test]
  fn scroll_chains_inner_then_outer() {
    let mut st = nested(UiState::default());
    let outer = st.scroll(Id::of("outer")).unwrap();
    assert_eq!((outer.content, outer.max()), (Size::new(100.0, 290.0), Point::new(0.0, 190.0)));
    // Children keep their size along the scroll axis: no shrinking to fit.
    assert_eq!(st.last.rect(Id::of("inner")).unwrap().h, 50.0);

    // Over the inner column: it takes all 40 (its max is 50).
    assert!(ev(&mut st, wheel(10.0, 10.0, 0.0, -40.0, true, Phase::None)));
    assert_eq!((offset(&st, "inner"), offset(&st, "outer")), (40.0, 0.0));
    // 10 more to its limit, 30 to the outer.
    ev(&mut st, wheel(10.0, 10.0, 0.0, -40.0, true, Phase::None));
    assert_eq!((offset(&st, "inner"), offset(&st, "outer")), (50.0, 30.0));
    // The layout applies the offsets: the inner column moved up 30.
    let st2 = nested(std::mem::take(&mut st));
    assert_eq!(st2.last.rect(Id::of("inner")).unwrap().y, -30.0);
    st = st2;

    // Past the end: clamped, and at the limit nothing changes; then back to the top.
    ev(&mut st, wheel(10.0, 60.0, 0.0, -1000.0, true, Phase::None));
    assert_eq!(offset(&st, "outer"), 190.0);
    assert!(!ev(&mut st, wheel(10.0, 60.0, 0.0, -10.0, true, Phase::None)));
    st = nested(st);
    ev(&mut st, wheel(10.0, 60.0, 0.0, 1000.0, true, Phase::None));
    assert_eq!(offset(&st, "outer"), 0.0);
  }

  /// An offset the view set past the content since the last layout starts from the end: a
  /// scroll back moves the inner container, nothing reaches the outer one.
  #[test]
  fn a_scroll_after_an_offset_past_the_end_starts_from_it() {
    let mut st = nested(UiState::default());
    st.store.raw::<ScrollState>(Id::of("inner")).offset[1] = 500.0;
    ev(&mut st, wheel(10.0, 10.0, 0.0, 5.0, true, Phase::None));
    assert_eq!((offset(&st, "inner"), offset(&st, "outer")), (45.0, 0.0));
  }

  #[test]
  fn trackpad_gesture_stays_latched() {
    let mut st = nested(UiState::default());
    // Begins over the inner column: the whole gesture goes there first, even once the pointer
    // is over the outer one.
    ev(&mut st, wheel(10.0, 10.0, 0.0, 0.0, true, Phase::Began));
    ev(&mut st, wheel(10.0, 80.0, 0.0, -20.0, true, Phase::Changed));
    assert_eq!((offset(&st, "inner"), offset(&st, "outer")), (20.0, 0.0));
    // A new gesture over the outer one.
    ev(&mut st, wheel(10.0, 80.0, 0.0, 0.0, true, Phase::Began));
    ev(&mut st, wheel(10.0, 80.0, 0.0, -20.0, true, Phase::Changed));
    assert_eq!((offset(&st, "inner"), offset(&st, "outer")), (20.0, 20.0));
  }

  #[test]
  fn a_trackpad_takes_over_from_wheel_momentum() {
    let mut st = nested(UiState::default());
    let outer = Id::of("outer");
    // Below the inner column: 10 by trackpad, then 50 by the wheel, still to run.
    ev(&mut st, wheel(10.0, 80.0, 0.0, -10.0, true, Phase::None));
    ev(&mut st, wheel(10.0, 80.0, 0.0, -50.0, false, Phase::None));
    // Back 20 by trackpad: from where the content is, down to the top, the wheel's rest gone.
    ev(&mut st, wheel(10.0, 80.0, 0.0, 20.0, true, Phase::None));
    let s = st.store.peek::<ScrollState>(outer).unwrap();
    assert_eq!((s.offset[1], s.pending.y), (0.0, 0.0));
    st.tick(Duration::from_secs(1));
    assert_eq!(offset(&st, "outer"), 0.0);
  }

  #[test]
  fn a_grid_scrolls() {
    let grid = |st| {
      frame(st, |ui| {
        ui.id("g").grid(2, Style::new().w(px(100.0)).h(px(50.0)).scroll(Axes::VERTICAL), |ui| {
          for k in 0..6 {
            ui.id(("c", k)).el(Style::new().w(px(50.0)).h(px(20.0)));
          }
        });
      })
    };
    // Three rows of 20 in 50: 10 to scroll, past it clamped.
    let mut st = grid(UiState::default());
    assert!(ev(&mut st, wheel(10.0, 10.0, 0.0, -30.0, true, Phase::None)));
    let st = grid(st);
    assert_eq!(offset(&st, "g"), 10.0);
    assert_eq!(st.last.rect(Id::of(("c", 0))).unwrap().y, -10.0);
    assert_eq!(st.last.rect(Id::of(("c", 5))).unwrap().y, 30.0);
  }

  #[test]
  fn a_grid_scrolls_sideways() {
    let grid = |st| {
      frame(st, |ui| {
        ui.id("g").grid(1, Style::new().w(px(100.0)).h(px(50.0)).scroll(Axes::HORIZONTAL), |ui| {
          ui.id("wide").el(Style::new().w(px(300.0)).h(px(20.0)));
        });
      })
    };
    let mut st = grid(UiState::default());
    let g = st.scroll(Id::of("g")).unwrap();
    assert_eq!((g.content.w, g.max().x), (300.0, 200.0));

    // A wheel moves it, and the layout applies it; past the end clamped.
    ev(&mut st, wheel(10.0, 10.0, -50.0, 0.0, true, Phase::None));
    st = grid(st);
    assert_eq!(st.scroll(Id::of("g")).unwrap().offset.x, 50.0);
    assert_eq!(st.last.rect(Id::of("wide")).unwrap().x, -50.0);
    st = frame(st, |ui| ui.scroll_to(Id::of("g"), Point::new(500.0, 0.0)));
    st = grid(grid(st));
    assert_eq!(st.scroll(Id::of("g")).unwrap().offset.x, 200.0);
    assert_eq!(st.last.rect(Id::of("wide")).unwrap().x, -200.0);
  }

  #[test]
  fn an_emptied_list_scrolls_back_to_the_top() {
    let list = |n: usize| {
      move |st| {
        frame(st, |ui| {
          ui.id("list").col(Style::new().w(px(50.0)).h(px(50.0)).scroll(Axes::VERTICAL), |ui| {
            for _ in 0..n {
              ui.el(Style::new().w(px(50.0)).h(px(30.0)));
            }
          });
        })
      }
    };

    let mut st = list(10)(UiState::default());
    ev(&mut st, wheel(10.0, 10.0, 0.0, -150.0, true, Phase::None));
    st = list(10)(st);
    assert_eq!(offset(&st, "list"), 150.0);
    st = list(0)(st);
    assert_eq!(offset(&st, "list"), 0.0);
    st = list(10)(st);
    assert_eq!(offset(&st, "list"), 0.0);
  }

  #[test]
  fn wheel_momentum_stops_at_the_end_of_shrunk_content() {
    let rows = |n: usize| {
      move |st| {
        frame(st, |ui| {
          ui.id("outer").col(Style::new().w(px(100.0)).h(px(100.0)).scroll(Axes::VERTICAL), |ui| {
            ui.id("inner").col(
              Style::new().w(px(100.0)).h(px(50.0)).scroll(Axes::VERTICAL),
              |ui| {
                for _ in 0..n {
                  ui.el(Style::new().w(px(100.0)).h(px(25.0)));
                }
              },
            );
            ui.el(Style::new().w(px(100.0)).h(px(300.0)));
          });
        })
      }
    };

    // The inner column at 10 with 40 of the wheel to run, then its end moves from 50 to 25.
    let mut st = rows(4)(UiState::default());
    ev(&mut st, wheel(10.0, 10.0, 0.0, -10.0, true, Phase::None));
    ev(&mut st, wheel(10.0, 10.0, 0.0, -40.0, false, Phase::None));
    st = rows(3)(st);
    // 5 more: the inner one has none to take, the outer one gets the 5 alone.
    ev(&mut st, wheel(10.0, 10.0, 0.0, -5.0, false, Phase::None));
    st.tick(Duration::from_secs(1));
    assert_eq!((offset(&st, "inner"), offset(&st, "outer")), (25.0, 5.0));
  }

  #[test]
  fn wheel_momentum_runs_on_ticks() {
    let mut st = nested(UiState::default());
    ev(&mut st, wheel(10.0, 80.0, 0.0, -36.0, false, Phase::None));
    assert_eq!(offset(&st, "outer"), 0.0);
    assert_eq!(st.input.moving, [Id::of("outer")]);
    let mut last = 0.0;
    for k in 1..=60 {
      st.tick(Duration::from_millis(k * 8));
      let y = offset(&st, "outer");
      assert!(y >= last, "{y} < {last}");
      last = y;
    }

    assert!((last - 36.0).abs() < 1e-3 && st.input.moving.is_empty(), "{last}");
    // A horizontal strip scrolls sideways under a wheel.
    let mut st = frame(UiState::default(), |ui| {
      ui.id("strip").row(Style::new().w(px(100.0)).h(px(20.0)).scroll(Axes::HORIZONTAL), |ui| {
        ui.el(Style::new().w(px(300.0)).h(px(20.0)));
      });
    });
    ev(&mut st, wheel(10.0, 10.0, 0.0, -50.0, false, Phase::None));
    st.tick(Duration::from_secs(1));
    assert_eq!(st.scroll(Id::of("strip")).unwrap().offset.x, 50.0);
  }

  #[test]
  fn hidden_tab_keeps_its_scroll_offset_while_retained() {
    let tab = |show: bool, keep: bool| {
      move |ui: &mut Ui| {
        if keep {
          ui.retain(Id::of("tab"));
        }

        if show {
          ui.id("tab").col(Style::new(), |ui| {
            ui.id("list").col(Style::new().w(px(50.0)).h(px(50.0)).scroll(Axes::VERTICAL), |ui| {
              ui.el(Style::new().w(px(50.0)).h(px(500.0)));
            });
          });
        }
      }
    };
    let mut st = frame(UiState::default(), tab(true, false));
    ev(&mut st, wheel(10.0, 10.0, 0.0, -70.0, true, Phase::None));

    // Hidden two frames but retained: the offset is there when it shows again.
    st = frame(st, tab(false, true));
    st = frame(st, tab(false, true));
    st = frame(st, tab(true, false));
    assert_eq!(offset(&st, "list"), 70.0);
    // Hidden without retaining: gone.
    st = frame(st, tab(false, false));
    st = frame(st, tab(true, false));
    assert_eq!(offset(&st, "list"), 0.0);

    // Hidden while the wheel's momentum runs: it stops where it is, and a later scroll up
    // doesn't take the rest of it.
    ev(&mut st, wheel(10.0, 10.0, 0.0, -100.0, false, Phase::None));
    st.tick(Duration::from_millis(16));
    let at = offset(&st, "list");
    assert!(at > 0.0 && at < 100.0, "{at}");
    st = frame(st, tab(false, true));
    st.tick(Duration::from_secs(1));
    st = frame(st, tab(true, false));
    assert_eq!(offset(&st, "list"), at);
    ev(&mut st, wheel(10.0, 10.0, 0.0, 10.0, false, Phase::None));
    st.tick(Duration::from_secs(2));
    assert_eq!(offset(&st, "list"), (at - 10.0).max(0.0));
  }

  #[test]
  fn tab_focus_reveals_the_focused_element() {
    let list = |ui: &mut Ui| {
      ui.id("list").col(Style::new().w(px(50.0)).h(px(100.0)).scroll(Axes::VERTICAL), |ui| {
        for i in 0..10 {
          ui.id(("item", i)).el(Style::new().w(px(50.0)).h(px(30.0)).focusable());
        }
      });
    };
    let mut st = frame(UiState::default(), list);
    for _ in 0..5 {
      st.focus_next(FocusDirection::Next);
    }
    // The fifth item, 120..150, shows at the bottom of the 100 high list.
    assert_eq!(st.focus(), Some(Id::of(("item", 4))));
    st = frame(st, list);
    assert_eq!(offset(&st, "list"), 50.0);

    st.focus_next(FocusDirection::Previous);
    st.focus_next(FocusDirection::Previous);
    st.focus_next(FocusDirection::Previous);
    st = frame(st, list);
    assert_eq!(offset(&st, "list"), 30.0);
  }

  #[test]
  fn tab_focus_in_a_window_overlay_leaves_the_scroll_under_it() {
    // A popup on the window, built in a 50-high list, scrolling two items in one's height.
    let list = |ui: &mut Ui| {
      ui.id("list").col(Style::new().w(px(50.0)).h(px(50.0)).scroll(Axes::VERTICAL), |ui| {
        ui.el(Style::new().w(px(50.0)).h(px(1000.0)));
        let pop = Style::new().w(px(50.0)).h(px(20.0)).scroll(Axes::VERTICAL);
        ui.id("pop").float(Float::window().offset(100.0, 70.0)).col(pop, |ui| {
          for i in 0..2 {
            ui.id(("item", i)).el(Style::new().w(px(50.0)).h(px(20.0)).focusable());
          }
        });
      });
    };

    let mut st = frame(UiState::default(), list);
    st.focus_next(FocusDirection::Next);
    st.focus_next(FocusDirection::Next);
    st = frame(st, list);
    assert_eq!(st.focus(), Some(Id::of(("item", 1))));
    assert_eq!((offset(&st, "list"), offset(&st, "pop")), (0.0, 20.0));
  }

  #[test]
  fn tab_focus_in_a_popup_leaves_its_anchor_scroll() {
    // A popup below a 100-high scrolling panel, in a 50-high scroll: the panel's offset can't
    // move it, the outer one shows it.
    let view = |ui: &mut Ui| {
      ui.id("outer").col(Style::new().w(px(50.0)).h(px(50.0)).scroll(Axes::VERTICAL), |ui| {
        ui.id("panel").col(Style::new().w(px(50.0)).h(px(100.0)).scroll(Axes::VERTICAL), |ui| {
          ui.el(Style::new().w(px(50.0)).h(px(1000.0)));
          let pop = Style::new().w(px(50.0)).h(px(20.0));
          ui.id("pop").float(Float::parent().attach(UnitPoint::BOTTOM_LEADING)).col(pop, |ui| {
            ui.id("item").el(Style::new().w(px(50.0)).h(px(20.0)).focusable());
          });
        });
        ui.el(Style::new().w(px(50.0)).h(px(100.0)));
      });
    };

    let mut st = frame(UiState::default(), view);
    st.focus_next(FocusDirection::Next);
    st = frame(st, view);
    assert_eq!(st.focus(), Some(Id::of("item")));
    assert_eq!((offset(&st, "panel"), offset(&st, "outer")), (0.0, 70.0));
  }

  #[test]
  fn reveal_scrolls_the_least() {
    let list = |ui: &mut Ui| {
      ui.id("list").col(Style::new().w(px(50.0)).h(px(100.0)).scroll(Axes::VERTICAL), |ui| {
        ui.el(Style::new().w(px(50.0)).h(px(1000.0)));
      });
    };
    let id = Id::of("list");
    let mut st = frame(UiState::default(), list);
    for (r, want) in [((300.0, 20.0), 220.0), ((250.0, 20.0), 220.0), ((100.0, 20.0), 100.0)] {
      st = frame(st, |ui| {
        ui.reveal(id, Rect::new(0.0, r.0, 10.0, r.1), None);
        list(ui);
      });
      assert_eq!(offset(&st, "list"), want, "{r:?}");
    }
  }

  /// Anchored, the anchor's point of the rect goes on the viewport's, as far as the content
  /// goes: across too, where the area scrolls both ways.
  #[test]
  fn reveal_puts_the_anchor_on_the_viewports() {
    let area = |ui: &mut Ui| {
      let s = Style::new().w(px(100.0)).h(px(100.0)).scroll(Axes::ALL);
      ui.id("area").col(s, |ui| _ = ui.el(Style::new().w(px(1000.0)).h(px(1000.0))));
    };
    let id = Id::of("area");
    let mut st = frame(UiState::default(), area);
    let cases = [
      (UnitPoint::TOP, (300.0, 20.0), [260.0, 300.0]),
      (UnitPoint::CENTER, (300.0, 20.0), [260.0, 260.0]),
      (UnitPoint::BOTTOM_TRAILING, (300.0, 20.0), [220.0, 220.0]),
      (UnitPoint::TOP_LEADING, (990.0, 10.0), [900.0, 900.0]),
      (UnitPoint::BOTTOM, (10.0, 10.0), [0.0, 0.0]),
    ];
    for (anchor, (y, h), want) in cases {
      st = frame(st, |ui| {
        ui.reveal(id, Rect::new(y, y, h, h), Some(anchor));
        area(ui);
      });
      let off = st.scroll(id).unwrap().offset;
      assert_eq!([off.x, off.y], want, "{anchor:?} at {y}");
    }
  }
}
