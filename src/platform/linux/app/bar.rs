// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The menu bar on Linux: a GtkMenuBar above each window's area, in a vertical box, built from the
//! bar's model ([crate::commands]) once the app sets its commands, its menus' titles with
//! mnemonics, their items as the context menus' ([gtk_menu::fill]). GTK runs it: F10 and the
//! arrows, Alt and a title's letter, the mouse, the theme's look in light and dark. A choice runs
//! from an idle, outside the window's borrow ([on_chosen]); a shortcut nobody used chooses its
//! item ([key]); Edit's items are insensitive while nobody can run them, set as their menu shows
//! ([on_show]).

use std::cell::RefCell;
use std::ffi::{CString, c_char, c_int, c_uint};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;

use super::super::dl::fns;
use super::super::{FALSE, Fp, P, S, TRUE, connect_id, each, gtk, lib, slot, with_data};
use super::{gtk_menu, shell};
use crate::commands::{Bar, Standard};
use crate::keys::{Command, KeyEvent};
use crate::menu::Item;
use crate::platform::menu_bar::{access_keys, chosen_by, credit_lines, marked};
use crate::{Event, Icon, shell as app};

/// The high bit of a menu's number in [gtk_menu::fill]'s data: the bar of the window in the rest.
pub const MENU: u64 = 1 << 31;
/// `GTK_ORIENTATION_VERTICAL`.
const VERTICAL: c_int = 1;

fns!(Bars {
  fn gtk_box_new(orientation: c_int, spacing: c_int) -> P;
  fn gtk_box_pack_start(b: P, child: P, expand: c_int, fill: c_int, padding: c_uint);
  fn gtk_box_pack_end(b: P, child: P, expand: c_int, fill: c_int, padding: c_uint);
  fn gtk_menu_bar_new() -> P;
  fn gtk_menu_new() -> P;
  fn gtk_menu_item_new_with_mnemonic(label: S) -> P;
  fn gtk_menu_item_set_submenu(item: P, menu: P);
  fn gtk_menu_shell_append(shell: P, item: P);
  fn gtk_widget_get_preferred_height(w: P, min: *mut c_int, natural: *mut c_int);
  fn gtk_widget_set_sensitive(w: P, on: c_int);
  fn gtk_window_get_icon(w: P) -> P;
  fn gtk_container_get_children(c: P) -> *mut GList;
  fn g_list_free(list: *mut GList);
});

/// GLib's doubly linked list, as `gtk_container_get_children` gives it.
#[repr(C)]
struct GList {
  data: P,
  next: *mut GList,
  prev: *mut GList,
}

fn bars() -> &'static Bars {
  static BARS: OnceLock<Option<Bars>> = OnceLock::new();
  BARS.get_or_init(|| Bars::load(&lib()?)).as_ref().expect("GTK 3 has its menu bar functions")
}

thread_local! {
  static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
  /// Each window's bar's icons, by window, as [gtk_menu::fill] numbers them.
  static ICONS: RefCell<Vec<(u64, Vec<Icon>)>> = const { RefCell::new(Vec::new()) };
}

/// The app's bar from now on, on every window with a title bar; a window busy up the stack gets
/// it a moment later.
pub fn set(bar: Bar) {
  BAR.set(Some(bar));
  unsafe { on_set(null_mut()) };
}

/// Gives the windows not busy the bar ([super::super::Win::set_bar]); tries again later while one
/// is.
unsafe extern "C" fn on_set(_: P) -> c_int {
  if each(|w| w.set_bar()) {
    unsafe { (gtk().g_timeout_add)(10, on_set as Fp, null_mut()) };
  }

  FALSE
}

/// `area` in a vertical box that `window` holds, at its end, so the bar packed at its start goes
/// over it; the box.
pub fn wrap(window: P, area: P) -> P {
  let (g, b) = (gtk(), bars());
  // SAFETY: new widgets of ours, which the window owns once added.
  unsafe {
    let column = (b.gtk_box_new)(VERTICAL, 0);
    (b.gtk_box_pack_end)(column, area, TRUE, TRUE, 0);
    (g.gtk_container_add)(window, column);
    column
  }
}

