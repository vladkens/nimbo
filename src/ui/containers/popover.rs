// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A popover, SwiftUI's `.popover(isPresented:)` and AppKit's `NSPopover` ([Ui::popover]): the
//! theme's popup box with an arrow at the element it was opened from, over the window, its
//! content the app's (a field to name something, a few controls); and that box with its arrow in
//! the flow ([Ui::callout]): a window at a tray icon pointing at it.

use crate::NamedKey;
use crate::keys::{Binding, Command, Key, Shortcut};
use crate::scene::{Color, Frame, Point, Rect};
use crate::ui::widgets::OnPopup;
use crate::ui::{Float, Id, InnerResponse, Role, Shadow, Style, Theme, Ui, UnitPoint, pct, px};

/// Paint order among overlays: over the content, under menus (a pop-up in it opens over it).
const POPOVER_Z: i32 = 900;
/// The least distance from the window's edges.
const EDGE: f32 = 6.0;
/// The arrow's height, to its tip's round end.
const ARROW: f32 = 9.0;
/// Half the arrow's base, where its straight sides would meet the box's edge.
const BASE: f32 = 10.0;
/// The radius of the concave curves joining the arrow's sides to the box's edge.
const FILLET: f32 = 3.0;
/// A popover's corners: rounder than a menu's ([Theme::popup](crate::ui::Theme::popup)), as
/// NSPopover's on macOS 26.
const RADIUS: f32 = 16.0;
/// Escape cancels from anything in the box that doesn't use it itself (a button).
const KEYS: &[Binding] =
  &[Binding::new(Shortcut::new(Key::Named(NamedKey::Escape)), Command::Cancel)];
/// The radius of the arrow's tip.
const TIP: f32 = 2.0;

/// A popover between frames: shown last frame, the focus before it opened.
#[derive(Default)]
struct Open {
  open: bool,
  prev: Option<Id>,
}

