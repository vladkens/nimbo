// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! One instance of the app: the first launch holds a lock in its folder while it runs and takes
//! one-line messages from other processes (a second launch's [OPEN], an uninstaller's [QUIT],
//! the app's own); a second launch finds it, sends what it wanted and ends. Its [OPEN] carries
//! what its command line opens the app with ([crate::open::OPEN_ARG]), which reaches
//! [Main::on_open] in the instance: how a document or a link opened on Windows and Linux, which
//! start a process for each, reaches the app that runs.
//!
//! | | the lock | where messages come |
//! |---|---|---|
//! | macOS | `instance.lock` in the folder | a Unix socket, `$TMPDIR/nimbo-<hash>.sock` |
//! | Linux | the same | a Unix socket, `$XDG_RUNTIME_DIR/nimbo-<hash>.sock` |
//! | Windows | the same | a named pipe, `\\.\pipe\nimbo-<hash>`, for this user only |
//!
//! The folder is the app's data folder ([crate::paths::data_dir]), or one given to the `*_in`
//! variants (a dev build, a test). The OS lets the lock go however the process ends, and a dead
//! instance's socket is replaced. A launch claims before the loop and hands the instance to
//! [Main::serve], which keeps it while the loop runs:
//!
//! ```no_run
//! use nimbo::instance::{self, Claim};
//! use nimbo::{AppInfo, Presence};
//!
//! const INFO: AppInfo = AppInfo::new("com.example.app", "App");
//! let instance = match instance::claim(&INFO) {
//!   Ok(Claim::Primary(instance)) => Some(instance),
//!   Ok(Claim::Running) => return instance::send(&INFO, instance::OPEN).unwrap_or_default(),
//!   Err(_) => None,
//! };
//!
//! nimbo::app(INFO, |main| {
//!   // A second launch's "open" runs this, as a reopen from the Dock does.
//!   main.on_reopen(|_main| { /* show the settings */ });
//!   // "quit" quits after the handler; the app's own messages come here.
//!   if let Some(instance) = instance {
//!     _ = main.serve(instance, |_main, msg| eprintln!("message: {}", msg.name));
//!   }
//! });
//! ```
//!
//! Ported from wavo-app's `src/ctl.rs` and `quit_and_wait` in `src/cli.rs` (vladkens, MIT,
//! <https://github.com/vladkens/wavo-app>).

use std::fs::{self, TryLockError};
use std::io::{self, ErrorKind};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(doc)]
use crate::Main;
use crate::open::{self, Opened};
use crate::platform::instance as imp;
use crate::{AppInfo, paths};

/// Shows the app: what a second launch sends. [Main::serve] runs [Main::on_reopen]'s hook for it,
/// or [Main::on_open]'s with what the launch's command line opens.
pub const OPEN: &str = "open";
/// Quits the app, for [quit_and_wait]: [Main::serve] runs [Main::quit] after the app's handler.
pub const QUIT: &str = "quit";

/// The lock's file in the instance's folder.
const LOCK: &str = "instance.lock";
/// How long [send_in] may take: the instance may still be starting, and on Windows the pipe
/// may serve another sender, then the instance reads the line.
const SEND_WAIT: Duration = Duration::from_secs(3);
/// How long a sender tries while the lock is held but nothing takes the message: an instance
/// that started at the same time has yet to listen.
const STARTING: Duration = Duration::from_secs(1);
/// How long a sender may take to send its line.
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(1);
/// The longest line taken: a message, an activation token and what it opens. A launch's longer
/// list goes in several.
pub(crate) const MAX_LINE: usize = 64 * 1024;

/// What [claim] found.
pub enum Claim {
  /// This process is the app's instance until it is dropped: hand it to [Main::serve].
  Primary(Instance),
  /// Another process is: [send] it what this launch wanted.
  Running,
}

/// The app's one instance: its lock and the place messages come to, let go when dropped.
pub struct Instance(imp::Server);

impl Instance {
  /// Calls `on` with each message, on a thread of its own; once.
  pub(crate) fn listen(&mut self, on: impl Fn(Message) + Send + 'static) -> io::Result<()> {
    self.0.serve(move |line| {
      if let Some(cmd) = Message::parse(line) {
        on(cmd);
      }
    })
  }
}

