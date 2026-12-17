// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What Windows' and Linux's menu bars share, the windows' own ([crate::Main::set_commands]): the
//! item a shortcut chooses ([chosen_by]), the menus' access keys ([access_keys], [marked]), and
//! About's credits as text ([credit_lines]).

use crate::commands::{Bar, Standard};
use crate::keys::{KeyEvent, Shortcut};
use crate::menu::Item;
use crate::{AppInfo, Credit};

/// The action number of the item in `bar` that key `k`, which nobody used, chooses (Windows and
/// Linux, as AppKit runs a menu's key equivalents): the first enabled one with that shortcut, in
/// an enabled menu. Not Edit's: a text field binds their keys itself, and the platform sends a
/// key nobody used on as its command ([crate::keys::Os::command]).
pub(crate) fn chosen_by((menu, standard): &Bar, k: &KeyEvent) -> Option<usize> {
  fn find(items: &[Item<usize>], hit: &dyn Fn(usize, Shortcut) -> bool) -> Option<usize> {
    items.iter().filter(|it| it.is_enabled()).find_map(|it| match it {
      Item::Submenu { menu, .. } => find(&menu.items, hit),
      it => it.action().copied().filter(|&n| it.shortcut().is_some_and(|s| hit(n, s))),
    })
  }

  let edit = |n: usize| matches!(standard.get(n), Some(Some(Standard::Edit(_))));
  find(&menu.items, &|n, s| s.matches(k) && !edit(n))
}

/// Where each of `titles` has its access key (Alt and the letter, F10 aside), by character
/// index: the first word's start, else letter, that no title before it has; none when all are
/// taken. Ideographs are left out: a layout for them types Latin letters with Alt.
pub(crate) fn access_keys(titles: &[&str]) -> Vec<Option<usize>> {
  let mut taken = Vec::new();
  let key = |c: char| c.to_lowercase().next().filter(|_| c.is_alphanumeric() && c < '\u{2e80}');
  let mut access = |title: &str| {
    let chars: Vec<char> = title.chars().collect();
    let start = |i: usize| i == 0 || !chars[i - 1].is_alphanumeric();
    let free = |&i: &usize| key(chars[i]).is_some_and(|c| !taken.contains(&c));
    let (starts, rest): (Vec<usize>, Vec<usize>) = (0..chars.len()).partition(|&i| start(i));
    let i = starts.into_iter().chain(rest).find(free)?;
    taken.extend(key(chars[i]));
    Some(i)
  };
  titles.iter().map(|t| access(t)).collect()
}

/// `label` as a menu's title with its access key: `mark` (Windows' `&`, GTK's `_`) before the
/// character at `at`, a `mark` of its own doubled.
pub(crate) fn marked(label: &str, at: Option<usize>, mark: char) -> String {
  let mut out = String::with_capacity(label.len() + 2);
  for (i, c) in label.chars().enumerate() {
    if Some(i) == at {
      out.push(mark);
    }

    if c == mark {
      out.push(mark);
    }

    out.push(c);
  }

  out
}

/// About's credits ([AppInfo::credits]) as plain text, translated now, one a line (`serde —
/// Settings files`): GTK's about dialog has them as its comments, Windows' message box under the
/// name and the version.
pub(crate) fn credit_lines(info: &AppInfo) -> String {
  let line = |c: &Credit| format!("{} — {}", c.name, c.what);
  info.get_credits().iter().map(line).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::commands::{CommandGroupPlacement, Commands};
  use crate::keys::{Code, Key, Modifiers, Os};
  use crate::menu::Menu;

  /// A key nobody used chooses the enabled item it is the shortcut of, in an enabled menu; not
  /// Edit's, which go to the field as commands.
  #[test]
  fn a_shortcut_chooses_its_item() {
    let key = |c: char, mods: Modifiers| KeyEvent {
      key: Key::Char(c),
      text: None,
      code: Code::Unidentified,
      mods,
      repeat: false,
    };
    let p = Shortcut::char('p').cmd();
    let track = Menu::new(vec![Item::button("play", "Play").key(p)]);
    let off = Item::button("new", "New").key(Shortcut::char('n').cmd()).enabled(false);
    let commands =
      Commands::new().replacing(CommandGroupPlacement::NewItem, vec![off]).menu("Track", track);
    let (mut bar, app) = commands.bar_on(Os::Windows, "Wavo");

    let play = chosen_by(&bar, &key('p', p.mods)).and_then(|n| app[n]);
    assert_eq!(play, Some("play"));
    assert_eq!(chosen_by(&bar, &key('p', Modifiers::empty())), None);
    assert_eq!(chosen_by(&bar, &key('n', p.mods)), None, "a disabled item's");
    assert_eq!(chosen_by(&bar, &key('c', p.mods)), None, "Edit's Copy is the field's");
    let quit = chosen_by(&Commands::<()>::new().bar_on(Os::Linux, "Wavo").0, &key('q', p.mods));
    assert_eq!(quit, Some(1), "Linux's Quit");

    let at = bar.0.items.iter().position(|m| m.label() == "Track").unwrap_or_default();
    bar.0.items[at] = bar.0.items[at].clone().enabled(false);
    assert_eq!(chosen_by(&bar, &key('p', p.mods)), None, "a disabled menu's");
  }

  /// Each title's access key is a word's first letter no title before it took, else another
  /// letter; marked with the OS's character, which doubles where the title has one.
  #[test]
  fn titles_get_access_keys() {
    let en = ["File", "Edit", "View", "Track", "Help"];
    assert_eq!(access_keys(&en), [Some(0); 5]);
    let de = ["Datei", "Bearbeiten", "Darstellung", "Hilfe"];
    assert_eq!(access_keys(&de), [Some(0), Some(0), Some(1), Some(0)]);
    assert_eq!(access_keys(&["Fix", "Find & Replace", "Fi"]), [Some(0), Some(7), Some(1)]);
    let other = ["Файл", "Правка", "ファイル", "A", "a"];
    assert_eq!(access_keys(&other), [Some(0), Some(0), None, Some(0), None]);
    assert_eq!(marked("Find & Replace", Some(7), '&'), "Find && &Replace");
    assert_eq!(marked("Save_as", Some(0), '_'), "_Save__as");
    assert_eq!(marked("ファイル", None, '&'), "ファイル");
  }

  /// About's credits as text: a name and what it gives a line, in the app's order; none without
  /// them.
  #[test]
  fn credits_read_as_lines() {
    use crate::Localized;
    const CREDITS: [Credit; 2] = [
      Credit::new(Localized::new("serde"), Localized::new("Settings files"), "https://serde.rs"),
      Credit::new(Localized::new("The icons"), Localized::new("By their designers"), "https://a.b"),
    ];
    let app = AppInfo::new("com.example.app", "App");
    assert_eq!(credit_lines(&app), "");
    let lines = credit_lines(&app.credits(&CREDITS));
    assert_eq!(lines, "serde — Settings files\nThe icons — By their designers");
  }
}
