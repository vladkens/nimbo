// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! GDK's input events on the area into [Event]s: the pointer (moves, buttons with click
//! counts, the exit, a broken grab), scrolling (a touchpad's smooth deltas with phases, a
//! wheel's in lines), a touchpad's pinch (Wayland only, in GTK 3), focus and keys ([keys]: their
//! repeats are presses of a key already down, the Latin key of a shortcut from GDK's keymap). A
//! key nobody used goes through a GtkIMContextSimple, GTK's dead keys and compose table, into
//! [Event::Text], or through the PC editing keys into [Event::Command]. While a text field that
//! takes input methods has focus, keys go first to a GtkIMMulticontext, the input method the
//! user runs (ibus, fcitx5): its preedit comes as marked text and its commits as [Ime] events,
//! its candidates placed at the caret.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::{CStr, c_char, c_int, c_uint};
use std::ptr::null_mut;
use std::sync::OnceLock;

use super::app::{bar, gtk_menu};
use super::dl::fns;
use super::{
  CURRENT, Fp, P, TRUE, Win, as_window, busy, connect, gtk, keys, lib, point, window_busy, with,
};
use crate::Modifiers;
use crate::app::{Event, Ime, MouseButton, Phase, WHEEL_LINE};
use crate::keys::{Os, printable};
use crate::scene::{Point, Rect};
use crate::ui::Id;

/// The events the area asks for (GdkEventMask): motion, buttons, keys, crossing, focus,
/// scrolling (smooth too) and touchpad gestures.
pub const EVENTS: c_int = 1 << 2
  | 1 << 8
  | 1 << 9
  | 1 << 10
  | 1 << 11
  | 1 << 12
  | 1 << 13
  | 1 << 14
  | 1 << 21
  | 1 << 23
  | 1 << 24;

// GdkEventType.
const MOTION: c_int = 3;
const BUTTON_PRESS: c_int = 4;
const BUTTON_2PRESS: c_int = 5;
const BUTTON_3PRESS: c_int = 6;
const BUTTON_RELEASE: c_int = 7;
const KEY_PRESS: c_int = 8;
const KEY_RELEASE: c_int = 9;
const ENTER: c_int = 10;
const LEAVE: c_int = 11;
const FOCUS: c_int = 12;
const SCROLL: c_int = 31;
const GRAB_BROKEN: c_int = 35;
const PINCH: c_int = 42;
/// The state bit of a key an input method gave back unused (ibus' and fcitx's
/// `IGNORED_MASK`): offered to it already.
const GIVEN_BACK: c_uint = 1 << 25;
/// `GDK_NOTIFY_INFERIOR`: a crossing into a child window, still ours.
const INFERIOR: c_int = 2;
/// `GDK_SOURCE_TOUCHPAD`, `GDK_SOURCE_TRACKPOINT`.
const TOUCHPAD: c_int = 6;
const TRACKPOINT: c_int = 7;
/// Points per unit of a touchpad's smooth delta: GDK's Wayland backend gives the compositor's
/// pixels over 10 (so a wheel's click is 1.5 under sway, which sends libinput's 15, as in every
/// GTK 3 app there).
const PRECISE: f32 = 10.0;

/// The longest gap between clicks that counts them as one double (triple) click, in
/// milliseconds, and how far apart they may be: GTK's defaults (400 ms, 5 px).
const CLICK_TIME: u32 = 400;
const CLICK_DIST: f32 = 5.0;
/// A touchpad's events further apart than this, in ms, are two gestures.
const GESTURE_GAP: u32 = 150;

/// `GdkRectangle`, in the window's coordinates (points).
#[repr(C)]
#[derive(Clone, Copy, PartialEq)]
pub struct GdkRect {
  x: c_int,
  y: c_int,
  w: c_int,
  h: c_int,
}

/// `GdkKeymapKey`.
#[repr(C)]
pub struct KeymapKey {
  keycode: c_uint,
  group: c_int,
  level: c_int,
}

/// `GdkEventCrossing`, up to its detail.
#[repr(C)]
struct Crossing {
  kind: c_int,
  window: P,
  send_event: i8,
  subwindow: P,
  time: u32,
  x: f64,
  y: f64,
  x_root: f64,
  y_root: f64,
  mode: c_int,
  detail: c_int,
}

/// `GdkEventFocus`.
#[repr(C)]
struct Focus {
  kind: c_int,
  window: P,
  send_event: i8,
  focus_in: i16,
}

/// `GdkEventTouchpadPinch`, up to its scale.
#[repr(C)]
struct Pinch {
  kind: c_int,
  window: P,
  send_event: i8,
  phase: i8,
  fingers: i8,
  time: u32,
  x: f64,
  y: f64,
  dx: f64,
  dy: f64,
  angle: f64,
  scale: f64,
}

