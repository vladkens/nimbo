// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Who is at the other end of the input method's socket ([crate::input_method]'s "Who may
//! type"): its audit token (`LOCAL_PEERTOKEN`), its code by that token
//! (`SecCodeCopyGuestWithAttributes`), checked valid now and read for its Team ID and identifier;
//! [trusts] decides. The last peer trusted is kept by its token, which names one process.

use std::ffi::c_void;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::ptr::{self, NonNull};
use std::sync::{Mutex, OnceLock};

use objc2_core_foundation::{
  CFBoolean, CFData, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};
use objc2_security::{
  SecCSFlags, SecCode, SecStaticCode, kSecCSSigningInformation, kSecCodeInfoEntitlementsDict,
  kSecCodeInfoFlags, kSecCodeInfoIdentifier, kSecCodeInfoTeamIdentifier, kSecGuestAttributeAudit,
};

use super::wire::{Signer, trusts};

/// `<sys/un.h>`: the level of a local socket's options, and the peer's audit token.
const SOL_LOCAL: i32 = 0;
const LOCAL_PEERTOKEN: i32 = 6;

type Token = [u32; 8];

/// `kSecCodeSignatureRuntime`, the hardened runtime in a signature's flags.
const RUNTIME: i64 = 0x10000;
/// Entitlements that let another process put code into one: `DYLD_` variables, a debugger.
const INJECTING: [&str; 2] =
  ["com.apple.security.cs.allow-dyld-environment-variables", "com.apple.security.get-task-allow"];

#[link(name = "System")]
unsafe extern "C" {
  fn getsockopt(fd: i32, level: i32, name: i32, value: *mut c_void, len: *mut u32) -> i32;
}

/// Whether the peer of `stream` may talk to this process (`id`: and has that identifier).
pub fn check(stream: &UnixStream, id: Option<&str>) -> Result<(), String> {
  static LAST: Mutex<Option<(Token, Option<String>)>> = Mutex::new(None);
  let token = peer_token(stream).ok_or("the peer's token can't be read")?;
  let want = id.map(str::to_string);
  let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
  if last.as_ref() == Some(&(token, want.clone())) {
    return Ok(());
  }

  let ours = ours().as_ref().map_err(|e| format!("this process's signature: {e}"))?;
  let theirs = signer(Some(token))?;
  trusts(ours, &theirs, id)?;
  *last = Some((token, want));
  Ok(())
}

/// This process's signer, read once; when it can't be read, nothing is trusted.
fn ours() -> &'static Result<Signer, String> {
  static OURS: OnceLock<Result<Signer, String>> = OnceLock::new();
  OURS.get_or_init(|| signer(None))
}

fn peer_token(stream: &UnixStream) -> Option<Token> {
  let mut token: Token = [0; 8];
  let mut len = size_of::<Token>() as u32;
  // SAFETY: a socket's fd and a buffer of `len` bytes for the token.
  let err = unsafe {
    getsockopt(stream.as_raw_fd(), SOL_LOCAL, LOCAL_PEERTOKEN, (&raw mut token).cast(), &mut len)
  };
  (err == 0 && len as usize == size_of::<Token>()).then_some(token)
}

/// The signer of the process with audit token `token`, or of this one for `None`; `Err` when its
/// signature isn't valid.
fn signer(token: Option<Token>) -> Result<Signer, String> {
  let code = code(token)?;
  // SAFETY: a code object, no requirement.
  let valid = unsafe { code.check_validity(SecCSFlags::empty(), None) };
  if valid != 0 {
    return Err(format!("its signature isn't valid ({valid})"));
  }

  let info = signing_info(&code)?;
  let text = |key: &CFString| {
    info.get(key).and_then(|v| v.downcast_ref::<CFString>().map(|s| s.to_string()))
  };
  // SAFETY: CFString constants of the framework.
  let (team, id, flags, entitlements) = unsafe {
    let flags = info.get(kSecCodeInfoFlags).and_then(|v| v.downcast_ref::<CFNumber>()?.as_i64());
    let entitlements = info.get(kSecCodeInfoEntitlementsDict);
    (text(kSecCodeInfoTeamIdentifier), text(kSecCodeInfoIdentifier), flags, entitlements)
  };

  // SAFETY: an entitlements dictionary has string keys.
  let entitlements: Option<CFRetained<CFDictionary<CFString, CFType>>> =
    entitlements.map(|e| unsafe { CFRetained::cast_unchecked(e) });
  let granted = |key: &str| {
    let value = entitlements.as_ref().and_then(|e| e.get(&CFString::from_str(key)));
    value.and_then(|v| v.downcast_ref::<CFBoolean>().map(|b| b.as_bool())).unwrap_or(false)
  };
  let injectable = INJECTING.iter().any(|&key| granted(key));
  let hardened = flags.is_some_and(|f| f & RUNTIME != 0);
  Ok(Signer { team, id: id.unwrap_or_default(), hardened, injectable })
}

/// The code of the process with audit token `token`, or of this one for `None`.
fn code(token: Option<Token>) -> Result<CFRetained<SecCode>, String> {
  let mut code: *mut SecCode = ptr::null_mut();
  let flags = SecCSFlags::empty();
  // SAFETY: an attributes dictionary of the audit token's data, or this process; `code` receives
  // a +1 reference.
  let err = unsafe {
    match token {
      Some(token) => {
        let bytes = std::slice::from_raw_parts((&raw const token).cast::<u8>(), size_of::<Token>());
        let data = CFData::from_bytes(bytes);
        let attrs =
          CFDictionary::<CFString, CFType>::from_slices(&[kSecGuestAttributeAudit], &[&*data]);
        let attrs = Some(attrs.as_opaque());
        SecCode::copy_guest_with_attributes(None, attrs, flags, NonNull::from(&mut code))
      }
      None => SecCode::copy_self(flags, NonNull::from(&mut code)),
    }
  };

  // SAFETY: a Copy function's +1 reference, or null.
  let code = NonNull::new(code).filter(|_| err == 0).map(|c| unsafe { CFRetained::from_raw(c) });
  code.ok_or_else(|| format!("its code can't be found ({err})"))
}

/// What `code`'s signature says: its Team ID, identifier, flags and entitlements among the rest.
fn signing_info(code: &SecCode) -> Result<CFRetained<CFDictionary<CFString, CFType>>, String> {
  let mut info: *const CFDictionary = ptr::null();
  let what = SecCSFlags(kSecCSSigningInformation);
  // SAFETY: a SecCode is a SecStaticCode where the call takes one (Apple documents both); `info`
  // receives a +1 dictionary.
  let err = unsafe {
    let static_code = &*(code as *const SecCode).cast::<SecStaticCode>();
    SecCode::copy_signing_information(static_code, what, NonNull::from(&mut info))
  };

  // SAFETY: a Copy function's +1 reference, or null.
  let info =
    NonNull::new(info.cast_mut()).filter(|_| err == 0).map(|i| unsafe { CFRetained::from_raw(i) });
  let info = info.ok_or_else(|| format!("its signature can't be read ({err})"))?;
  // SAFETY: the signing information's keys are strings.
  Ok(unsafe { CFRetained::cast_unchecked(info) })
}