/// A message from another process, sent as one line: `<name>`, `<name>\t<token>`, or with what
/// it opens after them as URIs, `<name>\t<token>\t<uri>\t<uri>` (the token may be empty), none
/// with a tab or a line break in it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Message {
  /// What it asks: [OPEN], [QUIT] or the app's own.
  pub name: String,
  /// The desktop's activation token the sender was started with (`XDG_ACTIVATION_TOKEN` on
  /// Wayland, `DESKTOP_STARTUP_ID` on X11), which lets a window come to the front for it: while
  /// [Main::serve]'s handler runs, [Main::open] and [crate::Window::front] use it (Linux).
  pub token: Option<String>,
  /// What [OPEN] opens ([Main::on_open]).
  pub(crate) opened: Vec<Opened>,
}

impl Message {
  /// `name` sent by this process, with the token it was started with; [OPEN] with what its
  /// command line opens.
  fn new(name: &str) -> Self {
    let env = |k| std::env::var(k).ok().filter(|t: &String| !t.is_empty());
    let token = env("XDG_ACTIVATION_TOKEN").or_else(|| env("DESKTOP_STARTUP_ID"));
    let opened = if name == OPEN { open::args(std::env::args_os()) } else { Vec::new() };
    Self { name: name.into(), token, opened }
  }

  /// The lines sent, one unless what it opens takes more; `None` when the name can't be one. A
  /// token that can't be, or makes the line too long, is left out, and so is an item that alone
  /// would.
  fn lines(&self) -> Option<Vec<String>> {
    let plain = |s: &str| !s.trim().is_empty() && !s.contains(['\t', '\n', '\r']);
    if !plain(&self.name) || self.name.len() >= MAX_LINE {
      return None;
    }

    let fits = |t: &&str| plain(t) && self.name.len() + t.len() + 2 <= MAX_LINE;
    // The token's place, empty without one.
    let head = format!("{}\t{}", self.name, self.token.as_deref().filter(fits).unwrap_or_default());
    let uris = self.opened.iter().filter_map(Opened::to_uri);
    // `\t` and the line break after the head.
    let uris = uris.filter(|u| head.len() + u.len() + 2 <= MAX_LINE);
    let (mut lines, mut line) = (Vec::new(), head.clone());
    for uri in uris {
      if line.len() + uri.len() + 2 > MAX_LINE {
        lines.push(line + "\n");
        line = head.clone();
      }

      line = line + "\t" + &uri;
    }

    // A bare message as it was: `open`, `open\t<token>`.
    if line == head {
      line = head.trim_end_matches('\t').into();
    }

    lines.push(line + "\n");
    Some(lines)
  }

  /// The first line of what was read, its line break optional.
  fn parse(read: &str) -> Option<Self> {
    let line = read.lines().next().unwrap_or_default();
    let mut fields = line.split('\t');
    let name = fields.next().unwrap_or_default().trim();
    let token = fields.next().filter(|t| !t.is_empty()).map(String::from);
    let opened = fields.filter(|u| !u.is_empty()).map(Opened::uri).collect();
    (!name.is_empty()).then(|| Self { name: name.into(), token, opened })
  }
}

/// Becomes the app's one instance unless another process is: [claim_in] its data folder
/// ([crate::paths::data_dir]), made if missing.
pub fn claim(app: &AppInfo) -> io::Result<Claim> {
  let dir = paths::data_dir(app.id);
  fs::create_dir_all(&dir)?;
  claim_in(&dir)
}

/// Becomes the instance for the folder `dir`, which exists, unless another process is: the lock
/// `instance.lock` in it, and the place messages come to.
pub fn claim_in(dir: &Path) -> io::Result<Claim> {
  let lock = imp::lock_file(&dir.join(LOCK))?;
  match lock.try_lock() {
    Ok(()) => Ok(Claim::Primary(Instance(imp::Server::bind(dir, lock)?))),
    Err(TryLockError::WouldBlock) => Ok(Claim::Running),
    Err(TryLockError::Error(e)) => Err(e),
  }
}