fns!(Gdk {
  fn gdk_event_get_event_type(ev: P) -> c_int;
  fn gdk_event_get_coords(ev: P, x: *mut f64, y: *mut f64) -> c_int;
  fn gdk_event_get_button(ev: P, button: *mut c_uint) -> c_int;
  fn gdk_event_get_state(ev: P, state: *mut c_uint) -> c_int;
  fn gdk_event_get_time(ev: P) -> u32;
  fn gdk_event_get_keyval(ev: P, keyval: *mut c_uint) -> c_int;
  fn gdk_event_get_keycode(ev: P, code: *mut u16) -> c_int;
  fn gdk_event_get_scroll_direction(ev: P, dir: *mut c_int) -> c_int;
  fn gdk_event_get_scroll_deltas(ev: P, x: *mut f64, y: *mut f64) -> c_int;
  fn gdk_event_is_scroll_stop_event(ev: P) -> c_int;
  fn gdk_event_get_source_device(ev: P) -> P;
  fn gdk_device_get_source(device: P) -> c_int;
  fn gdk_event_copy(ev: P) -> P;
  fn gdk_event_free(ev: P);
  fn gdk_keyval_to_unicode(keyval: c_uint) -> u32;
  fn gdk_display_get_default() -> P;
  fn gdk_keymap_get_for_display(display: P) -> P;
  fn gdk_keymap_get_modifier_state(keymap: P) -> c_uint;
  fn gdk_keymap_get_entries_for_keycode(keymap: P, code: c_uint, keys: *mut *mut KeymapKey,
    keyvals: *mut *mut c_uint, n: *mut c_int) -> c_int;
  fn gtk_im_context_simple_new() -> P;
  fn gtk_im_multicontext_new() -> P;
  fn gtk_im_context_get_preedit_string(im: P, s: *mut *mut c_char, attrs: P, cursor: *mut c_int);
  fn gtk_im_context_set_cursor_location(im: P, rect: *const GdkRect);
  fn gtk_im_context_set_client_window(im: P, window: P);
  fn gtk_im_context_filter_keypress(im: P, ev: P) -> c_int;
  fn gtk_im_context_focus_in(im: P);
  fn gtk_im_context_focus_out(im: P);
  fn gtk_im_context_reset(im: P);
  fn g_free(p: P);
  fn g_object_unref(obj: P);
  fn g_idle_add(f: Fp, data: P) -> c_uint;
});

fn gdk() -> &'static Gdk {
  static GDK: OnceLock<Option<Gdk>> = OnceLock::new();
  GDK.get_or_init(|| Gdk::load(&lib()?)).as_ref().expect("GTK 3 has GDK's functions")
}

thread_local! {
  /// Events that came while the window was busy, copied, to run after it in order; set while
  /// they run, so a callback among them adds to the queue rather than running it again. Each
  /// with the window it came to.
  static STASH: RefCell<VecDeque<(u64, P)>> = const { RefCell::new(VecDeque::new()) };
  static REPLAYING: Cell<bool> = const { Cell::new(false) };
  /// Text the input context committed during a key press.
  static TYPED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
  /// The input methods' commits and preedits, by window, sent once it is free
  /// ([Win::drain_ime]).
  static IME: RefCell<VecDeque<(u64, Ime)>> = const { RefCell::new(VecDeque::new()) };
  /// The idle callback after an empty preedit runs: it goes out too.
  static FLUSH: Cell<bool> = const { Cell::new(false) };
  /// The number of the input context made last ([new_ime]), and the live ones' windows: a
  /// context let go stays mute ([owner]).
  static IME_GEN: Cell<usize> = const { Cell::new(0) };
  static LIVE: RefCell<Vec<(usize, u64)>> = const { RefCell::new(Vec::new()) };
}

/// The last press: its button, the event's time (milliseconds, wrapping), place and click count.
type Click = (MouseButton, u32, Point, u32);

/// The pointer and keyboard as the events left them.
pub struct Input {
  mods: Modifiers,
  mouse: Point,
  /// The buttons down, and whether the pointer left meanwhile: it exits as the last goes up.
  buttons: Vec<MouseButton>,
  outside: bool,
  last_click: Option<Click>,
  /// A touchpad scroll is under way, and its last event's time (ms).
  scrolling: bool,
  scrolled: u32,
  /// A pinch's scale since it began, at the last update.
  pinch: f64,
  /// The keys down (hardware code and keyval): a press of one is a repeat.
  held: Vec<(u16, u32)>,
  /// Dead keys and compose sequences ([TYPED]).
  im: P,
  /// The user's input method, made anew for each field ([Input::fresh_ime]), the field it is
  /// on for (none: off), and the caret's rect it was told.
  ime: P,
  ime_on: Option<Id>,
  caret: Option<GdkRect>,
  /// The area's GdkWindow, which the input contexts work for.
  window: P,
  /// The field had marked text after the last callback; the input method's own events came
  /// since ([Win::drain_ime]).
  ime_marked: bool,
  ime_call: bool,
  /// The window has the keyboard focus: the keymap's modifiers are ours.
  focused: bool,
  /// The focus its own context menu's grab took, kept as the window's ([gtk_menu::is_up]).
  kept: bool,
  /// The window's id, and its input context's number ([new_ime]).
  id: u64,
  ime_n: usize,
  /// A copy of the last secondary press, ours: the trigger of the context menu it asks for
  /// ([super::app::gtk_menu]), whose grab takes its seat and button.
  pub press: P,
}

