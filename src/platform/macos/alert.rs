// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! System alerts on macOS ([crate::Alert]) as `NSAlert`s: a sheet over the window that asked
//! ([crate::Alert::show]), its answer sent to the window, or app-modal with none
//! ([crate::Main::alert]), run from the loop's own work, the app activated for it.
//!
//! NSAlert puts its first button in the primary place (the right, the top when they stack), the
//! next beside it; Return and Escape are set on the default and the Cancel buttons by role, not
//! by title, as AppKit would. A sheet asked for while one is up waits for it: AppKit queues it.

use block2::RcBlock;
use objc2::Message;
use objc2::rc::Retained;
use objc2_app_kit::{
  NSAlert, NSAlertFirstButtonReturn, NSControlStateValueOn, NSModalResponse, NSWindow,
};
use objc2_foundation::NSString;

use super::view::View;
use crate::Alert;
use crate::app::Event;
use crate::menu::ButtonRole;
use crate::shell::OnAlert;
use crate::ui::Id;

/// Shows `a` as a sheet over `window`, sending its answer to `view` as [Event::Alert] for `on`.
pub fn sheet(view: &View, window: &NSWindow, on: Id, a: &Alert<usize>) {
  let (alert, order) = build(a);
  let (view, shown) = (view.retain(), alert.clone());
  let done = RcBlock::new(move |r: NSModalResponse| {
    let (button, suppressed) = read(&shown, &order, r);
    view.send(Event::Alert { on, button, suppressed });
  });
  alert.beginSheetModalForWindow_completionHandler(window, Some(&done));
}

/// Runs `a` app-modal in front of every app, then `done` with its answer.
pub fn alert(a: Alert<usize>, done: OnAlert) {
  let (alert, order) = build(&a);
  super::activate(super::mtm());
  let r = alert.runModal();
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
  let (cancel, default) = (a.cancel_button(), a.default_button());
  let mut order = a.primary();
  if let Some(c) = cancel {
    order.insert(if default == cancel { 0 } else { order.len().min(1) }, c);
  }

  for &i in &order {
    let b = &a.buttons[i];
    let button = alert.addButtonWithTitle(&ns(&b.label));
    let key = match Some(i) {
      k if k == default => "\r",
      k if k == cancel => "\u{1b}",
      _ => "",
    };

    button.setKeyEquivalent(&ns(key));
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

/// The button chosen by response `r` (its number in the alert, `None` for a sheet ended without
/// one) and the suppression check box.
fn read(alert: &NSAlert, order: &[usize], r: NSModalResponse) -> (Option<usize>, bool) {
  let button = usize::try_from(r - NSAlertFirstButtonReturn).ok().and_then(|k| order.get(k));
  let on = alert.showsSuppressionButton()
    && alert.suppressionButton().is_some_and(|b| b.state() == NSControlStateValueOn);
  (button.copied(), on)
}
