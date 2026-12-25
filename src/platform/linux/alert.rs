// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! System alerts on Linux ([crate::Alert]) as GTK 3 message dialogs: modal and transient for the
//! window that asked ([crate::Alert::show]), its answer sent to the window, or on their own,
//! above the others ([crate::Main::alert]). Made and shown from an idle, outside the window's
//! borrow; GTK doesn't block while one is up, and its answer goes from an idle after `response`,
//! waiting while the window is busy up the stack.
//!
//! The buttons go left to right Cancel first, Return's last, the rest between in the order given
//! reversed, as GNOME's dialogs have them; each answers with its number, Escape or the window's
//! close with `GTK_RESPONSE_DELETE_EVENT`, read as Cancel. Return's gets GNOME's
//! `suggested-action` style, a destructive one `destructive-action`. The check box goes in the
//! message area under the text.

use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_int};
use std::ptr::null_mut;
use std::sync::OnceLock;

use super::dbus::cstr;
use super::dl::fns;
use super::{FALSE, Fp, P, S, TRUE, connect_id, gtk, lib, load, slot, window_busy, with_data};
use crate::Alert;
use crate::app::Event;
use crate::diag::say;
use crate::menu::ButtonRole;
use crate::shell::OnAlert;
use crate::ui::Id;

/// `GTK_DIALOG_MODAL | GTK_DIALOG_DESTROY_WITH_PARENT`.
const MODAL: c_int = 1 | 2;
/// `GTK_MESSAGE_WARNING` and `GTK_MESSAGE_QUESTION`.
const WARNING: c_int = 1;
const QUESTION: c_int = 2;
/// `GTK_BUTTONS_NONE`.
const NO_BUTTONS: c_int = 0;

fns!(Dialogs {
  fn gtk_dialog_add_button(d: P, label: S, response: c_int) -> P;
  fn gtk_dialog_set_default_response(d: P, response: c_int);
  fn gtk_message_dialog_get_message_area(d: P) -> P;
  fn gtk_check_button_new_with_label(label: S) -> P;
  fn gtk_toggle_button_get_active(b: P) -> c_int;
  fn gtk_widget_get_style_context(w: P) -> P;
  fn gtk_style_context_add_class(c: P, name: S);
  fn gtk_widget_show(w: P);
  fn gtk_window_set_keep_above(w: P, on: c_int);
});

/// The constructors, variadic: looked up apart from [Dialogs].
type New = unsafe extern "C" fn(P, c_int, c_int, c_int, *const c_char, ...) -> P;
type Secondary = unsafe extern "C" fn(P, *const c_char, ...);

fn dialogs() -> Option<&'static (Dialogs, New, Secondary)> {
  static FOUND: OnceLock<Option<(Dialogs, New, Secondary)>> = OnceLock::new();
  let find = || {
    let lib = lib()?;
    // SAFETY: GTK 3's functions of these signatures (gtkmessagedialog.h).
    let (new, secondary) = unsafe {
      (
        lib.sym::<New>("gtk_message_dialog_new\0")?,
        lib.sym("gtk_message_dialog_format_secondary_text\0")?,
      )
    };
    Some((Dialogs::load(&lib)?, new, secondary))
  };
  FOUND.get_or_init(find).as_ref()
}

/// Where an alert's answer goes.
enum To {
  /// Window `win`'s alert `on`.
  Window {
    win: u64,
    on: Id,
  },
  App(OnAlert),
}

/// An alert of ours, by number: what it shows (until made), its dialog and check box once made,
/// and its answer once given.
struct Up {
  n: u64,
  alert: Option<Alert<usize>>,
  to: To,
  dialog: P,
  check: P,
  answer: Option<(Option<usize>, bool)>,
}

thread_local! {
  static UP: RefCell<Vec<Up>> = const { RefCell::new(Vec::new()) };
  static NEXT: Cell<u64> = const { Cell::new(0) };
}

/// Window `win` asks for `a` as its alert `on`: shown from an idle.
pub fn ask(win: u64, on: Id, a: Alert<usize>) {
  queue(a, To::Window { win, on });
}

/// Shows `a` on its own, above the other windows, then `done` with its answer; logged where GTK
/// isn't there, answered with no button.
pub fn alert(a: Alert<usize>, done: OnAlert) {
  if load().is_none() || dialogs().is_none() {
    say!(Warn, "alert, with no GTK to show it: {}: {}", a.title, a.message);
    return done(None, false);
  }

  queue(a, To::App(done));
}

fn queue(a: Alert<usize>, to: To) {
  let n = NEXT.get() + 1;
  NEXT.set(n);
  let (dialog, check) = (null_mut(), null_mut());
  UP.with_borrow_mut(|u| u.push(Up { n, alert: Some(a), to, dialog, check, answer: None }));
  unsafe { (gtk().g_idle_add)(on_show as Fp, n as usize as P) };
}

