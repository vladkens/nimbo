// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What reaches an app from the system: input and window events, the appearance, IME
//! composition, and the waker that asks for the next frame.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use crate::geom::{Color, Point};
use crate::keys::{Command, KeyEvent};
use crate::system::Change;
use crate::transfer::Transfer;
use crate::ui::{Action, Id, Role};
use crate::window::WindowState;
use crate::{Code, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MouseButton {
  Left,
  Right,
  Middle,
  Other(u8),
}

/// A gesture phase, as AppKit reports it for trackpad scrolls and their momentum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum Phase {
  /// A mouse wheel, or no gesture.
  #[default]
  None,
  MayBegin,
  Began,
  Changed,
  Ended,
  Cancelled,
}

/// Input in view coordinates (points, y down), independent of NSEvent. More kinds may come in a
/// minor release: a `match` on it ends with `_ =>`.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum Event {
  /// Pointer moved, with or without a button held (drag).
  MouseMove {
    pos: Point,
    mods: Modifiers,
  },
  MouseDown {
    pos: Point,
    button: MouseButton,
    clicks: u32,
    mods: Modifiers,
  },
  MouseUp {
    pos: Point,
    button: MouseButton,
    mods: Modifiers,
  },
  /// The pointer left the view.
  MouseExit,
  /// `delta` in points, positive y when content should move down (toward the top of the
  /// document). Trackpads set `precise` and report `phase`, then `momentum` after lift-off.
  Scroll {
    pos: Point,
    delta: Point,
    precise: bool,
    phase: Phase,
    momentum: Phase,
    mods: Modifiers,
  },
  KeyDown(KeyEvent),
  KeyUp(KeyEvent),
  /// Text typed: a key no one used, as AppKit's text input turns it into text (`insertText:`,
  /// dead keys composed). Never empty, no control characters.
  Text(String),
  /// A key's command: from a binding, or a key no one used as AppKit's text input turns it into
  /// one (`doCommandBySelector:`: arrows, Backspace, Enter, Ctrl-A).
  Command(Command),
  /// Modifier keys changed.
  Mods(Modifiers),
  /// A modifier key went down or up, by its place ([Code::AltRight], [Code::Fn]): what a
  /// hotkey recorder needs to take one alone (`right_option`). After the [Event::Mods] it
  /// changed; to the focused element first ([crate::Ui::modifier_key]), then the app. Autorepeats
  /// send none.
  Modifier {
    key: Code,
    down: bool,
  },
  /// A trackpad pinch: `delta` is the change in magnification (0.1 is 10% larger).
  Magnify {
    pos: Point,
    delta: f32,
    phase: Phase,
    mods: Modifiers,
  },
  /// The window became or stopped being the key window.
  Focus(bool),
  /// The window moved or resized, was minimized, zoomed or taken into full screen, or back: its
  /// state now ([crate::WindowControl::state]), also once as it opens. The runtime drops
  /// repeats; a view that read the state is drawn again, as is one whose app used the event.
  Window(WindowState),
  /// The user or the system asks to close the window: its close button, Cmd-W or Close Window,
  /// Alt-F4, the window or taskbar menu's Close, the window manager's. Unused, the window closes;
  /// used, it stays open, as AppKit's `windowShouldClose(_:)` answering no: the app asks first
  /// (unsaved changes) and closes it later itself ([crate::WindowControl::close]). Not sent for
  /// a close the app asks for, nor as the app quits ([crate::Main::on_quit_request] asks then).
  CloseRequest,
  /// An input method composing or committing text, for the focused text field.
  Ime(Ime),
  /// The OS's light or dark setting or accent colour changed, or is first known (before the
  /// first frame), or the app chose its light or dark ([crate::Main::set_color_scheme]): the
  /// theme follows it unless the app set one (`Ui::set_theme`).
  Appearance(Appearance),
  /// A change in the system the app watches ([crate::Main::watch]), to read again
  /// ([crate::system]); redraws when the app uses it.
  System(Change),
  /// Files dragged over the window, the pointer at `pos`; the hover follows it, so
  /// [crate::Cx::hovered] tells where they would go. The item has the files only: a drag of text
  /// or an image alone isn't taken.
  DragOver {
    pos: Point,
    item: Transfer,
  },
  /// The dragged files left the window, or the drag ended elsewhere.
  DragExit,
  /// Files dropped on the window at `pos`, the item's files.
  Drop {
    pos: Point,
    item: Transfer,
  },
  /// The files or folders picked in the panel the window asked for ([crate::Ui::file_dialog]),
  /// in the panel's order: one unless it picks several ([crate::FileDialog::multiple]); none when
  /// cancelled.
  FileDialog(Vec<PathBuf>),
  /// The system alert `on` asked for closed ([crate::Alert::show]): with the button of that
  /// number in its [crate::Alert::buttons], or with none (`None`: Escape, an alert that couldn't
  /// show), the check box on or off. Delivered to `on` in a view pass, then to the app when no
  /// view took it.
  Alert {
    on: Id,
    button: Option<usize>,
    suppressed: bool,
  },
  /// The item chosen in the context menu of `on` the platform showed ([crate::Ui::native_menu]),
  /// by its action's number ([crate::Menu]); `None` when dismissed. Delivered to `on` in a view
  /// pass, then to the app when no view took it.
  Menu {
    on: Id,
    item: Option<usize>,
  },
  /// Assistive technology acting on the element `id` (VoiceOver's press, a slider's increment,
  /// a field's new text): the runtime takes it through the input paths, then the app hears it,
  /// the press as a click ([crate::Cx::clicked]). `role` is the node's, as the client saw it: a
  /// node of `id` with another role refuses it.
  A11y {
    id: Id,
    role: Role,
    action: Action,
  },
}