impl Input {
  pub fn new(id: u64) -> Self {
    let g = gdk();
    let (ime, ime_n) = new_ime(null_mut(), id);
    let im = unsafe { (g.gtk_im_context_simple_new)() };
    unsafe { connect(im, c"commit", on_commit as Fp, 0) };

    Self {
      mods: Modifiers::empty(),
      mouse: Point::new(0.0, 0.0),
      buttons: Vec::new(),
      outside: false,
      last_click: None,
      scrolling: false,
      scrolled: 0,
      pinch: 1.0,
      held: Vec::new(),
      im,
      ime,
      ime_on: None,
      caret: None,
      window: null_mut(),
      ime_marked: false,
      ime_call: false,
      focused: false,
      kept: false,
      id,
      ime_n,
      press: null_mut(),
    }
  }

  /// The area has its GdkWindow, which the input contexts work for.
  pub fn realized(&mut self, window: P) {
    self.window = window;
    for im in [self.im, self.ime] {
      unsafe { (gdk().gtk_im_context_set_client_window)(im, window) };
    }
  }

  /// Keeps `press` (a copy, or null) as the last secondary press, the one before freed.
  fn keep(&mut self, press: P) {
    let old = std::mem::replace(&mut self.press, press);
    if !old.is_null() {
      unsafe { (gdk().gdk_event_free)(old) };
    }
  }

  /// Lets the input method's composition go: a new context takes its place, so what the old
  /// one still sends (a commit as it loses the focus, a reply under way) reaches no field. The
  /// field kept what was composed as typed. GTK's fields hold a context each; this is ours per
  /// field focused.
  fn fresh_ime(&mut self) {
    let g = gdk();
    unsafe {
      (g.gtk_im_context_reset)(self.ime);
      (g.gtk_im_context_focus_out)(self.ime);
      (g.gtk_im_context_set_client_window)(self.ime, null_mut());
      (g.g_object_unref)(self.ime);
    }

    let id = self.id;
    LIVE.with_borrow_mut(|l| l.retain(|e| e.0 != self.ime_n));
    IME.with_borrow_mut(|q| q.retain(|e| e.0 != id));
    (self.ime, self.ime_n) = new_ime(self.window, id);
    self.caret = None;
  }
}

/// The area's `event` signal: every input event, before GTK's own handlers. While the window
/// is busy, a copy waits for [replay].
pub unsafe extern "C" fn on_event(_: P, ev: P, _: P) -> c_int {
  match with(None, |w| Some(w.event(ev))) {
    Some(used) => used as c_int,
    None if busy() => {
      let copy = unsafe { (gdk().gdk_event_copy)(ev) };
      STASH.with_borrow_mut(|s| s.push_back((CURRENT.get(), copy)));
      TRUE
    }
    None => 0,
  }
}

impl Drop for Input {
  fn drop(&mut self) {
    LIVE.with_borrow_mut(|l| l.retain(|e| e.0 != self.ime_n));
    for im in [self.im, self.ime] {
      unsafe { (gdk().g_object_unref)(im) };
    }

    self.keep(null_mut());
  }
}

/// Runs the events that waited for their window, oldest first, unless they already run further
/// up the stack; stops at one whose window is still busy (another window's callback ran during
/// its paste), which the window's own call runs once it returns.
pub fn replay() {
  if REPLAYING.replace(true) {
    return;
  }

  drain(&STASH, window_busy, |id, ev| {
    as_window(id, || unsafe { on_event(null_mut(), ev, null_mut()) });
    unsafe { (gdk().gdk_event_free)(ev) };
  });
  REPLAYING.set(false);
}

/// Runs `queue`'s items in order, each with its window's id, while that window isn't `busy`:
/// the first one that is stays first.
fn drain<T: Copy>(
  queue: &'static std::thread::LocalKey<RefCell<VecDeque<(u64, T)>>>,
  busy: impl Fn(u64) -> bool,
  mut run: impl FnMut(u64, T),
) {
  while let Some((id, item)) = queue.with_borrow(|q| q.front().copied()) {
    if busy(id) {
      break;
    }

    queue.with_borrow_mut(|q| q.pop_front());
    run(id, item);
  }
}

/// The default display's keymap.
fn keymap() -> P {
  let g = gdk();
  unsafe { (g.gdk_keymap_get_for_display)((g.gdk_display_get_default)()) }
}

