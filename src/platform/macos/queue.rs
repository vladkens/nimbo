// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Work for the main thread from any thread, run in order by a version-0 source on the main run
//! loop in its common modes, not as main-queue blocks. The main queue is serial: work that runs a
//! nested loop from a block of it (an app-modal alert's `runModal`, a context menu a timer's frame
//! opens) held every block behind it, timers and frames too, until that loop ended. A source's
//! perform is a plain run-loop callout: the loop it runs performs the source again, and the work
//! queued behind goes on there.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use dispatch2::{DispatchQoS, DispatchQueue, DispatchTime, GlobalQueueIdentifier};
use objc2_core_foundation::{
  CFRetained, CFRunLoop, CFRunLoopSource, CFRunLoopSourceContext, kCFRunLoopCommonModes,
};

type Job = Box<dyn FnOnce() + Send>;

/// Runs `f` on the main thread after `delay`, after the work already queued, in every mode of
/// the main run loop (a menu tracking, a modal panel), also inside a nested loop that posted work
/// runs.
pub(super) fn post(delay: Duration, f: Job) {
  static MAIN: OnceLock<&Queue> = OnceLock::new();
  let main = MAIN.get_or_init(|| Queue::new(CFRunLoop::main().expect("nimbo: no main run loop")));
  main.after(delay, f);
}

/// The jobs for one run loop and the source that runs them there (set once it is made: it reads
/// the queue).
struct Queue {
  run_loop: CFRetained<CFRunLoop>,
  source: OnceLock<CFRetained<CFRunLoopSource>>,
  jobs: Mutex<VecDeque<Job>>,
}

// SAFETY: CoreFoundation's run loops and their sources are thread-safe: any thread signals or
// wakes them; the jobs are `Send` and behind a lock.
unsafe impl Send for Queue {}
unsafe impl Sync for Queue {}

impl Queue {
  /// A queue on `run_loop`, never freed: its source reads it.
  fn new(run_loop: CFRetained<CFRunLoop>) -> &'static Self {
    let q: &'static Self =
      Box::leak(Box::new(Self { run_loop, source: OnceLock::new(), jobs: Mutex::default() }));
    let info = std::ptr::from_ref(q).cast_mut().cast::<c_void>();
    let mut cx = CFRunLoopSourceContext {
      version: 0,
      info,
      retain: None,
      release: None,
      copyDescription: None,
      equal: None,
      hash: None,
      schedule: None,
      cancel: None,
      perform: Some(perform),
    };
    // SAFETY: a version-0 context, copied by the call.
    let source = unsafe { CFRunLoopSource::new(None, 0, &mut cx) };
    let source = source.expect("nimbo: CFRunLoopSourceCreate failed");
    q.run_loop.add_source(Some(q.source.get_or_init(|| source)), unsafe { kCFRunLoopCommonModes });
    q
  }

  fn signal(&self) {
    if let Some(source) = self.source.get() {
      source.signal();
    }
  }

  fn push(&self, f: Job) {
    self.jobs.lock().unwrap_or_else(|e| e.into_inner()).push_back(f);
    self.signal();
    self.run_loop.wake_up();
  }

  /// Pushes `f` after `delay`, timed on a background queue that no nested loop holds.
  fn after(&'static self, delay: Duration, f: Job) {
    if delay.is_zero() {
      return self.push(f);
    }

    let when = DispatchTime::try_from(delay).unwrap_or(DispatchTime::NOW);
    let queue = DispatchQueue::global_queue(GlobalQueueIdentifier::QualityOfService(
      DispatchQoS::UserInteractive,
    ));
    let _ = queue.after(when, move || self.push(f));
  }

  /// The next job, the source signalled again while more wait: a nested loop the job runs takes
  /// them.
  fn next(&self) -> Option<Job> {
    let mut jobs = self.jobs.lock().unwrap_or_else(|e| e.into_inner());
    let job = jobs.pop_front();
    if !jobs.is_empty() {
      self.signal();
    }

    job
  }

  fn len(&self) -> usize {
    self.jobs.lock().unwrap_or_else(|e| e.into_inner()).len()
  }
}

/// A [Queue]'s perform: the jobs queued when it came, not those they queue (a job posting itself
/// again lets the loop's events in between).
unsafe extern "C-unwind" fn perform(info: *mut c_void) {
  // SAFETY: the leaked queue the source was made with.
  let q = unsafe { &*info.cast::<Queue>() };
  for _ in 0..q.len() {
    let Some(job) = q.next() else { return };
    job();
  }
}

#[cfg(test)]
mod tests {
  use std::sync::Arc;

  use objc2_core_foundation::{CFRunLoopRunResult, CFString};

  use super::*;

  /// Work posted while a job runs a nested loop in another mode, as `runModal` does, runs in
  /// it: the job queued behind that one, one posted from another thread and a delayed one.
  #[test]
  fn a_job_in_a_nested_loop_holds_nothing() {
    let modal = || CFString::from_static_str("NSModalPanelRunLoopMode");
    let rl = CFRunLoop::current().unwrap();
    rl.add_common_mode(Some(&modal()));
    let q = Queue::new(rl);
    let log = Arc::new(Mutex::new(Vec::new()));
    let say = |s: &'static str| {
      let log = log.clone();
      Box::new(move || log.lock().unwrap().push(s)) as Job
    };

    let (thread, later, l) = (say("thread"), say("later"), log.clone());
    q.push(Box::new(move || {
      l.lock().unwrap().push("modal");
      std::thread::spawn(move || q.push(thread));
      q.after(Duration::from_millis(30), later);
      for _ in 0..200 {
        if l.lock().unwrap().len() == 4 {
          break;
        }

        CFRunLoop::run_in_mode(Some(&modal()), 0.01, true);
      }
    }));
    q.push(say("behind"));
    let mode = unsafe { objc2_core_foundation::kCFRunLoopDefaultMode };
    assert_eq!(CFRunLoop::run_in_mode(mode, 1.0, true), CFRunLoopRunResult::HandledSource);
    let mut log = log.lock().unwrap().clone();
    log[1..].sort();
    assert_eq!(log, ["modal", "behind", "later", "thread"]);
  }

  /// A job that posts itself again runs once per perform: the loop gets back in between.
  #[test]
  fn a_job_posted_by_a_job_waits_for_the_next_perform() {
    let q = Queue::new(CFRunLoop::current().unwrap());
    let runs = Arc::new(Mutex::new(0));
    fn again(q: &'static Queue, runs: Arc<Mutex<u32>>) {
      q.push(Box::new(move || {
        *runs.lock().unwrap() += 1;
        again(q, runs);
      }));
    }

    again(q, runs.clone());
    let mode = unsafe { objc2_core_foundation::kCFRunLoopDefaultMode };
    CFRunLoop::run_in_mode(mode, 1.0, true);
    assert_eq!(*runs.lock().unwrap(), 1);
  }
}
