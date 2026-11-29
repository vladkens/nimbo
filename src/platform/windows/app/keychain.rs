// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The keychain on Windows ([crate::keychain]): Credential Manager's generic credentials, kept on
//! this machine for the user (`CRED_PERSIST_LOCAL_MACHINE`), named by the service and the account
//! ([target]), the account as the user name. It never asks the user. Thread-safe: any thread.
//! A process without the user's interactive logon session has none: over SSH, or elevated by a
//! scheduled task after a restart, a write fails with `ERROR_NO_SUCH_LOGON_SESSION`.

use std::io;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_NO_SUCH_LOGON_SESSION, ERROR_NOT_FOUND};
use windows_sys::Win32::Security::Credentials::{
  CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW,
  CredWriteW,
};

use super::super::wide;
use crate::Error;
use crate::platform::credential_target as target;

/// What failed, with the system's message for the last error: [Error::Unsupported] where the
/// process has no logon session with credentials (SSH, a service, a task's elevated token).
fn failed(what: &str) -> Error {
  let e = io::Error::last_os_error();
  match e.raw_os_error() == Some(ERROR_NO_SUCH_LOGON_SESSION as i32) {
    true => Error::Unsupported(format!("Credential Manager has no logon session here: {e}")),
    false => Error::System(format!("Credential Manager {what}: {e}")),
  }
}

fn not_found() -> bool {
  io::Error::last_os_error().raw_os_error() == Some(ERROR_NOT_FOUND as i32)
}

pub fn set(service: &str, account: &str, secret: &[u8]) -> Result<(), Error> {
  let (mut name, mut user) = (wide(&target(service, account)), wide(account));
  let cred = CREDENTIALW {
    Type: CRED_TYPE_GENERIC,
    TargetName: name.as_mut_ptr(),
    CredentialBlobSize: secret.len() as u32,
    CredentialBlob: secret.as_ptr().cast_mut(),
    Persist: CRED_PERSIST_LOCAL_MACHINE,
    UserName: user.as_mut_ptr(),
    ..CREDENTIALW::default()
  };
  // SAFETY: the strings and the blob outlive the call, which copies them.
  match unsafe { CredWriteW(&cred, 0) } {
    0 => Err(failed("didn't store the secret")),
    _ => Ok(()),
  }
}

pub fn get(service: &str, account: &str) -> Result<Option<Vec<u8>>, Error> {
  let name = wide(&target(service, account));
  let mut cred: *mut CREDENTIALW = null_mut();
  // SAFETY: a NUL-terminated name; the credential Windows allocates is freed after the copy.
  unsafe {
    if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut cred) == 0 {
      return match not_found() {
        true => Ok(None),
        false => Err(failed("didn't read the secret")),
      };
    }

    let c = &*cred;
    let blob = match c.CredentialBlob.is_null() {
      true => Vec::new(),
      false => std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec(),
    };

    CredFree(cred.cast());
    Ok(Some(blob))
  }
}

pub fn delete(service: &str, account: &str) -> Result<bool, Error> {
  let name = wide(&target(service, account));
  // SAFETY: a NUL-terminated name.
  match unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } {
    0 if not_found() => Ok(false),
    0 => Err(failed("didn't delete the secret")),
    _ => Ok(true),
  }
}
