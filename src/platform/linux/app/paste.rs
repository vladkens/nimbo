// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The clipboard for a paste of the app's own on Linux ([crate::clipboard]): GTK's CLIPBOARD
//! selection, read target by target (each a wait in a nested main loop, as GTK's own reads), and
//! served by the app: GTK asks for a target's data at each read (`gtk_clipboard_set_with_data`),
//! and tells when another owner takes the selection (its clear callback), which ends what the app
//! served. On Wayland, where only the app with the keyboard focus can set the clipboard, the
//! RemoteDesktop session's clipboard does all of it ([super::remote]) once the desktop gave it,
//! its targets the MIME types; else XWayland's CLIPBOARD, which the compositor shares with the
//! Wayland apps (GNOME 42 has no Clipboard portal, and takes XWayland's selection without the
//! focus) once it read the targets: an offer waits for that ([taken]); before XWayland, the
//! compositor's data control, where it has it (wlroots', Hyprland: [datactl]). None without either.
//! X11 and Wayland keep no change count. On the main thread while the app runs.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_int, c_uint, c_ulong};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use super::super::dl::fns;
use super::super::{CLIPBOARD, Fp, Gtk, P, display, lib, load};
use super::{datactl, remote, running};
use crate::clipboard::Snapshot;

// What the plain-text clipboard ([super::super::clipboard]) doesn't need.
fns!(Selection {
  fn gtk_clipboard_get_for_display(display: P, selection: usize) -> P;
  fn gtk_clipboard_wait_for_targets(c: P, targets: *mut *mut P, n: *mut c_int) -> c_int;
  fn gtk_clipboard_wait_for_contents(c: P, target: P) -> P;
  fn gtk_clipboard_set_with_data(c: P, t: *const Target, n: c_uint, get: Fp, clear: Fp, data: P)
    -> c_int;
  fn gtk_clipboard_set_can_store(c: P, targets: *const Target, n: c_int);
  fn gtk_clipboard_clear(c: P);
  fn gtk_selection_data_get_data_with_length(d: P, len: *mut c_int) -> *const u8;
  fn gtk_selection_data_get_target(d: P) -> P;
  fn gtk_selection_data_get_data_type(d: P) -> P;
  fn gtk_selection_data_get_format(d: P) -> c_int;
  fn gtk_selection_data_set(d: P, kind: P, format: c_int, data: *const u8, len: c_int);
  fn gtk_selection_data_free(d: P);
  fn gdk_atom_name(atom: P) -> *mut c_char;
  fn gdk_atom_intern(name: *const c_char, only_if_exists: c_int) -> P;
  fn gdk_window_add_filter(w: P, f: Fp, data: P);
  fn gdk_window_remove_filter(w: P, f: Fp, data: P);
});

/// `GtkTargetEntry`.
#[repr(C)]
struct Target {
  target: *const c_char,
  flags: c_uint,
  info: c_uint,
}

/// The targets an offer's text goes as (UTF-8 each), a typed write's too, then KDE's marker that
/// clipboard managers skip.
pub(in super::super) const TEXT: [&str; 3] =
  ["UTF8_STRING", "text/plain;charset=utf-8", "text/plain"];
const MARKER: (&str, &[u8]) = ("x-kde-passwordManagerHint", b"secret");
/// How long the compositor may take to ask for XWayland's selection, and how long after it asked
/// the Wayland app in focus may take to get it.
const ASK: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_millis(50);
/// `SelectionRequest`, an X event's type.
const REQUEST: c_int = 30;

/// `XSelectionRequestEvent`, up to the selection.
#[repr(C)]
struct Request {
  kind: c_int,
  serial: c_ulong,
  send_event: c_int,
  display: P,
  owner: c_ulong,
  requestor: c_ulong,
  selection: c_ulong,
}
/// Targets about the selection, not data in it.
pub(super) const META: [&str; 5] = ["TARGETS", "TIMESTAMP", "MULTIPLE", "SAVE_TARGETS", "DELETE"];

type OnRead = Box<dyn FnMut()>;
const UNREACHED_WHY: &str = "the clipboard can't be reached: GTK isn't running";
/// Targets with their bytes.
type Types = Vec<(String, Vec<u8>)>;

/// What the app serves: its number, the types, and who hears the text read (an offer's).
struct Served {
  id: u64,
  types: Vec<(String, Vec<u8>)>,
  on_read: Option<OnRead>,
}

