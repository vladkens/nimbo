// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The tray's menu as each OS gets it, with nothing on screen (a detached tray: no status item,
//! notify icon or D-Bus item): built from a [Menu] (a header, labels, shortcuts, check marks,
//! disabled and destructive items, separators, a submenu), rebuilt as it opens, kept while open (a
//! new one waits for it to close, the app told as it closes), and items chosen through the OS's own
//! path, reaching the app by id; a left click the app's once it takes them; icons from RGBA and
//! from path data, an item's icon, and the title beside them where the OS has one. A plain test on
//! Windows and Linux (`tests/tray.rs`); on macOS the NSMenu and NSImage are main thread only, which
//! the test harness isn't.

use std::cell::RefCell;
use std::rc::Rc;

use nimbo::tray::{Tray, TrayIcon};
use nimbo::{ButtonRole, Icon, Item, Menu, Rect, Shortcut};

fn menu(n: u32) -> Menu<&'static str> {
  let sizes = Menu::new(vec![Item::toggle("small", "Small", true), Item::button("large", "Large")]);
  Menu::new(vec![
    Item::section(&format!("Status {n}")),
    Item::Divider,
    Item::submenu("Size", sizes),
    Item::button("settings", "Settings…").key(Shortcut::char(',').cmd()).icon(Icon::GEAR),
    Item::button("reset", "Reset").role(ButtonRole::Destructive),
    Item::button("quit", "Quit").key(Shortcut::char('q').cmd()),
  ])
}

pub fn run() {
  let px = (0..36 * 36).flat_map(|i| [0, 0, 0, if i % 2 == 0 { 255 } else { 0 }]).collect();
  let tray = Tray::detached(TrayIcon::Rgba { w: 36, h: 36, scale: 2.0, px }, "Idle");
  tray.set_menu(&menu(0));
  let (comma, q) = match cfg!(target_os = "macos") {
    true => ("⌘,", "⌘q"),
    false => ("Ctrl+,", "Ctrl+Q"),
  };

  let want = [
    "Status 0||off|disabled|header".to_string(),
    "-".into(),
    "Size||off|enabled".into(),
    "  Small||on|enabled".into(),
    "  Large||off|enabled".into(),
    format!("Settings…|{comma}|off|enabled"),
    // No destructive style in the OS's menus: a plain item.
    "Reset||off|enabled".into(),
    format!("Quit|{q}|off|enabled"),
  ];
  // Each item as the OS has it, but for its icon's size, which is the OS's.
  let items = |t: &Tray<&'static str>| {
    let lines = t.describe().split_off(1);
    lines
      .iter()
      .map(|l| l.split("|icon ").next().unwrap_or_default().to_owned())
      .collect::<Vec<_>>()
  };
  assert_eq!(items(&tray), want);
  let icons: Vec<_> = tray.describe().iter().map(|l| l.contains("|icon ")).collect();
  assert_eq!(icons, [false, false, false, false, false, false, true, false, false], "Settings'");
  assert!(tray.describe()[0].starts_with("icon "), "{:?}", tray.describe()[0]);

  // Opening refreshes it; the callbacks get the tray.
  let opened = Rc::new(RefCell::new(0));
  let o = opened.clone();
  tray.on_open(move |_, t| {
    *o.borrow_mut() += 1;
    t.set_menu(&menu(*o.borrow()));
  });
  let chosen = Rc::new(RefCell::new(Vec::new()));
  let c = chosen.clone();
  tray.on_item(move |_, _, id: &str| c.borrow_mut().push(id.to_owned()));
  let closed = Rc::new(RefCell::new(0));
  let c = closed.clone();
  tray.on_close(move |_, _| *c.borrow_mut() += 1);

  tray.opening();
  assert_eq!((*opened.borrow(), items(&tray)[0].as_str()), (1, "Status 1||off|disabled|header"));
  tray.choose(&[3]);
  tray.choose(&[2, 1]);
  // A header chooses nothing.
  tray.choose(&[0]);
  tray.choose(&[4]);
  tray.choose(&[5]);
  assert_eq!(*chosen.borrow(), ["settings", "large", "reset", "quit"]);

  // Open, the menu stays as it is (its submenus too); the last one set comes as it closes.
  // (A click closes the menu on Linux: it is opened again first.)
  tray.closing();
  tray.opening();
  assert_eq!(items(&tray)[0], "Status 2||off|disabled|header", "the refresh as it opens");
  tray.set_menu(&menu(7));
  tray.set_menu(&menu(8));
  assert_eq!(items(&tray)[0], "Status 2||off|disabled|header");
  tray.closing();
  assert_eq!(items(&tray)[0], "Status 8||off|disabled|header");

  // Once for each time it was open, whether it closed on a click (Linux) or not.
  assert_eq!(*closed.borrow(), 2);
  tray.closing();
  assert_eq!(*closed.borrow(), 2, "closed already");
  tray.set_menu(&menu(9));
  assert_eq!(items(&tray)[0], "Status 9||off|disabled|header", "closed: at once");

  tray.set_icon(TrayIcon::path(24.0, "M2 2H22V22Z"));
  assert!(tray.describe()[0].starts_with("icon "));

  // Windows has no title; an empty one takes it away.
  tray.set_title("4:59");
  let head = tray.describe()[0].clone();
  assert_eq!(head.ends_with(" title=4:59"), !cfg!(windows), "{head:?}");
  tray.set_title("");
  assert!(!tray.describe()[0].contains("title="));

  // Once the app takes clicks, a left one goes to it with the icon's frame, each time while no
  // window of the tray's shows; the menu stays for the right one.
  let clicks = Rc::new(RefCell::new(Vec::new()));
  let c = clicks.clone();
  tray.on_click(move |_, _, frame| c.borrow_mut().push(frame));
  let frame = Rect::new(1000.0, 0.0, 30.0, 24.0);
  tray.click(frame);
  tray.click(frame);
  assert_eq!(*clicks.borrow(), [frame, frame]);
  assert_eq!(items(&tray)[0], "Status 9||off|disabled|header");
  assert_eq!(tray.frame(), None, "nothing on screen");
}
