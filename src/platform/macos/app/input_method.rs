// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The app's side of its input method on macOS ([crate::input_method]): Text Input Sources to
//! register, enable, select and disable it (HIToolbox, on the main thread), its process ended
//! after an update, the apps' stale lists without it ([caches]), and its socket to send it requests
//! from any thread once [trust] says it is the app's; the input method's own side is [server].

mod caches;
mod server;
mod trust;
mod wire;

use std::cell::Cell;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::ptr::{self, NonNull};
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{ClassType, msg_send};
use objc2_app_kit::{NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, Type};
use objc2_foundation::{NSBundle, NSDictionary, NSDistributedNotificationCenter, NSString, NSURL};

pub use self::server::serve;
use self::wire::{Reply, Request, read_frame, socket_name, write_frame};
use super::super::keyboard::{
  CFTypeRef, TISCreateInputSourceList, TISGetInputSourceProperty, kTISPropertyInputSourceID,
};
use crate::input_method::bundle::Plist;
use crate::input_method::{Client, Inserted, NotInserted, Status, WAIT};
use crate::{Error, paths};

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
  fn removexattr(path: *const std::ffi::c_char, name: *const std::ffi::c_char, options: i32)
  -> i32;
  fn confstr(name: i32, buf: *mut std::ffi::c_char, len: usize) -> usize;
  fn kill(pid: i32, signal: i32) -> i32;
}

/// How long after [enable] nimbo still looks for the person's Allow, to select it then.
const ALLOW_WAIT: Duration = Duration::from_secs(600);
/// How long a started input method has to listen before it is opened again.
const REOPEN_AFTER: Duration = Duration::from_millis(500);
/// System Settings, which shows the consent sheet only when it starts with it.
const SETTINGS: &str = "com.apple.systempreferences";
/// Its Keyboard pane, a process of its own, which reads the input sources once.
const KEYBOARD_PANE: &str = "com.apple.Keyboard-Settings.extension";
/// `confstr`'s names of the user's own folders in `/var/folders/…/`: `T/` and `C/`.
const USER_TEMP_DIR: i32 = 65537;
const USER_CACHE_DIR: i32 = 65538;

/// The pause between deselecting and selecting it again after an update: with none the apps keep
/// their dead sessions; 50 ms was enough in a VM.
const RESELECT_GAP: Duration = Duration::from_millis(150);
/// How long this process takes to read the enabled input sources again; enough in a VM.
const REREAD: Duration = Duration::from_millis(300);
/// How long after [enable] asked another call asks nothing: one click, one sheet.
const DEBOUNCE: Duration = Duration::from_secs(3);