/// Makes and shows alert `data`, transient for its window while that is open.
unsafe extern "C" fn on_show(data: P) -> c_int {
  let n = data as usize as u64;
  let found = UP.with_borrow_mut(|u| {
    let up = u.iter_mut().find(|u| u.n == n)?;
    let win = match up.to {
      To::Window { win, .. } => Some(win),
      To::App(_) => None,
    };

    Some((up.alert.take()?, win))
  });
  let Some((a, win)) = found else { return FALSE };
  let parent = win.and_then(|w| slot(w, |s| s.window)).unwrap_or(null_mut());
  let Some((f, new, secondary)) = dialogs() else {
    unsafe { answer(n, None, false) };
    return FALSE;
  };

  let g = gtk();
  let destructive = a.buttons.iter().any(|b| b.role == ButtonRole::Destructive);
  let kind = if destructive { WARNING } else { QUESTION };

  let (title, message) = (cstr(&a.title), cstr(&a.message));
  // SAFETY: GTK's calls on the main thread on a dialog of ours; the texts through "%s".
  let (dialog, check) = unsafe {
    let flags = if parent.is_null() { 0 } else { MODAL };
    let dialog = new(parent, flags, kind, NO_BUTTONS, c"%s".as_ptr(), title.as_ptr());
    if !a.message.is_empty() {
      secondary(dialog, c"%s".as_ptr(), message.as_ptr());
    }

    let (cancel, default) = (a.cancel_button(), a.default_button());
    let order = cancel.into_iter().chain(a.primary().into_iter().rev());
    for i in order {
      let b = &a.buttons[i];
      let button = (f.gtk_dialog_add_button)(dialog, cstr(&b.label).as_ptr(), i as c_int);
      let style = match b.role {
        ButtonRole::Destructive => Some(c"destructive-action"),
        _ if Some(i) == default && Some(i) != cancel => Some(c"suggested-action"),
        _ => None,
      };

      if let Some(class) = style {
        (f.gtk_style_context_add_class)((f.gtk_widget_get_style_context)(button), class.as_ptr());
      }
    }

    if let Some(d) = default {
      (f.gtk_dialog_set_default_response)(dialog, d as c_int);
    }

    let check = match &a.suppression {
      Some(label) => {
        let check = (f.gtk_check_button_new_with_label)(cstr(label).as_ptr());
        (g.gtk_container_add)((f.gtk_message_dialog_get_message_area)(dialog), check);
        (f.gtk_widget_show)(check);
        check
      }
      None => null_mut(),
    };

    if parent.is_null() {
      (f.gtk_window_set_keep_above)(dialog, TRUE);
    }

    connect_id(dialog, c"response", on_response as Fp, 0, n);
    connect_id(dialog, c"destroy", on_destroy as Fp, 0, n);
    (g.gtk_window_present)(dialog);
    (dialog, check)
  };

  let made = |u: &mut Up| (u.dialog, u.check) = (dialog, check);
  UP.with_borrow_mut(|u| u.iter_mut().filter(|u| u.n == n).for_each(made));
  FALSE
}

/// Alert `data` closed with `response`: a button's number, or a negative `GtkResponseType`
/// (Escape, the window closed).
unsafe extern "C" fn on_response(_: P, response: c_int, data: P) {
  let n = data as usize as u64;
  let Some((f, ..)) = dialogs() else { return };
  let check = UP.with_borrow(|u| u.iter().find(|u| u.n == n).map(|u| u.check));
  let on =
    check.is_some_and(|c| !c.is_null() && unsafe { (f.gtk_toggle_button_get_active)(c) } != 0);
  unsafe { answer(n, usize::try_from(response).ok(), on) };
}

/// Alert `data`'s dialog is destroyed: with its window, it closed with no button.
unsafe extern "C" fn on_destroy(_: P, data: P) {
  let n = data as usize as u64;
  let open = |u: &mut Up| u.answer.is_none().then(|| u.dialog = null_mut()).is_some();
  if UP.with_borrow_mut(|u| u.iter_mut().find(|u| u.n == n).is_some_and(open)) {
    unsafe { answer(n, None, false) };
  }
}

/// Keeps alert `n`'s answer, closes its dialog, and sends the answer from an idle.
unsafe fn answer(n: u64, button: Option<usize>, suppressed: bool) {
  let dialog = UP.with_borrow_mut(|u| {
    let up = u.iter_mut().find(|u| u.n == n)?;
    up.answer = Some((button, suppressed));
    Some(std::mem::replace(&mut up.dialog, null_mut()))
  });
  let g = gtk();
  if let Some(d) = dialog.filter(|d| !d.is_null()) {
    unsafe { (g.gtk_widget_destroy)(d) };
  }

  unsafe { (g.g_idle_add)(on_done as Fp, n as usize as P) };
}

/// Sends alert `data`'s answer to its window, or runs the app's callback; while the window is in
/// use up the stack (a nested loop), the answer waits for it.
unsafe extern "C" fn on_done(data: P) -> c_int {
  let n = data as usize as u64;
  let win = UP.with_borrow(|u| match u.iter().find(|u| u.n == n)?.to {
    To::Window { win, .. } => Some(Some(win)),
    To::App(_) => Some(None),
  });
  let Some(win) = win else { return FALSE };
  if win.is_some_and(window_busy) {
    unsafe { (gtk().g_timeout_add)(10, on_done as Fp, data) };
    return FALSE;
  }

  let up = UP.with_borrow_mut(|u| Some(u.remove(u.iter().position(|u| u.n == n)?)));
  let Some(Up { to, answer: Some((button, suppressed)), .. }) = up else { return FALSE };
  match to {
    To::Window { win, on } => {
      with_data(win as usize as P, false, |w| w.send(Event::Alert { on, button, suppressed }));
    }
    To::App(done) => done(button, suppressed),
  }

  FALSE
}
