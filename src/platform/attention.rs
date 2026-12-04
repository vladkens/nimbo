// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The attention requests open ([crate::Main::request_attention]) where the OS keeps none of its
//! own (Windows' flashing buttons, Linux's urgency): their ids, and what the windows show while
//! they are open, a critical request's mark over an informational one's. Portable, for its tests.

use std::cell::RefCell;

use crate::shell::UserAttentionType;

/// How the windows show what is open: the OS's `apply`, a fake in tests.
pub(crate) type Apply = fn(Option<UserAttentionType>);

#[derive(Default)]
struct Requests {
  open: Vec<(i64, UserAttentionType)>,
  last: i64,
}

impl Requests {
  /// What the windows show: a critical request's mark while one is open, else an informational's.
  fn shown(&self) -> Option<UserAttentionType> {
    let kinds = || self.open.iter().map(|r| r.1);
    kinds().find(|&k| k == UserAttentionType::Critical).or_else(|| kinds().next())
  }
}

thread_local! {
  static REQUESTS: RefCell<Requests> = RefCell::default();
}

/// A request of `kind` opens: the windows show it again, even as they showed it already (a new
/// message flashes anew); its id.
pub(crate) fn request(kind: UserAttentionType, apply: Apply) -> i64 {
  let (id, shown) = REQUESTS.with_borrow_mut(|r| {
    r.last += 1;
    r.open.push((r.last, kind));
    (r.last, r.shown())
  });
  apply(shown);
  id
}

/// Request `id` ends: the windows show what is still open, when that changed.
pub(crate) fn cancel(id: i64, apply: Apply) {
  let (was, now) = REQUESTS.with_borrow_mut(|r| {
    let was = r.shown();
    r.open.retain(|o| o.0 != id);
    (was, r.shown())
  });
  if was != now {
    apply(now);
  }
}

/// The app came to the front: every request ends, and the windows show none if they showed one.
pub(crate) fn activated(apply: Apply) {
  if !REQUESTS.with_borrow_mut(|r| std::mem::take(&mut r.open)).is_empty() {
    apply(None);
  }
}

#[cfg(test)]
mod tests {
  use std::cell::RefCell;

  use super::*;
  use crate::shell::UserAttentionType::{Critical, Informational};

  thread_local! {
    static SHOWN: RefCell<Vec<Option<UserAttentionType>>> = const { RefCell::new(Vec::new()) };
  }

  fn apply(k: Option<UserAttentionType>) {
    SHOWN.with_borrow_mut(|s| s.push(k));
  }

  /// Each request shows anew with its own id; a critical one's mark stays over an informational
  /// one's until it ends, and the last to end takes the mark with it.
  #[test]
  fn the_strongest_request_open_shows() {
    let a = request(Informational, apply);
    let b = request(Critical, apply);
    let c = request(Informational, apply);
    assert!(a < b && b < c);
    assert_eq!(SHOWN.take(), [Some(Informational), Some(Critical), Some(Critical)]);

    cancel(c, apply);
    assert_eq!(SHOWN.take(), [], "the critical one shows still");
    cancel(b, apply);
    cancel(b, apply);
    cancel(a, apply);
    assert_eq!(SHOWN.take(), [Some(Informational), None]);
  }

  /// The app coming to the front ends every request: their ids cancel nothing after, and a new
  /// request shows alone.
  #[test]
  fn coming_to_the_front_ends_them_all() {
    let a = request(Critical, apply);
    request(Informational, apply);
    activated(apply);
    activated(apply);
    assert_eq!(SHOWN.take(), [Some(Critical), Some(Critical), None]);

    let b = request(Informational, apply);
    cancel(a, apply);
    assert_eq!(SHOWN.take(), [Some(Informational)]);
    cancel(b, apply);
    assert_eq!(SHOWN.take(), [None]);
  }
}
