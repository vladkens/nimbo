// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The menu bar's commands, as SwiftUI's `.commands`: the standard menus of a Mac app (the app
//! menu, File, Edit, View, Window, Help) and the app's own ([Commands]), its menus after View, as
//! `CommandMenu`, and its items before, after or in place of a standard group
//! ([CommandGroupPlacement]), as `CommandGroup`. macOS shows them as the app's menu bar, Windows
//! and Linux as each window's ([crate::Main::set_commands]), in their own conventions: no app
//! menu, Services, Hide or Window menu; About last in Help, Settings… in File on Windows and
//! Preferences in Edit on Linux (GNOME's), Exit or Quit last in File, and no empty menu.

use crate::keys::{Command, EDIT_KEYS, Os, Shortcut, shortcut};
use crate::menu::{Item, Menu, map};
use crate::t;

/// A group of the standard menus, where the app's items go ([Commands::before],
/// [Commands::after], [Commands::replacing]), as SwiftUI's `CommandGroupPlacement`. A group with
/// no standard items stays empty until the app adds some.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CommandGroupPlacement {
  /// The app menu's About {name}.
  AppInfo,
  /// Settings… ([Commands::settings]).
  AppSettings,
  /// Services, which the system fills.
  SystemServices,
  /// Hide {name}, Hide Others, Show All.
  AppVisibility,
  /// Quit {name}.
  AppTermination,
  /// File's first group.
  NewItem,
  /// Close Window.
  SaveItem,
  ImportExport,
  PrintItem,
  /// Edit's Undo and Redo.
  UndoRedo,
  /// Cut, Copy, Paste, Select All.
  Pasteboard,
  TextEditing,
  TextFormatting,
  /// View's first group.
  Toolbar,
  /// Enter Full Screen.
  Sidebar,
  /// Window's Minimize and Zoom.
  WindowSize,
  /// Bring All to Front; the system lists the windows after it.
  WindowArrangement,
  /// Help, where the system adds its search field.
  Help,
}

use CommandGroupPlacement as P;

/// A standard menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Title {
  App,
  File,
  Edit,
  View,
  Window,
  Help,
}

impl Title {
  /// Its title in the app `name`.
  fn label(self, name: &str) -> String {
    let t = match self {
      Title::App => return name.to_owned(),
      // Translators: the menu bar's menus.
      Title::File => t!("File"),
      Title::Edit => t!("Edit"),
      Title::View => t!("View"),
      Title::Window => t!("Window"),
      Title::Help => t!("Help"),
    };

    t.to_string()
  }
}

/// The standard menus in order, each its groups, a divider between sections.
type Layout = &'static [(Title, &'static [&'static [P]])];

const EDIT: &[&[P]] = &[&[P::UndoRedo], &[P::Pasteboard], &[P::TextEditing, P::TextFormatting]];
const VIEW: &[&[P]] = &[&[P::Toolbar], &[P::Sidebar]];
const WINDOW: &[&[P]] = &[&[P::WindowSize], &[P::WindowArrangement]];
const FILE: [&[P]; 3] = [&[P::NewItem], &[P::SaveItem, P::ImportExport], &[P::PrintItem]];
/// Settings… and what an app puts by it, as Windows and GNOME apps place them; macOS's app
/// menu's groups that have none there go with it.
const SETTINGS: &[P] = &[P::AppSettings, P::SystemServices, P::AppVisibility];

const MAC: Layout = &[
  (
    Title::App,
    &[
      &[P::AppInfo],
      &[P::AppSettings],
      &[P::SystemServices],
      &[P::AppVisibility],
      &[P::AppTermination],
    ],
  ),
  (Title::File, &FILE),
  (Title::Edit, EDIT),
  (Title::View, VIEW),
  (Title::Window, WINDOW),
  (Title::Help, &[&[P::Help]]),
];

/// Windows': Settings… in File before Exit; About last in Help.
const WINDOWS: Layout = &[
  (Title::File, &[FILE[0], FILE[1], FILE[2], SETTINGS, &[P::AppTermination]]),
  (Title::Edit, EDIT),
  (Title::View, VIEW),
  (Title::Window, WINDOW),
  (Title::Help, &[&[P::Help], &[P::AppInfo]]),
];

/// GNOME's: Preferences last in Edit, Quit last in File.
const LINUX: Layout = &[
  (Title::File, &[FILE[0], FILE[1], FILE[2], &[P::AppTermination]]),
  (Title::Edit, &[EDIT[0], EDIT[1], EDIT[2], SETTINGS]),
  (Title::View, VIEW),
  (Title::Window, WINDOW),
  (Title::Help, &[&[P::Help], &[P::AppInfo]]),
];

/// Where the app's items go beside a group's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
  Before,
  After,
  Replacing,
  /// In place of the group's, the settings item running the item's action, labelled as the OS
  /// names it ([Commands::settings]).
  Settings,
}

