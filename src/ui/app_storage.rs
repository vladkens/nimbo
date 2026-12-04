// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A view's controls bound to the app's settings ([Ui::app_storage]), as SwiftUI's `@AppStorage`
//! in a `Toggle`: the store is the environment's ([UserDefaults::standard] unless a container or
//! the window put another), and a window that read it redraws when a value changes elsewhere.

use std::sync::Arc;

use super::{EnvironmentValue, Id, Ui};
use crate::defaults::{AppStorage, Stored, UserDefaults, Watcher};

/// [UserDefaults::standard] where neither a container ([Ui::environment]) nor the window
/// ([Ui::set_environment]) put a store of the app's own.
impl EnvironmentValue for UserDefaults {
  fn default_value(_: &Ui) -> Self {
    UserDefaults::standard()
  }
}

impl Ui<'_> {
  /// `key`'s value for `f` to edit, as SwiftUI's `@AppStorage` bound to a control: the switch in
  /// `ui.app_storage(&WRAP, |ui, on| ui.toggle(on, "Wrap"))` shows it, what it leaves is set; a
  /// window that reads the store redraws when a value changes, here or elsewhere.
  pub fn app_storage<T: Stored, R>(
    &mut self,
    key: &AppStorage<T>,
    f: impl FnOnce(&mut Self, &mut T) -> R,
  ) -> R {
    let store = self.environment_value::<UserDefaults>();
    let waker = self.waker().clone();
    // Kept while the window reads a store: dropped, the stores let it go.
    let watcher = self.state::<Option<Watcher>>(Id::of("nimbo.app_storage"));
    let watcher = watcher.get_or_insert_with(|| Arc::new(move || waker.wake()));
    store.watch(watcher);

    let mut v = store.get(key);
    let was = v.clone();
    let r = f(self, &mut v);
    if v != was {
      store.set(key, v);
    }

    r
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::app::App;
  use crate::scene::Size;
  use crate::{Harness, Id};

  const WRAP: AppStorage<bool> = AppStorage::new("wrap", false);

  /// Two switches bound to one key, in the store put for the window, else the standard; what
  /// each showed in the last frame.
  #[derive(Default)]
  struct Two {
    store: Option<UserDefaults>,
    shown: (bool, bool),
  }

  impl App for Two {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_environment(self.store.clone());
      self.shown.0 = ui.app_storage(&WRAP, |ui, on| {
        ui.id("a").toggle(on, "A");
        *on
      });
      self.shown.1 = ui.app_storage(&WRAP, |ui, on| {
        ui.id("b").toggle(on, "B");
        *on
      });
    }
  }

  fn window(store: Option<UserDefaults>) -> Harness<Two> {
    let mut h = Harness::new(Two { store, ..Two::default() }, Size::new(200.0, 100.0), 1.0);
    h.frame();
    h
  }

  /// A click on one switch sets the key in the standard store: both switches show it.
  #[test]
  fn a_switch_bound_to_a_key() {
    let mut h = window(None);
    assert_eq!(h.app().shown, (false, false));
    assert!(h.click_id(Id::of("a")));
    h.frame();
    assert!(UserDefaults::standard().get(&WRAP));
    assert_eq!(h.app().shown, (true, true));
    UserDefaults::standard().remove(&WRAP);
  }

  /// A change in one window redraws another that reads the store, also one set from code; a
  /// window on a store of its own hears nothing of it.
  #[test]
  fn another_window_redraws() {
    let (mut one, mut two) = (window(None), window(None));
    let dir = std::env::temp_dir().join(format!("nimbo-app-storage-{}", std::process::id()));
    let mut apart = window(Some(UserDefaults::open(dir.join("settings.json"))));
    assert!(one.click_id(Id::of("b")));
    assert!(two.needs_frame());
    assert!(!apart.needs_frame());
    two.frame();
    assert_eq!(two.app().shown, (true, true));

    UserDefaults::standard().set(&WRAP, false);
    assert!(one.needs_frame() && two.needs_frame());
    one.frame();
    assert_eq!(one.app().shown, (false, false));
    assert!(!apart.needs_frame());
    _ = std::fs::remove_dir_all(&dir);
  }
}