/// Puts the app's bar for window `win` at the top of its box `column`, in place of `old` (null
/// for none): the new bar, null while the app has set none.
pub fn put(win: u64, column: P, old: P) -> P {
  let Some(new) = BAR.with_borrow(|b| b.as_ref().map(|(m, _)| build(win, &m.items))) else {
    return old;
  };

  let (g, b) = (gtk(), bars());
  // SAFETY: GTK's calls on widgets of ours: the old bar goes with its menus.
  unsafe {
    if !old.is_null() {
      (g.gtk_widget_destroy)(old);
    }

    (b.gtk_box_pack_start)(column, new, FALSE, FALSE, 0);
    (g.gtk_widget_show_all)(new);
  }

  new
}

/// The height `bar` takes in GTK's units, 0 for none: the window is sized with it.
pub fn height(bar: P) -> c_int {
  let (mut min, mut natural) = (0, 0);
  if !bar.is_null() {
    unsafe { (bars().gtk_widget_get_preferred_height)(bar, &mut min, &mut natural) };
  }

  natural
}

/// The bar of `menus` for window `win`: each a menu under its title, the title's mnemonic
/// marked, Edit's items set as it shows.
fn build(win: u64, menus: &[Item<usize>]) -> P {
  let b = bars();
  let titles: Vec<&str> = menus.iter().map(Item::label).collect();
  let mut icons = Vec::new();
  // SAFETY: new widgets of ours: the bar owns its items, an item its menu.
  let bar = unsafe {
    let bar = (b.gtk_menu_bar_new)();
    for (i, ((it, title), key)) in menus.iter().zip(&titles).zip(access_keys(&titles)).enumerate() {
      let Item::Submenu { menu: items, .. } = it else { continue };
      let label = CString::new(marked(title, key, '_').replace('\0', "")).unwrap_or_default();
      let item = (b.gtk_menu_item_new_with_mnemonic)(label.as_ptr());
      let menu = (b.gtk_menu_new)();
      gtk_menu::fill(menu, &items.items, MENU | win, &mut icons);

      connect_id(menu, c"show", on_show as Fp, 0, win << 32 | i as u64);
      (b.gtk_menu_item_set_submenu)(item, menu);
      (b.gtk_menu_shell_append)(bar, item);
    }

    bar
  };

  ICONS.with_borrow_mut(|all| {
    all.retain(|e| e.0 != win);
    all.push((win, icons));
  });
  bar
}

/// Icon `i` of window `win`'s bar, as [gtk_menu::fill] numbered it.
pub fn icon(win: u64, i: usize) -> Option<Icon> {
  ICONS.with_borrow(|all| all.iter().find(|e| e.0 == win)?.1.get(i).copied())
}

/// The bar's menu `data & 0xffffffff` of window `data >> 32` shows: each of Edit's items
/// sensitive as someone in the window runs its command ([crate::app::Runtime::can]), as it was
/// while the window is busy up the stack.
unsafe extern "C" fn on_show(menu: P, data: P) {
  let (win, i) = (data as usize as u64 >> 32, data as usize & 0xffff_ffff);

  let commands = BAR.with_borrow(|b| {
    let (bar, standard) = b.as_ref()?;
    let Some(Item::Submenu { menu, .. }) = bar.items.get(i) else { return None };
    let edit = |n: &usize| match standard.get(*n) {
      Some(Some(Standard::Edit(c))) => Some(*c),
      _ => None,
    };
    Some(menu.items.iter().map(|it| it.action().and_then(edit)).collect::<Vec<_>>())
  });
  let Some(commands) = commands else { return };
  let b = bars();
  // SAFETY: the menu's own list of its items, which we free; one widget per item, in order.
  unsafe {
    let list = (b.gtk_container_get_children)(menu);
    let mut at = list;
    for cmd in commands {
      if at.is_null() {
        break;
      }

      if let Some(c) = cmd
        && let Some(can) = with_data(win as usize as P, None, |w| Some(w.rt.can(c)))
      {
        (b.gtk_widget_set_sensitive)((*at).data, can as c_int);
      }

      at = (*at).next;
    }

    (b.g_list_free)(list);
  }
}

