// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The menu bar on Windows: each window with a title bar gets its own menu (`SetMenu`) under it,
//! built from the bar's model ([crate::commands]) once the app sets its commands, its menus'
//! titles with access keys, their items as the context menus' ([menu::build]), and the content
//! keeping its size. Windows runs it: Alt or F10 and the arrows, Alt and a title's letter, the
//! mouse; the chosen item comes as `WM_COMMAND` ([command]), its number + 1 as the command id. A
//! shortcut nobody used chooses its item ([key]); Edit's items are greyed while nobody can run
//! them ([enable]). The bar's strip stays light in dark mode; its menus are light or dark as the
//! context menus ([menu]).

use std::cell::RefCell;
use std::ptr::null_mut;
use std::time::Duration;

use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::super::{modal, wide, with_window};
use super::{menu, shell};
use crate::commands::{Bar, Standard};
use crate::keys::{Command, KeyEvent};
use crate::menu::Item;
use crate::platform::menu_bar::{access_keys, chosen_by, credit_lines, marked};
use crate::{Event, shell as app, t};

thread_local! {
  static BAR: RefCell<Option<Bar>> = const { RefCell::new(None) };
  /// Each window's bar's icons, by window: its menus don't own them ([menu::Popup]).
  static ICONS: RefCell<Vec<(isize, Vec<HBITMAP>)>> = const { RefCell::new(Vec::new()) };
}

/// The app's bar from now on, on every window with a title bar.
pub fn set(bar: Bar, windows: &[HWND]) {
  BAR.set(Some(bar));
  for &hwnd in windows {
    attach(hwnd);
  }
}

/// Gives window `hwnd` the app's bar, in place of the one it had, when the app set one and the
/// window has a title bar (an overlay has none); the content keeps its size, the window growing
/// or shrinking by what the bar takes (maximized, the frame it comes back to).
pub fn attach(hwnd: HWND) {
  let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
  if style & WS_CAPTION != WS_CAPTION {
    return;
  }

  let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
  let mut icons = Vec::new();
  let new = BAR.with_borrow(|b| b.as_ref().map(|(m, _)| build(&m.items, scale, &mut icons)));
  let Some(new) = new else { return };
  let before = client(hwnd);
  let old = unsafe { GetMenu(hwnd) };
  unsafe { SetMenu(hwnd, new) };
  if !old.is_null() {
    unsafe { DestroyMenu(old) };
  }

  detach(hwnd);
  ICONS.with_borrow_mut(|all| all.push((hwnd as isize, icons)));

  let grow = before.bottom - client(hwnd).bottom;
  if grow != 0 && unsafe { IsZoomed(hwnd) } != 0 {
    // Maximized, the frame it comes back to grows.
    let mut p =
      WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    unsafe { GetWindowPlacement(hwnd, &mut p) };
    p.rcNormalPosition.bottom += grow;
    unsafe { SetWindowPlacement(hwnd, &p) };
  } else if grow != 0 {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe { GetWindowRect(hwnd, &mut r) };
    let flags = SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE;
    let (w, h) = (r.right - r.left, r.bottom - r.top + grow);
    unsafe { SetWindowPos(hwnd, null_mut(), 0, 0, w, h, flags) };
  }
}

fn client(hwnd: HWND) -> RECT {
  let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
  unsafe { GetClientRect(hwnd, &mut r) };
  r
}

/// Lets window `hwnd`'s bar's icons go: the bar has gone, or goes with the window.
pub(crate) fn detach(hwnd: HWND) {
  let gone = ICONS.with_borrow_mut(|all| {
    let i = all.iter().position(|e| e.0 == hwnd as isize)?;
    Some(all.remove(i).1)
  });
  for b in gone.unwrap_or_default() {
    unsafe { DeleteObject(b) };
  }
}

/// Whether window `hwnd` has the bar: its frame is sized with it, and Alt goes to it.
pub(crate) fn shown(hwnd: HWND) -> bool {
  !unsafe { GetMenu(hwnd) }.is_null()
}

/// The bar of `menus`, each a popup under its title, the title's access key marked; its items'
/// icons drawn for `scale` pixels a point go to `icons`.
fn build(menus: &[Item<usize>], scale: f32, icons: &mut Vec<HBITMAP>) -> HMENU {
  let bar = unsafe { CreateMenu() };
  let titles: Vec<&str> = menus.iter().map(Item::label).collect();
  for ((it, title), key) in menus.iter().zip(&titles).zip(access_keys(&titles)) {
    let Item::Submenu { menu: items, .. } = it else { continue };
    let popup = menu::fill(&items.items, scale, icons);
    let text = wide(&marked(title, key, '&'));
    unsafe { AppendMenuW(bar, MF_POPUP | MF_STRING, popup as usize, text.as_ptr()) };
  }

  bar
}