/// After a modifier key, once GDK's queued events ran (an idle source comes after them): the
/// modifiers as GDK's keymap has them, which knows a Shift held since before the focus came
/// that `held` doesn't (it stays down as the other Shift goes up). Not on the keymap's
/// `state-changed`: on Wayland that runs ahead of the key events queued before it.
unsafe extern "C" fn on_settled(_: P) -> c_int {
  with((), |w| {
    if w.input.focused {
      let state = unsafe { (gdk().gdk_keymap_get_modifier_state)(keymap()) };
      w.mods(keys::mods(state));
    }
  });

  0
}

unsafe extern "C" fn on_commit(_: P, s: *const c_char, _: P) {
  let text = unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned();
  TYPED.with_borrow_mut(|t| t.push(text));
}

/// A GtkIMMulticontext on `window` (none yet: set when the area is realized), its commits and
/// preedits queued for window `id`; and its number.
fn new_ime(window: P, id: u64) -> (P, usize) {
  let g = gdk();
  let ime = unsafe { (g.gtk_im_multicontext_new)() };
  let n = IME_GEN.get() + 1;
  IME_GEN.set(n);
  LIVE.with_borrow_mut(|l| l.push((n, id)));

  // Each handler gets its context's number: one kept alive by a reply under way stays mute.
  let connect = |signal: &CStr, cb: Fp| unsafe {
    let free = std::ptr::null();
    (gtk().g_signal_connect_data)(ime, signal.as_ptr(), cb, n as P, free, 0);
  };
  connect(c"commit", on_ime_commit as Fp);
  connect(c"preedit-changed", on_preedit as Fp);
  unsafe {
    if !window.is_null() {
      (g.gtk_im_context_set_client_window)(ime, window);
    }
  }

  (ime, n)
}

/// The window of live input context `n`; none for one let go.
fn owner(n: P) -> Option<u64> {
  LIVE.with_borrow(|l| l.iter().find(|e| e.0 == n as usize).map(|e| e.1))
}

/// Queues an input method's event for window `id`. An empty preedit right before a commit goes:
/// GTK clears the preedit before committing, and the commit replaces the marked text in one step.
fn queue(q: &mut VecDeque<(u64, Ime)>, id: u64, ime: Ime) {
  let last = q.iter().rposition(|e| e.0 == id);
  if let Ime::Commit { .. } = ime
    && let Some(i) = last
    && matches!(&q[i].1, Ime::Mark { text, .. } if text.is_empty())
  {
    q.remove(i);
  }

  q.push_back((id, ime));
}

/// The input method committed text: queued, then sent as soon as the window is free (now,
/// unless a key press of ours is under way).
unsafe extern "C" fn on_ime_commit(_: P, s: *const c_char, n: P) {
  let Some(id) = owner(n) else { return };
  let text = unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned();
  IME.with_borrow_mut(|q| queue(q, id, Ime::Commit { text, replace: None }));
  as_window(id, || with((), |_| {}));
}

/// An empty preedit no commit followed: the composition was cancelled.
unsafe extern "C" fn on_ime_idle(id: P) -> c_int {
  FLUSH.set(true);
  as_window(id as u64, || with((), |_| {}));
  FLUSH.set(false);
  0
}

/// The preedit changed: the text being composed and the input method's caret in it (in
/// characters; [Ime] counts UTF-16).
unsafe extern "C" fn on_preedit(im: P, n: P) {
  let Some(id) = owner(n) else { return };

  let g = gdk();
  let (mut s, mut cursor) = (null_mut(), 0);
  let text = unsafe {
    (g.gtk_im_context_get_preedit_string)(im, &mut s, null_mut(), &mut cursor);
    let text = CStr::from_ptr(s).to_string_lossy().into_owned();
    (g.g_free)(s.cast());
    text
  };
  let at = text.chars().take(cursor.max(0) as usize).map(char::len_utf16).sum::<usize>();
  // An empty one waits for the commit that may follow it ([queue]), until GDK's events ran.
  let empty = text.is_empty();
  IME.with_borrow_mut(|q| queue(q, id, Ime::Mark { text, sel: at..at, replace: None }));
  match empty {
    true => _ = unsafe { (g.g_idle_add)(on_ime_idle as Fp, id as P) },
    false => as_window(id, || with((), |_| {})),
  }
}

