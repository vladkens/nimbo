// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A periodic timer the view counts on ([Ui::timer]), as SwiftUI's `Timer.publish(every:)`: the
//! periods that ended since it last told, each told to one pass, and the frame at the end of the
//! next asked for. The view may run any number of times, so what it keeps from time adds what it
//! is told, never the time between two of its runs; a timer the view no longer asks for draws no
//! frames, and asked again it starts over, not counting the time it was stopped.
//!
//! ```ignore
//! if self.elapsed < self.duration {
//!   self.elapsed += ui.timer(Id::of("clock"), TICK) as f32 * TICK.as_secs_f32();
//! }
//! ```

use std::time::Duration;

use super::{Id, Ui};

/// A timer's start, the periods told since, and the frame it was last asked in, by the frames
/// built before it ([super::FrameStats::count]).
#[derive(Default)]
struct Ticks {
  start: Duration,
  period: Duration,
  told: u128,
  /// The frame count as it was last asked, and whether that was in a pass between frames.
  frame: Option<(u64, bool)>,
}

impl Ui<'_> {
  /// A timer that fires every `period` from the first frame that asks for it, as SwiftUI's
  /// `Timer.publish(every:)` with `.onReceive` (or `TimelineView(.periodic(from:by:))`): the
  /// periods that ended since it last told, each told to one pass only, so a view that runs
  /// again adds nothing; a frame follows at the end of the next. Kept per `id` (`id.key("name")`
  /// for several on one element). A frame that doesn't ask for it stops it: it draws no frames,
  /// and asked again it starts over from then, the time it was stopped not counted; another
  /// `period` starts it over too.
  pub fn timer(&mut self, id: Id, period: Duration) -> u32 {
    let (now, frame) = (self.now(), self.st.stats.count);
    // Running while every frame built since it was last asked asked too, at the same period:
    // asked in a frame, the passes after it and the next frame read one count more; asked in a
    // pass, only the passes and the frame that follow it read the same count. Else it starts.
    let pass = self.pass;
    let t = self.state::<Ticks>(id);
    let running = t.frame.is_some_and(|(f, in_pass)| frame <= f + u64::from(!in_pass));
    if !running || t.period != period {
      *t = Ticks { start: now, period, ..Ticks::default() };
    }

    t.frame = Some((frame, pass));
    let (p, since) = (period.as_nanos().max(1), now.saturating_sub(t.start).as_nanos());
    let told = std::mem::replace(&mut t.told, since / p);
    let n = u32::try_from(since / p - told).unwrap_or(u32::MAX);
    self.request_frame_in(Duration::from_nanos(u64::try_from(p - since % p).unwrap_or(u64::MAX)));
    n
  }
}

#[cfg(test)]
mod tests {
  use std::time::Duration;

  use crate::Harness;
  use crate::app::App;
  use crate::scene::Size;
  use crate::ui::{Id, Ui};

  const TICK: Duration = Duration::from_millis(100);

  /// Ticks counted while `on`, every `slow` period if set, else every [TICK], and the passes that
  /// counted some; the timer kept by the button's id, whose state outlives a frame that doesn't
  /// ask for it.
  #[derive(Default)]
  struct Counter {
    on: bool,
    slow: Option<Duration>,
    ticks: u32,
    passes: u32,
  }

  impl App for Counter {
    fn view(&mut self, ui: &mut Ui) {
      if self.on {
        let n = ui.timer(Id::of("button"), self.slow.unwrap_or(TICK));
        self.ticks += n;
        self.passes += (n > 0) as u32;
      }

      ui.id("button").button("Count");
    }
  }

  /// A tick a period, each told once though the view runs more often; none while stopped, nor
  /// for the time it was, and no frames meanwhile.
  #[test]
  fn a_timer_ticks_each_period_once_and_stopped_draws_nothing() {
    let mut h =
      Harness::new(Counter { on: true, ..Counter::default() }, Size::new(200.0, 100.0), 1.0);
    assert_eq!(h.app().ticks, 0, "none at its start");
    assert_eq!(h.due_in(), Some(TICK));
    h.wait(Duration::from_millis(350));
    assert_eq!(h.app().ticks, 3);

    // A period ended: the click's pass tells it, the frame after it at the same time nothing.
    let passes = h.app().passes;
    h.advance(TICK);
    h.click_id(Id::of("button"));
    h.frame();
    assert_eq!((h.app().ticks, h.app().passes), (4, passes + 1));
    h.advance(Duration::from_millis(200));
    h.frame();
    assert_eq!(h.app().ticks, 6, "the periods since, at once");

    h.app_mut().on = false;
    h.frame();
    h.wait(Duration::from_millis(50));
    assert!(!h.needs_frame() && h.due_in().is_none(), "stopped, no frames");
    assert_eq!(h.wait(Duration::from_secs(2)), 0);

    h.app_mut().on = true;
    h.frame();
    assert_eq!(h.app().ticks, 6, "the time stopped not counted");
    h.wait(Duration::from_millis(150));
    assert_eq!(h.app().ticks, 7);
  }

  /// Last asked in a pass between frames, then not by the frame after it: stopped, so asked
  /// again in a pass it starts over, the time between not counted.
  #[test]
  fn a_frame_after_a_pass_that_asked_stops_it() {
    let mut h = Harness::new(Counter::default(), Size::new(200.0, 100.0), 1.0);
    // A click runs the view once to deliver it, between frames.
    let pass = |h: &mut Harness<Counter>, on: bool| {
      h.app_mut().on = on;
      h.click_id(Id::of("button"));
    };
    pass(&mut h, true);
    h.app_mut().on = false;
    h.frame();
    h.advance(Duration::from_secs(2));
    pass(&mut h, true);
    assert_eq!(h.app().ticks, 0, "the stopped time not counted");
  }

  /// A longer period, asked while it runs, starts it over: nothing counted from the shorter
  /// one's periods, then one tick a longer period.
  #[test]
  fn another_period_starts_it_over() {
    let mut h =
      Harness::new(Counter { on: true, ..Counter::default() }, Size::new(200.0, 100.0), 1.0);
    h.wait(Duration::from_millis(550));
    assert_eq!(h.app().ticks, 5);

    h.app_mut().slow = Some(Duration::from_secs(1));
    h.frame();
    assert_eq!(h.app().ticks, 5);
    h.wait(Duration::from_millis(1050));
    assert_eq!(h.app().ticks, 6);
  }
}