/// The bar's command `id` in window `hwnd` (`WM_COMMAND` from a menu): the app's item to its answer
/// ([crate::Main::set_commands]), Close Window as the close button, Exit quits, About ([about]),
/// Edit's item its command in the window, as its key would.
pub(crate) fn command(hwnd: HWND, id: usize) {
  let Some(n) = id.checked_sub(1) else { return };
  let Some(standard) = BAR.with_borrow(|b| b.as_ref()?.1.get(n).copied()) else { return };
  let Some(s) = standard else { return app::chosen(n) };
  match s {
    Standard::Close => unsafe { _ = PostMessageW(hwnd, WM_CLOSE, 0, 0) },
    Standard::Quit => app::quit_chosen(shell::id(hwnd), false),
    Standard::About => about(hwnd),
    Standard::Edit(cmd) => run(hwnd as isize, cmd),
    _ => {}
  }
}

/// Runs the command of Edit's item in window `hwnd`, once it is free when it is busy up the stack.
fn run(hwnd: isize, cmd: Command) {
  if with_window(hwnd as HWND, |w| w.send(Event::Command(cmd))).is_none() {
    shell::post(Duration::from_millis(10), Box::new(move || run(hwnd, cmd)));
  }
}

/// About: a message box over window `hwnd` with the app's name and version, then its credits a
/// line each.
pub(super) fn about(hwnd: HWND) {
  let info = shell::info();
  let name = info.name();
  let mut text = info.get_version().map_or(name.to_owned(), |v| format!("{name} {v}"));
  let credits = credit_lines(&info);
  if !credits.is_empty() {
    text = format!("{text}\n\n{credits}");
  }

  let (title, text) = (wide(&t!("About {name}", name)), wide(&text));
  // A modal loop: the windows' frames follow it, as under an alert.
  modal(1);
  unsafe { MessageBoxW(hwnd, text.as_ptr(), title.as_ptr(), MB_OK | MB_ICONINFORMATION) };
  modal(-1);
}

/// Greys Edit's items in `popup`, about to open, where nobody in window `hwnd` runs their command
/// ([crate::app::Runtime::can]); a popup not of the bar (a context menu) is left alone.
pub(crate) fn enable(hwnd: HWND, popup: HMENU) {
  if !holds(unsafe { GetMenu(hwnd) }, popup) {
    return;
  }

  for i in 0..unsafe { GetMenuItemCount(popup) }.max(0) {
    let id = unsafe { GetMenuItemID(popup, i) };
    let n = (id as usize).wrapping_sub(1);
    let Some(Some(Standard::Edit(cmd))) = BAR.with_borrow(|b| b.as_ref()?.1.get(n).copied()) else {
      continue;
    };

    // Busy up the stack: enabled, as macOS's are.
    let can = with_window(hwnd, |w| w.rt.can(cmd)).unwrap_or(true);
    let flags = MF_BYCOMMAND | if can { MF_ENABLED } else { MF_GRAYED };
    unsafe { EnableMenuItem(popup, id, flags) };
  }
}

/// Whether `popup` is one of `menu`'s submenus, at any depth.
fn holds(menu: HMENU, popup: HMENU) -> bool {
  !menu.is_null()
    && (0..unsafe { GetMenuItemCount(menu) }.max(0)).any(|i| {
      let sub = unsafe { GetSubMenu(menu, i) };
      !sub.is_null() && (sub == popup || holds(sub, popup))
    })
}

/// A key nobody used in window `hwnd`: the bar's item it is the shortcut of runs, as if chosen
/// ([chosen_by]); whether one did.
pub(crate) fn key(hwnd: HWND, k: &KeyEvent) -> bool {
  if !shown(hwnd) {
    return false;
  }

  let Some(n) = BAR.with_borrow(|b| chosen_by(b.as_ref()?, k)) else { return false };
  unsafe { SendMessageW(hwnd, WM_COMMAND, n + 1, 0) };
  true
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::Commands;
  use crate::locale::{self, Locale};

  /// The bar's titles carry their access keys; their items are the context menus', their ids the
  /// actions' numbers + 1.
  #[test]
  fn titles_have_access_keys() {
    locale::set_thread(Locale::Tag("en"), &[]);
    let (bar, _) = Commands::<()>::new().bar("Wavo");
    let menu = build(&bar.0.items, 1.0, &mut Vec::new());
    let text = |m: HMENU, i: u32| {
      let mut buf = [0u16; 64];
      let n = unsafe { GetMenuStringW(m, i, buf.as_mut_ptr(), 64, MF_BYPOSITION) };
      String::from_utf16_lossy(&buf[..n.max(0) as usize])
    };
    assert_eq!((0..3).map(|i| text(menu, i)).collect::<Vec<_>>(), ["&File", "&Edit", "&Help"]);
    let file = unsafe { GetSubMenu(menu, 0) };
    assert_eq!(text(file, 0), "Close Window\tCtrl+W");
    assert_eq!((text(file, 2), unsafe { GetMenuItemID(file, 2) }), ("Exit".into(), 2));
    unsafe { DestroyMenu(menu) };
  }
}