/// Sends the message `name` to the app's instance: [send_in] its data folder.
pub fn send(app: &AppInfo, name: &str) -> io::Result<()> {
  send_in(&paths::data_dir(app.id), name)
}

/// Sends the message `name` to the instance for `dir`, with this process's activation token
/// ([Message::token]), within 3 s: an instance that holds the lock but doesn't listen yet (it
/// started at the same time) is given a second; `Err` when none runs. On Windows it waits until
/// the instance has read it, and lets it come to the front: this process, in front, allows it.
pub fn send_in(dir: &Path, name: &str) -> io::Result<()> {
  deliver(dir, &Message::new(name), Instant::now() + SEND_WAIT)
}

/// Sends `cmd` by `deadline`, a line at a time, tried again for up to [STARTING] while nothing
/// takes it but an instance holds the lock.
fn deliver(dir: &Path, cmd: &Message, deadline: Instant) -> io::Result<()> {
  let bad = || io::Error::new(ErrorKind::InvalidInput, "a command is one line without tabs");
  let retry = deadline.min(Instant::now() + STARTING);
  for line in cmd.lines().ok_or_else(bad)? {
    loop {
      match imp::send(dir, &line, deadline) {
        Err(e)
          if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::ConnectionRefused)
            && Instant::now() < retry
            && running(dir).unwrap_or(false) =>
        {
          thread::sleep(Duration::from_millis(20));
        }
        sent => break sent?,
      }
    }
  }

  Ok(())
}

/// Asks the app's instance to quit ([QUIT]) and waits up to `timeout` for its lock:
/// [quit_and_wait_in] its data folder.
pub fn quit_and_wait(app: &AppInfo, timeout: Duration) -> io::Result<()> {
  quit_and_wait_in(&paths::data_dir(app.id), timeout)
}

/// Asks the instance for `dir` to quit ([QUIT], which [Main::serve] answers with [Main::quit]) and
/// waits up to `timeout` for it to let its lock go: `Ok` once none runs (at once when none did),
/// `Err` of [ErrorKind::TimedOut] while one still does; sending counts in the `timeout`. Before an
/// uninstall removes its files, from a process other than the app's.
pub fn quit_and_wait_in(dir: &Path, timeout: Duration) -> io::Result<()> {
  let deadline = Instant::now() + timeout;
  let mut asked = false;
  while running(dir)? {
    if Instant::now() >= deadline {
      return Err(io::Error::new(ErrorKind::TimedOut, "the app is still running"));
    }

    if !asked {
      asked = true;
      _ = deliver(dir, &Message::new(QUIT), deadline);
    }

    thread::sleep(Duration::from_millis(20));
  }

  Ok(())
}

/// Whether an instance holds the lock in `dir`: tried, and let go at once.
fn running(dir: &Path) -> io::Result<bool> {
  let lock = match imp::lock_file(&dir.join(LOCK)) {
    Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
    lock => lock?,
  };

  match lock.try_lock() {
    Ok(()) => Ok(false),
    Err(TryLockError::WouldBlock) => Ok(true),
    Err(TryLockError::Error(e)) => Err(e),
  }
}

