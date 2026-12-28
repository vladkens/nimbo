// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Accessibility access (ApplicationServices' `AXIsProcessTrustedWithOptions`; on macOS 27.3+
//! its all-applications target, looked up by name, and `CGPreflightPostEventAccess`) and Secure
//! Input (Carbon's `IsSecureEventInputEnabled`), declared by hand: the objc2 crates for them would
//! add crates for two calls; the microphone through `AVCaptureDevice`, sent by name; System Audio
//! Recording, which has no public API, through the private TCC framework's `TCCAccessPreflight`
//! and `TCCAccessRequest`, looked up with `dlsym` as AudioCap's `AudioRecordingPermission.swift`
//! does (https://github.com/insidegui/AudioCap, BSD-2-Clause, Copyright (c) 2024 Guilherme Rambo).

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use block2::{Block, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject};
use objc2::{AnyThread, class, define_class, msg_send, sel};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString, CFType};
use objc2_foundation::{
  NSBundle, NSDistributedNotificationCenter, NSNotification, NSNotificationSuspensionBehavior,
  NSString, ns_string,
};

use crate::permissions::Access;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
  static kAXTrustedCheckOptionPrompt: &'static CFString;
  fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
  fn CGPreflightPostEventAccess() -> bool;
}

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
  fn IsSecureEventInputEnabled() -> u8;
}

// libSystem, <dlfcn.h>.
unsafe extern "C" {
  fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
  fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

const RTLD_LAZY: c_int = 0x1;
/// `RTLD_DEFAULT`: every image loaded, in load order.
const RTLD_DEFAULT: *mut c_void = -2isize as *mut c_void;
const RTLD_LOCAL: c_int = 0x4;

/// Whether the process is trusted for Accessibility; `prompt` asks the system to show its dialog
/// if not. On macOS 27.3+ that means trusted for all applications (Choose Apps passes plain AX).
pub fn accessibility(prompt: bool) -> bool {
  let all = all_apps();
  if prompt {
    return ax_trusted(true, all);
  }

  watch_changes();
  let first = || match all {
    // Any AX check of an untrusted app there notes it as recently denied.
    // SAFETY: no arguments, no preconditions; it never prompts.
    Some(_) => unsafe { CGPreflightPostEventAccess() },
    None => ax_trusted(false, None),
  };
  match NEWS.lock() {
    Ok(mut news) => {
      // Before 27.3 a check costs nothing and AX hears of the changes too.
      if all.is_none() {
        news.answer = news.answer.filter(|_| news.at.is_some());
      }

      news.answer(Instant::now(), first, || ax_trusted(false, all))
    }
    Err(_) => first(),
  }
}

/// The answer so far, and what macOS told of who has Accessibility since.
static NEWS: Mutex<News> = Mutex::new(News { at: None, answer: None });
/// AX asked just as macOS tells of a change gives the answer from before it, and keeps that for the
/// process until the next change; this long after, it gives the new one.
const SETTLED: Duration = Duration::from_secs(1);

struct News {
  /// A change AX wasn't asked about yet; of any app, macOS doesn't say which.
  at: Option<Instant>,
  /// The first answer, or AX's after the last change.
  answer: Option<bool>,
}

impl News {
  /// `first` runs once, `ask` once a change, when it settled; until then the answer from before it.
  fn answer(
    &mut self,
    now: Instant,
    first: impl FnOnce() -> bool,
    ask: impl FnOnce() -> bool,
  ) -> bool {
    if self.at.take_if(|at| now.saturating_duration_since(*at) >= SETTLED).is_some() {
      self.answer = Some(ask());
    }

    // Asked in the middle of a change, the first answer could be the one kept.
    match (self.answer, self.at) {
      (Some(answer), _) => answer,
      (None, Some(_)) => false,
      (None, None) => *self.answer.insert(first()),
    }
  }
}

define_class!(
  // SAFETY: NSObject has no subclassing requirements; Observer has no Drop impl.
  #[unsafe(super(NSObject))]
  #[name = "NimboAccessibilityObserver"]
  struct Observer;

  impl Observer {
    #[unsafe(method(changed:))]
    fn changed(&self, _: &NSNotification) {
      if let Ok(mut news) = NEWS.lock() {
        news.at = Some(Instant::now());
      }
    }
  }
);

/// Hears of the changes from now on; delivered at once, as the person is in System Settings then,
/// and the center holds notifications back from an app in the background by default.
fn watch_changes() {
  static WATCH: Once = Once::new();
  WATCH.call_once(|| {
    // SAFETY: NSObject's `init`.
    let observer: Retained<Observer> = unsafe { msg_send![Observer::alloc(), init] };
    // SAFETY: the observer has `changed:`, taking a notification, and is never released.
    unsafe {
      NSDistributedNotificationCenter::defaultCenter()
        .addObserver_selector_name_object_suspensionBehavior(
          &observer,
          sel!(changed:),
          Some(ns_string!("com.apple.accessibility.api")),
          None,
          NSNotificationSuspensionBehavior::DeliverImmediately,
        );
    }

    std::mem::forget(observer);
  });
}

/// Whether [accessibility]'s `prompt` shows a dialog: not on macOS 27.3+, which shows none to an
/// app that isn't an assistive technology; the app is added in System Settings by hand there.
pub fn accessibility_prompts() -> bool {
  all_apps().is_none()
}

/// `AXIsProcessTrustedWithOptions` with `prompt` and, given, the target option and its value.
fn ax_trusted(prompt: bool, target: Option<(&CFString, &CFString)>) -> bool {
  // SAFETY: a static of the framework.
  let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
  let flag = CFBoolean::new(prompt);
  let options = match target {
    Some((option, all)) => {
      CFDictionary::<CFString, CFType>::from_slices(&[key, option], &[flag.as_ref(), all.as_ref()])
    }
    None => CFDictionary::<CFString, CFType>::from_slices(&[key], &[flag.as_ref()]),
  };
  // SAFETY: a dictionary of the documented keys to a CFBoolean and a CFString, alive across the
  // call.
  unsafe { AXIsProcessTrustedWithOptions((&raw const *options).cast()) != 0 }
}

/// macOS 27.3's `kAXTrustedCheckOptionTargetBundleIdentifier` and
/// `kAXTrustedCheckTargetAllApplications`, looked up by name (linked, they would keep the app from
/// starting on an older macOS); `None` before 27.3.
fn all_apps() -> Option<(&'static CFString, &'static CFString)> {
  static ALL: OnceLock<Option<(usize, usize)>> = OnceLock::new();
  let load = || {
    // SAFETY: the pseudo-handle and NUL-terminated names; each symbol is a `CFStringRef const`,
    // a constant of the framework, alive for the process.
    let string = |name: &CStr| unsafe {
      let p = dlsym(RTLD_DEFAULT, name.as_ptr()).cast::<*const CFString>();
      Some(p).filter(|p| !p.is_null()).map(|p| *p).filter(|s| !s.is_null()).map(|s| s as usize)
    };
    let option = string(c"kAXTrustedCheckOptionTargetBundleIdentifier")?;
    Some((option, string(c"kAXTrustedCheckTargetAllApplications")?))
  };
  let (option, all) = (*ALL.get_or_init(load))?;
  // SAFETY: the framework's constants, never released.
  Some(unsafe { (&*(option as *const CFString), &*(all as *const CFString)) })
}

pub fn secure_input() -> bool {
  // SAFETY: no arguments, no preconditions.
  unsafe { IsSecureEventInputEnabled() != 0 }
}

/// AVFoundation, loaded at the first question about the microphone (not linked: most apps never
/// ask, and it would load at every launch); then its `AVMediaTypeAudio`, the constant "soun".
fn audio() -> Option<&'static NSString> {
  static LOADED: OnceLock<bool> = OnceLock::new();
  let path = ns_string!("/System/Library/Frameworks/AVFoundation.framework");
  // SAFETY: a system framework, whose initializers are Apple's.
  let load = || NSBundle::bundleWithPath(path).is_some_and(|b| unsafe { b.load() });
  let loaded = LOADED.get_or_init(load);
  loaded.then(|| ns_string!("soun"))
}

