// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! nimbo's diagnostics, through the `log` facade so an app's own logger keeps them: `say!(Warn,
//! "paste: {why}")` goes to the app's logger when it takes the level and the target (the module
//! that says it, as `nimbo::paste`), else to stderr as `nimbo: <line>`, as with no logger at all.
//! A loss or a failure is `Warn` (`Error` when the app can't go on), a trace an env variable turns
//! on `Debug`, one said each frame `Trace`.

use log::{Level, Metadata};

/// Whether the app's logger takes a line at `level` from `target`: no logger, or one that leaves
/// the level or the target out, sends it to stderr instead.
pub(crate) fn logged(level: Level, target: &str) -> bool {
  level <= log::STATIC_MAX_LEVEL
    && level <= log::max_level()
    && log::logger().enabled(&Metadata::builder().level(level).target(target).build())
}

/// A line at the `log::Level` named first, formatted as `format!` does, to the app's logger or
/// to stderr ([logged]).
macro_rules! say {
  ($level:ident, $($arg:tt)+) => {
    match $crate::diag::logged(::log::Level::$level, ::core::module_path!()) {
      true => ::log::log!(::log::Level::$level, $($arg)+),
      false => ::std::eprintln!("nimbo: {}", ::core::format_args!($($arg)+)),
    }
  };
}

pub(crate) use say;

#[cfg(test)]
mod tests {
  use std::sync::Mutex;

  use log::{LevelFilter, Log, Record};

  use super::*;

  /// The lines of this module's target up to warn; every other line it leaves to stderr, so the
  /// crate's other tests, running alongside once it is the logger, print as before.
  struct Sink(Mutex<Vec<String>>);

  impl Log for Sink {
    fn enabled(&self, m: &Metadata) -> bool {
      m.target() == module_path!() && m.level() <= Level::Warn
    }

    fn log(&self, r: &Record) {
      if self.enabled(r.metadata()) {
        self.0.lock().unwrap().push(r.args().to_string());
      }
    }

    fn flush(&self) {}
  }

  static SINK: Sink = Sink(Mutex::new(Vec::new()));

  // The only test that sets the process's logger, which can be set once.
  #[test]
  fn lines_go_to_the_logger_that_takes_them_else_to_stderr() {
    assert!(!logged(Level::Error, module_path!()), "no logger: stderr");

    log::set_logger(&SINK).unwrap();
    log::set_max_level(LevelFilter::Trace);
    let n = 2;
    say!(Warn, "lost {n}");
    say!(Debug, "a trace");
    assert_eq!(*SINK.0.lock().unwrap(), ["lost 2"]);

    assert!(logged(Level::Warn, module_path!()));
    assert!(!logged(Level::Debug, module_path!()), "a level the logger leaves out: stderr");
    assert!(!logged(Level::Warn, "nimbo::paste"), "a target the logger leaves out: stderr");

    log::set_max_level(LevelFilter::Error);
    assert!(!logged(Level::Warn, module_path!()), "past the max level: stderr");
    log::set_max_level(LevelFilter::Trace);
  }
}
