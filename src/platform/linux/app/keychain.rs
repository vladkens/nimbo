// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The keychain on Linux ([crate::keychain]): the Secret Service (`org.freedesktop.secrets`:
//! GNOME Keyring, KWallet) over the session bus ([dbus]), its items in the default collection
//! with the attributes `service` and `account`, as `secret-tool` reads them. A session of the
//! `plain` algorithm: the secret goes unencrypted over the local bus, as libsecret's does where
//! it can't encrypt. A locked collection is unlocked, and a missing default one made, through
//! the service's prompt, which waits for the user ([dbus::call_until]). Any thread.
//! <https://specifications.freedesktop.org/secret-service-spec/latest/>

use std::ffi::c_int;
use std::time::Duration;

use super::super::P;
use super::super::dbus::{self, Gv, V};
use crate::Error;

const NAME: &str = "org.freedesktop.secrets";
const PATH: &str = "/org/freedesktop/secrets";
const SERVICE: &str = "org.freedesktop.Secret.Service";
const COLLECTION: &str = "org.freedesktop.Secret.Collection";
const ITEM: &str = "org.freedesktop.Secret.Item";
const PROMPT: &str = "org.freedesktop.Secret.Prompt";
const ITEM_LABEL: &str = "org.freedesktop.Secret.Item.Label";
const ITEM_ATTRIBUTES: &str = "org.freedesktop.Secret.Item.Attributes";
const MS: c_int = 5000;
/// How long the user has to answer the service's prompt.
const ASK: Duration = Duration::from_secs(300);

/// The attributes of an item: what it is found by.
fn attributes(service: &str, account: &str) -> V {
  let entry = |k: &str, v: &str| V::Entry(Box::new(V::s(k)), Box::new(V::s(v)));
  V::Array("{ss}", vec![entry("service", service), entry("account", account)])
}

/// `CreateItem`'s arguments: the label and attributes, the secret (`(oayays)`: the session, no
/// parameters with `plain`, the value, its content type) and to replace an item of the same
/// attributes.
fn create_item(session: &str, service: &str, account: &str, secret: &[u8]) -> V {
  let label = V::S(format!("{service} ({account})"));
  let attrs = attributes(service, account);
  let props = V::dict(vec![(ITEM_LABEL, label), (ITEM_ATTRIBUTES, attrs)]);
  let kind = match std::str::from_utf8(secret) {
    Ok(_) => "text/plain; charset=utf8",
    Err(_) => "application/octet-stream",
  };

  let value = vec![V::O(session.into()), V::Bytes(Vec::new()), V::Bytes(secret.into()), V::s(kind)];
  V::Tuple(vec![props, V::Tuple(value), V::B(true)])
}

/// A session with the service, closed when dropped.
struct Session {
  bus: P,
  path: String,
}

impl Session {
  fn open() -> Result<Self, Error> {
    let bus = dbus::session().map_err(Error::Unsupported)?;
    let args = V::Tuple(vec![V::s("plain"), V::Var(Box::new(V::s("")))]);
    let rep =
      dbus::call(bus, NAME, PATH, SERVICE, "OpenSession", args, MS).map_err(|e| {
        match ["ServiceUnknown", "NameHasNoOwner"].iter().any(|n| e.contains(n)) {
          true => {
            Error::Unsupported(format!("no Secret Service (GNOME Keyring, KWallet) runs: {e}"))
          }
          false => Error::System(format!("the Secret Service didn't open a session: {e}")),
        }
      })?;
    Ok(Self { bus, path: rep.child(1).str() })
  }

  fn call(&self, path: &str, iface: &str, method: &str, args: V) -> Result<Gv, Error> {
    let rep = dbus::call(self.bus, NAME, path, iface, method, args, MS);
    rep.map_err(|e| Error::System(format!("the Secret Service's {method}: {e}")))
  }

  /// Shows prompt `path` (none at `/`) and waits for the user: the prompt's result.
  fn prompt(&self, path: &str) -> Result<Option<Gv>, Error> {
    if path == "/" || path.is_empty() {
      return Ok(None);
    }

    let names = [NAME, path, PROMPT, "Prompt"];
    let args = V::Tuple(vec![V::s("")]);
    let done = dbus::call_until(self.bus, names, args, "Completed", ASK)
      .map_err(|e| Error::System(format!("the Secret Service's prompt: {e}")))?
      .ok_or_else(|| Error::System("the Secret Service's prompt had no answer".into()))?;
    match done.child(0).bool() {
      true => Err(Error::System("the keyring's prompt was dismissed".into())),
      false => Ok(Some(done.child(1).inner())),
    }
  }

