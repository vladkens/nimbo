// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The input method's own process on macOS ([crate::input_method::serve]): an InputMethodKit
//! server (the framework loaded here, never linked into the app) whose controller takes no keys
//! and keeps the session macOS activated last, the focused app's; and the message port the app
//! sends its requests to, answered on the main thread, where InputMethodKit calls in.
//!
//! An insert reads the field's selection and length, inserts, and reads them again until they
//! moved by the text ([judge]) or [WAIT] passed; the field's app answers each read from its own
//! main thread, so the answer to an asynchronous insert (Safari, Chrome) comes while this one
//! waits.

use std::cell::RefCell;
use std::ffi::c_void;
use std::fmt::Write as _;
use std::time::{Duration, Instant};

use objc2::rc::{Allocated, Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject};
use objc2::{ClassType, MainThreadMarker, define_class, extern_class, msg_send};
use objc2_app_kit::{NSApplication, NSRunningApplication};
use objc2_core_foundation::{
  CFData, CFDictionary, CFMessagePort, CFNumber, CFRetained, CFRunLoop, CFString, CFType,
  kCFRunLoopCommonModes,
};
use objc2_core_graphics::CGSessionCopyCurrentDictionary;
use objc2_foundation::{NSBundle, NSRange, NSString, ns_string};

use super::super::permissions;
use crate::Error;
use crate::input_method::bundle::{self, Bundle};
use crate::input_method::{CONTROLLER, Client, Probe, Reply, Request, judge};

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
  let mtm = MainThreadMarker::new().ok_or(Error::Unsupported("serve runs on the main thread".into()))?;
  let main = NSBundle::mainBundle();
  let path = std::path::PathBuf::from(main.bundlePath().to_string());
  let dict = main.infoDictionary().ok_or(Error::Unsupported("not in a bundle".into()))?;
  // SAFETY: an Info.plist's keys are strings.
  let dict = unsafe { Retained::cast_unchecked(dict) };
  let plist = super::plist(&dict);
  bundle::check(&plist).map_err(|e| Error::Unsupported(format!("not an input method: {e}")))?;
  let me = Bundle::new(&path, &plist).map_err(Error::Unsupported)?;

  let kit = NSBundle::bundleWithPath(ns_string!("/System/Library/Frameworks/InputMethodKit.framework"));
  // SAFETY: a system framework, whose initializers are Apple's.
  if !kit.is_some_and(|k| unsafe { k.load() }) {
    return Err(Error::Unsupported("InputMethodKit doesn't load".into()));
  }

  let server_class = AnyClass::get(c"IMKServer").ok_or(Error::Unsupported("no IMKServer".into()))?;
  debug_assert_eq!(Controller::class().name().to_str(), Ok(CONTROLLER));
  let name = NSString::from_str(&format!("{}_Connection", me.id));
  let id = NSString::from_str(&me.id);
  // SAFETY: IMKServer's initializer: a connection name and the bundle id.
  let server: Option<Retained<AnyObject>> = unsafe {
    let alloc: Allocated<AnyObject> = msg_send![server_class, alloc];
    msg_send![alloc, initWithName: &*name, bundleIdentifier: &*id]
  };
  let server = server.ok_or(Error::System("IMKServer did not start".into()))?;

  let port_name = CFString::from_str(&me.port());
  // SAFETY: a callback of the port's type, no context.
  let port = unsafe {
    CFMessagePort::new_local(None, Some(&port_name), Some(received), std::ptr::null_mut(), std::ptr::null_mut())
  };
  let port = port.ok_or_else(|| Error::System(format!("port {} is taken", me.port())))?;
  let source = CFMessagePort::new_run_loop_source(None, Some(&port), 0);
  let main_loop = CFRunLoop::main().ok_or(Error::System("no main run loop".into()))?;
  // SAFETY: the common modes constant.
  main_loop.add_source(source.as_deref(), unsafe { kCFRunLoopCommonModes });

  NSApplication::sharedApplication(mtm).run();
  drop((server, port, source));
  Err(Error::System("the run loop ended".into()))
}

/// The port's callback: a request in, its answer out (+1, released by the port).
unsafe extern "C-unwind" fn received(
  _port: *mut CFMessagePort,
  id: i32,
  data: *const CFData,
  _info: *mut c_void,
) -> *const CFData {
  // SAFETY: the port passes its message's data or null.
  let bytes = unsafe { data.as_ref() }.map(|d| d.to_vec()).unwrap_or_default();
  let text = match Request::decode(id, &bytes) {
    Some(request) => answer(request),
    None => "outcome=unknown\n".into(),
  };
  CFRetained::into_raw(CFData::from_bytes(text.as_bytes())).as_ptr().cast_const()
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

/// Inserts `text` and looks until the field shows it ([LOOKS]).
fn insert(client: &AnyObject, about: Client, text: &str) -> String {
  let n = text.encode_utf16().count();
  let before = probe(client);
  let start = Instant::now();
  let ns = NSString::from_str(text);
  // SAFETY: IMKTextInput's insert: a string and a range, `NSNotFound` for the selection.
  let () = unsafe { msg_send![client, insertText: &*ns, replacementRange: NSRange::new(NOT_FOUND, 0)] };
  let sent = start.elapsed();

  let mut trace = format!("before {} sent {:.1}ms", show(before), ms(sent));
  let mut now = before;
  let mut shown = judge(before, before, n);
  for at in LOOKS {
    if shown != crate::input_method::wire::Shown::NotYet {
      break;
    }

    let wait = Duration::from_millis(at).saturating_sub(start.elapsed());
    std::thread::sleep(wait);
    now = probe(client);
    shown = judge(before, now, n);
  }

  let _ = write!(trace, " after {} at {:.1}ms", show(now), ms(start.elapsed()));
  let reply = match shown {
    crate::input_method::wire::Shown::Yes => Reply::Inserted { client: about, confirmed: true },
    crate::input_method::wire::Shown::Blind => Reply::Inserted { client: about, confirmed: false },
    crate::input_method::wire::Shown::NotYet => Reply::Lost(about),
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
  Probe { selection, length: usize::try_from(length).ok() }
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
  let dict: CFRetained<CFDictionary<CFString, CFType>> = unsafe { CFRetained::cast_unchecked(dict) };
  let pid = dict.get(&CFString::from_static_str("kCGSSessionSecureInputPID"))?;
  let pid = pid.downcast_ref::<CFNumber>()?.as_i32()?;
  // SAFETY: a pid of any value: a dead one finds no app.
  let app: Option<Retained<NSRunningApplication>> =
    unsafe { msg_send![NSRunningApplication::class(), runningApplicationWithProcessIdentifier: pid] };
  app?.bundleIdentifier().map(|s| s.to_string())
}
