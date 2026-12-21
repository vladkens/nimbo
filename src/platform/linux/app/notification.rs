// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Notifications on Linux ([crate::notification]): `org.freedesktop.Notifications` on the session
//! bus ([dbus]), the desktop's notification server (GNOME Shell, Plasma, dunst, mako), the app
//! named by its name and its desktop entry (`desktop-entry`, [crate::desktop]'s), which gives the
//! icon. The server's own numbers are kept by the app's ids: one posted again closes the earlier
//! one and shows anew. GTK's thread.
//! <https://specifications.freedesktop.org/notification-spec/latest/>

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_int;

use super::super::dbus::{self, V};
use super::info;
use crate::permissions::Access;

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const MS: c_int = 2000;

thread_local! {
  /// The server's number of each notification posted with an id.
  static SHOWN: RefCell<HashMap<String, u32>> = RefCell::default();
  /// The server takes markup in the body (`body-markup`), so text goes escaped; asked again
  /// until a server answers.
  static MARKUP: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Every session may have a server; [post] says when none runs.
pub fn available() -> Result<(), String> {
  Ok(())
}

/// `body` as the server shows it: escaped where it reads markup, which would take `<` and `&` as
/// tags and entities.
fn body_text(body: &str, markup: bool) -> String {
  match markup {
    true => body.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"),
    false => body.into(),
  }
}

/// `Notify`'s arguments: the app's name, none replaced (0), no icon of its own (the desktop
/// entry's shows; a name with no icon installed draws a blank page on Plasma), the summary and
/// body, no actions, the desktop entry, the server's own timeout (-1).
fn notify((name, id): (&str, &str), title: &str, body: &str, markup: bool) -> V {
  let hints = V::dict(vec![("desktop-entry", V::s(id))]);
  let (title, body) = (V::s(title), V::S(body_text(body, markup)));
  let args = vec![V::s(name), V::U(0), V::s(""), title, body, V::Array("s", vec![])];
  V::Tuple([args, vec![hints, V::I(-1)]].concat())
}

pub fn post(title: &str, body: &str, id: Option<&str>) -> Result<(), String> {
  let bus = dbus::session()?;
  let call = |method: &str, args: V| dbus::call(bus, NAME, PATH, NAME, method, args, MS);
  let markup = MARKUP.get().or_else(|| {
    let caps = call("GetCapabilities", V::Tuple(vec![])).ok()?;
    let markup = caps.child(0).strs().iter().any(|c| c == "body-markup");
    MARKUP.set(Some(markup));
    Some(markup)
  });

  // The earlier one goes and this one shows anew, not `replaces_id`: Plasma updates one whose
  // popup has expired unseen. One gone already answers an error, ignored.
  if let Some(old) = id.and_then(|id| SHOWN.with_borrow_mut(|s| s.remove(id))) {
    let _ = call("CloseNotification", V::Tuple(vec![V::U(old)]));
  }

  let app = info();
  // No answer: no server to show it either, so the escaping hardly matters; Notify says why.
  let args = notify((app.name, app.id), title, body, markup.unwrap_or(true));
  let rep = call("Notify", args).map_err(|e| format!("no notification server took it: {e}"))?;
  if let Some(id) = id {
    SHOWN.with_borrow_mut(|s| s.insert(id.into(), rep.child(0).u32()));
  }

  Ok(())
}

/// Nothing asks: the desktop's settings mute an app.
pub fn access() -> Access {
  Access::Granted
}

pub fn request_access(done: Box<dyn FnOnce(bool) + Send>) {
  done(true)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn notify_takes_the_spec_s_arguments() {
    let args = notify(("Example", "com.example.app"), "Export finished", "a < b & c", true);
    assert_eq!(args.ty(), "(susssasa{sv}i)");
    let V::Tuple(items) = &args else { unreachable!() };
    assert_eq!((&items[1], &items[2]), (&V::U(0), &V::s("")));
    assert_eq!(items[4], V::s("a &lt; b &amp; c"));
    assert_eq!(body_text("a < b", false), "a < b");
  }
}
