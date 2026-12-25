// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app's side of its input method on macOS ([crate::input_method]): Text Input Sources to
//! register, enable, select and disable it (HIToolbox, on the main thread), its process ended
//! after an update, and a `CFMessagePort` to send it requests from any thread; the input method's
//! own side is [server].

mod server;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::ptr::{self, NonNull};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{ClassType, msg_send};
use objc2_app_kit::NSRunningApplication;
use objc2_core_foundation::{
  CFArray, CFBoolean, CFData, CFDictionary, CFMessagePort, CFRetained, CFString, CFType, Type,
};
use objc2_foundation::{NSBundle, NSDictionary, NSString, NSURL};

pub use self::server::serve;
use super::super::keyboard::{
  CFTypeRef, TISCreateInputSourceList, TISGetInputSourceProperty, kTISPropertyInputSourceID,
};
use crate::Error;
use crate::input_method::bundle::{Plist, Value};
use crate::input_method::{NotInserted, Reply, Request, Status, WAIT};

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
  static kTISPropertyInputSourceIsEnabled: CFTypeRef;
  static kTISPropertyInputSourceIsSelected: CFTypeRef;
  fn TISRegisterInputSource(url: CFTypeRef) -> i32;
  fn TISEnableInputSource(src: CFTypeRef) -> i32;
  fn TISDisableInputSource(src: CFTypeRef) -> i32;
  fn TISSelectInputSource(src: CFTypeRef) -> i32;
  fn TISDeselectInputSource(src: CFTypeRef) -> i32;
}

#[link(name = "System")]
unsafe extern "C" {
  fn removexattr(path: *const std::ffi::c_char, name: *const std::ffi::c_char, options: i32) -> i32;
}

/// How long after [enable] nimbo still looks for the person's Allow, to select it then.
const ALLOW_WAIT: Duration = Duration::from_secs(600);
/// System Settings, which shows the consent sheet only when it starts with it.
const SETTINGS: &str = "com.apple.systempreferences";
/// The run-loop mode a request on the main thread waits for its answer in: nothing else runs.
const REPLY_MODE: &str = "NimboInputMethodReply";

thread_local! {
  /// The generation of the latest [enable]'s wait for the Allow; an older one stops.
  static ASKED: Cell<u32> = const { Cell::new(0) };
}

pub fn bundle_path() -> Option<PathBuf> {
  Some(PathBuf::from(NSBundle::mainBundle().bundlePath().to_string()))
}

pub fn input_methods() -> PathBuf {
  std::env::home_dir().unwrap_or_default().join("Library/Input Methods")
}

/// The bundle's Info.plist, its text and flag values.
pub fn info(path: &Path) -> Result<Plist, Error> {
  let file = path.join("Contents/Info.plist");
  let url = NSURL::fileURLWithPath(&NSString::from_str(&file.to_string_lossy()));
  let no_error = ptr::null_mut::<*mut AnyObject>();
  // SAFETY: a file URL and no error out; an Info.plist's keys are strings, its values
  // property-list objects.
  let dict: Option<Retained<NSDictionary<NSString, AnyObject>>> = unsafe {
    msg_send![NSDictionary::<NSString, AnyObject>::class(), dictionaryWithContentsOfURL: &*url, error: no_error]
  };
  let dict = dict.ok_or_else(|| Error::Invalid(format!("{} can't be read", file.display())))?;
  Ok(plist(&dict))
}

/// An Info.plist dictionary's text and flag values.
pub(super) fn plist(dict: &NSDictionary<NSString, AnyObject>) -> Plist {
  let mut out = Plist::new();
  for key in dict.allKeys() {
    let Some(value) = dict.objectForKey(&key) else { continue };
    // SAFETY: property-list objects are CF types, toll-free bridged.
    let cf: &CFType = unsafe { &*(Retained::as_ptr(&value).cast::<CFType>()) };
    let value = match (cf.downcast_ref::<CFString>(), cf.downcast_ref::<CFBoolean>()) {
      (Some(s), _) => Value::Text(s.to_string()),
      (_, Some(b)) => Value::Flag(b.as_bool()),
      _ => Value::Other,
    };
    out.insert(key.to_string(), value);
  }

  out
}

pub fn status(id: &str) -> Status {
  let Some(src) = source(id) else { return Status::NotInstalled };
  // SAFETY: the source is alive while read.
  let (enabled, selected) = unsafe {
    (flag(&src, kTISPropertyInputSourceIsEnabled), flag(&src, kTISPropertyInputSourceIsSelected))
  };
  match (enabled, selected) {
    (false, _) => Status::Disabled,
    (true, false) => Status::Unselected,
    (true, true) => Status::Ready,
  }
}

pub fn register(path: &Path) -> Result<(), Error> {
  let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
  // SAFETY: an NSURL is a CFURL (toll-free bridged).
  let err = unsafe { TISRegisterInputSource(Retained::as_ptr(&url).cast()) };
  checked("TISRegisterInputSource", err)
}

/// Asks macOS to enable it: System Settings, quit first if it runs (it shows the sheet only when
/// it starts with it), opens on Keyboard with the consent sheet; then the input method is selected
/// once the person allows it, looked for every half second.
pub fn enable(id: &str) -> Result<(), Error> {
  let generation = ASKED.get() + 1;
  ASKED.set(generation);
  let settings = running(SETTINGS);
  for app in &settings {
    app.terminate();
  }

  let id = id.to_string();
  let start = Instant::now();
  let ask = move || {
    let Some(src) = source(&id) else { return };
    // SAFETY: a live source.
    let err = unsafe { TISEnableInputSource(raw(&src)) };
    if err != 0 {
      eprintln!("nimbo: TISEnableInputSource of {id}: {err}");
    }

    select_once_allowed(id, generation, start);
  };
  if settings.is_empty() {
    ask();
  } else {
    after_quit(ask, Instant::now());
  }

  Ok(())
}

