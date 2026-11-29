// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The keychain on macOS ([crate::keychain]): generic passwords in the login keychain through
//! Security's `SecItem*`, by `kSecAttrService` and `kSecAttrAccount`. The file-based keychain,
//! not the data protection one, which needs a signed app's entitlement; it asks the user before
//! another app (or another build of an unsigned one) reads an item. Thread-safe: any thread.

use std::ptr::{NonNull, null, null_mut};

use objc2_core_foundation::{CFBoolean, CFData, CFDictionary, CFRetained, CFString, CFType};
use objc2_security::{
  SecCopyErrorMessageString, SecItemAdd, SecItemCopyMatching, SecItemDelete, SecItemUpdate,
  errSecDuplicateItem, errSecItemNotFound, kSecAttrAccount, kSecAttrService, kSecClass,
  kSecClassGenericPassword, kSecMatchLimit, kSecMatchLimitOne, kSecReturnData, kSecValueData,
};

use crate::Error;

/// `OSStatus`: 0 is success.
type Status = i32;
type Query = CFRetained<CFDictionary<CFString, CFType>>;

/// A dictionary of `pairs` and the generic password of `service` and `account`.
fn query(service: &str, account: &str, pairs: &[(&CFString, &CFType)]) -> Query {
  let (service, account) = (CFString::from_str(service), CFString::from_str(account));
  // SAFETY: Security's constant keys and values, CFStrings that live for the process.
  let mut keys = unsafe { vec![kSecClass, kSecAttrService, kSecAttrAccount] };
  let mut values: Vec<&CFType> = vec![unsafe { kSecClassGenericPassword }, &service, &account];
  for (k, v) in pairs {
    keys.push(k);
    values.push(v);
  }

  CFDictionary::from_slices(&keys, &values)
}

/// Security's message for `status`, with what failed.
fn failed(what: &str, status: Status) -> Error {
  // SAFETY: no preconditions; `reserved` is null as documented.
  let msg = unsafe { SecCopyErrorMessageString(status, null_mut()) };
  let msg = msg.map_or_else(|| "unknown error".into(), |m| m.to_string());
  Error::System(format!("the keychain {what}: {msg} ({status})"))
}

/// Adds the item, or changes its data when there is one.
pub fn set(service: &str, account: &str, secret: &[u8]) -> Result<(), Error> {
  let data = CFData::from_bytes(secret);
  // SAFETY: CFString keys with values of the types Security reads for them.
  let status = unsafe {
    let item = query(service, account, &[(kSecValueData, &data)]);
    match SecItemAdd(item.as_opaque(), null_mut()) {
      s if s == errSecDuplicateItem => {
        let change = CFDictionary::<CFString, CFType>::from_slices(&[kSecValueData], &[&data]);
        SecItemUpdate(query(service, account, &[]).as_opaque(), change.as_opaque())
      }
      s => s,
    }
  };

  match status {
    0 => Ok(()),
    s => Err(failed("didn't store the secret", s)),
  }
}

pub fn get(service: &str, account: &str) -> Result<Option<Vec<u8>>, Error> {
  let mut out: *const CFType = null();
  // SAFETY: a query of CFString keys, the data returned retained for us (the Copy rule).
  let status = unsafe {
    let yes = CFBoolean::new(true);
    let one = [(kSecReturnData, yes as &CFType), (kSecMatchLimit, kSecMatchLimitOne)];
    SecItemCopyMatching(query(service, account, &one).as_opaque(), &mut out)
  };

  match status {
    // SAFETY: a +1 CFData (kSecReturnData with one match), released when dropped.
    0 => match NonNull::new(out as *mut CFData) {
      Some(data) => Ok(Some(unsafe { CFRetained::from_raw(data) }.to_vec())),
      None => Ok(Some(Vec::new())),
    },
    s if s == errSecItemNotFound => Ok(None),
    s => Err(failed("didn't read the secret", s)),
  }
}

pub fn delete(service: &str, account: &str) -> Result<bool, Error> {
  // SAFETY: a query of CFString keys.
  match unsafe { SecItemDelete(query(service, account, &[]).as_opaque()) } {
    0 => Ok(true),
    s if s == errSecItemNotFound => Ok(false),
    s => Err(failed("didn't delete the secret", s)),
  }
}