/// `AVCaptureDevice`'s status for audio; granted when AVFoundation can't be loaded (no prompt can
/// show then either).
pub fn microphone() -> Access {
  let Some(audio) = audio() else { return Access::Granted };
  // SAFETY: the class method takes a media type and returns an `AVAuthorizationStatus`.
  let status: isize =
    unsafe { msg_send![class!(AVCaptureDevice), authorizationStatusForMediaType: audio] };
  match status {
    0 => Access::NotDetermined,
    1 => Access::Restricted,
    2 => Access::Denied,
    _ => Access::Granted,
  }
}

/// `done` goes to the main thread from AVFoundation's.
pub fn request_microphone(done: Box<dyn FnOnce(bool) + Send>) {
  let Some(audio) = audio() else { return done(true) };
  let done = Mutex::new(Some(done));
  let block = RcBlock::new(move |granted: Bool| {
    if let Some(done) = done.lock().ok().and_then(|mut d| d.take()) {
      super::post(Duration::ZERO, Box::new(move || done(granted.as_bool())));
    }
  });
  // SAFETY: a media type and a block, which the method copies.
  let _: () = unsafe {
    msg_send![class!(AVCaptureDevice), requestAccessForMediaType: audio, completionHandler: &*block]
  };
}

/// TCC's two calls, as AudioCap declares them: the preflight answers 0 (granted), 1 (denied) or
/// another value (not asked yet); the request shows the prompt once and calls the block with the
/// answer, later, on a queue of its own.
struct Tcc {
  preflight: Preflight,
  request: Request,
}

