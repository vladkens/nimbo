// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! SIGTERM on macOS (a `kill`, launchd's `launchctl bootout`, a shutdown's last word): while the
//! loop runs, the app quits as [crate::Main::quit] does, its quit hook running, rather than being
//! killed. A handler that does nothing keeps the signal from killing (an ignored one would be
//! ignored by the processes the app starts too), and a dispatch source, which hears the signal
//! whatever its handler, posts the quit to the main run loop ([super::queue]): no AppKit call in a
//! signal handler. Once the loop stops the signal kills again, so a second one ends a quit hook
//! that hangs.

use std::cell::{Cell, RefCell};
use std::ffi::c_int;
use std::time::Duration;

use block2::RcBlock;
use dispatch2::{
  _dispatch_source_type_signal, DispatchObject, DispatchQoS, DispatchQueue, DispatchRetained,
  DispatchSource, GlobalQueueIdentifier,
};

use super::app::post;

const SIGTERM: c_int = 15;

/// A `sighandler_t`: `SIG_DFL` (0), `SIG_IGN` (1) or a handler.
type Handler = usize;

unsafe extern "C" {
  fn signal(sig: c_int, handler: Handler) -> Handler;
}

thread_local! {
  /// SIGTERM caught while the loop runs.
  static TERM: RefCell<Option<Caught>> = const { RefCell::new(None) };
  /// SIGTERM came: the system quits the app.
  static ENDS: Cell<bool> = const { Cell::new(false) };
}

/// SIGTERM quits the app from the loop, its quit hook running, rather than killing it.
pub(super) fn catch_term() {
  ENDS.set(false);
  let caught = Caught::new(|| post(Duration::ZERO, Box::new(on_term)));
  TERM.set(Some(caught));
}

/// The loop stopped: SIGTERM ends the process again.
pub(super) fn let_term() {
  TERM.take();
}

fn on_term() {
  // Late, once the loop stopped: nothing to quit.
  if TERM.with_borrow(Option::is_some) {
    ENDS.set(true);
    super::shell::quit();
  }
}

/// The system quits the app ([crate::Main::terminating]).
pub(super) fn ends() -> bool {
  ENDS.get()
}

/// SIGTERM going to a function, off the main thread, rather than ending the process, until
/// dropped: then the handler from before again.
struct Caught {
  source: DispatchRetained<DispatchSource>,
  old: Handler,
}

impl Caught {
  fn new(f: impl Fn() + Send + 'static) -> Self {
    let ty = (&raw const _dispatch_source_type_signal).cast_mut();
    let queue =
      DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(DispatchQoS::Utility));
    // SAFETY: a signal source takes the signal's number and no mask.
    let source = unsafe { DispatchSource::new(ty, SIGTERM as usize, 0, Some(&queue)) };
    let block = RcBlock::new(f);
    // SAFETY: dispatch copies the block; `f` may run on any thread.
    unsafe { source.set_event_handler_with_block(RcBlock::as_ptr(&block)) };
    // Heard before the signal stops killing: one in between kills, none is lost.
    source.activate();
    // SAFETY: a handler that touches nothing is async-signal-safe.
    let old = unsafe { signal(SIGTERM, ignore as extern "C" fn(c_int) as Handler) };
    Self { source, old }
  }
}

impl Drop for Caught {
  fn drop(&mut self) {
    // SAFETY: the handler the process had before.
    unsafe { signal(SIGTERM, self.old) };
    self.source.cancel();
  }
}

extern "C" fn ignore(_: c_int) {}

#[cfg(test)]
mod tests {
  use std::process::Command;
  use std::sync::mpsc;

  use super::*;

  unsafe extern "C" {
    fn kill(pid: c_int, sig: c_int) -> c_int;
  }

  const CHILD: &str = "NIMBO_TERM_CHILD";

  /// A SIGTERM to the process goes to the function rather than ending it. In a process of its
  /// own (this test run again): libtest's other threads share this one.
  #[test]
  fn sigterm_is_caught_rather_than_killing() {
    if std::env::var_os(CHILD).is_some() {
      let (tx, rx) = mpsc::channel();
      let caught = Caught::new(move || tx.send(()).unwrap());
      // SAFETY: SIGTERM to this process, whose handler is ours now.
      unsafe { kill(std::process::id() as c_int, SIGTERM) };
      let heard = rx.recv_timeout(Duration::from_secs(5)).is_ok();
      drop(caught);
      std::process::exit(if heard { 0 } else { 3 });
    }

    let path = module_path!().split_once("::").map_or("", |(_, p)| p);
    let name = format!("{path}::sigterm_is_caught_rather_than_killing");
    let exe = std::env::current_exe().unwrap();
    let out = Command::new(exe).args(["--exact", &name]).env(CHILD, "1").output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", out.status);
  }
}