impl Ui<'_> {
  /// `content` in the theme's popup box with an arrow at the element `anchor` (built before) while
  /// `presented`: under it, or above where only that fits, moved into the window. Tab and
  /// Shift-Tab stay among its controls. A click outside or Escape closes it (`presented` false),
  /// as the app may; focus then goes back where it was. The box is `anchor.key("popover")`;
  /// `content`'s result while it shows.
  pub fn popover<R>(
    &mut self,
    anchor: Id,
    presented: &mut bool,
    content: impl FnOnce(&mut Self) -> R,
  ) -> Option<R> {
    let card = anchor.key("popover");
    let mut st = std::mem::take(self.state::<Open>(card));
    if !*presented {
      if st.open {
        self.focus(st.prev);
      }

      return None;
    }

    // The box takes the focus, for Escape, unless a field in it takes it.
    if !st.open {
      st = Open { open: true, prev: self.focus_id() };
      self.focus(Some(card));
    }

    // Escape on the box, or cancelled in a field in it (the field passes it on).
    let mut close = !self.window_focused();
    match self.key_down(card) {
      Some(k) if k.key == Key::Named(NamedKey::Escape) && k.mods.is_empty() => close = true,
      Some(_) => self.pass(card),
      None => {}
    }

    match self.command(card) {
      Some(Command::Cancel) => close = true,
      Some(_) => self.pass(card),
      None => {}
    }

    // Under it, the whole window takes the click that closes it.
    let away = card.key("away");
    let cover = Style::new().w(pct(100.0)).h(pct(100.0));
    self.with_id(away).float(Float::window().z(POPOVER_Z)).el(cover);
    close |= self.clicked(away);
    if close {
      *presented = false;
      self.focus(st.prev);
      return None;
    }

    // Tab stays in the box, as the cover keeps the pointer off what is under it.
    self.keep_focus_in(card);
    // Placed by its size, measured last frame: built again before painting when it showed only
    // now, or its size changed, so it never shows a frame out of place.
    self.settle(card);
    let (t, size) = (self.theme(), self.size());
    let (a, laid) = (self.rect(anchor).unwrap_or_default(), self.rect(card));
    let (w, h) = laid.map_or((0.0, 0.0), |r| (r.w, r.h));

    // Under the anchor, or flipped above; its top under the window's own buttons.
    let least = self.titlebar().and_then(|t| t.buttons).map_or(EDGE, |b| b.y + b.h + EDGE);
    let below = a.y + a.h + ARROW;
    let (down, up) = (size.h - EDGE - below, a.y - ARROW - least);
    let flip = h > down && up > down;

    let mid = a.x + a.w / 2.0;
    let x = (mid - w / 2.0).min(size.w - EDGE - w).max(EDGE);
    let at = if flip { a.y - ARROW - h } else { below };
    // Kept in the window where neither side has the room, its arrow gone then.
    let y = at.min(size.h - EDGE - h).max(least);
    let arrow = laid.is_some() && y == at;
    let fl = match laid {
      Some(_) => Float::window().offset(x, y).z(POPOVER_Z + 1),
      // Out of sight, placed when built again.
      None => Float::window().anchor(UnitPoint::BOTTOM_LEADING).offset(x, -100.0).z(POPOVER_Z + 1),
    };

    let s = popover_box(&t).hit().focusable_quiet().max_w(size.w - 2.0 * EDGE);
    // The arrow at the anchor's middle: its tip on the anchor's edge.
    let tip = arrow.then(|| Point::new(mid, if flip { a.y } else { a.y + a.h }));
    self.with_id(card).keymap(KEYS).float(fl);
    let out = self.boxed(s, tip, content).inner;
    self.a11y(card, Role::Group);
    *self.state::<Open>(card) = st;
    Some(out)
  }

  /// `content` in the theme's popup box, a popover's ([Ui::popover]), with its arrow out of the
  /// box's top or bottom edge, whichever faces `tip`, toward it: a point in the window beyond
  /// that edge, the arrow along it clear of the box's corners. A window placed at a tray icon
  /// points at it ([Ui::tray_icon]): the icon's bottom middle under a menu bar, its top middle
  /// over a taskbar. The arrow takes its room beyond the box's edge in the flow. No `tip`, the
  /// box alone. The box is the id set for it, its arrow `id.key("arrow")`; [Ui::drags_window]
  /// before it makes the box move the window, a notice dragged off its icon (its arrow then goes:
  /// the window no longer at the icon has none).
  pub fn callout<R>(
    &mut self,
    tip: Option<Point>,
    content: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<R> {
    let (id, drags) = (self.take_id(), self.take_drags_window());
    let up = tip.map(|p| self.faces_up(id, p));
    let room = |on: bool| if on { ARROW } else { 0.0 };
    let pads = [room(up == Some(true)), 0.0, room(up == Some(false)), 0.0];
    // A shorter shadow than the popover's: [CALLOUT_SHADOW] points around the box.
    let t = self.theme();
    let s = popover_box(&t).shadow(Shadow::new(2.0, CALLOUT_SHADOW - 2.0, t.shadow));
    // The id and [Ui::drags_window] the box's, not the room's around it, keyed off it.
    self
      .with_id(id.key("room"))
      .col(Style::new().pads(pads), |ui| {
        if drags {
          ui.drags_window();
        }

        ui.with_id(id).boxed(s, tip, content)
      })
      .inner
  }

  /// A popup box of style `s`, its arrow at `tip` ([Ui::callout]).
  fn boxed<R>(
    &mut self,
    s: Style,
    tip: Option<Point>,
    content: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<R> {
    let id = self.take_id();
    let up = tip.map(|p| self.faces_up(id, p));
    self.with_id(id).environment(OnPopup(true)).col(s, |ui| {
      let out = content(ui);
      if let (Some(tip), Some(up)) = (tip, up) {
        ui.arrow(id.key("arrow"), tip, up);
      }

      out
    })
  }

  /// Whether the arrow of box `id` toward `tip` comes out of its top: by where the box was, the
  /// tip over it; before it was laid out, the tip in the window's top half.
  fn faces_up(&self, id: Id, tip: Point) -> bool {
    self.rect(id).map_or(tip.y < self.size().h / 2.0, |r| tip.y <= r.y)
  }

  /// The arrow of the box it is built in, at `tip` over its top (`up`) or under its bottom: one
  /// shape with the box, its sides curving into the box's edge, the edge's colour a hairline out
  /// (a pixel at least, unbroken down the slopes), the box's inside over it and over the edge
  /// between the arrow's shoulders.
  fn arrow(&mut self, id: Id, tip: Point, up: bool) {
    let t = self.theme();
    let (edge, bg, line) = (t.sizes.menu_edge, t.menu, t.menu_line);
    // A strip along the edge, reaching 2 points into the box: its rect gives the edge's place.
    let (attach, anchor, dy) = match up {
      true => (UnitPoint::TOP_LEADING, UnitPoint::BOTTOM_LEADING, 2.0),
      false => (UnitPoint::BOTTOM_LEADING, UnitPoint::TOP_LEADING, -2.0),
    };

    let at = Float::parent().attach(attach).anchor(anchor).offset(0.0, dy);
    let strip = Style::new().w(pct(100.0)).h(px(ARROW + 3.0));
    self.with_id(id).float(at).canvas(strip, move |f, r| {
      // The box's edge on a pixel; the tip beyond it, or no arrow.
      let y0 = if up { r.y + ARROW + 1.0 } else { r.y + 2.0 };
      let y0 = (y0 * f.scale()).round() / f.scale();
      let dir = if up { -1.0 } else { 1.0 };
      if (tip.y - y0) * dir < ARROW - 1.0 {
        return;
      }

      // At the tip clear of the box's corners; a box too narrow for that, its middle.
      let room = RADIUS + Shape::new(0.0).cx;
      let (lo, hi) = (r.x + room, r.x + r.w - room);
      // On a pixel's edge, its two sides alike.
      let m = if lo <= hi { tip.x.clamp(lo, hi) } else { r.x + r.w / 2.0 };
      let m = (m * f.scale()).round() / f.scale();
      if edge > 0.0 {
        fill(f, m, y0, dir, Shape::new(0.0), 0.0, line);
        let e = edge.max(1.0 / f.scale());
        fill(f, m, y0, dir, Shape::new(e), e + 1.0 / f.scale(), bg);
      } else {
        fill(f, m, y0, dir, Shape::new(0.0), 1.0 / f.scale(), bg);
      }
    });
  }
}

/// How far a callout's shadow reaches past its box, at most: the room a window of its own (a
/// notice at a tray icon) leaves around it, so the shadow fades out before the window's edge.
const CALLOUT_SHADOW: f32 = 14.0;

/// The theme's popup box as a popover's: rounder, roomier.
fn popover_box(t: &Theme) -> Style {
  t.popup().radius(RADIUS).pad(14.0).gap(10.0)
}

/// The arrow's outline moved in by `e`, as half its width at a distance from the box's edge
/// toward the tip: a concave curve off the edge, a straight side, a round tip. Its sides run
/// from [BASE] at the edge to where they would meet, a little past the tip's round end at
/// [ARROW]; the curves keep their centres moved in, so the hairline between two of them is `e`
/// wide all along.
#[derive(Clone, Copy)]
struct Shape {
  e: f32,
  /// The sides' slope, across per along.
  k: f32,
  /// The sides' length across their slope per point along, √(1 + k²).
  n: f32,
  /// Where the tip's circle's centre is along, and the fillet's across (its along is [FILLET]).
  c: f32,
  cx: f32,
}

impl Shape {
  fn new(e: f32) -> Self {
    // The sides' height for the tip's end at ARROW: h − TIP (√(h² + B²)/B − 1) = ARROW.
    let (q, a) = (TIP / BASE, ARROW - TIP);
    let h = (a + (a * a - (1.0 - q * q) * (a * a - q * q * BASE * BASE)).sqrt()) / (1.0 - q * q);
    let k = BASE / h;
    let n = (1.0 + k * k).sqrt();
    Self { e, k, n, c: (BASE - TIP * n) / k, cx: BASE - k * FILLET + FILLET * n }
  }

  /// Where the shape ends at the tip.
  fn end(self) -> f32 {
    self.c + (TIP - self.e).max(0.0)
  }

  /// Half the width at `v` along, beyond the box's edge (negative in the box: the fillet's
  /// widest).
  fn half(self, v: f32) -> f32 {
    let (Self { e, k, n, c, cx }, rf, rt) = (self, FILLET + self.e, (TIP - self.e).max(0.0));
    match v {
      _ if v > self.end() => 0.0,
      _ if v <= -e => cx,
      _ if v <= FILLET - rf * k / n => cx - (rf * rf - (v - FILLET) * (v - FILLET)).max(0.0).sqrt(),
      _ if v <= c + rt * k / n => BASE - e * n - k * v,
      _ => (rt * rt - (v - c) * (v - c)).max(0.0).sqrt(),
    }
  }
}

/// Fills arrow `shape`, its base on the box's edge `y0` around `m`, its tip off in `dir` (1 down,
/// -1 up), reaching `back` into the box: in pixel rows that don't overlap, so a translucent colour
/// has no darker dots.
fn fill(f: &mut Frame, m: f32, y0: f32, dir: f32, shape: Shape, back: f32, color: Color) {
  let (start, end) = (-back, shape.end());
  let half = |v: f32| if v < start { 0.0 } else { shape.half(v) };
  let (a, b) = (y0 + dir * start, y0 + dir * end);
  let row = 1.0 / f.scale();
  let mut y = (a.min(b) * f.scale()).floor() * row;
  while y < a.max(b) {
    // The row's mean width, so a row the tip only reaches into is as faint as it is covered.
    let w = (0..4).map(|i| half((y + row * (i as f32 + 0.5) / 4.0 - y0) * dir)).sum::<f32>() / 4.0;
    if w > 0.0 {
      f.rect(Rect::new(m - w, y, 2.0 * w, row), color, 0.0);
    }

    y += row;
  }
}

#[cfg(test)]
mod tests {
  use crate::app::App;
  use crate::keys::Key;
  use crate::scene::{Point, Rect, Size};
  use crate::ui::{Id, Style, Theme, Ui, grow, pct, px};
  use crate::{Harness, Modifiers, NamedKey};

  #[derive(Default)]
  struct Name {
    shown: bool,
    name: String,
    saved: Option<String>,
    /// Only a line, no field.
    quote: bool,
  }

  impl App for Name {
    fn view(&mut self, ui: &mut Ui) {
      let b = ui.with_id(Id::of("who")).button("Untitled");
      if b.clicked {
        self.shown = !self.shown;
      }

      let (name, saved, quote) = (&mut self.name, &mut self.saved, self.quote);
      let mut shown = self.shown;
      ui.popover(b.id, &mut shown, |ui| {
        ui.text("Rename Untitled", ui.theme().label());
        if quote {
          return;
        }

        let f = ui.with_id(Id::of("name")).autofocus().text_field(name, "Name");
        if f.submitted {
          *saved = Some(name.clone());
        }

        ui.with_id(Id::of("save")).button("Save");
      });
      self.shown = shown && saved.is_none();
    }
  }

  fn harness() -> Harness<Name> {
    let mut h = Harness::new(Name::default(), Size::new(320.0, 240.0), 1.0);
    h.frame();
    h
  }

  #[test]
  fn opens_under_its_anchor_and_takes_the_focus_to_its_field() {
    let mut h = harness();
    h.click_id(Id::of("who"));
    // Placed in the frame it opens in, its arrow at its anchor.
    h.frame();
    let (a, c) = (h.rect(Id::of("who")).unwrap(), h.rect(Id::of("who").key("popover")).unwrap());
    assert_eq!(c.y, a.y + a.h + 9.0, "{c:?} under {a:?}");
    assert!(h.rect(Id::of("who").key("popover").key("arrow")).is_some());
    assert_eq!(h.focus_id(), Some(Id::of("name")));
  }

  #[test]
  fn a_click_outside_or_escape_closes_it() {
    let mut h = harness();
    h.click_id(Id::of("who"));
    h.frame();
    h.click(300.0, 230.0);
    assert!(!h.app().shown);

    h.click_id(Id::of("who"));
    h.frame();
    h.key(Key::Named(NamedKey::Escape), Modifiers::empty());
    h.frame();
    assert!(!h.app().shown);
    assert!(h.rect(Id::of("who").key("popover")).is_none());
  }

  #[test]
  fn escape_closes_one_without_a_field() {
    let mut h = harness();
    h.app_mut().quote = true;
    h.click_id(Id::of("who"));
    h.frame();
    assert_eq!(h.focus_id(), Some(Id::of("who").key("popover")));
    h.key(Key::Named(NamedKey::Escape), Modifiers::empty());
    h.frame();
    assert!(!h.app().shown);
    // A click doesn't focus a button: back to none.
    assert_eq!(h.focus_id(), None, "back where it was");
  }

  #[test]
  fn tab_stays_in_it_and_escape_closes_it_from_a_button() {
    let mut h = harness();
    h.click_id(Id::of("who"));
    h.frame();
    for to in ["save", "name", "save"] {
      h.key(Key::Named(NamedKey::Tab), Modifiers::empty());
      assert_eq!(h.focus_id(), Some(Id::of(to)));
    }

    h.key(Key::Named(NamedKey::Tab), Modifiers::SHIFT);
    assert_eq!(h.focus_id(), Some(Id::of("name")));
    h.key(Key::Named(NamedKey::Tab), Modifiers::SHIFT);
    h.key(Key::Named(NamedKey::Escape), Modifiers::empty());
    h.frame();
    assert!(!h.app().shown);
  }

  /// A popover taller than the room on either side of its anchor.
  struct Tall;

  impl App for Tall {
    fn view(&mut self, ui: &mut Ui) {
      ui.with_id(Id::of("pad")).el(Style::new().h(px(80.0)));
      let b = ui.with_id(Id::of("more")).button("More");
      ui.popover(b.id, &mut true, |ui| {
        for i in 0..5 {
          ui.text(format!("Line {i}"), ui.theme().label());
        }
      });
    }
  }

  #[test]
  fn a_tall_one_stays_in_the_window() {
    let mut h = Harness::new(Tall, Size::new(320.0, 240.0), 1.0);
    h.frame();
    h.frame();
    let card = Id::of("more").key("popover");
    let c = h.rect(card).unwrap();
    let a = h.rect(Id::of("more")).unwrap();
    assert!(c.h > 240.0 - 6.0 - (a.y + a.h + 9.0) && c.h > a.y - 9.0 - 6.0, "no room: {c:?}");
    assert!(c.y >= 6.0 && c.y + c.h <= 234.0, "{c:?}");
    assert!(h.rect(card.key("arrow")).is_none());
  }

  #[test]
  fn return_in_its_field_is_the_apps() {
    let mut h = harness();
    h.click_id(Id::of("who"));
    h.frame();
    h.type_text("Notes");
    h.key(Key::Named(NamedKey::Enter), Modifiers::empty());
    h.frame();
    assert_eq!(h.app().saved.as_deref(), Some("Notes"));
    assert!(!h.app().shown);
  }

  /// A popover with one digit in it, narrower than the arrow's room between its corners.
  struct Narrow;

  impl App for Narrow {
    fn view(&mut self, ui: &mut Ui) {
      let b = ui.with_id(Id::of("count")).button("Count");
      ui.popover(b.id, &mut true, |ui| ui.text("1", ui.theme().label()));
    }
  }

  #[test]
  fn a_narrow_one_has_its_arrow_in_its_middle() {
    let mut h = Harness::new(Narrow, Size::new(320.0, 240.0), 1.0);
    h.frame();
    h.frame();
    let card = Id::of("count").key("popover");
    let (c, a) = (h.rect(card).unwrap(), h.rect(card.key("arrow")).unwrap());
    assert!(c.w < 42.0, "{c:?}");
    assert!((a.x + a.w / 2.0 - (c.x + c.w / 2.0)).abs() < 1.0, "{a:?} in {c:?}");
  }

  /// A popover over a link at the window's top (its arrow up) or bottom (down) in a theme, and
  /// a line more in it for each click on its button.
  struct Pointing {
    up: bool,
    theme: Theme,
    lines: usize,
  }

  impl App for Pointing {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(self.theme);
      let (up, lines) = (self.up, &mut self.lines);
      let s = Style::new().w(pct(100.0)).h(pct(100.0)).bg(self.theme.bg).pad(20.0).center();
      ui.col(s, |ui| {
        let gap = |ui: &mut Ui| _ = ui.el(Style::new().h(grow()));
        if !up {
          gap(ui);
        }

        let b = ui.with_id(Id::of("link")).link("Update Available");
        if up {
          gap(ui);
        }

        ui.popover(b.id, &mut true, |ui| {
          ui.text("Version 2 is available", ui.theme().label());
          for i in 0..*lines {
            ui.text(format!("Line {i}"), ui.theme().label());
          }

          if ui.with_id(Id::of("more")).button("More").clicked {
            *lines += 1;
          }
        });
      });
    }
  }

  fn pointing(up: bool, theme: Theme, scale: f32) -> Harness<Pointing> {
    let mut h = Harness::new(Pointing { up, theme, lines: 0 }, Size::new(320.0, 200.0), scale);
    h.frame();
    h
  }

  /// The arrow is one shape with the box: no edge across its base, no dots where its sides meet
  /// the edge or each other; both looks, both ways, 1x and 2x, the shots into `NIMBO_SHOTS`.
  #[test]
  fn the_arrow_joins_the_box_without_a_line() {
    let card = Id::of("link").key("popover");
    let looks = [("light", Theme::PLATES_LIGHT), ("dark", Theme::PLATES_DARK)];
    for (scale, (look, theme), up) in [1.0, 2.0]
      .into_iter()
      .flat_map(|k| looks.into_iter().flat_map(move |t| [(k, t, false), (k, t, true)]))
    {
      let mut h = pointing(up, theme, scale);
      let (c, a) = (h.rect(card).unwrap(), h.rect(card.key("arrow")).unwrap());
      let img = h.render();
      let at = format!("{look}-{}-{scale}x", if up { "up" } else { "down" });
      if let Some(dir) = std::env::var_os("NIMBO_SHOTS") {
        img.save_png(&std::path::PathBuf::from(dir).join(format!("popover-{at}.png"))).unwrap();
      }

      // Points `v` out from the box's edge toward the tip, and the pixels' greys there.
      let px = 1.0 / scale;
      let out = |v: f32| if up { c.y - v } else { c.y + c.h + v };
      let link = h.rect(Id::of("link")).unwrap();
      let mid = link.x + link.w / 2.0;
      assert!(a.x <= mid && mid <= a.x + a.w, "{at}: {a:?} at {link:?}");
      let grey = |dx: f32, v: f32| i32::from(img.pixel(mid + dx, out(v))[0]);
      let (fill, line) = (grey(0.0, -4.0), grey(-40.0, -px / 2.0));
      assert!((line - fill).abs() > 4, "{at}: an edge {line} on the fill {fill}");
      // The box's last row of pixels and the arrow's first, inside it: the fill.
      for dx in -6..=6 {
        assert!((grey(dx as f32, -px / 2.0) - fill).abs() <= 1, "{at}: the box's edge at {dx}");
        assert!((grey(dx as f32, px / 2.0) - fill).abs() <= 1, "{at}: the arrow's base at {dx}");
      }

      // No pixel further from the fill than the edge or the arrow's sides halfway down them.
      let dev = |v: f32| (-12..=12).map(|dx| (grey(dx as f32, v) - fill).abs()).max().unwrap();
      let most = dev(4.5).max((line - fill).abs());
      for v in (-2..20).map(|i| i as f32 * 0.5) {
        assert!(dev(v) <= most + 6, "{at}: {} at {v} past the lines' {most}", dev(v));
      }
    }
  }

  /// Content that grows moves the box above its anchor in the same frame, its arrow still at it.
  #[test]
  fn it_moves_with_its_size_at_once() {
    let mut h = pointing(false, Theme::PLATES_LIGHT, 1.0);
    let card = Id::of("link").key("popover");
    let (a, c) = (h.rect(Id::of("link")).unwrap(), h.rect(card).unwrap());
    assert_eq!(c.y + c.h + 9.0, a.y, "{c:?} over {a:?}");
    h.click_id(Id::of("more"));
    h.frame();
    let grown = h.rect(card).unwrap();
    assert!(grown.h > c.h, "{grown:?}");
    assert_eq!(grown.y + grown.h + 9.0, a.y, "{grown:?} over {a:?}");
  }

  /// A window at a tray icon over it, as [crate::Config::tray_window] places one: a callout
  /// pointing at the icon's bottom middle.
  struct AtIcon(Theme);

  impl App for AtIcon {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(self.0);
      let tip = ui.tray_icon().map(|i| Point::new(i.x + i.w / 2.0, (i.y + i.h).max(0.0)));
      ui.col(Style::new().w(pct(100.0)).h(pct(100.0)).pads([0.0, 16.0, 16.0, 16.0]), |ui| {
        ui.with_id(Id::of("note")).drags_window().callout(tip, |ui| {
          ui.col(Style::new().w(px(280.0)), |ui| ui.text("Download finished", ui.theme().label()));
          ui.with_id(Id::of("ok")).button("OK");
        });
      });
    }
  }

  /// The callout's arrow comes out of its top at the tray icon's middle, its tip right under the
  /// icon; against the screen's edge, off the box's middle, still at the icon; no icon, no
  /// arrow and no room for one. Dragging the window is the box's, not its button's.
  #[test]
  fn a_callout_points_at_its_tray_icon() {
    let note = Id::of("note");
    for (x, theme) in [(150.0, Theme::PLATES_LIGHT), (280.0, Theme::PLATES_DARK)] {
      let mut h = Harness::new(AtIcon(theme), Size::new(340.0, 120.0), 2.0);
      // The window placed 4 points under a 24-point menu bar.
      h.set_tray_icon(Some(Rect::new(x, -28.0, 22.0, 24.0)));
      h.frame();
      h.frame();

      let (c, a) = (h.rect(note).unwrap(), h.rect(note.key("arrow")).unwrap());
      assert_eq!(c.y, 9.0, "the arrow's room over {c:?}");
      assert!(a.y + a.h > c.y && a.y < c.y, "{a:?} over {c:?}");

      let img = h.render();
      let fill = img.pixel(c.x + 30.0, c.y + 30.0);
      let mid = x + 11.0;
      // Down the arrow from the tip to the box: the fill under the icon's middle, not beside it.
      for v in [1.5, 4.0, 6.5] {
        assert_eq!(img.pixel(mid, c.y - v), fill, "{x}: the arrow under the icon at {v}");
        assert_ne!(img.pixel(mid + 12.0, c.y - v), fill, "{x}: the arrow's side at {v}");
      }
    }

    let mut h = Harness::new(AtIcon(Theme::PLATES_LIGHT), Size::new(340.0, 120.0), 1.0);
    h.frame();
    assert!(h.rect(note.key("arrow")).is_none());
    // The box drags the window, as the app asked of the callout; its button is clicked.
    let (c, ok) = (h.rect(note).unwrap(), h.rect(Id::of("ok")).unwrap());
    assert!(h.drags_window(c.x + c.w - 20.0, c.y + 10.0), "the box drags");
    assert!(!h.drags_window(ok.x + 4.0, ok.y + 4.0), "the button is clicked");
    assert_eq!(h.rect(note).unwrap().y, 0.0, "no room for an arrow");

    // On the popup's white, the push button a deeper grey than on a window's.
    let img = h.render();
    let [r, g, b, _] = img.pixel(ok.x + 3.0, ok.y + ok.h / 2.0);
    assert!((228..=234).contains(&r) && r == g && g == b, "{r} {g} {b}");
  }

  /// Down each side of the arrow, at one pixel a point, the edge's hairline shows on every row:
  /// a pixel lighter than the fill, as the box's edge is in the dark theme, not only its smoothing.
  #[test]
  fn the_arrows_edge_is_unbroken() {
    let mut h = Harness::new(AtIcon(Theme::PLATES_DARK), Size::new(340.0, 120.0), 1.0);
    h.set_tray_icon(Some(Rect::new(150.0, -28.0, 22.0, 24.0)));
    h.frame();
    h.frame();

    let (c, img) = (h.rect(Id::of("note")).unwrap(), h.render());
    let fill = img.pixel(c.x + 30.0, c.y + 30.0)[0];
    let edge = img.pixel(c.x + 60.0, c.y + 0.5)[0];
    assert!(edge > fill + 5, "the box's edge {edge} over its fill {fill}");
    for v in 1..8 {
      let y = c.y - v as f32 + 0.5;
      for side in [-1.0, 1.0] {
        let row = (0..16).map(|i| img.pixel(161.5 + side * i as f32, y)[0]).max().unwrap();
        assert!(row + 6 >= edge, "the edge at {v} on side {side}: {row}, the box's {edge}");
      }
    }
  }
}
