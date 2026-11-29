// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Secrets the OS keeps for the app, passwords and tokens: stored ([set]), read back ([get]) and
//! deleted ([delete]) by a service and an account, as Apple's generic passwords are, kept
//! encrypted by the OS between launches and locked with the user's login.
//!
//! | | where | what the user sees |
//! |---|---|---|
//! | macOS | the login keychain, `SecItem*` with `kSecClassGenericPassword` | Keychain Access: the item named by the service, with its account; `security find-generic-password -s <service> -a <account>` |
//! | Windows | Credential Manager, a generic credential kept on the machine (`CredWriteW`), named `<service>:<account>` | Control Panel's Windows Credentials; `cmdkey /list` |
//! | Linux | the Secret Service on the session bus (GNOME Keyring, KWallet), the default keyring's item with the attributes `service` and `account` | Seahorse (Passwords and Keys); `secret-tool lookup service <service> account <account>` |
//!
//! Each call waits for the OS's answer, which may wait for the user: macOS asks to allow an item
//! another build of the app made (an unsigned app's every rebuild), the Secret Service to unlock
//! the keyring (locked after a login without a password, or by the user) or to make the first
//! one. Calls run on any thread and never run a loop of the app's, so nothing calls back into a
//! window meanwhile; on the main thread its windows stop drawing while the prompt waits, so call
//! from a thread of the app's own where one may come, its answer back through a
//! [crate::Proxy]. Windows never asks.
//!
//! The system's keychain is used once [crate::app] runs. Before it, and in a process that never
//! runs it (tests, the [crate::Harness]), the secrets are kept in memory, a store per thread, so
//! tests never touch the user's keychain nor, run side by side, each other's secrets.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::platform::keychain as imp;
use crate::{Error, runloop};

/// The most bytes a secret holds, the least the OSes keep (Windows' Credential Manager,
/// `CRED_MAX_CREDENTIAL_BLOB_SIZE`), checked everywhere so an app that fits on one OS fits on
/// all.
pub const MAX_SECRET: usize = 2560;

thread_local! {
  /// The secrets where no app runs, by service and account: each test its own.
  static MEMORY: RefCell<BTreeMap<(String, String), Vec<u8>>> = RefCell::default();
}

/// Stores `secret` (text or bytes) for `service` and `account`, replacing the one there.
/// [Error::Invalid] for an empty service or account, a NUL in either, or a secret over
/// [MAX_SECRET].
pub fn set(service: &str, account: &str, secret: impl AsRef<[u8]>) -> Result<(), Error> {
  let secret = secret.as_ref();
  check(service, account)?;
  if secret.len() > MAX_SECRET {
    let n = secret.len();
    return Err(Error::Invalid(format!("a secret of {n} bytes: the most is {MAX_SECRET}")));
  }

  if runloop::started() {
    return imp::set(service, account, secret);
  }

  MEMORY.with_borrow_mut(|m| m.insert(key(service, account), secret.to_vec()));
  Ok(())
}

/// The secret stored for `service` and `account`, `None` when there is none; text stored is its
/// UTF-8 (`String::from_utf8`).
pub fn get(service: &str, account: &str) -> Result<Option<Vec<u8>>, Error> {
  check(service, account)?;
  match runloop::started() {
    true => imp::get(service, account),
    false => Ok(MEMORY.with_borrow(|m| m.get(&key(service, account)).cloned())),
  }
}

/// Deletes the secret stored for `service` and `account`: whether there was one.
pub fn delete(service: &str, account: &str) -> Result<bool, Error> {
  check(service, account)?;
  match runloop::started() {
    true => imp::delete(service, account),
    false => Ok(MEMORY.with_borrow_mut(|m| m.remove(&key(service, account)).is_some())),
  }
}

/// A service and an account every OS takes: neither empty, no NUL (a C string's end).
fn check(service: &str, account: &str) -> Result<(), Error> {
  for (what, s) in [("service", service), ("account", account)] {
    if s.is_empty() || s.contains('\0') {
      return Err(Error::Invalid(format!("a keychain item's {what} {s:?}: empty or with a NUL")));
    }
  }

  Ok(())
}

fn key(service: &str, account: &str) -> (String, String) {
  (service.into(), account.into())
}

#[cfg(test)]
mod tests {
  use super::*;

  /// Outside an app, a secret is kept in memory: stored, replaced, read and deleted.
  #[test]
  fn a_secret_outside_an_app_is_kept_in_memory() {
    let (s, a) = ("nimbo.test.memory", "ann");
    assert_eq!(get(s, a), Ok(None));
    set(s, a, "hunter2").unwrap();
    assert_eq!(get(s, a), Ok(Some(b"hunter2".to_vec())));
    set(s, a, [0u8, 255, 1]).unwrap();
    assert_eq!(get(s, a), Ok(Some(vec![0, 255, 1])));
    assert_eq!(get(s, "bob"), Ok(None), "another account's own");
    assert_eq!(delete(s, a), Ok(true));
    assert_eq!((get(s, a), delete(s, a)), (Ok(None), Ok(false)));
  }

  /// A store per thread: tests side by side never see each other's.
  #[test]
  fn each_thread_has_its_own_store() {
    let (s, a) = ("nimbo.test.threads", "ann");
    set(s, a, "mine").unwrap();
    std::thread::spawn(move || {
      assert_eq!(get(s, a), Ok(None));
      set(s, a, "theirs").unwrap();
    })
    .join()
    .unwrap();
    assert_eq!(get(s, a), Ok(Some(b"mine".to_vec())));
  }

  #[test]
  fn what_no_os_takes_is_refused() {
    let invalid = |r: Result<(), Error>| matches!(r, Err(Error::Invalid(_)));
    assert!(invalid(set("", "ann", "x")));
    assert!(invalid(set("nimbo.test", "", "x")));
    assert!(invalid(set("nimbo.test", "a\0b", "x")));
    assert!(invalid(set("nimbo.test", "ann", vec![0; MAX_SECRET + 1])));
    assert!(matches!(get("nimbo\0", "ann"), Err(Error::Invalid(_))));
    assert_eq!(set("nimbo.test.max", "ann", vec![7; MAX_SECRET]), Ok(()));
  }
}