impl Win {
  /// One GDK event; whether it was one of ours.
  fn event(&mut self, ev: P) -> bool {
    let g = gdk();
    let (mut x, mut y, mut state) = (0.0, 0.0, 0);
    let kind = unsafe {
      (g.gdk_event_get_coords)(ev, &mut x, &mut y);
      (g.gdk_event_get_state)(ev, &mut state);
      (g.gdk_event_get_event_type)(ev)
    };
    let (pos, mods) = (point(x, y, self.zoom), keys::mods(state));

    match kind {
      MOTION | ENTER => {
        self.input.mouse = pos;
        self.input.outside &= kind == MOTION;
        self.send(Event::MouseMove { pos, mods });
      }
      LEAVE => {
        // SAFETY: a crossing event.
        if unsafe { &*ev.cast::<Crossing>() }.detail != INFERIOR {
          self.input.outside = true;
          if self.input.buttons.is_empty() {
            self.send(Event::MouseExit);
          }
        }
      }
      BUTTON_PRESS | BUTTON_RELEASE => self.button(ev, kind == BUTTON_PRESS, pos, mods),
      // GTK's own double and triple clicks come after the presses, which count them here.
      BUTTON_2PRESS | BUTTON_3PRESS => {}
      GRAB_BROKEN => self.let_go(),
      SCROLL => self.scroll(ev, pos, mods),
      // SAFETY: a pinch event.
      PINCH => self.pinch(unsafe { &*ev.cast::<Pinch>() }, mods),
      KEY_PRESS | KEY_RELEASE => self.key(ev, kind == KEY_PRESS, state),
      // SAFETY: a focus event.
      FOCUS => self.focus(unsafe { &*ev.cast::<Focus>() }.focus_in != 0),
      _ => return false,
    }

    true
  }

  fn button(&mut self, ev: P, down: bool, pos: Point, mods: Modifiers) {
    let mut b = 0;
    unsafe { (gdk().gdk_event_get_button)(ev, &mut b) };
    // 8 and 9 are back and forward, AppKit's buttons 3 and 4.
    let button = match b {
      1 => MouseButton::Left,
      2 => MouseButton::Middle,
      3 => MouseButton::Right,
      8 | 9 => MouseButton::Other(b as u8 - 5),
      b => MouseButton::Other(b.min(255) as u8),
    };

    let i = &mut self.input;
    i.buttons.retain(|&x| x != button);
    if !down {
      let exit = i.outside && i.buttons.is_empty();
      self.send(Event::MouseUp { pos, button, mods });
      if exit {
        self.send(Event::MouseExit);
      }

      return;
    }

    // A click ends a composition as typed; the input method lets go of it ([Win::sync_ime]).
    if self.rt.ui.text_input().is_some_and(|t| t.marked().is_some()) {
      self.send(Event::Ime(Ime::Unmark));
    }

    if button == MouseButton::Right {
      self.input.keep(unsafe { (gdk().gdk_event_copy)(ev) });
    }

    let i = &mut self.input;
    i.buttons.push(button);
    let time = unsafe { (gdk().gdk_event_get_time)(ev) };
    let clicks = clicks(i.last_click, button, time, pos);
    i.last_click = Some((button, time, pos, clicks));
    self.send(Event::MouseDown { pos, button, clicks, mods });
  }

  /// Another client took the pointer while buttons were held: the press ends without a click,
  /// the buttons go up, and the pointer exits if it was out.
  pub(super) fn let_go(&mut self) {
    let (pos, mods) = (self.input.mouse, self.input.mods);
    let held = std::mem::take(&mut self.input.buttons);
    if !held.is_empty() {
      self.rt.cancel_press();
    }

    for button in held {
      self.send(Event::MouseUp { pos, button, mods });
    }

    if self.input.outside {
      self.send(Event::MouseExit);
    }
  }

  fn scroll(&mut self, ev: P, pos: Point, mods: Modifiers) {
    let g = gdk();
    let (mut dir, mut dx, mut dy) = (0, 0.0, 0.0);
    // Smooth (GDK's unit is a wheel's click), else a click up, down, left or right.
    let precise = match unsafe { (g.gdk_event_get_scroll_deltas)(ev, &mut dx, &mut dy) } {
      0 => {
        unsafe { (g.gdk_event_get_scroll_direction)(ev, &mut dir) };
        (dx, dy) = [(0.0, -1.0), (0.0, 1.0), (-1.0, 0.0), (1.0, 0.0)][dir.clamp(0, 3) as usize];
        false
      }
      _ => unsafe {
        let source = (g.gdk_device_get_source)((g.gdk_event_get_source_device)(ev));
        matches!(source, TOUCHPAD | TRACKPOINT)
      },
    };

    let stop = unsafe { (g.gdk_event_is_scroll_stop_event)(ev) } != 0;
    let time = unsafe { (g.gdk_event_get_time)(ev) };
    let gap = time.wrapping_sub(std::mem::replace(&mut self.input.scrolled, time));
    let phase = phase(&mut self.input.scrolling, precise, stop, gap);
    // A touchpad's distance is GTK's units, a point each at the zoom; a wheel's is lines.
    let unit = if precise { PRECISE / self.zoom } else { WHEEL_LINE };
    let delta = Point::new(-dx as f32 * unit, -dy as f32 * unit);
    self.send(Event::Scroll { pos, delta, precise, phase, momentum: Phase::None, mods });
  }