thread_local! {
  /// The generation of the latest [enable]'s wait for the Allow; an older one stops.
  static ASKED: Cell<u32> = const { Cell::new(0) };
  /// When [enable] asked last.
  static ASKED_AT: Cell<Option<Instant>> = const { Cell::new(None) };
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
  let mut out = Plist::default();
  for key in dict.allKeys() {
    let Some(value) = dict.objectForKey(&key) else { continue };
    // SAFETY: property-list objects are CF types, toll-free bridged.
    let cf: &CFType = unsafe { &*(Retained::as_ptr(&value).cast::<CFType>()) };
    if let Some(s) = cf.downcast_ref::<CFString>() {
      out.texts.insert(key.to_string(), s.to_string());
    } else if let Some(b) = cf.downcast_ref::<CFBoolean>() {
      out.flags.insert(key.to_string(), b.as_bool());
    }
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

/// Lets the apps that keep a list of input sources without `id` read a new one (see [caches]).
pub fn drop_stale_caches(id: &str) {
  caches::drop_stale(id);
}

/// Asks macOS to enable it: System Settings, quit first if it runs (it shows the sheet only when
/// it starts with it), opens on Keyboard with the consent sheet; then the input method is selected
/// once the person allows it, looked for every half second.
pub fn enable(id: &str) -> Result<(), Error> {
  if ASKED_AT.get().is_some_and(|at| at.elapsed() < DEBOUNCE) {
    return Ok(());
  }

  ASKED_AT.set(Some(Instant::now()));
  let generation = ASKED.get() + 1;
  ASKED.set(generation);
  let (id, left) = (id.to_string(), id.to_string());
  let start = Instant::now();
  reread_enabled();
  let ask = move || {
    if ASKED.get() != generation {
      return;
    }

    let Some(src) = source(&id) else { return };
    // Only now: the pane that ran would keep the list it read.
    caches::drop_stale(&id);
    // SAFETY: a live source.
    let err = unsafe { TISEnableInputSource(raw(&src)) };
    if err != 0 {
      eprintln!("nimbo: TISEnableInputSource of {id}: {err}");
    }

    select_once_allowed(id, generation, start);
  };
  let reread = move || {
    if ASKED.get() != generation || status(&left) == Status::NotInstalled {
      return;
    }

    // Allowed already: a copy deleted by hand leaves it so, and only System Settings may take it
    // back. Asked again, its Allow would change nothing and nobody would hear of it.
    if matches!(status(&left), Status::Unselected | Status::Ready) {
      caches::drop_stale(&left);
      caches::replaced();
      return reselect(left);
    }

    for app in running(SETTINGS) {
      app.terminate();
    }

    after_quit(ask, Instant::now());
  };
  super::post(REREAD, Box::new(reread));
  Ok(())
}

/// Has every process read which input sources are enabled again, as System Settings does after a
/// change (its own notification's name): this one knows only those that were installed when it
/// read them last.
fn reread_enabled() {
  let name = NSString::from_str("AppleEnabledInputSourcesChangedNotification");
  let center = NSDistributedNotificationCenter::defaultCenter();
  // SAFETY: no object and no user info.
  unsafe {
    center.postNotificationName_object_userInfo_deliverImmediately(&name, None, None, true);
  }
}

/// `f` once System Settings and its Keyboard pane have quit, up to 3 s.
fn after_quit(f: impl FnOnce() + Send + 'static, start: Instant) {
  let gone = running(SETTINGS).is_empty() && running(KEYBOARD_PANE).is_empty();
  if gone || start.elapsed() > Duration::from_secs(3) {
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
  ASKED_AT.set(None);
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
  let mut pids = Vec::new();
  for app in running(id) {
    // SAFETY: a `pid_t`.
    pids.push(unsafe { msg_send![&app, processIdentifier] });
    app.forceTerminate();
  }

  // Gone before the new build starts: a socket of the old one would pass for the new one's.
  let start = Instant::now();
  // SAFETY: signal 0 only asks whether the process is there.
  while pids.iter().any(|&pid: &i32| unsafe { kill(pid, 0) } == 0)
    && start.elapsed() < Duration::from_secs(2)
  {
    std::thread::sleep(Duration::from_millis(5));
  }
}

/// After a new build replaced a selected one: starts it (macOS starts an input method only as it
/// selects it or another app takes the focus) and, once it listens, deselects and selects it
/// again after a pause, so the apps that had a session with the ended process open one with the
/// new (they stay disconnected otherwise, typing included).
pub fn restart(path: &Path, id: &str) {
  if status(id) != Status::Ready {
    return;
  }

  open(path);
  let now = Instant::now();
  reselect_once_up(path.to_path_buf(), id.to_string(), now, now);
}

/// Starts the input method's app, with no alert when it can't: just after the old process ended,
/// macOS may still take it for running, and starts nothing.
fn open(path: &Path) {
  let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
  let config = NSWorkspaceOpenConfiguration::configuration();
  config.setActivates(false);
  config.setPromptsUserIfNeeded(false);
  NSWorkspace::sharedWorkspace()
    .openApplicationAtURL_configuration_completionHandler(&url, &config, None);
}

/// Selects `id` again once its socket answers, looking every 50 ms up to 5 s; `path` is opened
/// again when it doesn't within [REOPEN_AFTER] of `opened`, the last time.
fn reselect_once_up(path: PathBuf, id: String, start: Instant, mut opened: Instant) {
  if UnixStream::connect(socket_path(&id)).is_err() {
    if start.elapsed() < Duration::from_secs(5) {
      if opened.elapsed() >= REOPEN_AFTER {
        open(&path);
        opened = Instant::now();
      }

      let again = move || reselect_once_up(path, id, start, opened);
      super::post(Duration::from_millis(50), Box::new(again));
    }

    return;
  }

  reselect(id);
}

/// Deselects `id` and selects it after [RESELECT_GAP], so the apps open sessions with it.
fn reselect(id: String) {
  let Some(src) = source(&id) else { return };
  // SAFETY: a live source.
  unsafe { TISDeselectInputSource(raw(&src)) };
  // Selected again in the same turn, it stays as it was for the apps: they take a pause.
  let select = move || {
    if let Some(src) = source(&id) {
      // SAFETY: a live source.
      unsafe { TISSelectInputSource(raw(&src)) };
    }
  };
  super::post(RESELECT_GAP, Box::new(select));
}

pub fn symlink(target: &Path, at: &Path) -> std::io::Result<()> {
  std::os::unix::fs::symlink(target, at)
}

/// Drops the download's quarantine mark from a copied file.
pub fn unquarantine(path: &Path) {
  let Ok(path) = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()) else { return };
  // SAFETY: two C strings; a file without the attribute is left as it is.
  unsafe { removexattr(path.as_ptr(), c"com.apple.quarantine".as_ptr(), 0) };
}

/// Where input method `id` listens: a socket in the user's own temporary folder, as the system
/// names it (`confstr`), not by `TMPDIR`, which an app may be started with another of.
pub(super) fn socket_path(id: &str) -> PathBuf {
  user_dir(USER_TEMP_DIR).unwrap_or_else(paths::temp_dir).join(socket_name(id))
}

/// One of the user's own folders by its `confstr` name.
fn user_dir(name: i32) -> Option<PathBuf> {
  let mut buf = vec![0u8; 1024];
  // SAFETY: a buffer of its length; confstr writes a C string into it.
  let n = unsafe { confstr(name, buf.as_mut_ptr().cast(), buf.len()) };
  if n == 0 || n > buf.len() {
    return None;
  }

  buf.truncate(n - 1);
  Some(PathBuf::from(String::from_utf8_lossy(&buf).into_owned()))
}

pub fn insert(id: &str, text: &str) -> Result<Inserted, NotInserted> {
  let start = Instant::now();
  match request(id, Request::Insert(text))? {
    Reply::Inserted { client, confirmed } => {
      caches::connected(&client.bundle_id);
      Ok(Inserted { client, confirmed, took: start.elapsed() })
    }
    // No session, or a dead one: `client` tells them apart.
    Reply::NoClient => match client(id) {
      Err(e @ NotInserted::Reopen(_)) => Err(e),
      _ => Err(NotInserted::NoClient),
    },
    Reply::Untrusted(why) => Err(NotInserted::Untrusted(why)),
    Reply::Client(_) => Err(NotInserted::NoAnswer("a client for an insert".into())),
  }
}

pub fn client(id: &str) -> Result<Client, NotInserted> {
  match request(id, Request::Client)? {
    Reply::Client(client) => {
      caches::connected(&client.bundle_id);
      Ok(client)
    }
    // A field that isn't focused still leaves the app its session.
    Reply::NoClient => Err(caches::reopen().map_or(NotInserted::NoClient, NotInserted::Reopen)),
    Reply::Untrusted(why) => Err(NotInserted::Untrusted(why)),
    _ => Err(NotInserted::NoAnswer("an insert for a client".into())),
  }
}

/// Sends `request` to input method `id` once its signature is the app's, and reads its answer.
fn request(id: &str, request: Request) -> Result<Reply, NotInserted> {
  let mut stream = UnixStream::connect(socket_path(id)).map_err(|_| NotInserted::NotRunning)?;
  trust::check(&stream, Some(id)).map_err(NotInserted::Untrusted)?;
  let _ = stream.set_write_timeout(Some(Duration::from_secs(1)));
  let _ = stream.set_read_timeout(Some(WAIT + Duration::from_secs(1)));
  let (kind, data) = request.encode();
  let sent = write_frame(&mut stream, kind, data);
  // A refusal may come before the write (which then breaks): it is read either way.
  let answer = read_frame(&mut stream).map(|(_, answer)| answer);
  let answer = match (sent, answer) {
    (_, Ok(answer)) => answer,
    // The input method acts only on a whole request: nothing was typed.
    (Err(_), Err(_)) => return Err(NotInserted::NotRunning),
    (Ok(()), Err(e)) => return Err(NotInserted::NoAnswer(e.to_string())),
  };

  let text = String::from_utf8_lossy(&answer);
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
    let filter =
      CFDictionary::<CFString, CFString>::from_slices(&[key], &[&*CFString::from_str(id)]);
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
