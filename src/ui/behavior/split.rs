// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A split's behaviour ([Ui::split_behavior]): its divider dragged within both panes'
//! minimums and maximums, fitted to the split's size; and how a `Split` over it draws its
//! divider, the environment's [SplitStyle] ([Ui::split_style]) from a [SplitConfiguration], as
//! AppKit's `NSSplitView.dividerStyle` (SwiftUI's split views have no style).
//!
//! ```ignore
//! struct Rule;
//!
//! impl SplitStyle for Rule {
//!   fn make_body(&self, ui: &mut Ui, c: SplitConfiguration) {
//!     let ink = if c.is_held() { ACCENT } else { EDGE };
//!     ui.row(Style::new().size(grow(), grow()).bg(ink), |ui| {
//!       let at = Float::parent().attach(UnitPoint::CENTER).anchor(UnitPoint::CENTER);
//!       c.grip(ui).float(at).el(Style::new().size(px(9.0), grow()));
//!     });
//!   }
//! }
//!
//! Split::new(Axis::Horizontal).show(ui.split_style(&Rule), |ui, pane| { .. });
//! ```

use crate::scene::Point;
use crate::ui::{Axis, Behavior, Cursor, Id, Role, Ui, Value};

/// How a split's divider looks, as AppKit's `NSSplitView.dividerStyle`: [SplitStyle::make_body]
/// fills the divider's place between the panes, 1 point thick (wider draws over the panes), and
/// builds in it the grip to drag ([SplitConfiguration::grip]), floating as wide as it likes.
/// Chosen with [Ui::split_style] as `&'static`, a unit struct's `&MyStyle`.
pub trait SplitStyle: 'static {
  /// Builds the divider `config` describes.
  fn make_body(&self, ui: &mut Ui<'_>, config: SplitConfiguration);
}

/// What a [SplitStyle] draws: the divider's axis and its grip's state this frame.
#[non_exhaustive]
#[derive(Clone, Copy, Debug)]
pub struct SplitConfiguration {
  pub(crate) b: Behavior,
  pub(crate) axis: Axis,
}

impl SplitConfiguration {
  /// The grip's id, the split's `id.key("handle")`: for the style's hover fade.
  pub fn id(&self) -> Id {
    self.b.id
  }

  /// The split's: [Axis::Horizontal], panes side by side and the divider upright.
  pub fn axis(&self) -> Axis {
    self.axis
  }

  pub fn is_hovered(&self) -> bool {
    self.b.hovered
  }

  /// A button went down on the grip and is held, wherever the pointer is: a drag.
  pub fn is_held(&self) -> bool {
    self.b.held
  }

  /// Not disabled ([Ui::disabled]): the grip drags, and is drawn so.
  pub fn is_enabled(&self) -> bool {
    !self.b.disabled
  }

  /// Makes the next element the divider's grip: under its id, the resize pointer across the
  /// split over it while enabled, pressed and dragged along. Built once, in what the style builds.
  pub fn grip<'u, 'a>(&self, ui: &'u mut Ui<'a>) -> &'u mut Ui<'a> {
    let cursor = match (self.b.disabled, self.axis) {
      (true, _) => Cursor::Inherit,
      (false, Axis::Horizontal) => Cursor::ResizeX,
      (false, Axis::Vertical) => Cursor::ResizeY,
    };

    ui.with_id(self.b.id).pointer_style(cursor)
  }
}

/// A split's divider ([Ui::split_behavior]): its handle's input, and the first pane's share
/// to show and the panes' minimums, both fitted to the split's size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct SplitBehavior {
  pub handle: Behavior,
  pub shown: f32,
  pub min: [f32; 2],
}

impl Ui<'_> {
  /// A split `id` along `axis` (0: panes side by side) with its divider's handle `handle`:
  /// dragging the handle sets `ratio`, the first pane's share, keeping the pane under the
  /// pointer where it was grabbed, to where it was released, each pane within its `min` and
  /// `max` size. The fitted share and minimums come from the last frame's size, the view running
  /// again when the layout changes it ([Ui::settle]): narrower than both minimums, each pane gets
  /// its share of what there is; a maximum gives way to the other pane's minimum.
  pub fn split_behavior(
    &mut self,
    id: Id,
    handle: Id,
    axis: Axis,
    ratio: &mut f32,
    [min, max]: [[f32; 2]; 2],
  ) -> SplitBehavior {
    /// The pointer's distance from the divider when the drag began.
    #[derive(Default)]
    struct Grab(Option<f32>);

    let ax = axis.index();
    let b = self.begin(handle, Role::Splitter).unwrap_or_else(|| self.pointer_state(handle));
    let span = self.rect(id).map(|rect| if ax == 0 { (rect.x, rect.w) } else { (rect.y, rect.h) });
    // Fitted to the last frame's size: the view runs again if the layout changes it.
    self.settle(id);

    let min = match span {
      Some((_, len)) if min[0] + min[1] > (len - 1.0).max(0.0) => {
        let k = (len - 1.0).max(0.0) / (min[0] + min[1]);
        [min[0] * k, min[1] * k]
      }
      _ => min,
    };

    let fit = |r: f32| match span {
      Some((_, len)) if len > 0.0 => {
        let room = len - 1.0;
        let lo = min[0].max(room - max[1]) / len;
        r.clamp(lo, ((room - min[1]).min(max[0]) / len).max(lo))
      }
      _ => r,
    };

    let was = *ratio;
    let mut grab = std::mem::take(&mut self.state::<Grab>(id).0);
    let along = |p: Point| if ax == 0 { p.x } else { p.y };
    // Held, or released since the view last ran: its last move counts.
    let held = self.press().zip(self.mouse()).filter(|_| b.held);
    match (span, held.or(self.released(handle)).filter(|_| !b.disabled)) {
      (Some((lo, len)), Some((p, m))) => {
        // From where it was pressed, though no frame came between the press and this move, to
        // the divider where it shows.
        let (at, from) = (along(m), along(p.pos));
        let g = *grab.get_or_insert(from - (lo + fit(*ratio) * len));
        *ratio = fit((at - g - lo) / len.max(1.0));
      }
      _ => grab = None,
    }

    self.state::<Grab>(id).0 = grab.filter(|_| b.held);
    let (handle, shown) = (Behavior { changed: *ratio != was, ..b }, fit(*ratio));
    let share = Value::Number { now: shown.into(), min: 0.0, max: 1.0 };
    self.a11y(handle.id, Role::Splitter).value(share);
    SplitBehavior { handle, shown, min }
  }

  /// Draws the next split, or every split built in the next container, in `style`:
  /// `ui.split_style(&ThinSplitStyle).col(..)`.
  pub fn split_style(&mut self, style: &'static dyn SplitStyle) -> &mut Self {
    self.environment(style)
  }
}