/// FNV-1a, the same in every build: the instance's socket or pipe by its folder.
pub(crate) fn hash(bytes: &[u8]) -> u64 {
  bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// A line read as it comes, polled: `peek` the bytes waiting (`None` once the sender is gone),
/// `read` takes them; until a line break, [MAX_LINE] bytes or the sender's end, `None` after
/// [READ_TIMEOUT] with nothing more waiting. Windows' pipe, where a blocking read would wait for
/// a sender that sends nothing.
#[cfg(any(test, windows))]
pub(crate) fn read_polled(
  mut peek: impl FnMut() -> Option<usize>,
  mut read: impl FnMut(&mut [u8]) -> Option<usize>,
  timeout: Duration,
) -> Option<String> {
  let (deadline, mut line) = (Instant::now() + timeout, Vec::new());
  while !line.contains(&b'\n') && line.len() < MAX_LINE {
    let Some(waiting) = peek() else { break };
    if waiting == 0 {
      if Instant::now() >= deadline {
        return None;
      }

      thread::sleep(Duration::from_millis(5));
      continue;
    }

    let mut buf = [0u8; 4096];
    let Some(n) = read(&mut buf[..waiting.min(4096).min(MAX_LINE - line.len())]) else { break };
    line.extend_from_slice(&buf[..n]);
  }

  // The first line alone: what comes after is not the message's.
  line.truncate(line.iter().position(|&b| b == b'\n').map_or(line.len(), |i| i + 1));
  String::from_utf8(line).ok()
}

#[cfg(test)]
mod tests {
  use std::cell::RefCell;
  use std::collections::VecDeque;
  use std::path::PathBuf;
  use std::sync::mpsc;

  use super::*;

  /// A folder of its own under the system's temp one, removed when dropped.
  struct Dir(PathBuf);

  impl Dir {
    fn new(name: &str) -> Self {
      let dir = std::env::temp_dir().join(format!("nimbo-instance-{}-{name}", std::process::id()));
      _ = fs::remove_dir_all(&dir);
      fs::create_dir_all(&dir).unwrap();
      Self(dir)
    }
  }

  impl Drop for Dir {
    fn drop(&mut self) {
      _ = fs::remove_dir_all(&self.0);
    }
  }

  /// The instance for `dir`, its messages sent to the receiver.
  fn serve(dir: &Path) -> (Instance, mpsc::Receiver<Message>) {
    let Ok(Claim::Primary(mut instance)) = claim_in(dir) else {
      panic!("{} is taken", dir.display())
    };
    let (tx, rx) = mpsc::channel();
    instance.listen(move |cmd| _ = tx.send(cmd)).unwrap();
    (instance, rx)
  }

  fn recv(rx: &mpsc::Receiver<Message>) -> Message {
    rx.recv_timeout(Duration::from_secs(2)).unwrap()
  }

  #[test]
  fn a_second_claim_finds_the_first() {
    let dir = Dir::new("claim");
    let Ok(Claim::Primary(first)) = claim_in(&dir.0) else { panic!("not the first") };
    assert!(matches!(claim_in(&dir.0).unwrap(), Claim::Running));
    assert!(running(&dir.0).unwrap());

    drop(first);
    assert!(!running(&dir.0).unwrap(), "the lock is free");
    assert!(matches!(claim_in(&dir.0).unwrap(), Claim::Primary(_)));
  }

  #[test]
  fn commands_come_with_their_token() {
    let dir = Dir::new("send");
    let (instance, rx) = serve(&dir.0);
    let token = Some("gnome-shell/App/1234-1-host_TIME42".into());
    let open = Message { name: OPEN.into(), token, opened: vec![Opened::Url("myapp://a".into())] };
    deliver(&dir.0, &open, Instant::now() + SEND_WAIT).unwrap();
    assert_eq!(recv(&rx), open);
    send_in(&dir.0, "show settings").unwrap();
    assert_eq!(recv(&rx).name, "show settings");
    assert_eq!(send_in(&dir.0, "a\tb").unwrap_err().kind(), ErrorKind::InvalidInput);

    drop(instance);
    assert!(send_in(&dir.0, QUIT).is_err(), "gone with the instance");
  }

  #[cfg(unix)]
  #[test]
  fn a_dead_instances_socket_is_replaced() {
    let dir = Dir::new("dead");
    let path = imp::socket_path(&dir.0).unwrap();
    drop(std::os::unix::net::UnixListener::bind(&path).unwrap());
    assert!(path.exists());
    assert!(send_in(&dir.0, QUIT).is_err(), "nobody listens");

    let (_instance, rx) = serve(&dir.0);
    send_in(&dir.0, QUIT).unwrap();
    assert_eq!(recv(&rx).name, QUIT);
  }

  /// A sender that trickles bytes without a line is let go after [READ_TIMEOUT]: the next one
  /// gets through.
  #[cfg(unix)]
  #[test]
  fn a_slow_sender_does_not_hold_the_instance() {
    use std::io::Write;

    let dir = Dir::new("slow");
    let (_instance, rx) = serve(&dir.0);
    let path = imp::socket_path(&dir.0).unwrap();
    let slow = thread::spawn(move || {
      let mut s = std::os::unix::net::UnixStream::connect(path).unwrap();
      for _ in 0..6 {
        if s.write_all(b"x").is_err() {
          break;
        }

        thread::sleep(Duration::from_millis(300));
      }
    });
    thread::sleep(Duration::from_millis(50));
    send_in(&dir.0, OPEN).unwrap();
    assert_eq!(recv(&rx).name, OPEN, "the slow one dropped");
    slow.join().unwrap();
  }

  /// It waits for the instance to quit, at once when none runs, and gives up after the timeout.
  #[test]
  fn quit_and_wait_returns_once_the_lock_is_free() {
    let dir = Dir::new("quit");
    quit_and_wait_in(&dir.0, Duration::ZERO).unwrap();
    quit_and_wait_in(&dir.0.join("none"), Duration::ZERO).unwrap();

    let (instance, rx) = serve(&dir.0);
    let took = Instant::now();
    let err = quit_and_wait_in(&dir.0, Duration::from_millis(100)).unwrap_err();
    assert_eq!(err.kind(), ErrorKind::TimedOut);
    let took = took.elapsed();
    assert!(took >= Duration::from_millis(100) && took < Duration::from_millis(600), "{took:?}");
    assert_eq!(recv(&rx).name, QUIT);

    // The app quits on it, from its loop.
    let app = thread::spawn(move || {
      assert_eq!(recv(&rx).name, QUIT);
      drop(instance);
    });
    quit_and_wait_in(&dir.0, Duration::from_secs(5)).unwrap();
    app.join().unwrap();
    assert!(matches!(claim_in(&dir.0).unwrap(), Claim::Primary(_)));
  }

  /// A second launch that finds the lock taken before the first listens (both started at once)
  /// waits for it.
  #[test]
  fn a_send_waits_for_an_instance_that_is_starting() {
    let dir = Dir::new("starting");
    let lock = imp::lock_file(&dir.0.join(LOCK)).unwrap();
    lock.try_lock().unwrap();
    let path = dir.0.clone();
    let first = thread::spawn(move || {
      thread::sleep(Duration::from_millis(200));
      let mut instance = Instance(imp::Server::bind(&path, lock).unwrap());
      let (tx, rx) = mpsc::channel();
      instance.listen(move |cmd| _ = tx.send(cmd)).unwrap();
      (instance, rx)
    });
    send_in(&dir.0, OPEN).unwrap();
    let (_instance, rx) = first.join().unwrap();
    assert_eq!(recv(&rx).name, OPEN);
  }

  #[test]
  fn lines_round_trip() {
    let cmd = |name: &str, token: Option<&str>| Message {
      name: name.into(),
      token: token.map(String::from),
      opened: Vec::new(),
    };
    let line = |c: &Message| c.lines().map(|l| l.concat());
    for c in
      [cmd("open", None), cmd("open", Some("x11-123_TIME9")), cmd("show settings", Some("t"))]
    {
      let l = line(&c).unwrap();
      assert!(l.ends_with('\n') && l.matches('\n').count() == 1, "{l:?}");
      assert_eq!(Message::parse(&l), Some(c.clone()));
    }

    assert_eq!(line(&cmd("open", Some("t"))).unwrap(), "open\tt\n");
    assert_eq!(Message::parse("open\r\n"), Some(cmd("open", None)), "a Windows line");
    assert_eq!(Message::parse(" quit "), Some(cmd("quit", None)), "no line break");
    assert_eq!(Message::parse("open\t"), Some(cmd("open", None)));
    assert_eq!(Message::parse("open\tt\nmore\n"), Some(cmd("open", Some("t"))), "the first line");
    for bad in ["", "\n", "\tt\n", " \n"] {
      assert_eq!(Message::parse(bad), None, "{bad:?}");
    }

    for bad in ["", " ", "a\tb", "a\nb", "a\rb", &"x".repeat(MAX_LINE)] {
      assert_eq!(line(&cmd(bad, None)), None, "{bad:?}");
    }

    // A token that can't be sent is left out.
    let long = "t".repeat(MAX_LINE);
    for token in ["a\tb", "a\nb", "", long.as_str()] {
      assert_eq!(line(&cmd("open", Some(token))).unwrap(), "open\n", "{token:?}");
    }
  }

  /// What an [OPEN] opens goes after its token, the token's place kept empty without one; a list
  /// too long for a line goes in several, each with the name and token, and an item too long
  /// for any is left out.
  #[test]
  fn what_it_opens_comes_in_lines() {
    let file = std::env::temp_dir().join("a\tb\nc.txt");
    let url = Opened::Url("myapp://chat/7".into());
    let open = |token: Option<&str>, opened: Vec<Opened>| Message {
      name: OPEN.into(),
      token: token.map(String::from),
      opened,
    };
    let both = vec![url.clone(), Opened::File(file.clone())];
    let m = open(None, both.clone());
    let lines = m.lines().unwrap();
    assert!(lines.len() == 1 && lines[0].starts_with("open\t\tmyapp://chat/7\tfile://"));
    assert_eq!(lines[0].matches(['\t', '\n']).count(), 4, "the file's escaped: {lines:?}");
    assert_eq!(Message::parse(&lines[0]), Some(m));
    let m = open(Some("t"), both);
    assert_eq!(Message::parse(&m.lines().unwrap()[0]), Some(m));

    let long = |c: char| Opened::Url(format!("myapp://{}", c.to_string().repeat(MAX_LINE / 3)));
    let too_long = Opened::Url(format!("myapp://{}", "x".repeat(MAX_LINE)));
    let lines = open(Some("t"), vec![long('a'), too_long, long('b'), long('c'), url]).lines();
    let lines = lines.unwrap();
    assert!(lines.iter().all(|l| l.len() <= MAX_LINE && l.starts_with("open\tt\t")), "{lines:?}");
    let got: Vec<_> = lines.iter().flat_map(|l| Message::parse(l).unwrap().opened).collect();
    assert_eq!(got, [long('a'), long('b'), long('c'), Opened::Url("myapp://chat/7".into())]);
    assert_eq!(lines.len(), 2);
  }

  /// Windows' pipe as a fake: the line in pieces as they come, a sender that sends nothing, one
  /// that goes without a line break, one that sends too much.
  #[test]
  fn polled_lines() {
    let polled = |pieces: &[&str], gone: bool| {
      let queue: VecDeque<Vec<u8>> = pieces.iter().map(|p| p.as_bytes().to_vec()).collect();
      let queue = RefCell::new(queue);
      let peek = || match queue.borrow().front() {
        Some(p) => Some(p.len()),
        None => (!gone).then_some(0),
      };
      let read = |buf: &mut [u8]| {
        let mut q = queue.borrow_mut();
        let p = q.front_mut()?;
        let n = buf.len().min(p.len());
        buf[..n].copy_from_slice(&p[..n]);
        p.drain(..n);
        if p.is_empty() {
          q.pop_front();
        }

        Some(n)
      };
      read_polled(peek, read, Duration::from_millis(30))
    };

    assert_eq!(polled(&["op", "en\tt", "ok\n"], false).as_deref(), Some("open\ttok\n"));
    assert_eq!(polled(&["quit"], true).as_deref(), Some("quit"), "the sender's end ends it");
    assert_eq!(polled(&["open\nmore"], true).as_deref(), Some("open\n"), "the first line");
    assert_eq!(polled(&[], false), None, "nothing sent within the time");
    assert_eq!(polled(&["qu"], false), None, "half a line within the time");
    let long = "x".repeat(MAX_LINE + 10);
    assert_eq!(polled(&[&long], false).map(|l| l.len()), Some(MAX_LINE));
  }

  #[test]
  fn hashes_as_fnv_1a() {
    assert_eq!((hash(b""), hash(b"a")), (0xcbf2_9ce4_8422_2325, 0xaf63_dc4c_8601_ec8c));
  }
}