thread_local! {
  static SERVED: RefCell<Option<Served>> = const { RefCell::new(None) };
  /// A window's typed write ([write]): its number and types.
  static WRITTEN: RefCell<Option<(u64, Types)>> = const { RefCell::new(None) };
  static NEXT: Cell<u64> = const { Cell::new(1) };
  /// A snapshot reads: the app's own reads of its offer are not the paste's.
  static SNAPSHOT: Cell<bool> = const { Cell::new(false) };
  /// XWayland's CLIPBOARD atom while [taken] waits, and whether an X client asked for it since.
  static WANTED: Cell<c_ulong> = const { Cell::new(0) };
  static ASKED: Cell<bool> = const { Cell::new(false) };
  /// The last offer the Wayland apps didn't get.
  static UNREACHED: Cell<u64> = const { Cell::new(0) };
}

/// The functions and the CLIPBOARD selection, while the app runs: XWayland's on Wayland, where
/// GTK's own reaches no other app without the focus.
fn clip() -> Option<(&'static Selection, &'static Gtk, P)> {
  let s = selection()?;
  let g = load()?;
  let display = match display::wayland() {
    true => display::xdisplay()?,
    false => unsafe { (g.gdk_display_get_default)() },
  };

  Some((s, g, unsafe { (s.gtk_clipboard_get_for_display)(display, CLIPBOARD) }))
}

/// The functions, while the app runs.
fn selection() -> Option<&'static Selection> {
  static SELECTION: OnceLock<Option<Selection>> = OnceLock::new();
  SELECTION.get_or_init(|| Selection::load(&lib()?)).as_ref().filter(|_| running())
}

pub fn change_count() -> Option<u64> {
  None
}

pub fn holds(id: u64) -> bool {
  SERVED.with_borrow(|s| s.as_ref().is_some_and(|s| s.id == id))
}

pub fn reaches(id: u64) -> bool {
  UNREACHED.get() != id
}

pub fn readable() -> bool {
  true
}

/// Wayland: GTK's write needs the keyboard focus, and its read sees the clipboard only with it.
pub fn offer_only() -> bool {
  display::wayland()
}

/// Another app's types read within `wait`, those apps paste first ([by_use]); GTK's own waits as
/// long as it waits.
pub fn snapshot(wait: Duration) -> Result<Snapshot, String> {
  let deadline = Instant::now() + wait;
  if let Some(r) = remote::clipboard() {
    return Ok(remote::snapshot(&r, deadline));
  }

  if datactl::available() {
    return Ok(datactl::snapshot(deadline));
  }

  let (s, _, c) = clip().ok_or(UNREACHED_WHY)?;
  let mut snapshot = Snapshot::default();
  // No targets: empty, or an owner that did not answer, which a restore must not empty.
  let Some(targets) = targets_of(s, c) else {
    snapshot.missing.push("TARGETS".into());
    return Ok(snapshot);
  };

  let mut types = Vec::new();
  for (kind, atom) in targets {
    SNAPSHOT.set(true);
    let data = contents(s, c, atom);
    SNAPSHOT.set(false);
    match data {
      Some(data) => types.push((kind, data)),
      None => snapshot.missing.push(kind),
    }
  }

  if !types.is_empty() {
    snapshot.items.push(types);
  }

  Ok(snapshot)
}

/// `types` (the owner's order) with those apps paste first: text, HTML, PNG and files, so a
/// snapshot that runs out of time keeps them (a GTK app encodes an image into each of its ~20
/// types at the read, 44 MB of BMP for 5K, in its own order, PNG last); [META]'s left out.
pub(super) fn by_use(types: &[String]) -> Vec<String> {
  const FIRST: [&str; 7] = [
    "UTF8_STRING",
    "text/plain;charset=utf-8",
    "text/plain",
    "text/html",
    "image/png",
    "text/uri-list",
    "x-special/gnome-copied-files",
  ];
  let mut types: Vec<String> =
    types.iter().filter(|t| !META.contains(&t.as_str())).cloned().collect();
  types.sort_by_key(|t| FIRST.iter().position(|f| f == t).unwrap_or(FIRST.len()));
  types
}

/// `item`'s types back in the owner's order (`types`), which a restore offers them in.
pub(super) fn in_order(item: &mut Types, types: &[String]) {
  item.sort_by_key(|(kind, _)| types.iter().position(|t| t == kind));
}