/// The app's commands in the menu bar, as SwiftUI's `.commands { … }`: menus of its own and
/// items at the standard groups, each chosen by an action of the app's type `A`, as a [Menu]'s
/// are. Empty, the standard bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Commands<A> {
  groups: Vec<(CommandGroupPlacement, At, Vec<Item<A>>)>,
  menus: Vec<(String, Menu<A>)>,
}

impl<A> Default for Commands<A> {
  fn default() -> Self {
    Self { groups: Vec::new(), menus: Vec::new() }
  }
}

impl<A> Commands<A> {
  pub fn new() -> Self {
    Self::default()
  }

  /// A menu of the app's own, after View and the menus added before it, as SwiftUI's
  /// `CommandMenu("Track") { … }`.
  pub fn menu(mut self, name: &str, menu: Menu<A>) -> Self {
    self.menus.push((name.into(), menu));
    self
  }

  /// `items` before group `p`'s, as SwiftUI's `CommandGroup(before:)`.
  pub fn before(self, p: CommandGroupPlacement, items: Vec<Item<A>>) -> Self {
    self.group(p, At::Before, items)
  }

  /// `items` after group `p`'s, as SwiftUI's `CommandGroup(after:)`.
  pub fn after(self, p: CommandGroupPlacement, items: Vec<Item<A>>) -> Self {
    self.group(p, At::After, items)
  }

  /// `items` in place of group `p`'s, as SwiftUI's `CommandGroup(replacing:)`: none removes
  /// the group (`replacing(CommandGroupPlacement::SaveItem, vec![])`, no Close Window).
  pub fn replacing(self, p: CommandGroupPlacement, items: Vec<Item<A>>) -> Self {
    self.group(p, At::Replacing, items)
  }

  /// The settings item running `action`, as SwiftUI's `Settings` scene adds it, with ⌘, (Ctrl+,):
  /// Settings… in the app menu on macOS and in File on Windows, Preferences in Edit on Linux.
  pub fn settings(self, action: A) -> Self {
    self.group(P::AppSettings, At::Settings, vec![Item::full(action, "")])
  }

  fn group(mut self, p: CommandGroupPlacement, at: At, items: Vec<Item<A>>) -> Self {
    self.groups.push((p, at, items));
    self
  }
}

/// A standard item, on the system's own action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standard {
  About,
  Services,
  Hide,
  HideOthers,
  ShowAll,
  Quit,
  Close,
  /// Edit's items, the command their key runs.
  Edit(Command),
  FullScreen,
  Minimize,
  Zoom,
  BringAllToFront,
}

/// An item's action in the bar: the system's or the app's.
#[derive(Clone, Debug, PartialEq)]
enum Action<A> {
  Standard(Standard),
  App(A),
}

/// The bar as the platform builds it: a submenu per menu (on macOS Window and Help the last two),
/// every item's action numbered depth first ([Menu::tagged]); and the standard actions by number.
pub(crate) type Bar = (Menu<usize>, Vec<Option<Standard>>);

impl<A: Clone> Commands<A> {
  /// The bar of the app `name` on this OS, and the app's actions by number.
  pub(crate) fn bar(&self, name: &str) -> (Bar, Vec<Option<A>>) {
    self.bar_on(Os::CURRENT, name)
  }

