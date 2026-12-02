// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Picking one of a few items ([Ui::pick_behavior]): tabs, a picker's segments, the toolbar's
//! tabs; their looks are `Tabs`, the picker styles over [super::PickerConfiguration::segments]
//! and `Ui::toolbar_tabs`.

use crate::ui::{Behavior, Id, Role, State, Ui};

impl Ui<'_> {
  /// One of `n` items picked by a click on `item(i)` or the arrows while `id` is focused: tabs, a
  /// segmented control. `at` is the picked one; `changed` when it moved. Read as a tab list, the
  /// picked tab selected and active; a look refines them (a segmented control's radio buttons).
  pub fn pick_behavior(
    &mut self,
    id: Id,
    n: usize,
    item: impl Fn(usize) -> Id,
    at: &mut Option<usize>,
  ) -> Behavior {
    let (off, was) = (self.begin(id, Role::TabList), *at);
    if off.is_none() {
      // Right and Down to the next item.
      let [x, y] = self.arrows(id);
      let step = x + y;
      if step != 0 && n > 0 {
        let i = at.map_or(0, |i| (i as i32 + step).clamp(0, n as i32 - 1));
        *at = Some(i as usize);
      }

      for i in 0..n {
        if self.clicked(item(i)) {
          *at = Some(i);
        }
      }
    }

    for i in 0..n {
      self.a11y(item(i), Role::Tab).state(State::Selected, *at == Some(i));
    }

    // The picked one has the cursor: a reader follows it as the arrows move it.
    if let Some(a) = self.a11y_of(id) {
      a.active(at.map(&item));
    }

    off.unwrap_or_else(|| Behavior { changed: *at != was, ..self.pointer_state(id) })
  }
}