/// The targets of clipboard `c` but [META]'s, by name and atom, waited for; `None` when the
/// owner gave none (empty, or it did not answer).
fn targets_of(s: &Selection, c: P) -> Option<Vec<(String, P)>> {
  let g = load()?;
  let (mut atoms, mut n) = (null_mut(), 0);
  if unsafe { (s.gtk_clipboard_wait_for_targets)(c, &mut atoms, &mut n) } == 0 {
    return None;
  }

  let mut targets = Vec::new();
  // SAFETY: GTK filled `n` atoms, freed below.
  for &atom in unsafe { std::slice::from_raw_parts(atoms, n.max(0) as usize) } {
    let name = unsafe { (s.gdk_atom_name)(atom) };
    let kind = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
    unsafe { (g.g_free)(name.cast()) };
    if !META.contains(&kind.as_str()) {
      targets.push((kind, atom));
    }
  }

  unsafe { (g.g_free)(atoms.cast()) };
  Some(targets)
}

/// The targets of clipboard `c` (a window's), waited for: a typed read's choice.
pub(in super::super) fn targets(c: P) -> Option<Vec<String>> {
  Some(targets_of(selection()?, c)?.into_iter().map(|t| t.0).collect())
}

/// The bytes of clipboard `c`'s target `name`, waited for.
pub(in super::super) fn contents_of(c: P, name: &str) -> Option<Vec<u8>> {
  let s = selection()?;
  let name = CString::new(name).ok()?;
  contents(s, c, unsafe { (s.gdk_atom_intern)(name.as_ptr(), 0) })
}

/// Clipboard `c` (a window's) serves `types` (targets with their bytes; none empties it), kept
/// after the app quits where a clipboard manager stores it. Apart from what a paste serves
/// ([SERVED]), which the portal's clipboard drops when the app's own GTK takes the clipboard.
pub(in super::super) fn write(c: P, types: Types) {
  let Some(s) = selection() else { return };
  let id = NEXT.replace(NEXT.get() + 1);
  let names: Vec<&str> = types.iter().map(|t| t.0.as_str()).collect();
  if take(s, c, &names, (give as Fp, forget as Fp), id) {
    WRITTEN.set(Some((id, types)));
    unsafe { (s.gtk_clipboard_set_can_store)(c, null(), 0) };
  }
}

/// `GtkClipboardGetFunc` of a window's write: target number `info` of what `data` (an id) holds.
unsafe extern "C" fn give(_c: P, out: P, info: c_uint, data: P) {
  let bytes = WRITTEN.with_borrow(|w| {
    let (_, types) = w.as_ref().filter(|w| w.0 == data as u64)?;
    Some(types.get(info as usize)?.1.clone())
  });
  if let (Some(s), Some(bytes)) = (selection(), bytes) {
    unsafe { set(s, out, &bytes) };
  }
}

/// `GtkClipboardClearFunc` of a window's write: another owner took the selection.
unsafe extern "C" fn forget(_c: P, data: P) {
  WRITTEN.with_borrow_mut(|w| _ = w.take_if(|w| w.0 == data as u64));
}

/// The owner's data for `target`, waited for: bytes of the target's own type, which a restore
/// serves as it (`TEXT` answered as `COMPOUND_TEXT`, 16- or 32-bit data count as missing).
fn contents(s: &Selection, c: P, target: P) -> Option<Vec<u8>> {
  let data = unsafe { (s.gtk_clipboard_wait_for_contents)(c, target) };
  if data.is_null() {
    return None;
  }

  let (mut len, mut p) = (0, null());
  let kind = unsafe { (s.gtk_selection_data_get_data_type)(data) };
  if kind == target && unsafe { (s.gtk_selection_data_get_format)(data) } == 8 {
    p = unsafe { (s.gtk_selection_data_get_data_with_length)(data, &mut len) };
  }

  // SAFETY: the selection data holds `len` bytes, copied before it is freed.
  let bytes = (!p.is_null() && len >= 0)
    .then(|| unsafe { std::slice::from_raw_parts(p, len as usize) }.to_vec());
  unsafe { (s.gtk_selection_data_free)(data) };
  bytes
}

/// Served by the app until another owner takes the selection, and kept after it quits where a
/// clipboard manager stores it.
pub fn restore(snapshot: Snapshot) -> Result<Vec<String>, String> {
  let types: Vec<_> = snapshot.items.into_iter().flatten().collect();
  let served =
    |types| serve(types, None).map(|_| Vec::new()).ok_or("the clipboard did not take it");
  if remote::clipboard().is_none() && datactl::available() {
    if types.is_empty() {
      SERVED.set(None);
      return datactl::clear()
        .then_some(Vec::new())
        .ok_or("the compositor did not empty it".into());
    }

    return Ok(served(types)?);
  }

  if remote::clipboard().is_some() {
    // The portal can't empty the clipboard: what it asks for of the app's own is not there.
    if types.is_empty() {
      SERVED.set(None);
      return Err("the portal can't empty the clipboard".into());
    }

    return Ok(served(types)?);
  }

  let (s, _, c) = clip().ok_or(UNREACHED_WHY)?;
  if types.is_empty() {
    // What the app owns goes (an offer, its plain text); GTK leaves another owner's alone.
    unsafe { (s.gtk_clipboard_clear)(c) };
    return Ok(Vec::new());
  }

  served(types)?;
  unsafe { (s.gtk_clipboard_set_can_store)(c, null(), 0) };
  Ok(Vec::new())
}