type Preflight = unsafe extern "C" fn(service: &CFString, options: *const c_void) -> i32;
type Request =
  unsafe extern "C" fn(service: &CFString, options: *const c_void, done: &Block<dyn Fn(u8)>);

/// The TCC framework's calls, looked up at the first question; `None` when either is missing.
fn tcc() -> Option<&'static Tcc> {
  static TCC: OnceLock<Option<Tcc>> = OnceLock::new();
  let load = || {
    let path = c"/System/Library/PrivateFrameworks/TCC.framework/Versions/A/TCC";
    // SAFETY: a NUL-terminated path; the handle stays open for the process.
    let lib = unsafe { dlopen(path.as_ptr(), RTLD_LAZY | RTLD_LOCAL) };
    if lib.is_null() {
      return None;
    }

    // SAFETY: an open handle and a NUL-terminated name.
    let sym = |name: &CStr| Some(unsafe { dlsym(lib, name.as_ptr()) }).filter(|p| !p.is_null());
    let (preflight, request) = (sym(c"TCCAccessPreflight")?, sym(c"TCCAccessRequest")?);
    // SAFETY: the functions have these types.
    let (preflight, request) = unsafe {
      (
        std::mem::transmute::<*mut c_void, Preflight>(preflight),
        std::mem::transmute::<*mut c_void, Request>(request),
      )
    };
    Some(Tcc { preflight, request })
  };
  TCC.get_or_init(load).as_ref()
}

/// TCC's service of System Audio Recording, new in macOS 14.4.
fn audio_capture() -> CFRetained<CFString> {
  CFString::from_static_str("kTCCServiceAudioCapture")
}

/// Restricted before macOS 14.4, which has no such permission; not determined when TCC's calls
/// are missing.
pub fn system_audio() -> Access {
  if !objc2::available!(macos = 14.4) {
    return Access::Restricted;
  }

  let Some(tcc) = tcc() else { return Access::NotDetermined };
  // SAFETY: a service name and no options, as AudioCap calls it; it never prompts.
  match unsafe { (tcc.preflight)(&audio_capture(), std::ptr::null()) } {
    0 => Access::Granted,
    1 => Access::Denied,
    _ => Access::NotDetermined,
  }
}

/// `done` goes to the main thread from TCC's queue; false at once where it can't ask.
pub fn request_system_audio(done: Box<dyn FnOnce(bool) + Send>) {
  let tcc = tcc().filter(|_| objc2::available!(macos = 14.4));
  let Some(tcc) = tcc else { return done(false) };
  let done = Mutex::new(Some(done));
  let block = RcBlock::new(move |granted: u8| {
    if let Some(done) = done.lock().ok().and_then(|mut d| d.take()) {
      super::post(Duration::ZERO, Box::new(move || done(granted != 0)));
    }
  });
  // SAFETY: a service name, no options and a block, which TCC copies to answer later.
  unsafe { (tcc.request)(&audio_capture(), std::ptr::null(), &block) };
}

#[cfg(test)]
mod tests {
  use super::*;

  /// macOS 27.3's target option and its all-applications value are found by name there, and not
  /// before; only then does the request show no dialog.
  #[test]
  fn all_apps_from_27_3() {
    assert_eq!(all_apps().is_some(), objc2::available!(macos = 27.3));
    assert_eq!(accessibility_prompts(), all_apps().is_none());
  }

  /// The first answer holds until a change; AX is asked once a change, when it settled.
  #[test]
  fn a_change_is_asked_about_once() {
    let (at, no) = (Instant::now(), || -> bool { unreachable!("asked too often") });
    let mut news = News { at: None, answer: None };
    assert!(!news.answer(at, || false, no));
    assert!(!news.answer(at + SETTLED, no, no));
    news.at = Some(at);
    assert!(!news.answer(at + SETTLED / 2, no, no), "not settled");
    assert!(news.answer(at + SETTLED, no, || true));
    assert!(news.answer(at + SETTLED * 2, no, no));
    news.at = Some(at + SETTLED * 3);
    assert!(news.answer(at + SETTLED * 3, no, no), "not settled");
    assert!(!news.answer(at + SETTLED * 4, no, || false), "taken back");

    let mut news = News { at: Some(at), answer: None };
    assert!(!news.answer(at, no, no), "the first question in the middle of a change");
    assert!(news.answer(at + SETTLED, no, || true));
  }

  /// The private calls are still there; neither is called, so nothing prompts.
  #[test]
  fn tcc_has_its_calls() {
    if objc2::available!(macos = 14.4) {
      assert!(tcc().is_some());
    }
  }
}