  fn unlock(&self, paths: &[String]) -> Result<(), Error> {
    if paths.is_empty() {
      return Ok(());
    }

    let objects = V::Array("o", paths.iter().map(|p| V::O(p.clone())).collect());
    let rep = self.call(PATH, SERVICE, "Unlock", V::Tuple(vec![objects]))?;
    self.prompt(&rep.child(1).str()).map(|_| ())
  }

  /// The default collection, unlocked; made (the user giving it a password) when there is none.
  fn collection(&self) -> Result<String, Error> {
    let alias = self.call(PATH, SERVICE, "ReadAlias", V::Tuple(vec![V::s("default")]))?;
    let mut path = alias.child(0).str();
    if path == "/" || path.is_empty() {
      let label = "org.freedesktop.Secret.Collection.Label";
      let args = V::Tuple(vec![V::dict(vec![(label, V::s("Login"))]), V::s("default")]);
      let rep = self.call(PATH, SERVICE, "CreateCollection", args)?;
      path = rep.child(0).str();
      if path == "/" {
        path = self.prompt(&rep.child(1).str())?.map(|v| v.str()).unwrap_or_default();
      }
    }

    if path == "/" || path.is_empty() {
      return Err(Error::System("the Secret Service has no default keyring".into()));
    }

    self.unlock(std::slice::from_ref(&path))?;
    Ok(path)
  }

  /// The items of `service` and `account`, unlocked.
  fn items(&self, service: &str, account: &str) -> Result<Vec<String>, Error> {
    let args = V::Tuple(vec![attributes(service, account)]);
    let rep = self.call(PATH, SERVICE, "SearchItems", args)?;
    let (mut items, locked) = (rep.child(0).strs(), rep.child(1).strs());
    self.unlock(&locked)?;
    items.extend(locked);
    Ok(items)
  }
}

impl Drop for Session {
  fn drop(&mut self) {
    let close = "org.freedesktop.Secret.Session";
    let _ = dbus::call(self.bus, NAME, &self.path, close, "Close", V::Tuple(Vec::new()), MS);
  }
}

pub fn set(service: &str, account: &str, secret: &[u8]) -> Result<(), Error> {
  let s = Session::open()?;
  let collection = s.collection()?;
  let rep =
    s.call(&collection, COLLECTION, "CreateItem", create_item(&s.path, service, account, secret))?;
  s.prompt(&rep.child(1).str()).map(|_| ())
}

pub fn get(service: &str, account: &str) -> Result<Option<Vec<u8>>, Error> {
  let s = Session::open()?;
  let Some(item) = s.items(service, account)?.into_iter().next() else { return Ok(None) };
  let rep = s.call(&item, ITEM, "GetSecret", V::Tuple(vec![V::O(s.path.clone())]))?;
  Ok(Some(rep.child(0).child(2).bytes()))
}

pub fn delete(service: &str, account: &str) -> Result<bool, Error> {
  let s = Session::open()?;
  let items = s.items(service, account)?;
  for item in &items {
    let rep = s.call(item, ITEM, "Delete", V::Tuple(Vec::new()))?;
    s.prompt(&rep.child(0).str())?;
  }

  Ok(!items.is_empty())
}

#[cfg(test)]
mod tests {
  use super::*;

  /// The calls' arguments have the types the spec gives.
  #[test]
  fn arguments_are_the_specs() {
    assert_eq!(attributes("s", "a").ty(), "a{ss}");
    assert_eq!(create_item("/s", "svc", "ann", b"pw").ty(), "(a{sv}(oayays)b)");
    let V::Tuple(args) = create_item("/s", "svc", "ann", &[0xff]) else { panic!() };
    let V::Tuple(secret) = &args[1] else { panic!() };
    assert_eq!(secret[3], V::s("application/octet-stream"));
    assert_eq!(secret[2], V::Bytes(vec![0xff]));
  }
}