/// Plain text as if copied, through data control where the compositor has it ([datactl]): GTK's
/// own Wayland clipboard needs the keyboard focus there; false elsewhere, and while the portal's
/// session serves the clipboard. A copy starts no session: only a paste asks the desktop.
pub fn write_text(text: &str) -> bool {
  if !datactl::available() || remote::serving() {
    return false;
  }

  let types = TEXT.iter().map(|t| (t.to_string(), text.as_bytes().to_vec())).collect();
  controlled(NEXT.replace(NEXT.get() + 1), types, None).is_some()
}

pub fn offer(text: &str, on_read: Option<OnRead>) -> Option<u64> {
  let mut types: Vec<_> = TEXT.iter().map(|t| (t.to_string(), text.as_bytes().to_vec())).collect();
  types.push((MARKER.0.into(), MARKER.1.to_vec()));
  let id = serve(types, on_read)?;
  // Not the Wayland apps' (KWin takes XWayland's selection only from an X window in focus), or
  // another owner's since.
  let xwayland = display::wayland() && remote::clipboard().is_none() && !datactl::available();
  if xwayland && !(taken() && holds(id)) {
    UNREACHED.set(id);
  }

  Some(id)
}

/// The compositor asked for XWayland's selection (its targets, as GNOME does at once), and had
/// [SETTLE] more to give it to the Wayland app in focus: a paste before it gets the clipboard
/// before the offer. The main loop turns meanwhile, which serves the request.
fn taken() -> bool {
  type Atom = unsafe extern "C" fn(P, *const c_char) -> c_ulong;
  let Some((s, g, _)) = clip() else { return false };
  let get = lib().and_then(|l| unsafe { l.sym::<Atom>("gdk_x11_get_xatom_by_name_for_display\0") });
  let (Some(get), Some(x)) = (get, display::xdisplay()) else { return false };
  WANTED.set(unsafe { get(x, c"CLIPBOARD".as_ptr()) });
  ASKED.set(false);
  unsafe { (s.gdk_window_add_filter)(null_mut(), on_x as Fp, null_mut()) };
  let (start, mut asked) = (Instant::now(), None);
  loop {
    asked = asked.or_else(|| ASKED.get().then(Instant::now));
    match asked {
      Some(at) if at.elapsed() >= SETTLE => break,
      None if start.elapsed() >= ASK => break,
      _ => {}
    }

    if unsafe { (g.g_main_context_iteration)(null_mut(), 0) } == 0 {
      std::thread::sleep(Duration::from_millis(2));
    }
  }

  unsafe { (s.gdk_window_remove_filter)(null_mut(), on_x as Fp, null_mut()) };
  asked.is_some()
}

/// `GdkFilterFunc` of every X event: notes a `SelectionRequest` of CLIPBOARD, and lets GTK
/// handle it.
unsafe extern "C" fn on_x(event: P, _: P, _: P) -> c_int {
  // SAFETY: an `XEvent`, its type the first int, and of this type an `XSelectionRequestEvent`.
  let e = event.cast::<Request>();
  if unsafe { (*e).kind == REQUEST && (*e).selection == WANTED.get() } {
    ASKED.set(true);
  }

  0
}

/// Takes the selection, serving `types`.
fn serve(types: Vec<(String, Vec<u8>)>, on_read: Option<OnRead>) -> Option<u64> {
  let id = NEXT.replace(NEXT.get() + 1);
  // Twice: a session the portal lost (it restarted) is forgotten at the first call, and the
  // second starts another.
  let mut portal = false;
  for _ in 0..2 {
    let Some(r) = remote::clipboard() else { break };
    portal = true;
    if remote::offer(&r, types.iter().map(|t| t.0.clone()).collect()) {
      SERVED.set(Some(Served { id, types, on_read }));
      return Some(id);
    }
  }

  if portal {
    return None;
  }

  if datactl::available() {
    return controlled(id, types, on_read);
  }

  let (s, _, c) = clip()?;
  let names: Vec<&str> = types.iter().map(|t| t.0.as_str()).collect();
  if !take(s, c, &names, (get as Fp, clear as Fp), id) {
    return None;
  }

  SERVED.set(Some(Served { id, types, on_read }));
  Some(id)
}

