// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! System alerts on macOS ([crate::Alert]) as `NSAlert`s: a sheet over the window that asked
//! ([crate::Alert::show]), its answer sent to the window, or app-modal with none
//! ([crate::Main::alert]), run from the loop's own work, the app activated for it.
//!
//! NSAlert puts its first button in the primary place (the right, the top when they stack), the
//! next beside it. The keys go by role, not by title as AppKit gives them, so in any language:
//! Return to the default button, Escape to the Cancel one, ⌘D to a destructive one besides
//! (AppKit's "Don't Save"). A button takes one key, so where Return's is the Cancel one (no
//! button confirms), Escape reaches it through a local key monitor while the alert is up
//! ([Esc]). A sheet asked for while one is up waits for it: AppKit queues it.

use std::cell::RefCell;
use std::ptr::{NonNull, null_mut};
use std::rc::Rc;

use block2::RcBlock;
use objc2::Message;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
  NSAlert, NSAlertFirstButtonReturn, NSControlStateValueOn, NSEvent, NSEventMask,
  NSEventModifierFlags, NSModalResponse, NSWindow,
};
use objc2_foundation::NSString;

use super::app::icon;
use super::view::View;
use crate::Alert;
use crate::app::Event;
use crate::menu::ButtonRole;
use crate::shell::OnAlert;
use crate::ui::Id;

/// Shows `a` as a sheet over `window`, sending its answer to `view` as [Event::Alert] for `on`.
pub fn sheet(view: &View, window: &NSWindow, on: Id, a: &Alert<usize>) {
  let (alert, order) = build(a);
  let esc = Rc::new(RefCell::new(Esc::watch(&alert, &order, a)));
  let (view, shown) = (view.retain(), alert.clone());
  let done = RcBlock::new(move |r: NSModalResponse| {
    esc.take();
    let (button, suppressed) = read(&shown, &order, r);
    view.send(Event::Alert { on, button, suppressed });
  });
  alert.beginSheetModalForWindow_completionHandler(window, Some(&done));
}

/// Runs `a` app-modal in front of every app, then `done` with its answer; once the app quits,
/// never: its modal loop would take the `stop:` meant for the app's.
pub fn alert(a: Alert<usize>, done: OnAlert) {
  if super::shell::quitting() {
    return;
  }

  let (alert, order) = build(&a);
  let esc = Esc::watch(&alert, &order, &a);
  super::activate(super::mtm());
  let r = alert.runModal();
  drop(esc);
  let (button, suppressed) = read(&alert, &order, r);
  done(button, suppressed);
}

/// The `NSAlert` of `a` and its buttons' numbers in the order added: Return's first, the Cancel
/// one beside it, the rest after; Return's is the Cancel one when no button confirms.
fn build(a: &Alert<usize>) -> (Retained<NSAlert>, Vec<usize>) {
  let ns = |s: &str| NSString::from_str(s);
  let alert = NSAlert::new(super::mtm());
  alert.setMessageText(&ns(&a.title));
  alert.setInformativeText(&ns(&a.message));
  if let Some(icon) = icon() {
    // SAFETY: an image.
    unsafe { alert.setIcon(Some(&icon)) };
  }

  let (cancel, default) = (a.cancel_button(), a.default_button());
  let mut order = a.primary();
  if let Some(c) = cancel {
    order.insert(if default == cancel { 0 } else { order.len().min(1) }, c);
  }

  for &i in &order {
    let b = &a.buttons[i];
    let button = alert.addButtonWithTitle(&ns(&b.label));
    let key = key(a, i);
    button.setKeyEquivalent(&ns(key));
    let cmd =
      if key == "d" { NSEventModifierFlags::Command } else { NSEventModifierFlags::empty() };
    button.setKeyEquivalentModifierMask(cmd);
    // macOS 11+: red where the alert has the style.
    button.setHasDestructiveAction(b.role == ButtonRole::Destructive);
  }

  if let Some(label) = &a.suppression {
    alert.setShowsSuppressionButton(true);
    if let Some(b) = alert.suppressionButton() {
      b.setTitle(&ns(label));
    }
  }

  (alert, order)
}