/// Item `n` of window `win`'s bar was chosen (its `activate`): it runs from an idle, outside the
/// menu's handling and any borrow.
pub fn activate(win: u64, n: usize) {
  unsafe { (gtk().g_idle_add)(on_chosen as Fp, (win << 32 | n as u64) as usize as P) };
}

/// A key nobody used in window `win`: the bar's item it is the shortcut of is chosen
/// ([chosen_by]), Quit told it came by its key, its autorepeats choosing nothing; whether one
/// was.
pub fn key(win: u64, k: &KeyEvent) -> bool {
  let Some(n) = BAR.with_borrow(|b| chosen_by(b.as_ref()?, k)) else { return false };
  let quit = BAR.with_borrow(|b| b.as_ref().and_then(|b| b.1.get(n).copied()));
  let quit = quit == Some(Some(Standard::Quit));
  if !(quit && k.repeat) {
    let data = win << 32 | (quit as u64) << 31 | n as u64;
    unsafe { (gtk().g_idle_add)(on_chosen as Fp, data as usize as P) };
  }

  true
}

/// [on_chosen]'s flag of an item chosen by its key.
const BY_KEY: usize = 1 << 31;

/// Item `data & 0x7fffffff` of window `data >> 32`'s bar, by its key with [BY_KEY]: the app's
/// goes to its answer ([crate::Main::set_commands]), Close Window asks to close the window as its
/// close button does, Quit quits once the app lets it ([app::quit_chosen]), About shows GTK's
/// about dialog, and Edit's item runs its command in the window, as its key would (from a
/// timeout while the window is busy up the stack).
unsafe extern "C" fn on_chosen(data: P) -> c_int {
  let (win, n) = (data as usize as u64 >> 32, data as usize & 0x7fff_ffff);
  let Some(standard) = BAR.with_borrow(|b| b.as_ref()?.1.get(n).copied()) else { return FALSE };
  let Some(s) = standard else {
    app::chosen(n);
    return FALSE;
  };

  match s {
    Standard::Close if app::close_requested(win) => shell::close(win),
    Standard::Quit => app::quit_chosen(Some(win), data as usize & BY_KEY != 0),
    Standard::About => about(slot(win, |s| s.window).unwrap_or(null_mut())),
    Standard::Edit(c) => run(win, c, data),
    _ => {}
  }

  FALSE
}

/// Runs Edit's command `c` in window `win`, or again from a timeout while it is busy.
fn run(win: u64, c: Command, data: P) {
  if shell::send(win, Event::Command(c)).is_none() && slot(win, |_| ()).is_some() {
    unsafe { (gtk().g_timeout_add)(10, on_chosen as Fp, data) };
  }
}

/// GTK's about dialog over `parent`: the app's name (its title "About {name}" in GTK's language),
/// version and credits as the comments, a line each, the window's icon or the theme's program icon
/// (GTK's own is a missing image). Its constructor is variadic: looked up apart from [Bars].
pub(super) fn about(parent: P) {
  type Show = unsafe extern "C" fn(P, *const c_char, ...);
  let Some(show) = lib().and_then(|l| unsafe { l.sym::<Show>("gtk_show_about_dialog\0") }) else {
    return;
  };

  let info = super::info();
  let name = CString::new(info.name()).unwrap_or_default();
  let version = info.get_version().and_then(|v| CString::new(v).ok());
  let credits = Some(credit_lines(&info)).filter(|c| !c.is_empty());
  let comments = credits.and_then(|c| CString::new(c).ok());
  let ptr = |s: &Option<CString>| s.as_ref().map_or(null(), |s| s.as_ptr());
  let icon =
    if parent.is_null() { null_mut() } else { unsafe { (bars().gtk_window_get_icon)(parent) } };
  let (key, logo) = if icon.is_null() {
    (c"logo-icon-name", c"application-x-executable".as_ptr() as P)
  } else {
    (c"logo", icon)
  };

  // SAFETY: the dialog's properties as name, value pairs, ended by null; the strings outlive the
  // call, which copies them.
  unsafe {
    show(
      parent,
      c"program-name".as_ptr(),
      name.as_ptr(),
      c"version".as_ptr(),
      ptr(&version),
      c"comments".as_ptr(),
      ptr(&comments),
      key.as_ptr(),
      logo,
      null::<c_char>(),
    )
  };
}