/// Takes clipboard `c` with targets `names`, numbered in order, which `callbacks` (GTK's get and
/// clear functions) serve as `id`; GTK copies the targets, and clears what was served before.
fn take(s: &Selection, c: P, names: &[&str], callbacks: (Fp, Fp), id: u64) -> bool {
  let names: Vec<CString> = names.iter().map(|&t| CString::new(t).unwrap_or_default()).collect();
  let targets: Vec<Target> = (names.iter().enumerate())
    .map(|(i, n)| Target { target: n.as_ptr(), flags: 0, info: i as c_uint })
    .collect();
  let ((get, clear), n) = (callbacks, targets.len() as c_uint);
  unsafe { (s.gtk_clipboard_set_with_data)(c, targets.as_ptr(), n, get, clear, id as P) != 0 }
}

/// `bytes` as the selection data `out` of the target asked for.
unsafe fn set(s: &Selection, out: P, bytes: &[u8]) {
  let len = bytes.len().min(c_int::MAX as usize) as c_int;
  unsafe {
    let target = (s.gtk_selection_data_get_target)(out);
    (s.gtk_selection_data_set)(out, target, 8, bytes.as_ptr(), len);
  }
}

/// Serves `types` as `id` through data control ([datactl]).
fn controlled(id: u64, types: Types, on_read: Option<OnRead>) -> Option<u64> {
  let names: Vec<String> = types.iter().map(|t| t.0.clone()).collect();
  // Set before it serves: a read comes only once the compositor has it.
  SERVED.set(Some(Served { id, types, on_read }));
  if !datactl::offer(&names, id) {
    SERVED.set(None);
    return None;
  }

  Some(id)
}

/// `GtkClipboardGetFunc`: a reader wants target number `info` of what `data` (an id) serves.
unsafe extern "C" fn get(_c: P, out: P, info: c_uint, data: P) {
  let Some(s) = selection() else { return };
  if let Some(bytes) = read(Some(data as u64), |i, _| i == info as usize) {
    unsafe { set(s, out, &bytes) };
  }
}

/// The bytes of the type `pick` finds (by its number and name) of what the app serves (as `id`,
/// when given); a read of the text that is not a snapshot's tells the offer's reader first.
pub(super) fn read(id: Option<u64>, pick: impl Fn(usize, &str) -> bool) -> Option<Vec<u8>> {
  let (id, bytes, text) = SERVED.with_borrow(|served| {
    let served = served.as_ref().filter(|s| id.is_none_or(|id| s.id == id))?;
    let (_, (kind, bytes)) = served.types.iter().enumerate().find(|(i, t)| pick(*i, &t.0))?;
    Some((served.id, bytes.clone(), kind != MARKER.0))
  })?;
  if !text || SNAPSHOT.get() {
    return Some(bytes);
  }

  let Some(mut on_read) = SERVED.with_borrow_mut(|s| s.as_mut()?.on_read.take()) else {
    return Some(bytes);
  };
  on_read();
  // Kept unless the selection went meanwhile: the next read tells again.
  SERVED.with_borrow_mut(|s| {
    if let Some(s) = s.as_mut().filter(|s| s.id == id) {
      s.on_read.get_or_insert(on_read);
    }
  });
  Some(bytes)
}

/// What the app serves now, its types and their bytes.
pub(super) fn served() -> Option<Vec<(String, Vec<u8>)>> {
  SERVED.with_borrow(|s| s.as_ref().map(|s| s.types.clone()))
}

/// The app serves the clipboard.
pub(super) fn serving() -> bool {
  SERVED.with_borrow(Option::is_some)
}

/// Another owner took the clipboard: what the app served goes.
pub(super) fn lost() {
  SERVED.set(None);
}

/// Another owner took what the app served as `id`: it goes, unless the app serves another since.
pub(super) fn lost_if(id: u64) {
  SERVED.with_borrow_mut(|s| _ = s.take_if(|s| s.id == id));
}

/// `GtkClipboardClearFunc`: another owner took the selection (or the app replaced it).
unsafe extern "C" fn clear(_c: P, data: P) {
  SERVED.with_borrow_mut(|s| _ = s.take_if(|s| s.id == data as u64));
}