  /// [Commands::bar] on `os`. On macOS File, Edit and View go when nothing is left in them, the
  /// system filling the others; elsewhere every menu left empty goes.
  pub(crate) fn bar_on(&self, os: Os, name: &str) -> (Bar, Vec<Option<A>>) {
    let layout = match os {
      Os::Mac => MAC,
      Os::Windows => WINDOWS,
      _ => LINUX,
    };

    let mut menus = Vec::new();
    for &(title, sections) in layout {
      let mut items = Vec::new();
      for section in sections {
        let part: Vec<_> = section.iter().flat_map(|&p| self.items(p, os, name)).collect();
        if !part.is_empty() && !items.is_empty() {
          items.push(Item::Divider);
        }

        items.extend(part);
      }

      let kept = os == Os::Mac && matches!(title, Title::App | Title::Window | Title::Help);
      if !items.is_empty() || kept {
        menus.push(Item::submenu(&title.label(name), Menu::new(items)));
      }

      if title == Title::View {
        let app = |m: &Menu<A>| Menu::new(map(&m.items, &mut |a: &A| Action::App(a.clone())));
        menus.extend(self.menus.iter().map(|(name, m)| Item::submenu(name, app(m))));
      }
    }

    let (menu, actions) = Menu::new(menus).tagged();
    let standard =
      actions.iter().map(|a| if let Action::Standard(s) = a { Some(*s) } else { None });
    let standard = standard.collect();
    let app = actions.into_iter().map(|a| if let Action::App(a) = a { Some(a) } else { None });
    ((menu, standard), app.collect())
  }

  /// Group `p`'s items on `os`: the standard ones or the app's last replacement, with the app's
  /// before and after them in the order given.
  fn items(&self, p: CommandGroupPlacement, os: Os, name: &str) -> Vec<Item<Action<A>>> {
    let (mut before, mut base, mut after) = (Vec::new(), standard(p, os, name), Vec::new());
    for (_, at, theirs) in self.groups.iter().filter(|g| g.0 == p) {
      let theirs = map(theirs, &mut |a: &A| Action::App(a.clone()));
      match at {
        At::Before => before.extend(theirs),
        At::After => after.extend(theirs),
        At::Replacing => base = theirs,
        At::Settings => {
          base = theirs.iter().filter_map(|it| Some(settings(os, it.action()?))).collect()
        }
      }
    }

    [before, base, after].concat()
  }
}

/// The settings item on `os` running `action`: macOS's and Windows' Settings…, GNOME's
/// Preferences.
fn settings<A: Clone>(os: Os, action: &A) -> Item<A> {
  let label = match os {
    Os::Linux => t!("Preferences"),
    _ => t!("Settings…"),
  };

  Item::full(action.clone(), &label).key(Shortcut::char(',').cmd())
}