/// `f` once System Settings has quit, up to 3 s.
fn after_quit(f: impl FnOnce() + Send + 'static, start: Instant) {
  if running(SETTINGS).is_empty() || start.elapsed() > Duration::from_secs(3) {
    return f();
  }

  super::post(Duration::from_millis(100), Box::new(move || after_quit(f, start)));
}

/// Selects `id` once it is enabled, looking every half second up to [ALLOW_WAIT] while no later
/// [enable] began.
fn select_once_allowed(id: String, generation: u32, start: Instant) {
  if ASKED.get() != generation || start.elapsed() > ALLOW_WAIT {
    return;
  }

  match status(&id) {
    Status::Unselected => {
      let _ = select(&id);
    }
    Status::Disabled => super::post(
      Duration::from_millis(500),
      Box::new(move || select_once_allowed(id, generation, start)),
    ),
    _ => {}
  }
}

pub fn select(id: &str) -> Result<(), Error> {
  let src = source(id).ok_or_else(|| Error::Invalid(format!("no input source {id}")))?;
  // SAFETY: a live source.
  checked("TISSelectInputSource", unsafe { TISSelectInputSource(raw(&src)) })
}

/// Deselects and disables it; nothing when macOS doesn't list it.
pub fn disable(id: &str) {
  ASKED.set(ASKED.get() + 1);
  let Some(src) = source(id) else { return };
  // SAFETY: a live source.
  unsafe {
    TISDeselectInputSource(raw(&src));
    TISDisableInputSource(raw(&src));
  }
}

/// Ends the input method's running process, if any: macOS starts the installed one again at the
/// next change of focus.
pub fn ended(id: &str) {
  for app in running(id) {
    app.forceTerminate();
  }
}

/// Drops the download's quarantine mark from a copied file.
pub fn unquarantine(path: &Path) {
  let Ok(path) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return };
  // SAFETY: two C strings; a file without the attribute is left as it is.
  unsafe { removexattr(path.as_ptr(), c"com.apple.quarantine".as_ptr(), 0) };
}

/// Sends `request` to the input method listening on `port` and reads its answer.
pub fn request(port: &str, request: Request) -> Result<Reply, NotInserted> {
  let remote = CFMessagePort::new_remote(None, Some(&CFString::from_str(port)));
  let remote = remote.ok_or(NotInserted::NotRunning)?;
  let (id, data) = request.encode();
  let data = CFData::from_bytes(data);
  let mode = CFString::from_static_str(REPLY_MODE);
  let mut out: *const CFData = ptr::null();
  let wait = (WAIT + Duration::from_secs(1)).as_secs_f64();
  // SAFETY: a remote port, data and a mode; `out` receives a +1 reference or stays null.
  let err = unsafe { remote.send_request(id, Some(&data), 1.0, wait, Some(&mode), &mut out) };
  // SAFETY: the reply is owned by the caller (Create rule).
  let out = NonNull::new(out.cast_mut()).map(|p| unsafe { CFRetained::from_raw(p) });
  let why = match err {
    0 => None,
    -1 => Some("the request timed out"),
    -2 => Some("the answer timed out"),
    -3 | -5 => return Err(NotInserted::NotRunning),
    _ => Some("transport error"),
  };
  if let Some(why) = why {
    return Err(NotInserted::NoAnswer(why.into()));
  }

  let text = out.map(|d| String::from_utf8_lossy(&d.to_vec()).into_owned()).unwrap_or_default();
  if std::env::var_os("NIMBO_INPUT_METHOD_TRACE").is_some() {
    eprintln!("nimbo: input method: {}", Reply::trace(&text).unwrap_or("-"));
  }

  Reply::decode(&text).ok_or_else(|| NotInserted::NoAnswer(format!("unreadable: {text:?}")))
}

/// The running apps with bundle id `id`.
fn running(id: &str) -> Vec<Retained<NSRunningApplication>> {
  NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(id)).to_vec()
}

/// The installed input source `id`, enabled or not.
fn source(id: &str) -> Option<CFRetained<CFType>> {
  // SAFETY: the key is a CFString constant; the list is retained (Create rule), its sources owned
  // by it.
  unsafe {
    let key = &*kTISPropertyInputSourceID.cast::<CFString>();
    let filter = CFDictionary::<CFString, CFString>::from_slices(&[key], &[&*CFString::from_str(id)]);
    let list = TISCreateInputSourceList((&raw const *filter).cast(), 1);
    let list: CFRetained<CFArray> = CFRetained::from_raw(NonNull::new(list.cast_mut().cast())?);
    if list.count() == 0 {
      return None;
    }

    let src = list.value_at_index(0).cast::<CFType>().as_ref()?;
    Some(src.retain())
  }
}

fn raw(src: &CFRetained<CFType>) -> CFTypeRef {
  CFRetained::as_ptr(src).as_ptr().cast_const().cast()
}

/// A CFBoolean property of `src`; false when it has none.
unsafe fn flag(src: &CFRetained<CFType>, key: CFTypeRef) -> bool {
  // SAFETY: the property is a CFBoolean owned by the source, or null.
  unsafe { TISGetInputSourceProperty(raw(src), key).cast::<CFBoolean>().as_ref() }
    .is_some_and(|b| b.as_bool())
}

fn checked(what: &str, err: i32) -> Result<(), Error> {
  match err {
    0 => Ok(()),
    e => Err(Error::System(format!("{what}: {e}"))),
  }
}
