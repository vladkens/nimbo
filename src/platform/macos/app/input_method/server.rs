// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The input method's own process on macOS ([crate::input_method::serve]): an InputMethodKit
//! server (the framework loaded here, never linked into the app) whose controller takes no keys
//! and keeps the session macOS activated last, the focused app's; and the socket the app sends
//! its requests to, read on a thread of its own, from apps [trust] passes, and answered on the
//! main thread, where InputMethodKit calls in.
//!
//! An insert reads the field's selection and length, inserts, and reads them again until they
//! moved by the text ([judge]) or [WAIT](crate::input_method::WAIT) passed; the field's app answers
//! each read from its own main thread, so the answer to an asynchronous insert (Safari, Chrome)
//! comes while this one waits.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use objc2::rc::{Allocated, Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{ClassType, MainThreadMarker, define_class, extern_class, msg_send};
use objc2_app_kit::{NSApplication, NSRunningApplication};
use objc2_core_foundation::{CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::{NSBundle, NSRange, NSString, ns_string};

use super::super::permissions;
use super::trust;
use super::wire::{Probe, Reply, Request, Shown, judge, read_frame, write_frame};
use crate::Error;
use crate::diag::say;
use crate::input_method::bundle::{self, Bundle};
use crate::input_method::{CONTROLLER, Client};

/// `NSNotFound`, a range's location when it has none.
const NOT_FOUND: usize = isize::MAX as usize;
/// When an insert looks at the field again, from the insert.
const LOOKS: [u64; 12] = [0, 2, 5, 10, 16, 25, 40, 60, 90, 130, 180, 250];

extern_class!(
  /// InputMethodKit's controller, one per client session.
  #[unsafe(super(NSObject))]
  #[name = "IMKInputController"]
  struct InputController;
);

define_class!(
  // SAFETY: IMKInputController is meant to be subclassed: the overrides keep its signatures, and
  // `Controller` has no ivars and no `Drop`.
  #[unsafe(super(InputController, NSObject))]
  #[name = "NimboInputController"]
  struct Controller;

  impl Controller {
    /// macOS made this session the active one: the focused app's.
    #[unsafe(method(activateServer:))]
    fn activate_server(&self, _sender: Option<&AnyObject>) {
      CURRENT.set(Some(Weak::new(self)));
    }

    #[unsafe(method(deactivateServer:))]
    fn deactivate_server(&self, _sender: Option<&AnyObject>) {
      let mine = CURRENT.with_borrow(|c| c.as_ref().and_then(Weak::load).is_some_and(|c| std::ptr::eq(&*c, self)));
      if mine {
        CURRENT.set(None);
      }
    }

    /// Never a key: typing stays the layout's.
    #[unsafe(method(handleEvent:client:))]
    fn handle_event(&self, _event: Option<&AnyObject>, _client: Option<&AnyObject>) -> Bool {
      Bool::NO
    }

    #[unsafe(method(recognizedEvents:))]
    fn recognized_events(&self, _client: Option<&AnyObject>) -> usize {
      0
    }
  }
);

thread_local! {
  /// The session macOS activated last and hasn't deactivated.
  static CURRENT: RefCell<Option<Weak<Controller>>> = const { RefCell::new(None) };
}

pub fn serve() -> Error {
  match run() {
    Ok(never) => match never {},
    Err(e) => e,
  }
}

fn run() -> Result<std::convert::Infallible, Error> {
  let mtm =
    MainThreadMarker::new().ok_or(Error::Unsupported("serve runs on the main thread".into()))?;
  let main = NSBundle::mainBundle();
  let path = std::path::PathBuf::from(main.bundlePath().to_string());
  let dict = main.infoDictionary().ok_or(Error::Unsupported("not in a bundle".into()))?;
  // SAFETY: an Info.plist's keys are strings.
  let dict = unsafe { Retained::cast_unchecked(dict) };
  let plist = super::plist(&dict);
  bundle::check(&plist).map_err(|e| Error::Unsupported(format!("not an input method: {e}")))?;
  let me = Bundle::new(&path, &plist).map_err(Error::Unsupported)?;

  let kit =
    NSBundle::bundleWithPath(ns_string!("/System/Library/Frameworks/InputMethodKit.framework"));
  // SAFETY: a system framework, whose initializers are Apple's.
  if !kit.is_some_and(|k| unsafe { k.load() }) {
    return Err(Error::Unsupported("InputMethodKit doesn't load".into()));
  }

  let server_class =
    AnyClass::get(c"IMKServer").ok_or(Error::Unsupported("no IMKServer".into()))?;
  // Registered with the runtime here, before IMKServer looks it up by name.
  if Controller::class().name().to_str() != Ok(CONTROLLER) {
    return Err(Error::System("the controller class has another name".into()));
  }

  let name = NSString::from_str(&format!("{}_Connection", me.id));
  let id = NSString::from_str(&me.id);
  // SAFETY: IMKServer's initializer: a connection name and the bundle id.
  let server: Option<Retained<AnyObject>> = unsafe {
    let alloc: Allocated<AnyObject> = msg_send![server_class, alloc];
    msg_send![alloc, initWithName: &*name, bundleIdentifier: &*id]
  };
  let server = server.ok_or(Error::System("IMKServer did not start".into()))?;

  let listener = listen(&super::socket_path(&me.id))?;
  // Answering once the run loop turns: the app selects the input method again when it answers,
  // and macOS's sessions reach it only from then on.
  let start = move || {
    let spawned = std::thread::Builder::new()
      .name("nimbo-input-method".into())
      .spawn(move || serve_on(&listener));
    if let Err(e) = spawned {
      say!(Warn, "input method: no thread: {e}");
    }
  };
  super::super::post(Duration::ZERO, Box::new(start));
  NSApplication::sharedApplication(mtm).run();
  drop(server);
  Err(Error::System("the run loop ended".into()))
}

/// Listens at `path`: a file left there by a process that ended is replaced; one that answers is
/// another copy running.
fn listen(path: &Path) -> Result<UnixListener, Error> {
  if UnixStream::connect(path).is_ok() {
    return Err(Error::System(format!("{} is taken: another copy runs", path.display())));
  }

  let _ = std::fs::remove_file(path);
  UnixListener::bind(path).map_err(|e| Error::System(format!("{}: {e}", path.display())))
}

/// Answers the requests on `listener` one at a time, from apps [trust] passes, on the main thread,
/// where InputMethodKit calls in.
fn serve_on(listener: &UnixListener) {
  for stream in listener.incoming() {
    let Ok(mut stream) = stream else { continue };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
    // Checked before the request is read: an untrusted asker holds the thread no longer than the
    // check; it reads the refusal after its write.
    if let Err(why) = trust::check(&stream, None) {
      let _ = write_frame(&mut stream, 0, Reply::Untrusted(why).encode(None).as_bytes());
      continue;
    }

    let Ok((kind, data)) = read_frame(&mut stream) else { continue };
    let (tx, rx) = mpsc::channel();
    let answer = move || {
      let text = match Request::decode(kind, &data) {
        Some(request) => answer(request),
        None => "outcome=unknown\n".into(),
      };

      let _ = tx.send(text);
    };
    super::super::post(Duration::ZERO, Box::new(answer));
    if let Ok(text) = rx.recv_timeout(Duration::from_secs(2)) {
      let _ = write_frame(&mut stream, 0, text.as_bytes());
    }
  }
}

fn answer(request: Request) -> String {
  let current = CURRENT.with_borrow(|c| c.as_ref().and_then(Weak::load));
  // SAFETY: IMKInputController's `client`, the session's IMKTextInput proxy.
  let client: Option<Retained<AnyObject>> = current.and_then(|c| unsafe { msg_send![&c, client] });
  let Some(client) = client else { return Reply::NoClient.encode(None) };
  let about = client_of(&client);
  match request {
    Request::Client => Reply::Client(about).encode(None),
    Request::Insert(text) => insert(&client, about, text),
  }
}

/// Inserts `text` and looks until the field shows it ([LOOKS]); nothing for an empty text, which
/// would delete the selection.
fn insert(client: &AnyObject, about: Client, text: &str) -> String {
  if text.is_empty() {
    return Reply::Inserted { client: about, confirmed: true }.encode(None);
  }

  let n = text.encode_utf16().count();
  let before = probe(client);
  if before.dead() {
    return Reply::NoClient.encode(Some("a dead session: nothing sent"));
  }

  let start = Instant::now();
  let ns = NSString::from_str(text);
  // SAFETY: IMKTextInput's insert: a string and a range, `NSNotFound` for the selection.
  let () =
    unsafe { msg_send![client, insertText: &*ns, replacementRange: NSRange::new(NOT_FOUND, 0)] };
  let sent = start.elapsed();

  let mut trace = format!("before {} sent {:.1}ms", show(before), ms(sent));
  let mut now = before;
  let mut shown = judge(before, before, n);
  for at in LOOKS {
    if matches!(shown, Shown::Yes | Shown::Blind) {
      break;
    }

    let wait = Duration::from_millis(at).saturating_sub(start.elapsed());
    std::thread::sleep(wait);
    now = probe(client);
    shown = judge(before, now, n);
  }

  let _ = write!(trace, " after {} at {:.1}ms", show(now), ms(start.elapsed()));
  let reply = match shown {
    Shown::Yes => Reply::Inserted { client: about, confirmed: true },
    Shown::Blind | Shown::Changed => Reply::Inserted { client: about, confirmed: false },
    Shown::NotYet => Reply::Lost(about),
  };

  reply.encode(Some(&trace))
}

fn ms(d: Duration) -> f64 {
  d.as_secs_f64() * 1000.0
}

fn show(p: Probe) -> String {
  let sel = p.selection.map_or("-".into(), |(at, len)| format!("{at}+{len}"));
  let len = p.length.map_or("-".into(), |l| l.to_string());
  format!("sel {sel} len {len}")
}

/// The field's selection and length now.
fn probe(client: &AnyObject) -> Probe {
  // SAFETY: IMKTextInput's `selectedRange` and `length`.
  let (range, length): (NSRange, isize) =
    unsafe { (msg_send![client, selectedRange], msg_send![client, length]) };
  let selection = (range.location != NOT_FOUND).then_some((range.location, range.length));
  // A dead session answers 2147483647 (or NSNotFound), as no field is ever that long.
  let length = usize::try_from(length).ok().filter(|&l| l < i32::MAX as usize);
  Probe { selection, length }
}

/// The client's app: its bundle id, and whether it holds Secure Input.
fn client_of(client: &AnyObject) -> Client {
  // SAFETY: IMKTextInput's `bundleIdentifier`, a string or nil.
  let id: Option<Retained<NSString>> = unsafe { msg_send![client, bundleIdentifier] };
  let bundle_id = id.map(|s| s.to_string()).unwrap_or_default();
  let secure = permissions::secure_input() && secure_holder().is_some_and(|h| h == bundle_id);
  Client { bundle_id, secure }
}

/// The bundle id of the app holding Secure Input: the session's `kCGSSessionSecureInputPID`.
fn secure_holder() -> Option<String> {
  let dict = CGSessionCopyCurrentDictionary()?;
  // SAFETY: the session's dictionary has string keys.
  let dict: CFRetained<CFDictionary<CFString, CFType>> =
    unsafe { CFRetained::cast_unchecked(dict) };
  let pid = dict.get(&CFString::from_static_str("kCGSSessionSecureInputPID"))?;
  let pid = pid.downcast_ref::<CFNumber>()?.as_i32()?;
  // SAFETY: a pid of any value: a dead one finds no app.
  let app: Option<Retained<NSRunningApplication>> = unsafe {
    msg_send![NSRunningApplication::class(), runningApplicationWithProcessIdentifier: pid]
  };
  app?.bundleIdentifier().map(|s| s.to_string())
}
