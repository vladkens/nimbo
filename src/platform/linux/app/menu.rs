// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A [Menu] as `com.canonical.dbusmenu` serves it: its items numbered depth first (the root 0,
//! then each item, separators and submenus too, in the order they show), each item's
//! properties, and the layout tree `GetLayout` returns, as plain data ([V]). An item's icon goes
//! as `icon-data`, a PNG in one colour: GNOME's AppIndicator shows an `icon-name` it can't find
//! yet as a placeholder (the tray's icon goes as pixels there too).

use super::super::dbus::V;
use super::super::keys::keysym;
use crate::keys::Shortcut;
use crate::platform::icon_alpha;
use crate::{Icon, Item, Menu, Modifiers, png};

/// An item's icon in pixels a side: 16 points at 2x, which a panel scales to its size.
pub const ICON: usize = 32;

/// An item of the menu by its number: the root (`item` none) or an item, and its children's
/// numbers.
pub struct Node<'a> {
  pub item: Option<&'a Item<usize>>,
  pub children: Vec<usize>,
}

/// The menu's items by number, the root first.
pub fn nodes(menu: &Menu<usize>) -> Vec<Node<'_>> {
  fn add<'a>(items: &'a [Item<usize>], out: &mut Vec<Node<'a>>) -> Vec<usize> {
    let mut ids = Vec::new();
    for it in items {
      let id = out.len();
      out.push(Node { item: Some(it), children: Vec::new() });
      ids.push(id);
      if let Item::Submenu { menu, .. } = it {
        out[id].children = add(&menu.items, out);
      }
    }

    ids
  }

  let mut out = vec![Node { item: None, children: Vec::new() }];
  out[0].children = add(&menu.items, &mut out);
  out
}

/// The number of the item at `path` (indices into the menu, then its submenus).
pub fn at(nodes: &[Node], path: &[usize]) -> Option<usize> {
  path.iter().try_fold(0, |id, &i| nodes.get(id)?.children.get(i).copied())
}

/// Item `id`'s dbusmenu properties: `label` (its `_` doubled, a single one being a mnemonic),
/// `enabled`, `type` for a separator, `toggle-type` and `toggle-state` when checkable,
/// `children-display` for a submenu, `shortcut`, `icon-data` in `tint`.
pub fn props(node: &Node, tint: [u8; 3]) -> V {
  let Some(it) = node.item else { return V::dict(vec![("children-display", V::s("submenu"))]) };
  if let Item::Divider = it {
    return V::dict(vec![("type", V::s("separator"))]);
  }

  let mut p =
    vec![("label", V::S(it.label().replace('_', "__"))), ("enabled", V::B(it.is_enabled()))];
  if let Item::Toggle { is_on, .. } = it {
    p.extend([("toggle-type", V::s("checkmark")), ("toggle-state", V::I(*is_on as i32))]);
  }

  if !node.children.is_empty() {
    p.push(("children-display", V::s("submenu")));
  }

  if let Some(keys) = it.shortcut().and_then(shortcut) {
    p.push(("shortcut", V::Array("as", vec![V::Array("s", keys.into_iter().map(V::S).collect())])));
  }

  if let Some(icon) = it.image() {
    p.push(("icon-data", V::Bytes(icon_png(icon, tint))));
  }

  V::dict(p)
}

/// `icon`'s PNG, [ICON] pixels square in `tint`.
fn icon_png(icon: Icon, tint: [u8; 3]) -> Vec<u8> {
  let (side, alpha) = icon_alpha(icon, 16.0, ICON as f32 / 16.0);
  let rgba: Vec<u8> = alpha.iter().flat_map(|&a| [tint[0], tint[1], tint[2], a]).collect();
  png::encode_rgba(side, side, &rgba)
}

/// An item's shortcut as dbusmenu writes one: the modifiers (`Control`, `Alt`, `Shift`,
/// `Super`), then the key's keysym name.
fn shortcut(s: Shortcut) -> Option<Vec<String>> {
  let mods = [
    (Modifiers::CONTROL, "Control"),
    (Modifiers::ALT, "Alt"),
    (Modifiers::SHIFT, "Shift"),
    (Modifiers::META, "Super"),
  ];
  let mut out: Vec<String> =
    mods.iter().filter(|m| s.mods.contains(m.0)).map(|m| m.1.into()).collect();
  out.push(keysym(s.key)?);
  Some(out)
}

/// The layout of item `id` and its children `depth` levels down (all for -1): `(ia{sv}av)`, the
/// items' numbers past the root's `base` higher, their icons in `tint`.
pub fn layout(nodes: &[Node], id: usize, depth: i32, base: i32, tint: [u8; 3]) -> V {
  let node = &nodes[id];
  let kid = |&c: &usize| V::Var(Box::new(layout(nodes, c, depth - 1, base, tint)));
  let kids = match depth {
    0 => Vec::new(),
    _ => node.children.iter().map(kid).collect(),
  };

  let id = if id == 0 { 0 } else { base + id as i32 };
  V::Tuple(vec![V::I(id), props(node, tint), V::Array("v", kids)])
}

