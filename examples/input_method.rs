// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The gallery's input method, and a command line to drive it from a terminal
//! (`nimbo::input_method`): started by macOS from its bundle (no arguments), it serves;
//! `scripts/input-method.py` builds the bundle, `Gallery Input.app`, beside it, the gallery's
//! Insert into an app block finds it there.
//!
//! `input_method <bundle> status | install | enable | client | insert <text> | uninstall`, and
//! `input_method info-plist <id> <name> <executable> <version>`, which the script writes into the
//! bundle. Text Input Sources wants the GUI session: over SSH, run it with `launchctl asuser`.
//! `\n` in the text is a newline.

use std::path::Path;
use std::time::{Duration, Instant};

use nimbo::input_method::{self, InputMethod, Status};

fn main() {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let args: Vec<&str> = args.iter().map(String::as_str).collect();
  match args[..] {
    [] => {
      eprintln!("input_method: {}", input_method::serve());
      std::process::exit(1);
    }
    ["info-plist", id, name, exe, version] => {
      print!("{}", input_method::info_plist(id, name, exe, version));
    }
    [path, ref command @ ..] => {
      let im = InputMethod::at(Path::new(path)).unwrap_or_else(|e| fail(&e.to_string()));
      run(&im, command);
    }
  }
}

fn run(im: &InputMethod, command: &[&str]) {
  match command {
    ["status"] => println!("{:?}", im.status()),
    ["install"] => {
      im.install().unwrap_or_else(|e| fail(&e.to_string()));
      // Over a running build, nimbo starts the new one and selects it again from the run loop.
      turn(Duration::from_secs(2));
    }
    ["enable"] => enable(im),
    ["uninstall"] => im.uninstall().unwrap_or_else(|e| fail(&e.to_string())),
    ["client"] => match im.client() {
      Ok(c) => println!("{} secure={}", c.bundle_id, c.secure),
      Err(e) => fail(&e.to_string()),
    },
    ["insert", text] => match im.insert(&text.replace("\\n", "\n")) {
      Ok(i) => {
        let took = i.took.as_secs_f64() * 1000.0;
        println!(
          "{} confirmed={} secure={} {took:.1}ms",
          i.client.bundle_id, i.confirmed, i.client.secure
        )
      }
      Err(e) => fail(&format!("{e:?}")),
    },
    _ => fail("usage: input_method <bundle> status|install|enable|client|insert <text>|uninstall"),
  }
}

/// Enables it and waits, the run loop turning, up to two minutes for the person's Allow and the
/// selection after it.
fn enable(im: &InputMethod) {
  let start = Instant::now();
  let mut asked = false;
  while start.elapsed() < Duration::from_secs(120) {
    match im.status() {
      Status::Ready => return println!("Ready after {:.1}s", start.elapsed().as_secs_f64()),
      Status::Disabled if asked => {}
      _ => {
        let now = im.enable().unwrap_or_else(|e| fail(&e.to_string()));
        println!("enable: {now:?}");
        asked = true;
      }
    }

    turn(Duration::from_millis(250));
  }

  fail("not allowed within two minutes");
}

/// Runs the main run loop for `d`: nimbo's waits for System Settings to quit and for the Allow
/// are posted to it.
#[cfg(target_os = "macos")]
fn turn(d: Duration) {
  use objc2_core_foundation::{CFRunLoop, kCFRunLoopDefaultMode};
  // SAFETY: the default mode's constant.
  CFRunLoop::run_in_mode(unsafe { kCFRunLoopDefaultMode }, d.as_secs_f64(), false);
}

#[cfg(not(target_os = "macos"))]
fn turn(d: Duration) {
  std::thread::sleep(d);
}

fn fail(why: &str) -> ! {
  eprintln!("input_method: {why}");
  std::process::exit(1);
}
