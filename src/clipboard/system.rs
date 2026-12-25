// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The system clipboard outside a window, an OS service: its types ([SystemClipboard]), and the
//! whole clipboard taken and put back ([Snapshot]) around text that tells when it is read
//! ([SystemClipboard::offer]); see the parent module.

use std::time::Duration;

use super::{Clipboard, Sealed};
use crate::platform::{clipboard, paste as imp};
use crate::transfer::Transfer;

/// The system clipboard as each window's runtime has it, for code outside a window (a tray menu's
/// Copy, a paste of the app's own). On the main thread, while the app runs ([crate::app()]):
/// Windows writes through the app's hidden window, Linux through GTK, which also serves the
/// contents to other apps; with no app running it reads nothing and writes nothing there.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemClipboard;

impl Sealed for SystemClipboard {}

impl Clipboard for SystemClipboard {
  fn read(&self) -> Option<String> {
    clipboard()?.read()
  }

  fn read_html(&self) -> Option<String> {
    clipboard()?.read_html()
  }

  fn read_image(&self) -> Option<Vec<u8>> {
    clipboard()?.read_image()
  }

  fn write(&mut self, item: Transfer) {
    if let Some(mut c) = clipboard() {
      c.write(item);
    }
  }
}

/// Every item on the clipboard with the bytes of each of its types, to put back as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Snapshot {
  /// Each item's types (the OS's names: see the module docs) with their bytes.
  pub items: Vec<Vec<(String, Vec<u8>)>>,
  /// The types whose bytes could not be read, by name: the owner gave none in time, the OS did
  /// not let the app read them ([SystemClipboard::readable]), or they are not bytes (Windows' GDI
  /// handles). A restore puts back the rest.
  pub missing: Vec<String>,
}

impl Snapshot {
  /// The bytes of every type of every item.
  pub fn bytes(&self) -> usize {
    self.items.iter().flatten().map(|(_, data)| data.len()).sum()
  }

  /// The clipboard had contents but none could be read: restoring this would empty it.
  pub fn unreadable(&self) -> bool {
    self.items.is_empty() && !self.missing.is_empty()
  }
}

/// How long [SystemClipboard::snapshot] waits for an app that gives its data at the read (Universal
/// Clipboard, a remote desktop, a GTK app encoding an image into each of its types), at most.
pub(crate) const READ: Duration = Duration::from_secs(5);

/// Text [SystemClipboard::offer] put on the clipboard, for [SystemClipboard::holds].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer(pub(crate) u64);

impl SystemClipboard {
  /// A number that changes whenever any app writes to the clipboard (macOS `changeCount`,
  /// Windows' sequence number), to tell whether it changed between two looks; `None` where the
  /// OS keeps none (Linux) or the app isn't running (Windows).
  pub fn change_count(&self) -> Option<u64> {
    imp::change_count()
  }

  /// The app may read what other apps put on the clipboard without the OS asking the user each
  /// time: on macOS 15.4+ unless Privacy & Security › Paste from Other Apps has it ask or deny
  /// (`NSPasteboard.accessBehavior`, which asks nothing to read; never decided, the first read
  /// asks once, and the answer stays); always elsewhere ([crate::permissions::Pane::Pasteboard]).
  pub fn readable(&self) -> bool {
    imp::readable()
  }

  /// The clipboard's contents, read within 5 s; `None` where it can't be reached (no app running,
  /// another app holding it open on Windows) or not read in time (macOS); a type not read in time
  /// is [missing](Snapshot::missing) on Linux.
  pub fn snapshot(&self) -> Option<Snapshot> {
    imp::snapshot(READ).ok()
  }

  /// Replaces the clipboard's contents with `snapshot`'s (an empty one empties it); false if the
  /// OS did not take them all. Linux keeps serving them from the app.
  pub fn restore(&self, snapshot: Snapshot) -> bool {
    imp::restore(snapshot).is_ok_and(|refused| refused.is_empty())
  }

  /// Puts `text` on the clipboard for a paste of the app's own, marked so clipboard managers and
  /// history skip it (macOS `org.nspasteboard.TransientType` and `ConcealedType`; Windows
  /// `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` and
  /// `CanUploadToCloudClipboard` off; Linux `x-kde-passwordManagerHint`). With `on_read` the text
  /// is handed out only when an app reads it, and `on_read` runs on the main thread at each read
  /// the OS asks the app for (macOS and Windows ask once and keep the text; GTK asks each time),
  /// any reader's (a clipboard manager that ignores the markers too), while the reader waits:
  /// post what it does to the clipboard ([crate::Proxy]), as the reader holds it open on
  /// Windows. `None` where it can't be reached.
  pub fn offer(&self, text: &str, on_read: Option<Box<dyn FnMut()>>) -> Option<Offer> {
    imp::offer(text, on_read).map(Offer)
  }

  /// The clipboard still holds `offer`: nothing was written since, by any app or this one.
  pub fn holds(&self, offer: Offer) -> bool {
    imp::holds(offer.0)
  }

  /// Other apps can paste `offer`: on Wayland without the portal's clipboard, once the compositor
  /// took XWayland's selection, which [offer](Self::offer) waits for; always elsewhere.
  pub fn reaches(&self, offer: Offer) -> bool {
    imp::reaches(offer.0)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn snapshots_count_their_bytes() {
    let item = |types: &[(&str, &[u8])]| -> Vec<(String, Vec<u8>)> {
      types.iter().map(|(t, d)| (t.to_string(), d.to_vec())).collect()
    };
    let snapshot = Snapshot {
      items: vec![item(&[("a", b"xyz"), ("b", b"")]), item(&[("c", b"12")])],
      missing: vec!["d".into()],
    };
    assert_eq!(snapshot.bytes(), 5);
    assert!(!snapshot.unreadable());
    assert!(Snapshot { missing: vec!["a".into()], ..Snapshot::default() }.unreadable());
    assert!(!Snapshot::default().unreadable(), "an empty clipboard comes back empty");
  }
}
