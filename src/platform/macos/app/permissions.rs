// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Accessibility access (ApplicationServices' `AXIsProcessTrustedWithOptions`) and Secure Input
//! (Carbon's `IsSecureEventInputEnabled`), declared by hand: the objc2 crates for them would add
//! crates for two calls; the microphone through `AVCaptureDevice`, sent by name; System Audio
//! Recording, which has no public API, through the private TCC framework's `TCCAccessPreflight`
//! and `TCCAccessRequest`, looked up with `dlsym` as AudioCap's `AudioRecordingPermission.swift`
//! does (https://github.com/insidegui/AudioCap, BSD-2-Clause, Copyright (c) 2024 Guilherme Rambo).

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use block2::{Block, RcBlock};
use objc2::runtime::Bool;
use objc2::{class, msg_send};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFRetained, CFString};
use objc2_foundation::{NSBundle, NSString, ns_string};

use crate::permissions::Access;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
  static kAXTrustedCheckOptionPrompt: &'static CFString;
  fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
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
const RTLD_LOCAL: c_int = 0x4;

/// Whether the process is trusted for Accessibility; `prompt` shows the system's dialog if not.
pub fn accessibility(prompt: bool) -> bool {
  // SAFETY: a static of the framework.
  let key: &CFString = unsafe { kAXTrustedCheckOptionPrompt };
  let options = CFDictionary::from_slices(&[key], &[CFBoolean::new(prompt)]);
  // SAFETY: a dictionary of the documented key to a CFBoolean, alive across the call.
  unsafe { AXIsProcessTrustedWithOptions((&raw const *options).cast()) != 0 }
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

  /// The private calls are still there; neither is called, so nothing prompts.
  #[test]
  fn tcc_has_its_calls() {
    if objc2::available!(macos = 14.4) {
      assert!(tcc().is_some());
    }
  }
}