  fn pinch(&mut self, p: &Pinch, mods: Modifiers) {
    let pos = point(p.x, p.y, self.zoom);
    // GdkTouchpadGesturePhase: begin, update, end, cancel. The scale is the gesture's since it
    // began; the delta is the change since the last update, as a fraction of it (×1.5 then ×2
    // is +50%, then +33%).
    let (delta, phase) = match p.phase {
      0 => {
        self.input.pinch = 1.0;
        (0.0, Phase::Began)
      }
      1 => {
        let last = std::mem::replace(&mut self.input.pinch, p.scale);
        let d = if last > 0.0 { p.scale / last - 1.0 } else { 0.0 };
        (d as f32, Phase::Changed)
      }
      2 => (0.0, Phase::Ended),
      _ => (0.0, Phase::Cancelled),
    };

    self.send(Event::Magnify { pos, delta, phase, mods });
  }

  /// The window took or lost the focus: taking it, the modifiers held now are ours; losing it,
  /// no key or modifier stays down. Its own context menu's grab keeps the focus the window's, as
  /// AppKit's and Win32's menus do: no [Event::Focus] pair for it.
  fn focus(&mut self, on: bool) {
    let g = gdk();
    if !on && self.input.focused && gtk_menu::is_up(self.id) {
      // The keys go to the menu, their releases too.
      self.input.kept = true;
      self.input.held.clear();
      return;
    }

    let state = unsafe { (g.gdk_keymap_get_modifier_state)(keymap()) };
    if on && std::mem::take(&mut self.input.kept) {
      self.mods(keys::mods(state));
      return;
    }

    self.input.focused = on;
    let ime = self.input.ime_on.map(|_| self.input.ime);
    for im in std::iter::once(self.input.im).chain(ime) {
      match on {
        true => unsafe { (g.gtk_im_context_focus_in)(im) },
        false => unsafe {
          (g.gtk_im_context_reset)(im);
          (g.gtk_im_context_focus_out)(im);
        },
      }
    }

    match on {
      // The app came to the front: its requests for attention end.
      true => super::app::shell::activated(),
      false => self.input.held.clear(),
    }

    self.mods(if on { keys::mods(state) } else { Modifiers::empty() });
    self.send(Event::Focus(on));
  }

  /// Its context menu went and the focus settled ([gtk_menu]): the focus kept for it is lost
  /// now unless the window is `active`.
  pub(super) fn menu_gone(&mut self, active: bool) {
    if std::mem::take(&mut self.input.kept) && !active {
      self.focus(false);
    }
  }

  /// Sends what the input method did since the last call; an empty preedit only while composing
  /// (GTK reports one after every commit too).
  pub(super) fn drain_ime(&mut self) {
    // An empty preedit last waits for its idle callback, in case a commit follows.
    let (flush, id) = (FLUSH.get(), self.input.id);
    let next = |q: &mut VecDeque<(u64, Ime)>| {
      let mut ours = q.iter().enumerate().filter(|e| e.1.0 == id).map(|e| e.0);
      let (first, more) = (ours.next()?, ours.next().is_some());
      let empty = matches!(&q[first].1, Ime::Mark { text, .. } if text.is_empty());
      if empty && !more && !flush { None } else { q.remove(first).map(|e| e.1) }
    };
    while let Some(ime) = IME.with_borrow_mut(next) {
      let empty = matches!(&ime, Ime::Mark { text, .. } if text.is_empty());
      if !empty || self.rt.ui.text_input().is_some_and(|t| t.marked().is_some()) {
        self.input.ime_call = true;
        self.send(Event::Ime(ime));
      }
    }
  }

  /// The input method only while a field that takes it has focus, told where the caret is; a
  /// composition the field ended by itself (the focus moved on, a click, a command) is dropped
  /// from it, the field having kept it as typed.
  pub(super) fn sync_ime(&mut self) {
    let g = gdk();
    let on = self.rt.ui.text_input().and(self.rt.ui.focus());
    let marked = self.rt.ui.text_input().is_some_and(|t| t.marked().is_some());
    let own = std::mem::take(&mut self.input.ime_call);
    let ended = std::mem::replace(&mut self.input.ime_marked, marked) && !marked && !own;
    if on != self.input.ime_on || ended && on.is_some() {
      if self.input.ime_on.is_some() {
        self.input.fresh_ime();
      }

      if on.is_some() && self.input.focused {
        unsafe { (g.gtk_im_context_focus_in)(self.input.ime) };
      }

      self.input.ime_on = on;
    }

    let ime = self.input.ime;
    let Some(r) = on.and_then(|_| self.rt.text_input()?.caret_rect()) else { return };
    let r = gdk_rect(r, self.zoom);
    if self.input.caret != Some(r) {
      self.input.caret = Some(r);
      unsafe { (g.gtk_im_context_set_cursor_location)(ime, &r) };
    }
  }