/// Group `p`'s standard items on `os`, in the app `name`.
fn standard<A>(p: CommandGroupPlacement, os: Os, name: &str) -> Vec<Item<Action<A>>> {
  use Command as C;
  use Standard as S;
  let item = |s, label: &str, key: Option<Shortcut>| {
    let it = Item::full(Action::Standard(s), label);
    if let Some(k) = key { it.key(k) } else { it }
  };
  let cmd = |c| Some(Shortcut::char(c).cmd());
  let edit = |c, label: &str| item(S::Edit(c), label, shortcut(EDIT_KEYS, c));

  let mac = os == Os::Mac;
  match p {
    P::AppInfo => vec![item(S::About, &t!("About {name}", name), None)],
    P::SystemServices if mac => vec![item(S::Services, &t!("Services"), None)],
    P::AppVisibility if mac => vec![
      item(S::Hide, &t!("Hide {name}", name), cmd('h')),
      item(S::HideOthers, &t!("Hide Others"), Some(Shortcut::char('h').cmd().option())),
      item(S::ShowAll, &t!("Show All"), None),
    ],
    P::AppTermination => match os {
      Os::Mac => vec![item(S::Quit, &t!("Quit {name}", name), cmd('q'))],
      // Translators: File's last item on Windows, which ends the app.
      Os::Windows => vec![item(S::Quit, &t!("Exit"), None)],
      // Translators: File's last item on Linux, which ends the app, as GNOME apps name it.
      _ => vec![item(S::Quit, &t!("Quit"), cmd('q'))],
    },
    P::SaveItem => vec![item(S::Close, &t!("Close Window"), cmd('w'))],
    P::UndoRedo => vec![edit(C::Undo, &t!("Undo")), edit(C::Redo, &t!("Redo"))],
    P::Pasteboard => vec![
      edit(C::Cut, &t!("Cut")),
      edit(C::Copy, &t!("Copy")),
      edit(C::Paste, &t!("Paste")),
      edit(C::SelectAll, &t!("Select All")),
    ],
    P::Sidebar if mac => {
      let key = Shortcut::char('f').cmd().ctrl();
      vec![item(S::FullScreen, &t!("Enter Full Screen"), Some(key))]
    }
    P::WindowSize if mac => {
      vec![item(S::Minimize, &t!("Minimize"), cmd('m')), item(S::Zoom, &t!("Zoom"), None)]
    }
    P::WindowArrangement if mac => {
      vec![item(S::BringAllToFront, &t!("Bring All to Front"), None)]
    }
    _ => Vec::new(),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::locale::{self, Locale};

  /// Each menu as `Title: item, item, -, item`, a key after its item as `+⌘Q` (on macOS as the
  /// host shows it, elsewhere as `os` names it: `+Ctrl+Q`).
  fn describe((bar, _): &Bar, os: Os) -> Vec<String> {
    let key = |k: Shortcut| if os == Os::Mac { k.label() } else { k.on(os).names() };
    let item = |it: &Item<usize>| match (it, it.shortcut()) {
      (Item::Divider, _) => "-".to_owned(),
      (_, Some(k)) => format!("{}+{}", it.label(), key(k)),
      _ => it.label().to_owned(),
    };
    let menu = |it: &Item<usize>| {
      let Item::Submenu { menu, .. } = it else { panic!("{it:?}") };
      let items: Vec<_> = menu.items.iter().map(item).collect();
      format!("{}: {}", it.label(), items.join(", "))
    };
    bar.items.iter().map(menu).collect()
  }

  #[derive(Clone, Debug, PartialEq)]
  enum Act {
    New,
    Settings,
    Play,
    Updates,
  }

  /// The standard bar: the app menu, File, Edit, View, Window and Help, on the system's actions.
  #[test]
  fn the_standard_bar() {
    locale::set_thread(Locale::Tag("en"), &[]);
    let (bar, app) = Commands::<Act>::new().bar_on(Os::Mac, "Wavo");
    let cmd = |k: &str| Shortcut::parse(k).unwrap().label();
    let want = [
      format!(
        "Wavo: About Wavo, -, Services, -, Hide Wavo+{}, Hide Others+{}, Show All, -, Quit Wavo+{}",
        cmd("cmd+h"),
        cmd("option+cmd+h"),
        cmd("cmd+q")
      ),
      format!("File: Close Window+{}", cmd("cmd+w")),
      format!(
        "Edit: Undo+{}, Redo+{}, -, Cut+{}, Copy+{}, Paste+{}, Select All+{}",
        cmd("cmd+z"),
        cmd("shift+cmd+z"),
        cmd("cmd+x"),
        cmd("cmd+c"),
        cmd("cmd+v"),
        cmd("cmd+a")
      ),
      format!("View: Enter Full Screen+{}", cmd("ctrl+cmd+f")),
      format!("Window: Minimize+{}, Zoom, -, Bring All to Front", cmd("cmd+m")),
      "Help: ".to_owned(),
    ];
    assert_eq!(describe(&bar, Os::Mac), want);
    assert!(app.iter().all(Option::is_none));
    let copy = bar.1.iter().position(|s| *s == Some(Standard::Edit(Command::Copy)));
    assert_eq!(copy, Some(10), "numbered depth first");
  }

  /// The app's items go before, after or in place of a group's, its menus after View; a menu
  /// left empty goes, and the window and help menus move with it.
  #[test]
  fn the_apps_commands_in_place() {
    locale::set_thread(Locale::Tag("en"), &[]);
    let (bar, app) = commands().bar_on(Os::Mac, "Wavo");
    let menus = describe(&bar, Os::Mac);
    let settings = Shortcut::parse("cmd+comma").unwrap().label();
    assert!(menus[0].starts_with(&format!(
      "Wavo: About Wavo, -, Settings…+{settings}, Check for Updates…, -, Services"
    )));

    assert_eq!(menus[1], "File: -, New Recording");
    let play = Shortcut::parse("cmd+p").unwrap().label();
    assert_eq!(menus[3], format!("Track: Play+{play}"), "no View: empty");
    assert_eq!(menus[4..].iter().map(|m| &m[..4]).collect::<Vec<_>>(), ["Wind", "Help"]);
    let acts: Vec<_> = app.into_iter().flatten().collect();
    assert_eq!(acts, [Act::Settings, Act::Updates, Act::New, Act::Play]);
    assert_eq!(bar.1.len(), bar.1.iter().filter(|s| s.is_some()).count() + 4);
  }

  /// [the_apps_commands_in_place]'s commands: Settings…, an item after it, New Recording, no
  /// Close Window or Full Screen, a Track menu.
  fn commands() -> Commands<Act> {
    let play = Menu::new(vec![Item::button(Act::Play, "Play").key(Shortcut::char('p').cmd())]);
    Commands::new()
      .after(P::AppSettings, vec![Item::button(Act::Updates, "Check for Updates…")])
      .settings(Act::Settings)
      .replacing(P::NewItem, vec![Item::button(Act::New, "New Recording")])
      .before(P::NewItem, vec![Item::Divider])
      .replacing(P::SaveItem, vec![])
      .replacing(P::Sidebar, vec![])
      .menu("Track", play)
  }

  /// Windows' and GNOME's bars: no app menu, Services, Hide, View or Window; About last in Help,
  /// Exit or Quit last in File, and Settings… in File (Windows) or Preferences in Edit (Linux).
  #[test]
  fn the_standard_bar_on_windows_and_linux() {
    locale::set_thread(Locale::Tag("en"), &[]);
    let edit = "Edit: Undo+Ctrl+Z, Redo+Ctrl+Shift+Z, -, Cut+Ctrl+X, Copy+Ctrl+C, Paste+Ctrl+V, \
                Select All+Ctrl+A";
    let (windows, _) = Commands::<Act>::new().bar_on(Os::Windows, "Wavo");
    let want = ["File: Close Window+Ctrl+W, -, Exit", edit, "Help: About Wavo"];
    assert_eq!(describe(&windows, Os::Windows), want);

    let (linux, _) = Commands::<Act>::new().bar_on(Os::Linux, "Wavo");
    let want = ["File: Close Window+Ctrl+W, -, Quit+Ctrl+Q", edit, "Help: About Wavo"];
    assert_eq!(describe(&linux, Os::Linux), want);
    let s = |s: Standard| linux.1.iter().position(|x| *x == Some(s));
    assert_eq!(
      (s(Standard::Close), s(Standard::Quit), s(Standard::About)),
      (Some(0), Some(1), Some(8))
    );
  }

  /// The app's commands on Windows and Linux: Settings… and the item after it in File before
  /// Exit, or in Edit as Preferences; its menus after Edit, View being empty.
  #[test]
  fn the_apps_commands_on_windows_and_linux() {
    locale::set_thread(Locale::Tag("en"), &[]);
    let (windows, app) = commands().bar_on(Os::Windows, "Wavo");
    let menus = describe(&windows, Os::Windows);
    assert_eq!(
      menus[0],
      "File: -, New Recording, -, Settings…+Ctrl+,, Check for Updates…, -, Exit"
    );
    assert!(menus[1].starts_with("Edit: Undo"));
    assert_eq!(menus[2..], ["Track: Play+Ctrl+P", "Help: About Wavo"]);
    let acts: Vec<_> = app.into_iter().flatten().collect();
    assert_eq!(acts, [Act::New, Act::Settings, Act::Updates, Act::Play]);

    let (linux, _) = commands().bar_on(Os::Linux, "Wavo");
    let menus = describe(&linux, Os::Linux);
    assert_eq!(menus[0], "File: -, New Recording, -, Quit+Ctrl+Q");
    assert!(menus[1].ends_with("Select All+Ctrl+A, -, Preferences+Ctrl+,, Check for Updates…"));
    assert_eq!(menus[2..], ["Track: Play+Ctrl+P", "Help: About Wavo"]);
  }
}