/// Light or dark, as SwiftUI's `ColorScheme`: the OS's ([Appearance]) or a theme's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ColorScheme {
  #[default]
  Light,
  Dark,
}

impl ColorScheme {
  /// [ColorScheme::Dark] when `dark`, else Light: from a platform's flag.
  pub const fn of(dark: bool) -> Self {
    if dark { ColorScheme::Dark } else { ColorScheme::Light }
  }

  /// The other one.
  pub const fn other(self) -> Self {
    Self::of(!self.is_dark())
  }

  pub const fn is_dark(self) -> bool {
    matches!(self, ColorScheme::Dark)
  }
}

/// `light` or `dark`.
impl std::str::FromStr for ColorScheme {
  type Err = String;

  fn from_str(s: &str) -> Result<Self, String> {
    match s {
      "light" => Ok(ColorScheme::Light),
      "dark" => Ok(ColorScheme::Dark),
      _ => Err(format!("{s:?} is not light or dark")),
    }
  }
}

/// The OS's look: its [ColorScheme] (the app's once it chose one, [crate::Main::set_color_scheme]),
/// the accent colour the user picked, if the OS has one, and its reduce motion
/// ([crate::Ui::appearance]).
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Appearance {
  pub scheme: ColorScheme,
  /// sRGB; `None` where the OS has none or the user left it to apps (macOS Multicolor).
  pub accent: Option<Color>,
  /// The user asked for less motion: macOS's Reduce motion, Windows' Animation effects off,
  /// GNOME's animations off ([crate::Ui::accessibility_reduce_motion]).
  pub reduce_motion: bool,
}

impl Appearance {
  pub const LIGHT: Self = Self { scheme: ColorScheme::Light, accent: None, reduce_motion: false };
  pub const DARK: Self = Self { scheme: ColorScheme::Dark, accent: None, reduce_motion: false };

  /// This look with reduce motion `on`: what a test sends ([Event::Appearance]) for the user's
  /// setting, as it sends [Appearance::DARK] for dark.
  pub const fn with_reduce_motion(self, on: bool) -> Self {
    Self { reduce_motion: on, ..self }
  }
}

/// What an input method does to the focused text field (macOS `NSTextInputClient`, Windows
/// IMM32, GTK's input method context). Ranges are UTF-16 code units of the field's text, as
/// AppKit and IMM32 count.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Ime {
  /// Shows `text` as marked text (the composition: underlined at the caret, not yet part of the
  /// value) in place of the marked text, or `replace` (a range of the field's text), or the
  /// selection; `sel` is the selection within `text` (the input method's caret or converted
  /// clause). Empty, it ends composing with nothing typed.
  Mark { text: String, sel: Range<usize>, replace: Option<Range<usize>> },
  /// Commits `text` in place of the marked text, or `replace`, or the selection.
  Commit { text: String, replace: Option<Range<usize>> },
  /// Keeps the marked text as typed (a click elsewhere, the input method switched off).
  Unmark,
}

/// Points per line for mouse wheels, which report lines rather than points.
pub const WHEEL_LINE: f32 = 18.0;

// MARK: Waker

type Notify = Box<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct WakerInner {
  woken: AtomicBool,
  notify: OnceLock<Notify>,
}

/// Requests a redraw from any thread (background loading, timers of other threads). Cheap to
/// clone; repeated wakes before the next frame coalesce into one.
#[derive(Clone, Default)]
pub struct Waker(Arc<WakerInner>);

impl Waker {
  pub fn wake(&self) {
    if !self.0.woken.swap(true, Ordering::AcqRel)
      && let Some(notify) = self.0.notify.get()
    {
      notify();
    }
  }

  /// Sets how a wake reaches the event loop (the window hops to the main thread).
  pub(crate) fn set_notify(&self, f: Notify) {
    let _ = self.0.notify.set(f);
  }

  pub(crate) fn take(&self) -> bool {
    self.0.woken.swap(false, Ordering::AcqRel)
  }
}
