// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A popover, SwiftUI's `.popover(isPresented:)` and AppKit's `NSPopover` ([Ui::popover]): the
//! theme's popup box with an arrow at the element it was opened from, over the window, its
//! content the app's (a field to name something, a few controls).

use crate::NamedKey;
use crate::keys::{Binding, Command, Key, Shortcut};
use crate::scene::Rect;
use crate::ui::{Float, Icon, Id, Role, Style, Ui, UnitPoint, pct, px};

/// Paint order among overlays: over the content, under menus (a pop-up in it opens over it).
const POPOVER_Z: i32 = 900;
/// The least distance from the window's edges.
const EDGE: f32 = 6.0;
/// The arrow's height and half its width.
const ARROW: f32 = 9.0;
/// Escape cancels from anything in the box that doesn't use it itself (a button).
const KEYS: &[Binding] =
  &[Binding::new(Shortcut::new(Key::Named(NamedKey::Escape)), Command::Cancel)];
/// The arrow, pointing up, in a 24 × 24 box.
const UP: Icon = Icon::filled("M0 24L12 0L24 24Z");
/// Pointing down.
const DOWN: Icon = Icon::filled("M0 0L12 24L24 0Z");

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
  /// as the app may; focus then goes back where it was. Its first frame lays it out of sight, to
  /// place it. The box is `anchor.key("popover")`; `content`'s result while it shows.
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
      self.request_frame();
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
      // Out of sight; placed from the next frame.
      None => Float::window().anchor(UnitPoint::BOTTOM_LEADING).offset(x, -100.0).z(POPOVER_Z + 1),
    };

    let s = t.popup().pad(14.0).gap(10.0).hit().focusable_quiet().max_w(size.w - 2.0 * EDGE);
    let r = self.with_id(card).keymap(KEYS).float(fl);
    let mut out = None;
    r.col(s, |ui| out = Some(content(ui)));
    self.a11y(card, Role::Group);

    // The arrow over the box's edge, its base hidden in the box: the edge's colour a hairline
    // out, the box's inside.
    if arrow {
      // At the anchor's middle clear of the box's corners; a box too narrow for that, its middle.
      let (lo, hi) = (x + 12.0 + ARROW, x + w - 12.0 - ARROW);
      let ax = if lo <= hi { mid.clamp(lo, hi) } else { x + w / 2.0 } - ARROW;
      let edge = t.sizes.menu_edge;
      let (ay, icon) = if flip { (y + h - edge, DOWN) } else { (y - ARROW + edge, UP) };
      let (bg, line) = (t.menu, t.menu_line);
      let at =
        Float::window().offset(ax - edge, ay - if flip { 0.0 } else { edge }).z(POPOVER_Z + 2);
      let box_ = Style::new().w(px(2.0 * (ARROW + edge))).h(px(ARROW + edge));
      self.with_id(card.key("arrow")).float(at).canvas(box_, move |f, r| {
        if edge > 0.0 {
          icon.draw(f, r, line);
        }

        let inner = match flip {
          true => Rect::new(r.x + edge, r.y, r.w - 2.0 * edge, r.h - edge),
          false => Rect::new(r.x + edge, r.y + edge, r.w - 2.0 * edge, r.h - edge),
        };

        icon.draw(f, inner, bg);
        // The box's edge under the arrow's base, covered.
        let y = if flip { r.y } else { r.y + r.h - edge };
        f.rect(Rect::new(inner.x + 1.0, y, inner.w - 2.0, edge + 0.5), bg, 0.0);
      });
    }

    *self.state::<Open>(card) = st;
    out
  }
}

#[cfg(test)]
mod tests {
  use crate::app::App;
  use crate::keys::Key;
  use crate::scene::Size;
  use crate::ui::{Id, Style, Ui, px};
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
    // Laid out out of sight, then placed.
    h.frame();
    h.frame();
    let (a, c) = (h.rect(Id::of("who")).unwrap(), h.rect(Id::of("who").key("popover")).unwrap());
    assert!(c.y > a.y + a.h, "{c:?} under {a:?}");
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
}