  /// Sends the modifiers when they changed.
  fn mods(&mut self, m: Modifiers) {
    if m != self.input.mods {
      self.input.mods = m;
      self.send(Event::Mods(m));
    }
  }

  /// A key down or up, with the modifiers before it in `state`. A modifier key changes them
  /// ([Event::Mods]) and, by its side, sends [Event::Modifier]; another goes to the app, then,
  /// unused, through the input context's compose into text, else the editing keys' commands.
  fn key(&mut self, ev: P, down: bool, state: c_uint) {
    let g = gdk();
    let (mut sym, mut hw) = (0, 0u16);
    unsafe {
      (g.gdk_event_get_keyval)(ev, &mut sym);
      (g.gdk_event_get_keycode)(ev, &mut hw);
    }

    // With a field's input method on, every key goes to it first, as in GTK's own fields, its
    // shortcuts too (Ctrl+Space, Shift alone); what it takes comes back as its commit or
    // preedit, what it gives back comes again, marked, as no new press.
    let again = state & GIVEN_BACK != 0;
    let ime = self.input.ime_on.is_some() && !again;
    let taken = ime && unsafe { (g.gtk_im_context_filter_keypress)(self.input.ime, ev) } != 0;
    let held = &mut self.input.held;
    let repeat = down && !again && held.iter().any(|&(h, _)| h == hw);
    if !again {
      held.retain(|&(h, _)| h != hw);
      if down {
        held.push((hw, sym));
      }
    }

    let code = keys::code(hw.saturating_sub(8) as u32);
    // A modifier counts for ours either way, once.
    if let Some(side) = keys::modifier(sym, code) {
      if again {
        return;
      }

      let syms: Vec<u32> = held.iter().map(|&(_, s)| s).collect();
      self.mods(keys::after(keys::mods(state), sym, down, &syms));
      if let Some(key) = side.filter(|_| !repeat) {
        self.send(Event::Modifier { key, down });
      }

      // GDK's own events go first: an idle source runs after them.
      unsafe { (g.g_idle_add)(on_settled as Fp, null_mut()) };
      return;
    }

    let mods = keys::mods(state);
    self.mods(mods);
    let ch = char::from_u32(unsafe { (g.gdk_keyval_to_unicode)(sym) }).filter(|&c| c != '\0');
    let k = keys::key_event(sym, ch, code, mods, repeat, || latin(hw, mods.shift()));
    if taken {
      return;
    }

    if !down {
      self.send(Event::KeyUp(k));
      return;
    }

    if self.send(Event::KeyDown(k)) {
      return;
    }

    // The menu bar's shortcuts, as macOS runs its key equivalents.
    if !self.bar.is_null() && bar::key(self.id, &k) {
      return;
    }

    // A shortcut types nothing and ends a compose sequence: GTK's context leaves Super out.
    if keys::types(mods) {
      TYPED.take();
      if unsafe { (g.gtk_im_context_filter_keypress)(self.input.im, ev) } != 0 {
        for text in TYPED.take().into_iter().filter(|t| printable(t)) {
          self.send(Event::Text(text));
        }

        return;
      }
    } else {
      unsafe { (g.gtk_im_context_reset)(self.input.im) };
    }

    if let Some(c) = Os::Linux.command(&k) {
      self.send(Event::Command(c));
    }
  }
}

/// A rect in points as GDK's at zoom `z`, whole units around it.
fn gdk_rect(r: Rect, z: f32) -> GdkRect {
  let (x, y) = ((r.x * z).floor() as c_int, (r.y * z).floor() as c_int);
  let (w, h) = (((r.x + r.w) * z).ceil() as c_int - x, ((r.y + r.h) * z).ceil() as c_int - y);
  GdkRect { x, y, w: w.max(1), h: h.max(1) }
}

/// The ASCII character hardware key `hw` types on the first layout that has one, at the Shift
/// level or not: shortcuts on a Russian layout match their Latin keys.
fn latin(hw: u16, shift: bool) -> Option<char> {
  let g = gdk();
  let (mut entries, mut vals, mut n) = (null_mut(), null_mut(), 0);
  let ok = unsafe {
    (g.gdk_keymap_get_entries_for_keycode)(keymap(), hw as c_uint, &mut entries, &mut vals, &mut n)
  };
  if ok == 0 || n <= 0 {
    return None;
  }

  // SAFETY: GDK's two arrays of `n`, ours to free.
  let found = unsafe {
    let keys = std::slice::from_raw_parts(entries, n as usize);
    let vals = std::slice::from_raw_parts(vals, n as usize);
    keys.iter().zip(vals).find_map(|(k, &v)| {
      let c = char::from_u32((g.gdk_keyval_to_unicode)(v))?;
      (k.level == shift as c_int && c.is_ascii_graphic()).then_some(c)
    })
  };
  unsafe {
    (g.g_free)(entries.cast());
    (g.g_free)(vals.cast());
  }

  found
}