/// Button `i`'s key in `a`: Return for the default one, Escape for the Cancel one, ⌘D (with the
/// mask [build] sets) for a destructive one besides, none for the rest.
fn key(a: &Alert<usize>, i: usize) -> &'static str {
  match Some(i) {
    k if k == a.default_button() => "\r",
    k if k == a.cancel_button() => "\u{1b}",
    _ if a.buttons[i].role == ButtonRole::Destructive => "d",
    _ => "",
  }
}

/// `kVK_Escape`.
const ESCAPE: u16 = 53;

/// Escape for the Cancel button that has Return instead: a local key monitor that clicks it while
/// the alert's window has the key, removed as this drops.
struct Esc(Retained<AnyObject>);

impl Esc {
  /// The monitor for `alert` of `a`, its buttons in `order`; none when Escape has its button.
  fn watch(alert: &NSAlert, order: &[usize], a: &Alert<usize>) -> Option<Self> {
    let cancel = a.cancel_button().filter(|&c| key(a, c) == "\r")?;
    let button = alert.buttons().objectAtIndex(order.iter().position(|&i| i == cancel)?);
    let window = alert.window();
    let block = RcBlock::new(move |e: NonNull<NSEvent>| -> *mut NSEvent {
      // SAFETY: AppKit hands the event for the call.
      let ev = unsafe { e.as_ref() };
      let ours =
        ev.window(super::mtm()).is_some_and(|w| Retained::as_ptr(&w) == Retained::as_ptr(&window));
      if !(ours && ev.keyCode() == ESCAPE) {
        return e.as_ptr();
      }

      // SAFETY: a nil sender, as a click from the keyboard.
      unsafe { button.performClick(None) };
      null_mut()
    });
    // SAFETY: the block lives as long as the monitor, which AppKit keeps until removed.
    let m = unsafe {
      NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::KeyDown, &block)
    };
    m.map(Self)
  }
}

impl Drop for Esc {
  fn drop(&mut self) {
    // SAFETY: the monitor [Esc::watch] added.
    unsafe { NSEvent::removeMonitor(&self.0) };
  }
}

/// The button chosen by response `r` (its number in the alert, `None` for a sheet ended without
/// one) and the suppression check box.
fn read(alert: &NSAlert, order: &[usize], r: NSModalResponse) -> (Option<usize>, bool) {
  let button = usize::try_from(r - NSAlertFirstButtonReturn).ok().and_then(|k| order.get(k));
  let on = alert.showsSuppressionButton()
    && alert.suppressionButton().is_some_and(|b| b.state() == NSControlStateValueOn);
  (button.copied(), on)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn keys(a: &Alert<usize>) -> Vec<&'static str> {
    (0..a.buttons.len()).map(|i| key(a, i)).collect()
  }

  /// Return, Escape and ⌘D by role, in any language; with no button to confirm, Return is the
  /// Cancel one's (and Escape reaches it through [Esc]).
  #[test]
  fn the_keys_go_by_role() {
    let save = Alert::new("Save?")
      .button("Save", ButtonRole::Confirm, 0)
      .button("Don't Save", ButtonRole::Destructive, 1)
      .button("Cancel", ButtonRole::Cancel, 2);
    assert_eq!(keys(&save), ["\r", "d", "\u{1b}"]);
    let close = Alert::new("Закрыть?").button("Не сохранять", ButtonRole::Destructive, 0).button(
      "Отменить",
      ButtonRole::Cancel,
      1,
    );
    assert_eq!(keys(&close), ["d", "\r"]);
    let delete = Alert::new("Delete?").button("Delete", ButtonRole::Destructive, 0);
    assert_eq!(keys(&delete), ["d"]);
  }
}
