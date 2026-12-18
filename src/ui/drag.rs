// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Drags out of the window ([Ui::draggable], SwiftUI's `.draggable`): an element that carries a
//! [Transfer], and the left press on it that moves past the OS's drag threshold, which begins
//! the drag ([DragOut]) the platform runs.

use super::{Ui, UiState};
use crate::app::MouseButton;
use crate::keys::Os;
use crate::scene::{Point, Rect};
use crate::transfer::Transfer;

/// A drag a press began ([crate::Runtime::take_drag]): what it carries, the element whose look
/// is its image, and the press's point, which the image keeps under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DragOut {
  pub item: Transfer,
  pub rect: Rect,
  /// The element's corners, which its image is cut to.
  pub radii: [f32; 4],
  pub at: Point,
}

/// How far a press moves before it drags, in points, as each OS has it: WebKit's 3 on the Mac,
/// Windows' `SM_CXDRAG` (4 pixels at 96 dpi), GTK's `gtk-dnd-drag-threshold` (8).
fn threshold(os: Os) -> f32 {
  match os {
    Os::Mac => 3.0,
    Os::Windows => 4.0,
    Os::Linux => 8.0,
  }
}

impl Ui<'_> {
  /// Lets the next element be dragged out of the window carrying `item`, as SwiftUI's
  /// `.draggable`: a file to Finder, Explorer or Files, which copy it, text to an editor, an
  /// image to an image app or a document: `ui.draggable(path.as_path()).row(tile, |ui| …)`,
  /// `ui.draggable("Hello").el(chip)`. A left press on it that moves past the OS's drag
  /// threshold begins the drag, the element's own look its image, and ends without a click (a
  /// press let go before still clicks); the OS runs the drag from there, the window drawing on.
  /// The element takes pointer input, as a named one does; an interactive element inside it (a
  /// button) keeps its own presses. An empty `item` begins none.
  pub fn draggable(&mut self, item: impl Into<Transfer>) -> &mut Self {
    self.next_transfer = Some(item.into());
    self
  }
}

impl UiState {
  /// The pointer moved to `pos`: with the left button held on a draggable element of the last
  /// frame, past the OS's threshold from the press, its drag begins, for the platform to take,
  /// and the press ends without a click. Whether it began.
  pub(crate) fn drag_out(&mut self, pos: Point) -> bool {
    let Some(p) = self.input.press.filter(|p| p.button == MouseButton::Left) else { return false };
    let moved = (pos.x - p.pos.x).abs().max((pos.y - p.pos.y).abs());
    if moved < threshold(self.os) {
      return false;
    }

    let item = self.last.transfers.iter().find(|t| t.0 == p.id).map(|t| &t.1);
    let (Some(item), Some(n)) = (item.filter(|i| !i.is_empty()), self.last.get(p.id)) else {
      return false;
    };

    let (rect, radii) = (n.rect, n.style.radii);
    self.drag = Some(DragOut { item: item.clone(), rect, radii, at: p.pos });
    self.input.press = None;
    true
  }
}

#[cfg(test)]
mod tests {
  use std::path::Path;

  use super::*;
  use crate::scene::Size;
  use crate::ui::{Id, Style, px};
  use crate::{App, Harness};

  /// A red tile that carries a file, a text one with a button inside, and a tile with nothing.
  #[derive(Default)]
  struct Tiles {
    clicks: usize,
    button: usize,
  }

  impl App for Tiles {
    fn view<'a>(&'a mut self, ui: &mut Ui<'a>) {
      let tile = Style::new().size(px(60.0), px(40.0));
      let file = ui.draggable(Path::new("/tmp/a.png")).with_id(Id::of("file"));
      if file.el(tile.bg([1.0, 0.0, 0.0, 1.0])).clicked {
        self.clicks += 1;
      }

      ui.draggable("Hi").col(tile.pad(10.0), |ui| {
        if ui.with_id(Id::of("in")).el(Style::new().size(px(20.0), px(20.0))).clicked {
          self.button += 1;
        }
      });
      ui.draggable(Transfer::new()).with_id(Id::of("empty")).el(tile);
    }
  }

  fn harness() -> Harness<Tiles> {
    let mut h = Harness::new(Tiles::default(), Size::new(200.0, 200.0), 2.0);
    h.set_os(Os::Mac);
    h.frame();
    h
  }

  /// A press moved within the threshold clicks on release; past it the drag begins with what
  /// the element carries and its look, the press ends without a click, and it is taken once.
  #[test]
  fn a_press_moved_past_the_threshold_drags() {
    let mut h = harness();
    h.press(10.0, 10.0);
    h.move_to(12.0, 11.0);
    h.release(12.0, 11.0);
    assert_eq!((h.app().clicks, h.dragged().is_none()), (1, true));

    h.press(10.0, 10.0);
    assert!(h.move_to(15.0, 10.0));
    h.release(40.0, 10.0);
    let (item, image) = h.dragged().expect("a drag");
    assert_eq!(item.files, [Path::new("/tmp/a.png")]);
    assert_eq!((image.size(), image.scale()), (Size::new(60.0, 40.0), 2.0));
    assert_eq!(image.pixel(30.0, 20.0), [255, 0, 0, 255], "the tile's red");
    assert_eq!(h.app().clicks, 1, "no click from the drag");
    assert!(h.dragged().is_none(), "taken once");
  }

  /// The threshold is the OS's: 4 on Windows, 8 on Linux.
  #[test]
  fn the_threshold_is_the_oss() {
    for (os, under, past) in [(Os::Windows, 3.5, 4.0), (Os::Linux, 7.5, 8.0)] {
      let mut h = harness();
      h.set_os(os);
      h.press(10.0, 10.0);
      h.move_to(10.0, 10.0 + under);
      assert!(h.dragged().is_none(), "{os:?} under");
      h.move_to(10.0 + past, 10.0);
      assert!(h.dragged().is_some(), "{os:?} past");
      h.release(10.0, 10.0);
    }
  }

  /// A button inside a draggable keeps its presses, which click; one carrying nothing begins
  /// no drag.
  #[test]
  fn a_button_inside_or_nothing_carried_does_not_drag() {
    let mut h = harness();
    h.press(20.0, 60.0);
    h.move_to(40.0, 60.0);
    h.release(20.0, 60.0);
    assert_eq!((h.dragged().is_none(), h.app().button), (true, 1));

    h.press(50.0, 45.0);
    h.move_to(90.0, 45.0);
    let (item, image) = h.dragged().expect("the text tile's own press drags");
    assert_eq!((item.text.as_deref(), image.size()), (Some("Hi"), Size::new(60.0, 40.0)));
    h.release(90.0, 45.0);

    h.press(10.0, 100.0);
    h.move_to(40.0, 100.0);
    assert!(h.dragged().is_none(), "the empty tile carries nothing");
  }
}