/// A press's click count after the `last` one: one more for the same button within
/// [CLICK_TIME] and [CLICK_DIST], else 1. By the events' own times, not when they are handled:
/// presses queued behind a slow paste don't make a double click.
fn clicks(last: Option<Click>, button: MouseButton, time: u32, pos: Point) -> u32 {
  match last {
    Some((b, t, p, n))
      if b == button
        && time.wrapping_sub(t) < CLICK_TIME
        && (p.x - pos.x).abs() < CLICK_DIST
        && (p.y - pos.y).abs() < CLICK_DIST =>
    {
      n + 1
    }
    _ => 1,
  }
}

/// A scroll's phase: a touchpad's begins, changes and ends with its stop event, or begins again
/// after a pause of [GESTURE_GAP] ms (GDK's X11 backend sends no stop: a new gesture over another
/// panel must not stay with the last one's); a wheel's has none.
fn phase(scrolling: &mut bool, precise: bool, stop: bool, gap: u32) -> Phase {
  let was = std::mem::replace(scrolling, precise && !stop) && gap < GESTURE_GAP;
  match (precise, was, stop) {
    (false, ..) => Phase::None,
    (true, true, true) => Phase::Ended,
    (true, false, true) => Phase::None,
    (true, false, false) => Phase::Began,
    (true, true, false) => Phase::Changed,
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  thread_local! {
    static QUEUE: RefCell<VecDeque<(u64, u32)>> = RefCell::new(VecDeque::from([(1, 10), (2, 20), (1, 11)]));
  }

  /// Window 2 is busy (waiting for a paste): window 1's first event runs, then the replay stops
  /// at window 2's, in order, rather than queuing it again forever.
  #[test]
  fn replay_stops_at_a_busy_window() {
    let mut ran = Vec::new();
    drain(&QUEUE, |id| id == 2, |id, ev| ran.push((id, ev)));
    assert_eq!(ran, [(1, 10)]);
    assert_eq!(QUEUE.with_borrow(|q| q.clone()), [(2, 20), (1, 11)]);
    drain(&QUEUE, |_| false, |id, ev| ran.push((id, ev)));
    assert_eq!(ran, [(1, 10), (2, 20), (1, 11)]);
  }

  /// Presses 600 ms apart are two clicks even when handled together; a second within 400 ms is
  /// a double click, across the clock's wrap too.
  #[test]
  fn clicks_count_by_the_events_time() {
    let (left, at) = (MouseButton::Left, Point::new(10.0, 10.0));
    let first = Some((left, 1000, at, 1));
    assert_eq!(clicks(first, left, 1600, at), 1);
    assert_eq!(clicks(first, left, 1300, at), 2);
    assert_eq!(clicks(Some((left, u32::MAX - 100, at, 2)), left, 100, at), 3);
    assert_eq!(clicks(first, MouseButton::Right, 1300, at), 1);
    assert_eq!(clicks(first, left, 1300, Point::new(20.0, 10.0)), 1);
  }

  /// GTK clears the preedit, then commits: the commit replaces the marked text alone, so the
  /// composition is one undo step and no value the app held applies in between.
  #[test]
  fn an_empty_preedit_before_a_commit_goes() {
    let mark = |t: &str| Ime::Mark { text: t.into(), sel: 0..0, replace: None };
    let commit = Ime::Commit { text: "你".into(), replace: None };
    let mut q = VecDeque::new();
    for ime in [mark("ni"), mark(""), commit.clone()] {
      queue(&mut q, 1, ime);
    }

    assert_eq!(q, [(1, mark("ni")), (1, commit.clone())]);
    // Alone, it stays: a cancel.
    queue(&mut q, 1, mark(""));
    assert_eq!(q.back(), Some(&(1, mark(""))));
    // Another window's commit leaves it: each window's events are its own.
    queue(&mut q, 2, commit.clone());
    assert_eq!(q.len(), 4);
  }

  #[test]
  fn a_touchpad_scroll_ends_with_its_stop() {
    let mut on = false;
    assert_eq!(phase(&mut on, true, false, 10), Phase::Began);
    assert_eq!(phase(&mut on, true, false, 10), Phase::Changed);
    assert_eq!(phase(&mut on, true, true, 10), Phase::Ended);
    assert!(!on);
    assert_eq!(phase(&mut on, true, true, 10), Phase::None, "a stop alone");
    // A wheel: no phases, and it ends a touchpad scroll.
    assert_eq!(phase(&mut on, true, false, 10), Phase::Began);
    assert_eq!(phase(&mut on, false, false, 10), Phase::None);
    assert!(!on);
    // No stop (X11): a pause begins the next gesture, over whichever panel it is.
    assert_eq!(phase(&mut on, true, false, 10), Phase::Began);
    assert_eq!(phase(&mut on, true, false, 10), Phase::Changed);
    assert_eq!(phase(&mut on, true, false, 400), Phase::Began);
  }
}