/// The menu as the tray's `describe` shows it: `label|key|on or off|enabled or disabled`, then
/// `|header` for a header (served as a disabled item) and `|icon <w>x<h>` for an icon, `-` a
/// separator, a submenu's items indented.
pub fn describe(nodes: &[Node], id: usize, depth: usize, out: &mut Vec<String>) {
  for &c in &nodes[id].children {
    let Some(it) = nodes[c].item else { continue };
    let pad = "  ".repeat(depth);
    if let Item::Divider = it {
      out.push(format!("{pad}-"));
      continue;
    }

    let on = if it.is_on() { "on" } else { "off" };
    let enabled = if it.is_enabled() { "enabled" } else { "disabled" };
    let head = if let Item::Section(_) = it { "|header" } else { "" };
    let icon = if it.image().is_some() { format!("|icon {ICON}x{ICON}") } else { String::new() };
    out.push(format!("{pad}{}|{}|{on}|{enabled}{head}{icon}", it.label(), it.key_label()));
    describe(nodes, c, depth + 1, out);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn menu() -> Menu<usize> {
    let sub = Menu::new(vec![Item::toggle(0, "A_1", true), Item::toggle(1, "B", false)]);
    Menu::new(vec![
      Item::section("Head"),
      Item::Divider,
      Item::submenu("Sub", sub),
      Item::button(2, "Quit").key(Shortcut::char('q').cmd()),
    ])
  }

  #[test]
  fn items_are_numbered_depth_first() {
    let m = menu();
    let n = nodes(&m);
    assert_eq!(n.len(), 7);
    assert_eq!(n[0].children, [1, 2, 3, 6]);
    assert_eq!(n[3].children, [4, 5]);
    assert_eq!((at(&n, &[2, 1]), at(&n, &[3]), at(&n, &[9])), (Some(5), Some(6), None));
  }

  #[test]
  fn a_header_is_disabled_and_has_no_items() {
    let m = Menu::new(vec![Item::section("Head").enabled(true)]);
    let n = nodes(&m);
    assert_eq!((n.len(), n[1].children.len()), (2, 0));
    let entry = |k: &str, v: V| V::Entry(Box::new(V::s(k)), Box::new(V::Var(Box::new(v))));
    let V::Array(_, head) = props(&n[1], [0; 3]) else { panic!() };
    assert!(head.contains(&entry("enabled", V::B(false))));
  }

  #[test]
  fn properties_and_layout() {
    let m = menu();
    let n = nodes(&m);
    let entry = |k: &str, v: V| V::Entry(Box::new(V::s(k)), Box::new(V::Var(Box::new(v))));
    let V::Array(_, sep) = props(&n[2], [0; 3]) else { panic!() };
    assert_eq!(sep, [entry("type", V::s("separator"))]);
    let V::Array(_, a) = props(&n[4], [0; 3]) else { panic!() };
    assert!(a.contains(&entry("label", V::s("A__1"))));
    assert!(a.contains(&entry("toggle-state", V::I(1))));

    // Checkable but off: the box shows empty, and turns on in place when it changes.
    let V::Array(_, b) = props(&n[5], [0; 3]) else { panic!() };
    assert!(b.contains(&entry("toggle-type", V::s("checkmark"))));
    assert!(b.contains(&entry("toggle-state", V::I(0))));
    let V::Array(_, head) = props(&n[1], [0; 3]) else { panic!() };
    assert!(!head.iter().any(|e| matches!(e, V::Entry(k, _) if **k == V::s("toggle-type"))));

    let V::Array(_, quit) = props(&n[6], [0; 3]) else { panic!() };
    let keys = V::Array("as", vec![V::Array("s", vec![V::s("Control"), V::s("q")])]);
    assert!(quit.contains(&entry("shortcut", keys)));

    assert_eq!(layout(&n, 0, -1, 0, [0; 3]).ty(), "(ia{sv}av)");
    let V::Tuple(root) = layout(&n, 0, 1, 100, [0; 3]) else { panic!() };
    assert_eq!(root[0], V::I(0), "the root keeps 0");
    let V::Array(_, kids) = &root[2] else { panic!() };
    let V::Var(sub) = &kids[2] else { panic!() };
    assert!(matches!(&**sub, V::Tuple(t) if t[0] == V::I(103)), "numbered past the base");
    assert!(matches!(&**sub, V::Tuple(t) if t[2] == V::Array("v", vec![])), "one level only");
  }

  /// An item's icon goes as a PNG in the tint, a 16 point square at 2x; one without has none.
  #[test]
  fn icons_go_as_pngs_in_the_tint() {
    let m = Menu::new(vec![Item::button(0, "Copy").icon(Icon::COPY), Item::button(1, "Paste")]);
    let n = nodes(&m);
    let icon = |v: V| match v {
      V::Array(_, entries) => entries.into_iter().find_map(|e| match e {
        V::Entry(k, v) if *k == V::s("icon-data") => Some(*v),
        _ => None,
      }),
      _ => None,
    };

    let Some(V::Var(png)) = icon(props(&n[1], [255, 0, 0])) else { panic!() };
    let V::Bytes(png) = *png else { panic!() };
    let (w, h, rgba) = png::decode(&png);
    assert_eq!((w, h), (ICON, ICON));
    let ink: Vec<_> = rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).collect();
    assert!(ink.len() > 40 && ink.iter().all(|p| p[..3] == [255, 0, 0]), "{}", ink.len());
    assert_eq!(icon(props(&n[2], [0; 3])), None);

    let mut out = Vec::new();
    describe(&n, 0, 0, &mut out);
    assert_eq!(out, ["Copy||off|enabled|icon 32x32", "Paste||off|enabled"]);
  }

  #[test]
  fn describes_like_the_other_platforms() {
    let m = menu();
    let mut out = Vec::new();
    describe(&nodes(&m), 0, 0, &mut out);
    let want = [
      "Head||off|disabled|header",
      "-",
      "Sub||off|enabled",
      "  A_1||on|enabled",
      "  B||off|enabled",
      "Quit|Ctrl+Q|off|enabled",
    ];
    assert_eq!(out, want);
  }
}
