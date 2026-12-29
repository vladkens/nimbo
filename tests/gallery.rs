// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Harness tests for `examples/gallery.rs`: every block's page builds and its widgets work and
//! draw in light and dark, a screen reader reads each by its role, and `docs/api.md` with its
//! pictures is the gallery's. Each test is named by what it checks.

#[path = "../examples/gallery.rs"]
#[expect(dead_code, reason = "its main and what this file doesn't use")]
// The example sets the Windows subsystem, an attribute of its own crate, not of this module.
#[cfg_attr(windows, expect(unused_attributes, reason = "its windows_subsystem"))]
mod gallery;

mod common;

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use common::{diff, mid, px, reads};
use gallery::canvas::{BAR_W, RUN, WORK};
use gallery::code::Kind;
use gallery::*;
use nimbo::a11y::{Action, Role};
use nimbo::defaults::{AppStorage, UserDefaults};
use nimbo::harness::Image;
use nimbo::open::Opened;
use nimbo::system::Change;
use nimbo::{
  AlertAnswer, Anchor, Appearance, ButtonRole, ColorScheme, Event, FileDialogKind, Harness, Icon,
  Id, Locale, Modifiers, NamedKey, Os, Point, Rect, Size, Theme, Transfer, alpha,
  character_palette, keychain, mix, os, paths,
};

type H = Harness<Gallery>;

fn gallery(page: usize, only: bool) -> H {
  Harness::new(Gallery::on(page, only), Size::new(WIDTH + 200.0, 600.0), 1.0)
}

fn page(name: &str) -> usize {
  BLOCKS.iter().position(|b| b.name == name).unwrap_or_else(|| panic!("no {name}"))
}

/// The first node assistive technology reads as `role` named `name`, in the enabled line: its
/// id and rect.
fn node(h: &H, role: Role, name: &str) -> (Id, Rect) {
  let n = h.find(role, name).unwrap_or_else(|| panic!("no {role:?} {name:?} in\n{}", h.a11y()));
  (n.id, n.rect)
}

fn find(h: &H, role: Role, name: &str) -> Id {
  node(h, role, name).0
}

/// The gallery on the page of block `name` in `look`.
fn on(name: &str, look: Appearance) -> H {
  let mut h = gallery(page(name), false);
  h.event(Event::Appearance(look));
  h.frame();
  h
}

const LOOKS: [(Appearance, Theme); 2] =
  [(Appearance::LIGHT, Theme::PLATES_LIGHT), (Appearance::DARK, Theme::PLATES_DARK)];

#[test]
fn every_block_has_a_page_named_by_it() {
  for (i, b) in BLOCKS.iter().enumerate() {
    let h = gallery(i, false);
    let title = format!("static text {:?}", b.name);
    assert!(h.a11y().lines().any(|l| l.trim() == title), "{}: {}", b.name, h.a11y());
    assert!(GROUPS.contains(&b.group), "{}", b.name);
  }
}

/// A row in view turns the page: the Text group's first, as the groups before grow.
#[test]
fn the_sidebar_turns_the_pages() {
  let mut h = gallery(0, false);
  let text = page("Text");
  h.click_id(Id::of(SIDEBAR).key(("row", text as u64)));
  h.frame();
  assert_eq!(h.app().page, text);
  let read = h.a11y();
  assert!(
    read.contains("static text \"Title\"") && read.contains("static text \"Secondary\""),
    "{read}"
  );
}

/// A press held on the header above the selected row ("Text" over "Text") keeps the row filled,
/// frame after frame.
#[test]
fn the_sidebar_keeps_its_selection_under_a_header_press() {
  let mut h = gallery(0, false);
  let row = h.rect(Id::of(SIDEBAR).key(("row", page("Text") as u64))).unwrap();
  let (x, y) = mid(row);
  h.click(x, y);
  h.wait(Duration::from_millis(100));
  let filled = h.render().pixel(5.0, y);
  h.move_to(x, row.y - 8.0);
  h.wait(Duration::from_millis(100));
  h.press(x, row.y - 8.0);
  for _ in 0..6 {
    h.wait(Duration::from_millis(8));
    assert_eq!(h.render().pixel(5.0, y), filled, "{:?}", h.app().sel.selected());
  }

  h.release(x, row.y - 8.0);
  h.frame();
  assert_eq!(h.app().page, page("Text"));
}

/// The switch reads on in its enabled line, disabled in its disabled one; a small one is
/// narrower, a large one wider; a small button is lower than the regular one, a large one higher.
#[test]
fn variants_are_disabled_and_sized() {
  let h = gallery(page("Switch"), false);
  let tree = h.a11y();
  let switches: Vec<&str> =
    tree.lines().map(str::trim).filter(|l| l.starts_with("switch")).collect();
  assert_eq!(switches.len(), 4, "enabled, disabled, small, large: {tree}");
  assert!(!switches[0].contains("disabled") && switches[1].contains("disabled"), "{switches:?}");
  let widths: Vec<f32> = h.find_all(Role::Switch).iter().map(|n| n.rect.w).collect();
  assert!(widths[2] < widths[0] && widths[3] > widths[0], "small, large: {widths:?}");
  let h = gallery(page("Button"), false);
  let buttons = h.find_all(Role::Button);
  let hs: Vec<f32> = buttons.iter().filter(|n| n.name == "Bordered").map(|n| n.rect.h).collect();
  assert!(hs.len() == 4 && hs[2] < hs[0] && hs[3] > hs[0], "small, large: {hs:?}");
}

/// Alone, a block's window is as wide as a page and as high as its variants, whatever it was.
#[test]
fn a_block_alone_is_as_high_as_its_variants() {
  for name in ["Button", "List sections", "Text"] {
    let mut h = gallery(page(name), true);
    h.frame();
    let (size, block) = (h.size(), h.rect(Id::of(BLOCK)).unwrap());
    assert_eq!((size.w, size.h), (WIDTH, block.h.ceil()), "{name}");
  }
}

/// The photo block shows the sunset the OS decoded, stretched to its box (blue sky at the top,
/// the dark ground at the bottom), filling a square and fitting one, kept across frames.
#[test]
fn the_photo_block_shows_the_decoded_photo() {
  let mut h = gallery(page("Photo"), true);
  assert_eq!(h.app().photo.as_ref().map(|p| (p.width(), p.height())), Some((240, 160)));
  for _ in 0..2 {
    // The photo, 120 × 80, inside the block's 20 points of padding.
    let b = h.rect(Id::of(BLOCK)).unwrap();
    let (x, y, img) = (b.x + 20.0, b.y + 20.0, h.render());
    let (sky, ground) = (img.pixel(x + 60.0, y + 2.0), img.pixel(x + 60.0, y + 78.0));
    assert!(diff(sky, [62, 72, 160, 255]) < 24, "sky {sky:?}");
    assert!(diff(ground, [22, 28, 44, 255]) < 24, "ground {ground:?}");
    // Filling a square: sky to its top; fitting it: letterboxed, no sky at its top.
    let (fill, fit) = (img.pixel(x + 170.0, y + 2.0), img.pixel(x + 260.0, y + 2.0));
    assert!(diff(fill, sky) < 24 && diff(fit, sky) > 48, "fill {fill:?}, fit {fit:?}");
    h.redraw();
    h.frame();
  }
}

/// In each appearance: a check box checked in its theme's accent, a switch that slides, the
/// slider dragged, a picker choosing by letters, a segment picked, a tooltip after a rest, a
/// recorder recording a chord and its ⊗ clearing it, the alert in its theme.
#[test]
fn every_widget_in_both_themes() {
  for (look, t) in LOOKS {
    let mut h = on("Check box", look);
    let (check, r) = node(&h, Role::CheckBox, "Wrap");
    h.click_id(check);
    h.leave();
    h.wait(Duration::from_millis(300));
    assert!(h.app().wrap);
    assert_eq!(h.render().pixel(r.x + 8.0, r.y + r.h / 2.0 - 6.0), px(t.accent()), "{look:?}");

    let mut h = on("Switch", look);
    let (switch, r) = node(&h, Role::Switch, "Live");
    let at = |h: &mut H| h.render().pixel(r.x + 6.0, r.y + r.h / 2.0);
    assert_eq!(at(&mut h), px(t.accent()), "on, in the accent");
    h.click_id(switch);
    h.leave();
    h.wait(Duration::from_millis(200));
    assert!(!h.app().live && at(&mut h) != px(t.accent()), "{look:?}");

    let mut h = on("Slider", look);
    let s = node(&h, Role::Slider, "Zoom").1;
    h.press(s.x + 2.0, s.y + s.h / 2.0);
    h.frame();
    h.move_to(s.x + s.w / 2.0, s.y + s.h / 2.0);
    h.frame();
    h.release(s.x + s.w / 2.0, s.y + s.h / 2.0);
    assert!((h.app().zoom - 100.0).abs() < 1.0, "{}", h.app().zoom);

    let mut h = on("Picker", look);
    let size = find(&h, Role::PopUpButton, "Size");
    h.click_id(size);
    h.frame();
    h.frame();
    assert!(h.rect(size.key("menu")).is_some(), "open");
    h.key('l', Modifiers::empty());
    h.key(NamedKey::Enter, Modifiers::empty());
    h.frame();
    assert_eq!(h.app().size, gallery::Size::Large);

    let mut h = on("Segmented picker", look);
    h.click_id(find(&h, Role::RadioButton, "Columns 3"));
    assert_eq!(h.app().view, 2);

    let mut h = on("Tooltip", look);
    let (save, r) = node(&h, Role::Button, "Save");
    let (x, y) = mid(r);
    h.move_to(x, y);
    h.wait(Duration::from_millis(400));
    assert!(h.rect(save.key("tip")).is_some(), "the tip after a rest");

    let mut h = on("Hotkey recorder", look);
    // The recorder: a button with no name, its shortcut its value.
    let rec = h.find(Role::Button, "").expect("a recorder");
    h.click_id(rec.id);
    h.key(NamedKey::F5, Modifiers::ALT);
    assert_eq!(h.app().hotkey.map(|k| k.to_string()).as_deref(), Some("option+f5"));
    h.frame();
    h.click_id(find(&h, Role::Button, "Clear"));
    assert_eq!(h.app().hotkey, None, "the ⊗ clears it");

    let mut h = on("Dialog", look);
    h.click_id(find(&h, Role::Button, "Delete…"));
    h.wait(Duration::from_millis(200));
    let dialog = Id::of(DIALOG);
    let card = h.rect(dialog.key("card")).expect("the dialog");
    let fill = h.render().pixel(card.x + card.w / 2.0, card.y + 8.0);
    assert_eq!(fill, px(t.dialog_fill()), "{look:?}");

    h.key(NamedKey::Escape, Modifiers::empty());
    h.frame();
    assert!(!h.app().ask && h.rect(dialog.key("card")).is_none());

    h.click_id(find(&h, Role::Button, "Delete…"));
    h.frame();
    h.click_id(dialog.key("action"));
    assert_eq!((h.app().deleted, h.app().ask), (1, false));
  }
}

/// The search field in each theme's look over its ground; cleared from its ⊗, typed again, the
/// text kept from one appearance to the other.
#[test]
fn the_search_field_in_both_themes() {
  let mut h = on("Search field", Appearance::LIGHT);
  for (look, t) in LOOKS {
    h.event(Event::Appearance(look));
    h.frame();
    let (field, r) = node(&h, Role::TextField, "Search");
    // White over the ground, as macOS's search fields: 30% in light, 12% in dark.
    let fill = alpha([1.0; 4], if look == Appearance::LIGHT { 0.3 } else { 0.12 });
    let want = px(mix(t.bg(), alpha(fill, 1.0), fill[3]));
    let got = h.render().pixel(r.x + r.w / 2.0, r.y + 4.0);
    assert!(diff(got, want) <= 1, "{look:?}: {got:?}, not {want:?}");

    if look == Appearance::LIGHT {
      h.click_id(field.key("clear"));
      h.frame();
      assert_eq!(h.app().query, "");
      assert!(h.rect(field.key("clear")).is_none());
      h.type_text("icons");
      h.frame();
    }
  }

  assert_eq!(h.app().query, "icons");
  let field = find(&h, Role::TextField, "Search");
  assert!(h.rect(field.key("clear")).is_some(), "its ⊗ back in the dark");
}

/// The emoji button shows only where the OS has a picker; clicked with the field focused it asks
/// for it and leaves the focus on the field, where the emoji picked comes at the caret. The
/// field's edit menu asks for it too, as Emoji & Symbols.
#[test]
fn the_character_palette_types_into_the_field() {
  let mut h = on("Character palette", Appearance::LIGHT);
  let button = h.find(Role::Button, "Emoji & Symbols");
  assert_eq!(button.is_some(), character_palette::available().is_ok(), "{}", h.a11y());
  let Some(button) = button.map(|n| n.id) else { return };

  let (field, r) = node(&h, Role::TextField, "Message");
  h.click(r.x + r.w - 4.0, r.y + r.h / 2.0);
  h.click_id(button);
  h.frame();
  assert!(h.character_palette(Some("😀")), "asked with the field focused");
  h.frame();
  assert_eq!((h.app().message.as_str(), h.focus_id()), ("Lunch at noon?😀", Some(field)));
  assert!(!h.character_palette(None), "asked once");

  h.right_click(r.x + 10.0, r.y + r.h / 2.0);
  assert!(h.click_menu_item("Emoji & Symbols"));
  h.frame();
  assert!(h.character_palette(Some("🎉")), "asked from the edit menu");
  h.frame();
  assert!(h.app().message.contains('🎉'), "{}", h.app().message);
}

/// The preferred color scheme block picks the app's light or dark, which a window's main thread
/// sets for the app (none here: the pick alone), and the gallery draws in the appearance that comes
/// back; its menu and panel are the OS's, asked of the platform, the menu's choice counted.
#[test]
fn the_preferred_color_scheme_block_picks_and_asks_the_os() {
  let mut h = on("Preferred color scheme", Appearance::LIGHT);
  h.set_native_menus(true);
  let ground = |h: &mut H| h.render().pixel(WIDTH + 190.0, 590.0);
  assert!(diff(ground(&mut h), px(Theme::PLATES_LIGHT.bg())) < 4);
  h.click_id(find(&h, Role::RadioButton, "Dark"));
  assert_eq!(h.app().scheme, Some(ColorScheme::Dark));
  h.event(Event::Appearance(Appearance::DARK));
  h.frame();
  assert!(diff(ground(&mut h), px(Theme::PLATES_DARK.bg())) < 4);
  h.click_id(find(&h, Role::RadioButton, "System"));
  assert_eq!(h.app().scheme, None);

  let (_, r) = node(&h, Role::Button, "Right-click me");
  h.right_click(r.x + 10.0, r.y + r.h / 2.0);
  h.frame();
  let (_, menu) = h.context_menu(Some("Copy")).expect("the OS's menu");
  assert_eq!(menu.items().len(), 1);
  h.frame();
  assert_eq!(h.app().copied, 1);

  h.click_id(find(&h, Role::Button, "Open…"));
  h.frame();
  assert!(h.file_dialog(&[]).is_some(), "the OS's panel");
}

/// The date picker, clicked on its year, takes typed digits, the arrows and the stepper, within
/// its range; its selected segment is on the accent in either look, and its width stays.
#[test]
fn the_date_picker_edits_its_segments() {
  for (look, theme) in LOOKS {
    let mut h = on("Date picker", look);
    let (id, r) = node(&h, Role::TextField, "Start");
    h.click(r.x + 12.0, r.y + r.h / 2.0);
    h.type_text("26");
    h.frame();
    let year = h.rect(id.key(("segment", 0))).unwrap();
    let on_accent = h.render().pixel(year.x + 2.0, year.y + year.h / 2.0);
    assert!(diff(on_accent, px(theme.accent())) < 4, "{on_accent:?}");

    // 26 is this century's; a step on the month, the day typed.
    h.key(NamedKey::ArrowRight, Modifiers::empty());
    h.click_id(id.key("increment"));
    h.key(NamedKey::ArrowRight, Modifiers::empty());
    h.type_text("31");
    assert_eq!(h.app().start.to_string(), "2026-12-31");
    h.key(NamedKey::ArrowLeft, Modifiers::empty());
    h.key(NamedKey::ArrowLeft, Modifiers::empty());
    h.key(NamedKey::ArrowUp, Modifiers::empty());
    h.key(NamedKey::ArrowUp, Modifiers::empty());
    h.frame();
    assert_eq!(h.app().start.to_string(), "2027-12-31", "the range ends with 2027");
    assert_eq!(h.rect(id).unwrap().w, r.w);
  }
}

/// With no field focused there is nothing to type into: the emoji button asks for nothing.
#[test]
fn the_character_palette_needs_a_focused_field() {
  let mut h = on("Character palette", Appearance::LIGHT);
  let Some(button) = h.find(Role::Button, "Emoji & Symbols") else { return };
  h.click_id(button.id);
  h.frame();
  assert!(!h.character_palette(Some("😀")));
  assert_eq!(h.app().message, "Lunch at noon?");
}

/// The send button announces "Sent" once; the level beside the slider is read as it changes.
#[test]
fn announcements_and_live_texts_reach_assistive_technology() {
  let mut h = on("Accessibility announcement", Appearance::LIGHT);
  let said = |h: &H| h.a11y().lines().filter(|l| l.starts_with("announcement ")).count();
  assert_eq!(said(&h), 0, "{}", h.a11y());
  let send = node(&h, Role::Button, "Send").1;
  h.click(mid(send).0, mid(send).1);
  h.frame();
  reads(&h.a11y(), &["announcement \"Sent\""]);
  assert_eq!(said(&h), 1, "{}", h.a11y());
  h.frame();
  assert_eq!(said(&h), 0, "{}", h.a11y());

  let h = on("Updates frequently", Appearance::LIGHT);
  reads(&h.a11y(), &["static text \"30%\" updates frequently"]);
}

/// A client's cancel of the dialog closes it as Escape does: the app hears its answer.
#[test]
fn a_client_cancels_a_dialog() {
  let mut h = on("Dialog", Appearance::LIGHT);
  h.click_id(find(&h, Role::Button, "Delete…"));
  h.frame();
  let dialog = h.find_all(Role::Dialog).first().map(|d| d.id).expect("a dialog");
  assert!(h.act(dialog, Action::Cancel));
  h.frame();
  assert!(h.find_all(Role::Dialog).is_empty() && !h.app().ask, "{}", h.a11y());
  assert_eq!(h.app().deleted, 0);
}

/// Each kind of widget is what it is to assistive technology: its role, name, value and states.
#[test]
fn every_widget_has_its_role() {
  let pages: [(&str, &[&str]); 11] = [
    ("Button", &["button \"Bordered\"", "button \"Prominent\" disabled"]),
    (
      "Help marks",
      &[
        "button \"Info\" desc \"An ⓘ explains what one line can't\"",
        "button \"Warning\" desc \"A warning tells what is wrong\"",
      ],
    ),
    ("Icon button", &["button \"Reset\""]),
    ("Check box", &["check box \"Wrap\" off", "check box \"Wrap\" off disabled"]),
    ("Switch", &["switch \"Live\" on"]),
    ("Slider", &["slider \"Zoom\" 60 in 0..200"]),
    ("Slider steps", &["slider \"Level\" 30 in 10..90", "static text \"50%\""]),
    (
      "Picker",
      &[
        "pop up button \"Size\" value \"Medium\"",
        "pop up button \"Size\" value \"Medium\" disabled",
      ],
    ),
    (
      "Segmented picker",
      &[
        "radio group active \"List 128\"",
        "radio button \"List 128\" on selected",
        "radio button \"Grid 12\" off",
      ],
    ),
    ("Progress", &["progress indicator 0.42 in 0..1"]),
    ("Link", &["link \"Learn more…\""]),
  ];
  for (name, lines) in pages {
    let h = gallery(page(name), false);
    reads(&h.a11y(), lines);
  }

  let h = gallery(page("Badge"), false);
  reads(&h.a11y(), &["static text \"New\""]);
  let h = gallery(page("Search field"), false);
  reads(&h.a11y(), &["text field \"Search\" value \"Switches\"", "button \"Clear\""]);
}

/// A segmented control goes to the next segment on Right and Down, back on Left and Up, and no
/// further than its ends: the arrows read as a list's, not a slider's.
#[test]
fn segments_step_down_and_up() {
  let mut h = gallery(page("Segmented picker"), false);
  let group = h.find_all(Role::RadioGroup).into_iter().next().expect("a radio group");
  h.set_focus(Some(group.id));
  let key = |h: &mut H, k: NamedKey| {
    h.key(k, Modifiers::empty());
    h.frame();
    h.app().view
  };
  assert_eq!(key(&mut h, NamedKey::ArrowDown), 1, "down: the next");
  assert_eq!(key(&mut h, NamedKey::ArrowRight), 2);
  assert_eq!(key(&mut h, NamedKey::ArrowDown), 2, "not past the last");
  assert_eq!(key(&mut h, NamedKey::ArrowUp), 1, "up: the one before");
  assert_eq!(key(&mut h, NamedKey::ArrowLeft), 0);
}

/// In each appearance a radio group picks by a click and by the arrows once focused, reads as
/// radio buttons in a group, draws the selected circle in the accent round a white dot, ringed
/// while focused, and goes grey disabled; the row's buttons share a line.
#[test]
fn a_radio_group_picks_by_click_and_arrows() {
  for (look, t) in LOOKS {
    let mut h = on("Radio group", look);
    let groups: Vec<Id> = h.find_all(Role::RadioGroup).iter().map(|g| g.id).collect();
    let item = |g: Id, i: usize| h.rect(g.key(("item", i))).unwrap();
    // The enabled column and row, then the disabled ones.
    let (col, row, off) = (groups[0], groups[1], groups[2]);
    assert!(item(col, 1).y > item(col, 0).y && item(row, 1).y == item(row, 0).y);
    assert!(item(row, 1).x > item(row, 0).x + item(row, 0).w);

    h.click_id(col.key(("item", 0usize)));
    assert_eq!(h.app().size, gallery::Size::Small, "{look:?}");
    h.frame();
    reads(&h.a11y(), &["radio group \"Size\" active \"Small\"", "radio button \"Large\" off"]);
    let circle = |h: &mut H, g: Id, i: usize, dx: f32| {
      let r = h.rect(g.key(("item", i))).unwrap();
      h.render().pixel(r.x + 8.0 + dx, r.y + r.h / 2.0)
    };
    assert_eq!(circle(&mut h, row, 0, -5.0), px(t.accent()), "{look:?}: the row follows");
    assert_eq!(circle(&mut h, col, 0, 0.0), px(t.on_accent()), "{look:?}: the dot");
    assert_ne!(circle(&mut h, col, 1, -5.0), px(t.accent()), "{look:?}");

    // Focused, Down and Right pick the next, Up the one before; the ring round the selected.
    let ground = circle(&mut h, col, 0, -9.5);
    h.set_focus(Some(col));
    h.key(NamedKey::ArrowDown, Modifiers::empty());
    h.key(NamedKey::ArrowRight, Modifiers::empty());
    assert_eq!(h.app().size, gallery::Size::Large, "{look:?}");
    h.key(NamedKey::ArrowUp, Modifiers::empty());
    assert_eq!(h.app().size, gallery::Size::Medium, "{look:?}");
    h.frame();
    assert_ne!(circle(&mut h, col, 1, -9.5), ground, "{look:?}: the ring");
    assert_eq!(circle(&mut h, col, 0, -9.5), ground, "{look:?}: none round the others");

    // Disabled, no accent: a grey circle, the dot in the dimmed label colour.
    let grey = |c: [u8; 4]| c[..3].iter().max().unwrap() - c[..3].iter().min().unwrap() < 12;
    let (edge, dot) = (circle(&mut h, off, 1, -5.0), circle(&mut h, off, 1, 0.0));
    assert!(grey(edge) && grey(dot) && edge != dot, "{look:?}: {edge:?} {dot:?}");
    h.click_id(off.key(("item", 2usize)));
    assert_eq!(h.app().size, gallery::Size::Medium, "{look:?}");
  }
}

/// The stepped slider's page ("Slider steps") at 2x in `look`: the enabled slider's id and rect.
fn steps(look: Appearance) -> (H, Id, Rect) {
  let size = Size::new(WIDTH + 200.0, 600.0);
  let mut h = Harness::new(Gallery::on(page("Slider steps"), false), size, 2.0);
  h.event(Event::Appearance(look));
  h.frame();
  let (id, r) = node(&h, Role::Slider, "Level");
  (h, id, r)
}

/// Where `v` of the stepped slider's 10..=90 sits along it, its track half a knob in from either
/// end.
fn level_x(r: Rect, v: f32) -> f32 {
  let inset = Theme::PLATES_LIGHT.sizes().knob()[0] / 2.0;
  r.x + inset + (r.w - 2.0 * inset) * (v - 10.0) / 80.0
}

/// A press, a drag and a click land on the nearest step, the knob drawn there.
#[test]
fn a_stepped_slider_snaps_drags_and_clicks() {
  let (mut h, _, r) = steps(Appearance::LIGHT);
  let y = r.y + r.h / 2.0;
  h.press(level_x(r, 33.0), y);
  h.frame();
  assert_eq!(h.app().level, 30.0);

  h.move_to(level_x(r, 47.0), y);
  h.frame();
  assert_eq!(h.app().level, 50.0);
  let knob = px(Theme::PLATES_LIGHT.knob());
  assert_eq!(h.render().pixel(level_x(r, 50.0), y), knob, "the knob jumped to the step");

  h.release(level_x(r, 47.0), y);
  h.frame();
  assert_eq!(h.app().level, 50.0);

  h.click(level_x(r, 74.0), y);
  assert_eq!(h.app().level, 70.0);
}

/// The arrows and assistive technology's increment and decrement move a step, to the range's
/// ends and no further; the value reads as it is.
#[test]
fn a_stepped_slider_moves_a_step() {
  let (mut h, id, _) = steps(Appearance::LIGHT);
  h.set_focus(Some(id));
  let key = |h: &mut H, k: NamedKey| {
    h.key(k, Modifiers::empty());
    h.frame();
  };

  key(&mut h, NamedKey::ArrowRight);
  assert_eq!(h.app().level, 40.0);
  key(&mut h, NamedKey::ArrowLeft);
  key(&mut h, NamedKey::ArrowLeft);
  assert_eq!(h.app().level, 20.0);

  assert!(h.act(id, Action::Decrement));
  assert!(h.act(id, Action::Decrement));
  assert_eq!(h.app().level, 10.0, "not below the start");
  assert!(h.act(id, Action::Increment));
  h.frame();
  reads(&h.a11y(), &["slider \"Level\" 20 in 10..90 focused"]);

  key(&mut h, NamedKey::ArrowUp);
  assert_eq!(h.app().level, 30.0, "up raises it, as AppKit's slider");
  key(&mut h, NamedKey::ArrowDown);
  key(&mut h, NamedKey::ArrowDown);
  assert_eq!(h.app().level, 10.0, "down lowers it");
  (0..10).for_each(|_| key(&mut h, NamedKey::ArrowRight));
  assert_eq!(h.app().level, 90.0, "not past the end");
}

/// Home and End take the slider to its ends, Page Up and Page Down two steps, by each platform's
/// keys (Ctrl-Home and Ctrl-End too on Windows and Linux), the knob drawn at the end; with no
/// step it pages by a tenth.
#[test]
fn a_slider_pages_and_goes_to_its_ends() {
  for os in [Os::Mac, Os::Windows, Os::Linux] {
    let (mut h, id, r) = steps(Appearance::LIGHT);
    h.set_os(os);
    h.set_focus(Some(id));
    let key = |h: &mut H, k: NamedKey, mods: Modifiers| {
      h.key(k, mods);
      h.frame();
      h.app().level
    };
    let none = Modifiers::empty();
    assert_eq!(key(&mut h, NamedKey::PageUp, none), 50.0, "{os:?}");
    assert_eq!(key(&mut h, NamedKey::PageDown, none), 30.0, "{os:?}");
    assert_eq!(key(&mut h, NamedKey::PageDown, none), 10.0, "{os:?}: not below the start");

    assert_eq!(key(&mut h, NamedKey::End, none), 90.0, "{os:?}");
    let knob = px(Theme::PLATES_LIGHT.knob());
    assert_eq!(h.render().pixel(level_x(r, 90.0), r.y + r.h / 2.0), knob, "{os:?}");
    assert_eq!(key(&mut h, NamedKey::PageUp, none), 90.0, "{os:?}: not past the end");
    assert_eq!(key(&mut h, NamedKey::Home, none), 10.0, "{os:?}");
    if os != Os::Mac {
      assert_eq!(key(&mut h, NamedKey::End, Modifiers::CONTROL), 90.0, "{os:?}");
      assert_eq!(key(&mut h, NamedKey::Home, Modifiers::CONTROL), 10.0, "{os:?}");
    }
  }

  let mut h = gallery(page("Slider"), false);
  h.set_focus(Some(find(&h, Role::Slider, "Zoom")));
  h.key(NamedKey::PageUp, Modifiers::empty());
  assert_eq!(h.app().zoom, 80.0, "a tenth of 0..200 over 60");
  h.key(NamedKey::End, Modifiers::empty());
  assert_eq!(h.app().zoom, 200.0);
}

/// In each appearance a dot in the tertiary colour under the track at every step but the one
/// under the knob, nothing between them; the labels under their steps, within the slider.
#[test]
fn a_stepped_slider_marks_its_steps() {
  for (look, t) in LOOKS {
    let (mut h, _, r) = steps(look);
    // A quarter point above and left of a dot's middle: inside it, off its rim.
    let y = r.y + r.h / 2.0 + t.sizes().knob()[1] / 2.0 - 1.25;
    let dot = px(t.tertiary());
    let img = h.render();
    for v in [10.0, 20.0, 40.0, 50.0, 60.0, 70.0, 80.0, 90.0] {
      let got = img.pixel(level_x(r, v) - 0.25, y);
      assert!(diff(got, dot) <= 8, "{look:?}: a dot at {v}: {got:?}, not {dot:?}");
    }

    for (x, what) in
      [(level_x(r, 55.0), "between dots"), (level_x(r, 30.0) - 0.25, "under the knob")]
    {
      let got = img.pixel(x, y);
      assert!(diff(got, dot) > 40, "{look:?}: no dot {what}: {got:?}");
    }

    let label = |name: &str| {
      let n = h.find(Role::StaticText, name);
      n.unwrap_or_else(|| panic!("no {name:?} in\n{}", h.a11y())).rect
    };
    let (first, mid50, last) = (label("10%"), label("50%"), label("90%"));
    assert!((mid(mid50).0 - level_x(r, 50.0)).abs() < 0.5, "{mid50:?} under 50 of {r:?}");
    assert!(first.x >= r.x && last.x + last.w <= r.x + r.w + 0.01, "{first:?} {last:?} in {r:?}");
    assert!(first.y >= r.y + r.h && mid50.y == first.y, "below the track: {first:?} {r:?}");
  }
}

/// A row's footer is in the row under its line, across its width: a slider there runs from the
/// plate's padding at the left to the switch's right edge, over the plate's fill with no
/// hairline above it, and takes its disabled look from the switch.
#[test]
fn a_row_footer_spans_its_row() {
  for (look, t) in LOOKS {
    let mut h = on("Row footer", look);
    let (_, slider) = node(&h, Role::Slider, "Level");
    let (switch, toggle) = node(&h, Role::Switch, "Turn off below 30%");
    let ends = (slider.x + slider.w - toggle.x - toggle.w).abs();
    assert!(ends < 0.5 && slider.y >= toggle.y + toggle.h, "{look:?}: {slider:?}, {toggle:?}");

    let (img, plate) = (h.render(), px(t.plate()));
    let on_plate = |x: f32, y: f32| diff(img.pixel(x, y), plate) <= 2;
    let y = slider.y + slider.h - 2.0;
    let pad = (1..40).find(|&d| !on_plate(slider.x - d as f32 + 0.5, y));
    assert_eq!(pad, Some(13), "{look:?}: 12 points of the plate left of {slider:?}");

    let x = slider.x + slider.w / 2.0 + 30.0;
    for y in (toggle.y + toggle.h) as i32..slider.y as i32 + 6 {
      assert!(on_plate(x, y as f32 + 0.5), "{look:?}: no plate at {x}, {y}");
    }

    let enabled =
      |h: &H| h.a11y().lines().filter(|l| l.trim() == "slider \"Level\" 30 in 10..90").count();
    assert_eq!(enabled(&h), 1, "{look:?}: on with the switch");
    h.click_id(switch);
    h.frame();
    assert_eq!(enabled(&h), 0, "{look:?}: off with the switch\n{}", h.a11y());
  }
}

/// The ⊗ of a recorder and of a search field are beside them, not inside the leaves, where a
/// screen reader wouldn't reach them.
#[test]
fn clear_marks_are_beside_their_controls() {
  for (name, first) in
    [("Hotkey recorder", "button value "), ("Search field", "text field \"Search\" value")]
  {
    let h = gallery(page(name), false);
    let dump = h.a11y();
    // The recorder's value is the platform's label of its shortcut (⌃⌥Space, Ctrl+Alt+Space).
    let lines: Vec<&str> = dump.lines().collect();
    let at =
      lines.iter().position(|l| l.trim_start().starts_with(first) && !l.contains("disabled"));
    let at = at.unwrap_or_else(|| panic!("no {first} in\n{dump}"));
    let next = lines[at + 1..].iter().find(|l| l.trim_start().starts_with("button \"Clear\""));
    let depth = |l: &str| l.len() - l.trim_start().len();
    assert_eq!(next.map(|l| depth(l)), Some(depth(lines[at])), "{name}: beside it\n{dump}");
  }
}

#[test]
fn the_dialog_asks_and_counts_its_action() {
  let mut h = gallery(page("Dialog"), false);
  let ask = find(&h, Role::Button, "Delete…");
  assert!(h.act(ask, Action::Press));
  h.frame();
  h.frame();
  assert!(h.app().ask);
  assert!(h.act(Id::of(DIALOG).key("action"), Action::Press));
  h.frame();
  assert_eq!((h.app().ask, h.app().deleted), (false, 1));
}

/// Each button asks for its panel, files of the block's types or folders, several at once, and
/// the block shows what the panel picked, a line each; a cancel shows nothing picked.
#[test]
fn the_file_importer_shows_what_its_panel_picked() {
  let mut h = gallery(page("File importer"), false);
  assert!(h.file_dialog(&[]).is_none(), "no panel before a click");
  assert!(h.act(find(&h, Role::Button, "Open Files…"), Action::Press));
  h.frame();
  let files = [PathBuf::from("/tmp/a.txt"), PathBuf::from("/tmp/b.md")];
  let asked = h.file_dialog(&files).expect("the open panel");
  assert_eq!(
    (asked.kind(), asked.get_types()),
    (FileDialogKind::Open, &["txt".into(), "md".into()][..])
  );
  assert!(asked.is_multiple());
  h.frame();
  assert_eq!(h.app().picked, files);
  reads(&h.a11y(), &["static text \"/tmp/a.txt\"", "static text \"/tmp/b.md\""]);

  assert!(h.act(find(&h, Role::Button, "Add Folders…"), Action::Press));
  h.frame();
  let asked = h.file_dialog(&[PathBuf::from("/tmp")]).expect("the folder panel");
  assert_eq!((asked.kind(), asked.is_multiple()), (FileDialogKind::Folder, true));
  h.frame();
  reads(&h.a11y(), &["static text \"/tmp\""]);

  assert!(h.act(find(&h, Role::Button, "Add Folders…"), Action::Press));
  h.frame();
  assert!(h.file_dialog(&[]).is_some(), "cancelled");
  h.frame();
  assert!(h.app().picked.is_empty());
  reads(&h.a11y(), &["static text \"Nothing picked\""]);
}

/// The activity block's switch holds an activity while on, and lets it go when turned off.
#[test]
fn the_activity_block_holds_the_display_while_on() {
  let mut h = gallery(page("Activity"), false);
  for on in [true, false] {
    let (x, y) = mid(node(&h, Role::Switch, "Keep the display on").1);
    h.click(x, y);
    h.frame();
    assert_eq!((h.app().playing, h.app().awake.is_some()), (on, on));
  }
}

/// The app icon block picks an icon by a click and by the arrows, as a group of radio buttons.
#[test]
fn the_app_icon_block_picks_an_icon() {
  let mut h = gallery(page("App icon"), false);
  h.click_id(find(&h, Role::RadioButton, "Mint"));
  assert_eq!(h.app().app_icon, 2);
  h.set_focus(Some(find(&h, Role::RadioGroup, "App icon")));
  h.key(NamedKey::ArrowLeft, Modifiers::empty());
  assert_eq!(h.app().app_icon, 1);
}

/// The alert block asks the system's alert with its three buttons, Return's Save, Cancel Escape's,
/// and the check box; the answer chosen and the check box reach it, Escape answering Cancel. With
/// no proxy (the harness) the button for no window does nothing.
#[test]
fn the_alert_asks_the_system_and_shows_its_answer() {
  let mut h = gallery(page("Alert"), true);
  assert!(h.find(Role::StaticText, "No answer yet").is_some());
  h.click_id(find(&h, Role::Button, "Close With No Window…"));
  assert!(h.alert(None, false).is_none(), "nothing asked of a window");

  h.click_id(find(&h, Role::Button, "Close…"));
  assert!(h.app().closing);
  let asked = h.alert(Some("Don't Save"), true).expect("the alert");
  assert_eq!(asked.title(), "Save the changes to “Notes”?");
  assert_eq!(asked.get_message(), "They are lost if you don't save them.");
  let buttons: Vec<_> = asked.buttons().iter().map(|b| (b.label(), b.role())).collect();
  let (save, discard) = (("Save", ButtonRole::Confirm), ("Don't Save", ButtonRole::Destructive));
  assert_eq!(buttons, [save, discard, ("Cancel", ButtonRole::Cancel)]);
  assert_eq!(asked.get_suppression_toggle(), Some("Don't ask again"));

  let discarded = AlertAnswer { action: Some(Close::Discard), suppressed: true };
  assert_eq!((h.app().closing, h.app().closed.as_ref()), (false, Some(&discarded)));
  h.frame();
  assert!(h.find(Role::StaticText, "Not saved, don't ask again").is_some());

  h.click_id(find(&h, Role::Button, "Close…"));
  h.alert(None, false).expect("asked again");
  assert_eq!(h.app().closed.as_ref().and_then(|a| a.action), Some(Close::Keep), "Escape");
}

/// The clipboard block's Copy puts the sunset's PNG, its HTML and plain text in one write; Paste
/// takes back the image and HTML another app put, the image decoded and fitted in the well (red at
/// its top left, green at its top right).
#[test]
fn the_clipboard_block_copies_and_pastes_its_types() {
  let mut h = gallery(page("Clipboard"), true);
  let (copy, paste) = (node(&h, Role::Button, "Copy"), node(&h, Role::Button, "Paste"));
  assert!(h.act(copy.0, Action::Press));
  h.frame();
  let cb = h.clipboard();
  assert_eq!(cb.read_image().as_deref(), Some(SUNSET_PNG));
  assert_eq!(
    (cb.read_html().as_deref(), cb.read().as_deref()),
    (Some(COPIED_HTML), Some(COPIED_TEXT))
  );

  let quadrants = include_bytes!("images/quadrants.png");
  h.clipboard().write(Transfer::new().png(&quadrants[..]).html("<i>theirs</i>"));
  assert!(h.act(paste.0, Action::Press));
  h.frame();
  assert_eq!(h.app().pasted.as_ref().map(|b| (b.width(), b.height())), Some((64, 48)));
  assert_eq!(h.app().pasted_html.as_deref(), Some("<i>theirs</i>"));
  let img = h.render();
  let (x, y) = (copy.1.x, paste.1.y + paste.1.h + 8.0);
  let (red, green) = (img.pixel(x + 30.0, y + 20.0), img.pixel(x + 90.0, y + 20.0));
  assert!(diff(red, [220, 40, 40, 255]) < 24, "red {red:?}");
  assert!(diff(green, [40, 180, 60, 255]) < 24, "green {green:?}");
}

/// The `assets` branch's pictures (`api/`), when its worktree is there: `.worktrees/assets` of the
/// repo's main checkout.
fn pictures() -> Option<std::path::PathBuf> {
  let common = ["rev-parse", "--path-format=absolute", "--git-common-dir"];
  let mut git = std::process::Command::new("git");
  git.args(common).current_dir(env!("CARGO_MANIFEST_DIR"));
  let out = git.output().ok().filter(|o| o.status.success())?;
  let dir = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
  Some(dir.parent()?.join(".worktrees/assets/api")).filter(|d| d.is_dir())
}

/// Compresses the picture `png` in place as `make api-shots` does (`scripts/api-shots.py`).
fn compress(png: &std::path::Path) {
  let quant = ["--quality=80-95", "--strip", "--skip-if-larger", "--force", "--ext", ".png"];
  for (tool, args) in [("pngquant", &quant[..]), ("oxipng", &["-o", "max", "--strip", "all"][..])] {
    let run = std::process::Command::new(tool).args(args).arg(png).status();
    let run = run.unwrap_or_else(|e| panic!("{tool}: {e} (brew install pngquant oxipng)"));
    // pngquant's 98-99: the picture kept as it was, smaller so.
    assert!(run.success() || run.code() == Some(98) || run.code() == Some(99), "{tool}: {run}");
  }
}

/// `docs/api.md` is what the gallery's table makes and, with the `assets` branch's worktree there
/// on macOS, each of its pictures is what the block draws now, byte for byte, compressed the same
/// way. Checked only by `make api-shots` (`NIMBO_API_SHOTS_STRICT`): a pull request changes
/// neither, and one run of it brings both up to date.
#[test]
fn the_api_doc_is_the_gallerys() {
  if std::env::var_os("NIMBO_API_SHOTS_STRICT").is_none() {
    return;
  }

  let root = env!("CARGO_MANIFEST_DIR");
  let doc = std::fs::read_to_string(format!("{root}/docs/api.md")).unwrap();
  assert!(doc == api_md(), "docs/api.md is stale: make api-shots");

  let Some(dir) = pictures().filter(|_| cfg!(target_os = "macos")) else { return };
  let fresh = std::env::temp_dir().join(format!("nimbo-api-{}", std::process::id()));
  std::fs::create_dir_all(&fresh).unwrap();
  for (i, b) in BLOCKS.iter().enumerate() {
    let path = dir.join(format!("{}.png", b.slug()));
    let png = path.display();
    let kept = std::fs::read(&path).unwrap_or_else(|_| panic!("no {png}: make api-shots"));

    // As `gallery <slug> --shot` draws it, staged.
    let mut h = Harness::new(Gallery::on(i, true), Size::new(WIDTH, 300.0), 2.0);
    h.event(Event::Appearance(Appearance::LIGHT));
    stage(&mut h);
    let shot = fresh.join(format!("{}.png", b.slug()));
    h.shot(&shot).unwrap();
    compress(&shot);
    assert!(std::fs::read(&shot).unwrap() == kept, "{png} is stale: make api-shots");
  }

  _ = std::fs::remove_dir_all(&fresh);
}

/// The About block reads the app's version, the OS's name and version and each folder as the
/// user reads it, `None` for a folder not on disk.
#[test]
fn the_about_block_shows_the_versions_and_folders() {
  let h = gallery(page("About"), true);
  let shown = |p: Option<std::path::PathBuf>| p.map_or("None".into(), |p| paths::display(&p));
  let id = "com.example.gallery";
  let values = [
    env!("CARGO_PKG_VERSION").to_string(),
    os::pretty_name().into(),
    os::version().unwrap_or("None").into(),
    shown(paths::documents()),
    shown(paths::videos()),
    paths::display(&paths::logs_dir(id)),
    paths::display(&paths::temp_dir()),
  ];
  let lines: Vec<String> = values.iter().map(|v| format!("static text {v:?}")).collect();
  let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
  reads(&h.a11y(), &lines);
  reads(&h.a11y(), &[&format!("static text {:?}", os::name()), "static text \"Temporary\""]);
  assert!(paths::logs_dir(id).ends_with(if cfg!(target_os = "macos") { id } else { "logs" }));
}

/// The app storage block's switch and check box show one setting: a click on either sets it in
/// the app's store (in memory here, as in every test) and flips both.
#[test]
fn app_storage_binds_both_to_one_setting() {
  const WRAP: AppStorage<bool> = AppStorage::new("wrap", true);
  let mut h = gallery(page("App storage"), true);
  reads(&h.a11y(), &["switch \"Wrap lines\" on", "check box \"The same setting\" on"]);
  h.click_id(find(&h, Role::CheckBox, "The same setting"));
  h.frame();
  assert!(!UserDefaults::standard().get(&WRAP));
  reads(&h.a11y(), &["switch \"Wrap lines\" off", "check box \"The same setting\" off"]);
  h.click_id(find(&h, Role::Switch, "Wrap lines"));
  h.frame();
  assert!(UserDefaults::standard().get(&WRAP));
}

/// End in the custom list style shows its last row whole, inside the box's padding.
#[test]
fn a_custom_list_ends_on_its_last_row() {
  let mut h = gallery(page("Custom list style"), true);
  let (_, list) = node(&h, Role::List, "");
  let (x, y) = mid(node(&h, Role::Row, "Row 1").1);
  h.click(x, y);
  h.key(NamedKey::End, Modifiers::empty());
  h.wait(Duration::from_millis(400));
  let (_, last) = node(&h, Role::Row, "Row 40");
  assert!((last.y + last.h - (list.y + list.h - 4.0)).abs() < 0.5, "{last:?} in {list:?}");
}

/// The list selection block, keyed by the crew's ids: a click selects a row and its name fills
/// the field, the keys move both on.
#[test]
fn a_list_selection_fills_its_field() {
  let mut h = gallery(page("List selection"), true);
  let picked = |h: &H| (h.app().crew.selected().copied(), h.app().crew_name.clone());
  assert_eq!(picked(&h), (Some(3), "Grace".into()));
  h.click_id(find(&h, Role::Row, "Linus"));
  assert_eq!(picked(&h), (Some(11), "Linus".into()));
  h.key(NamedKey::ArrowDown, Modifiers::empty());
  assert_eq!(picked(&h), (Some(5), "Margaret".into()));
  h.frame();
  reads(&h.a11y(), &["row \"Margaret\" selected"]);
}

// MARK: Code

/// Every arm that builds a block is a block's, and each block shows the body of its arm: whole
/// code, no `{ … }` standing for some, as wide as rustfmt makes it; the page reads it.
#[test]
fn every_block_shows_its_own_code() {
  let source = include_str!("../examples/gallery.rs");
  let arms = source.lines().map(str::trim_start);
  let arms = arms.filter(|l| l.starts_with('"') && l.contains("\" => Self::variants(ui, Shown::"));
  assert_eq!(arms.count(), BLOCKS.len(), "an arm of each block, of no other");
  assert_eq!(code::of("No such block"), None);
  for b in BLOCKS {
    let code = code::of(b.name).unwrap_or_else(|| panic!("no code of {}", b.name));
    assert!(!code.is_empty() && !code.contains("{ … }"), "{}: {code}", b.name);
    assert!(code.lines().all(|l| l.chars().count() <= 88), "{}: {code}", b.name);
    assert!(!code.starts_with(' ') && !code.ends_with('\n'), "{}: {code:?}", b.name);
  }

  let grid = code::of("Grid").unwrap();
  assert!(grid.contains("ui.grid(3, Style::new().w(px(132.0)).gap(6.0), |ui| {"), "{grid}");
}

/// Each block's call is written with its code's words, and those of the variants it is shown in
/// (`ui.disabled`, `ui.control_size`): an API renamed in the block and not in its call fails here.
#[test]
fn every_call_is_in_its_codes_words() {
  let source = include_str!("../examples/gallery.rs");
  let variants = &source[source.find("fn variants(").unwrap()..];
  let variants = &variants[..variants.find("\n  }\n").unwrap()];
  let words = |s: &str| -> Vec<String> {
    let s = s.split(|c: char| !c.is_alphanumeric() && c != '_');
    s.filter(|w| w.starts_with(|c: char| c.is_alphabetic() || c == '_'))
      .map(str::to_owned)
      .collect()
  };
  for b in BLOCKS {
    let code = code::of(b.name).unwrap();
    let known: HashSet<String> = words(&code).into_iter().chain(words(variants)).collect();
    assert!(!b.call.is_empty() && b.call.lines().count() <= 3, "{}: {:?}", b.name, b.call);
    let unknown: Vec<_> = words(b.call).into_iter().filter(|w| !known.contains(w)).collect();
    assert!(unknown.is_empty(), "{}: {unknown:?} of {:?} not in its code:\n{code}", b.name, b.call);
  }
}

/// The page shows the block's call; its link shows the whole code under it, and hides it again.
#[test]
fn the_page_opens_the_whole_code() {
  let mut h = gallery(page("Grid"), false);
  let (call, whole) = (BLOCKS[page("Grid")].call, code::of("Grid").unwrap());
  let line = whole.lines().map(str::trim).find(|l| l.len() > 10 && !call.contains(l)).unwrap();
  let shown = |h: &H| h.a11y().contains(line);
  assert!(h.a11y().contains(call.lines().next().unwrap()), "{}", h.a11y());
  assert!(!shown(&h));
  for open in [true, false] {
    h.click_id(Id::of(CODE));
    h.frame();
    assert_eq!(shown(&h), open, "{}", h.a11y());
  }
}

/// The code's tokens by kind: keywords, calls, types, numbers (not a range's dots), strings past
/// an escaped quote, characters but not lifetimes, macros and comments.
#[test]
fn code_is_coloured_by_kind() {
  let code = "let n = px(1.5); // a note\nui.el(Style::new()); 0..2 'k' \"a\\\"b\" Ui<'a> t!(x)";
  let kinds: Vec<(&str, Kind)> = code::tokens(code).filter(|t| t.1 != Kind::Plain).collect();
  let want = [
    ("let", Kind::Keyword),
    ("px", Kind::Call),
    ("1.5", Kind::Number),
    ("// a note", Kind::Comment),
    ("el", Kind::Call),
    ("Style", Kind::Type),
    ("new", Kind::Call),
    ("0", Kind::Number),
    ("2", Kind::Number),
    ("'k'", Kind::Str),
    ("\"a\\\"b\"", Kind::Str),
    ("Ui", Kind::Type),
    ("t!", Kind::Macro),
  ];
  assert_eq!(kinds, want);
  assert_eq!(code::tokens(code).map(|t| t.0).collect::<String>(), code, "every byte, in order");
}

// MARK: Layout

/// The first run of `c` in `at(v)` for `v` from `v0` to `v1`, a point at a time: where it starts
/// and ends.
fn first_run(c: [u8; 4], v0: f32, v1: f32, at: impl Fn(f32) -> [u8; 4]) -> Option<(f32, f32)> {
  let on = |v: &i32| diff(at(*v as f32 + 0.5), c) <= 4;
  let start = (v0 as i32..v1 as i32).find(on)?;
  let end = (start..v1 as i32).find(|v| !on(v)).unwrap_or(v1 as i32);
  Some((start as f32, end as f32))
}

/// Where the first run of colour `c` down `x` from `y0` to `y1` is: its top and bottom.
fn down(img: &Image, c: [u8; 4], x: f32, y0: f32, y1: f32) -> (f32, f32) {
  let run = first_run(c, y0, y1, |y| img.pixel(x, y));
  run.unwrap_or_else(|| panic!("no {c:?} down {x} from {y0} to {y1}"))
}

/// Where the first run of colour `c` along `y` from `x0` to `x1` is: its left and right.
fn across(img: &Image, c: [u8; 4], y: f32, x0: f32, x1: f32) -> (f32, f32) {
  let run = first_run(c, x0, x1, |x| img.pixel(x, y));
  run.unwrap_or_else(|| panic!("no {c:?} along {y} from {x0} to {x1}"))
}

/// Over each label, a row of boxes 16, 40 and 28 high, 8 apart, at its top, centre or bottom.
#[test]
fn the_row_block_aligns_its_boxes() {
  let mut h = on("Row", Appearance::LIGHT);
  let (img, accent) = (h.render(), px(Theme::PLATES_LIGHT.accent()));
  for (name, k) in [("Start", 0.0), ("Center", 0.5), ("End", 1.0)] {
    let label = node(&h, Role::StaticText, name).1;
    let x = mid(label).0;
    // The boxes are 24 wide, 8 apart: the tall one over the label's middle.
    let boxes: Vec<(f32, f32)> = [-32.0, 0.0, 32.0]
      .iter()
      .map(|dx| down(&img, accent, x + dx, label.y - 70.0, label.y))
      .collect();
    let hs: Vec<f32> = boxes.iter().map(|b| b.1 - b.0).collect();
    assert_eq!(hs, [16.0, 40.0, 28.0], "{name}: {boxes:?}");
    let at: Vec<f32> = boxes.iter().map(|b| b.0 + (b.1 - b.0) * k).collect();
    assert!(at.iter().all(|y| *y == at[0]), "{name}: {boxes:?}");
  }
}

/// Over each label, a column of bars 40, 88 and 64 wide, 6 apart, at its start, centre or end.
#[test]
fn the_column_block_aligns_its_bars() {
  let mut h = on("Column", Appearance::LIGHT);
  let (img, accent) = (h.render(), px(Theme::PLATES_LIGHT.accent()));
  for (name, k) in [("Start", 0.0), ("Center", 0.5), ("End", 1.0)] {
    let label = node(&h, Role::StaticText, name).1;
    let x = mid(label).0;
    // The bars' middles: the column's bottom 6 over the label, its border and padding 9.
    let bars: Vec<(f32, f32)> = [62.0, 42.0, 22.0]
      .iter()
      .map(|dy| across(&img, accent, label.y - dy, x - 60.0, x + 60.0))
      .collect();
    let ws: Vec<f32> = bars.iter().map(|b| b.1 - b.0).collect();
    assert_eq!(ws, [40.0, 88.0, 64.0], "{name}: {bars:?}");
    let at: Vec<f32> = bars.iter().map(|b| b.0 + (b.1 - b.0) * k).collect();
    assert!(at.iter().all(|v| *v == at[0]), "{name}: {bars:?}");
  }
}

/// The keypad's keys are 6 apart across and down, and the 0 spans two columns and their gap.
#[test]
fn the_grid_block_has_equal_gaps() {
  let mut h = on("Grid", Appearance::LIGHT);
  let img = h.render();
  let at = |name: &str| mid(node(&h, Role::StaticText, name).1);
  let ((x7, y7), (x8, _), (_, y4)) = (at("7"), at("8"), at("4"));
  // The keys' fill, the theme's raised colour over the ground, left of the 7.
  let key = img.pixel(x7 - 12.0, y7);
  // Measured clear of the digits, along the keys' tops and down their left sides, from a point
  // outside each key (40 by 32).
  let seven = across(&img, key, y7 - 12.0, x7 - 21.0, x7 + 30.0);
  let eight = across(&img, key, y7 - 12.0, x8 - 21.0, x8 + 30.0);
  let (top7, bottom7) = down(&img, key, x7 - 14.0, y7 - 17.0, y7 + 30.0);
  let top4 = down(&img, key, x7 - 14.0, y4 - 17.0, y4 + 30.0).0;

  assert_eq!((eight.0 - seven.1, top4 - bottom7), (6.0, 6.0), "across, down");
  assert_eq!((seven.1 - seven.0, bottom7 - top7), (40.0, 32.0), "a key");
  let (x0, y0) = at("0");
  let zero = across(&img, key, y0 - 12.0, x0 - 60.0, x0 + 60.0);
  assert_eq!(zero.1 - zero.0, 86.0, "two keys and their gap");
}

/// The chat opens at its newest message, at the bottom; the first ones are above the view.
#[test]
fn the_scroll_anchor_opens_at_the_newest() {
  let mut h = on("Scroll anchor", Appearance::LIGHT);
  // Assistive technology reads the last four in view, the others scrolled out of it.
  let dump = h.a11y();
  let line = |i: usize| dump.lines().find(|l| l.contains(&format!("\"Message {i}\"")));
  let shown: Vec<usize> =
    (1..=12).filter(|&i| line(i).is_some_and(|l| !l.ends_with(" offscreen"))).collect();
  assert_eq!(shown, [9, 10, 11, 12], "{dump}");
  assert!((1..=8).all(|i| line(i).is_some_and(|l| l.ends_with(" offscreen"))), "{dump}");
  let last = node(&h, Role::StaticText, "Message 12").1;
  let bubble = h.render().pixel(last.x - 4.0, mid(last).1);
  assert_eq!(bubble, px(Theme::PLATES_LIGHT.accent()), "the newest, mine, in view");
}

/// A click focuses the box, and ⌘K then counts on it; not before.
#[test]
fn the_keyboard_shortcut_counts_on_its_box() {
  let mut h = gallery(page("Keyboard shortcut"), false);
  let keys = nimbo::Shortcut::char('k').cmd().label();
  let (_, r) = node(&h, Role::StaticText, &format!("{keys} pressed: 0"));
  h.key(nimbo::Key::Char('k'), nimbo::CMD);
  h.frame();
  assert_eq!(h.app().counted, 0, "no box focused");
  let (x, y) = mid(r);
  h.click(x, y);
  h.key(nimbo::Key::Char('k'), nimbo::CMD);
  h.frame();
  assert_eq!(h.app().counted, 1);
  reads(&h.a11y(), &[&format!("static text \"{keys} pressed: 1\"")]);
}

// MARK: Canvas

/// The gallery on the Canvas page, high enough for all of it, a frame in.
fn canvas() -> (H, Rect) {
  let h = Harness::new(Gallery::on(CANVAS, false), Size::new(WIDTH + 200.0, 900.0), 1.0);
  let pad = h.rect(Id::of(PAD)).expect("the pad");
  (h, pad)
}

#[test]
fn the_canvas_page_follows_the_blocks_in_the_sidebar() {
  let mut h = gallery(0, false);
  h.set_focus(Some(Id::of(SIDEBAR)));
  h.key(NamedKey::End, Modifiers::empty());
  h.frame();
  assert_eq!(h.app().page, CANVAS);
  reads(
    &h.a11y(),
    &["row \"Canvas\" selected", "static text \"Canvas\"", "static text \"SHAPES\""],
  );
}

#[test]
fn the_canvas_draws_its_shapes_and_text() {
  let (mut h, pad) = canvas();
  let img = h.render();
  // The red square, at the shapes' start, 8 points in.
  let shapes = h.rect(Id::of(PAGE)).unwrap();
  let red = (0..400).find_map(|y| {
    let y = shapes.y + y as f32;
    (diff(img.pixel(pad.x + 20.0, y), px(nimbo::rgb(0xe5484d))) < 4).then_some(y)
  });
  assert!(red.is_some(), "no red square over x {}", pad.x + 20.0);
  // Text ink between the TEXT heading and the pad.
  let ink = (0..200).filter(|y| {
    let p = img.pixel(pad.x + 4.0, pad.y - 60.0 - *y as f32);
    diff(p, img.pixel(pad.x + 470.0, pad.y - 60.0 - *y as f32)) > 60
  });
  assert!(ink.count() > 4, "no text drawn left of the pad");
}

#[test]
fn the_pad_shows_raw_presses_drags_and_keys() {
  let (mut h, pad) = canvas();
  h.move_to(pad.x + 40.0, pad.y + 30.0);
  assert_eq!(h.app().pad.at, Some(nimbo::Point::new(pad.x + 40.0, pad.y + 30.0)));
  h.press(pad.x + 40.0, pad.y + 30.0);
  h.move_to(pad.x + 80.0, pad.y + 50.0);
  h.move_to(pad.x + 120.0, pad.y + 60.0);
  // Dragged out of the pad, the drag goes on.
  h.move_to(pad.x + 600.0, pad.y + 60.0);
  h.release(pad.x + 600.0, pad.y + 60.0);
  let p = &h.app().pad;
  assert_eq!((p.presses.len(), p.drag.len(), p.held), (1, 4, false));
  h.frame();
  reads(&h.a11y(), &["static text \"press at 40, 30 · click 1\""]);

  h.key(nimbo::Key::Char('k'), nimbo::CMD);
  h.frame();
  let label = nimbo::Shortcut::char('k').cmd().label();
  reads(&h.a11y(), &[&format!("static text \"key {label}\"")]);
}

#[test]
fn the_pad_ignores_the_pointer_elsewhere_and_other_pages() {
  let (mut h, pad) = canvas();
  h.click(pad.x + 10.0, pad.y - 40.0);
  assert!(h.app().pad.presses.is_empty());
  let mut h = gallery(0, false);
  h.key(nimbo::Key::Char('k'), Modifiers::empty());
  assert!(h.app().pad.last.is_empty(), "keys reach the pad on its page only");
}

/// The pacing scene paints its bar for RUN, spending WORK on each frame, then stands still: no
/// frame asked for.
#[test]
fn the_pace_scene_moves_then_stands_still() {
  let mut h = Harness::new(Pace::default(), PACE_SIZE, 1.0);
  assert!(h.needs_frame(), "moving");
  h.wait(RUN + Duration::from_millis(200));
  let moving = h.app().frames;
  assert!(moving > 1 && moving <= (RUN.as_millis() / WORK.as_millis()) as usize + 2, "{moving}");
  assert!(!h.needs_frame() && h.due_in().is_none(), "still");
  let img = h.render();
  // It crosses once a second: after 3 s, back where it set off.
  assert_eq!(img.pixel(BAR_W / 2.0, 40.0), px(nimbo::rgb(0x3b82f6)), "the bar");
  assert_eq!(img.pixel(BAR_W + 4.0, 40.0), px(nimbo::rgb(0x1c1c1e)), "the ground");
}

/// A block's disabled line dims what it shows, as AppKit dims a disabled control's labels: each
/// text (or mark) drawn fainter on the ground than in the enabled line above it, in both
/// appearances.
#[test]
fn disabled_lines_dim_their_texts() {
  let cases = [
    ("Slider", Role::StaticText, "60%"),
    ("Slider steps", Role::StaticText, "30%"),
    ("Toolbar", Role::StaticText, "Notes"),
    ("Tabs", Role::StaticText, "The general page"),
    ("Split", Role::StaticText, "Content · 60%"),
    ("Section", Role::StaticText, "640 MB used"),
    ("Help marks", Role::Button, "Info"),
    ("Help marks", Role::Button, "Warning"),
  ];
  for (look, t) in LOOKS {
    for (block, role, name) in cases {
      let mut h = Harness::new(Gallery::on(page(block), true), Size::new(WIDTH, 300.0), 2.0);
      h.event(Event::Appearance(look));
      h.frame();

      let img = h.render();
      // How far the farthest pixel of `r` is from the ground.
      let ground = px(t.bg());
      let ink = |r: Rect| {
        let all =
          (0..(r.w * 2.0) as i32).flat_map(|x| (0..(r.h * 2.0) as i32).map(move |y| (x, y)));
        let at = |(x, y): (i32, i32)| img.pixel(r.x + x as f32 / 2.0, r.y + y as f32 / 2.0);
        all.map(|p| diff(at(p), ground)).max().unwrap()
      };
      let all = h.find_all(role);
      let lines: Vec<Rect> = all.iter().filter(|n| n.name == name).map(|n| n.rect).collect();
      assert!(lines.len() >= 2, "{block}: {name:?} in {} lines", lines.len());
      let (on, off) = (ink(lines[0]), ink(lines[1]));
      assert!(off + 40 < on, "{block} {name:?} {look:?}: {on} enabled, {off} disabled");
    }
  }
}

/// The split block's line drags: the panes' shares follow it, as their labels say.
#[test]
fn the_split_blocks_line_drags() {
  let mut h = gallery(page("Split"), true);
  let (x, y) = mid(h.find_all(Role::Splitter)[0].rect);
  h.press(x, y);
  h.move_to(x + 30.0, y);
  h.release(x + 30.0, y);
  h.frame();
  let side = h.app().side;
  assert!(side > 0.45, "{side}");
  let label = format!("Sidebar · {:.0}%", side * 100.0);
  assert!(h.find(Role::StaticText, &label).is_some(), "no {label:?} in\n{}", h.a11y());
}

/// The identity block's tiles count their clicks by their names' ids: rotated, each tile keeps
/// its count, the count's part leaving the click to its tile.
#[test]
fn identity_keeps_each_tiles_count_as_they_rotate() {
  let mut h = gallery(page("Identity"), true);
  // A tile's id and its count's.
  let tile =
    |name: &str| (Id::of("identity").key(name), Id::of("identity").key(name).key("clicks"));
  let drafts = tile("Drafts");
  h.click_id(drafts.0);
  let (x, y) = mid(h.rect(drafts.1).unwrap());
  h.click(x, y);
  h.frame();
  assert_eq!(h.text(drafts.1), Some("2"));
  let before = h.rect(drafts.0).unwrap().x;

  let rotate = h.find(Role::Button, "Rotate").unwrap().id;
  h.click_id(rotate);
  h.frame();
  assert_eq!(h.app().tiles, ["Drafts", "Sent", "Inbox"]);
  assert!(h.rect(drafts.0).unwrap().x < before, "moved first");
  assert_eq!((h.text(drafts.1), h.text(tile("Inbox").1)), (Some("2"), Some("0")));
}

/// Tab focuses the focus block's tile, which shows the pointing hand, and passes the other by.
#[test]
fn focus_and_pointer_take_tab_and_the_hand() {
  let mut h = gallery(page("Focus and pointer"), true);
  let tile = Id::of("focus and pointer");
  h.key(NamedKey::Tab, Modifiers::empty());
  assert_eq!(h.focus_id(), Some(tile));
  h.key(NamedKey::Tab, Modifiers::empty());
  assert_ne!(h.focus_id(), Some(tile.key("not")));
  let (x, y) = mid(h.rect(tile).unwrap());
  h.move_to(x, y);
  assert_eq!(h.cursor(), nimbo::Cursor::Pointer);
}

/// The pointer visibility block: a key typed into its field hides the pointer until the mouse
/// moves, the I-beam back after; its area hides it; its button hides it until a move.
#[test]
fn the_pointer_hides_as_typed_over_the_area_and_by_the_button() {
  use nimbo::Cursor;
  let mut h = gallery(page("Pointer visibility"), true);
  let (field, r) = node(&h, Role::TextField, "Type here");
  let (x, y) = mid(r);
  h.click(x, y);
  assert_eq!(h.cursor(), Cursor::Text);
  h.type_text("hi");
  assert_eq!((h.app().typed.as_str(), h.cursor()), ("hi", Cursor::Hidden));
  h.move_to(x + 1.0, y);
  assert_eq!((h.focus_id(), h.cursor()), (Some(field), Cursor::Text));

  let area = h.find(Role::StaticText, "Hidden over this").unwrap().rect;
  let (x, y) = mid(area);
  h.move_to(x, y);
  assert_eq!(h.cursor(), Cursor::Hidden);

  let (x, y) = mid(node(&h, Role::Button, "Hide pointer").1);
  h.click(x, y);
  assert_eq!(h.cursor(), Cursor::Hidden);
  h.move_to(x + 1.0, y);
  assert_eq!(h.cursor(), Cursor::Pointer);
}

/// The frame request block asks for every frame and draws the time of each.
#[test]
fn frame_request_draws_every_frame() {
  let mut h = gallery(page("Frame request"), true);
  assert!(h.needs_frame());
  let at =
    |h: &H| h.find_all(Role::StaticText).into_iter().map(|n| n.name).find(|n| n.ends_with(" s"));
  let before = at(&h);
  h.wait(Duration::from_millis(100));
  assert_ne!(at(&h), before);
}

/// Staged, the scroll indicators block shows its knob in its red, scrolled two lines.
#[test]
fn the_scroll_indicators_show_their_red_knob_staged() {
  for (look, t) in LOOKS {
    let mut h =
      Harness::new(Gallery::on(page("Scroll indicators"), true), Size::new(WIDTH, 300.0), 1.0);
    h.event(Event::Appearance(look));
    stage(&mut h);
    let line = h.find(Role::StaticText, "Line 3").unwrap().rect;
    let img = h.render();
    let red = (0..260).any(|x| {
      let p = img.pixel(line.x - 20.0 + x as f32, line.y + 20.0);
      p[0] as i32 > p[1] as i32 + 60 && p[0] as i32 > p[2] as i32 + 60
    });
    assert!(red, "{look:?}: no red knob, {:?}", t.danger());
  }
}

/// The app icon badge block's buttons count messages and read them all, the count shown beside
/// them; on the app's icon in a window (its proxy posts it), none in the harness.
#[test]
fn the_badge_blocks_count_follows_its_buttons() {
  let mut h = gallery(page("App icon badge"), true);
  let mut press = |name: &str| {
    let b = h.find(Role::Button, name).unwrap_or_else(|| panic!("no {name:?}"));
    h.click_id(b.id);
    h.frame();
  };
  press("Message comes");
  press("Message comes");
  press("Read all");
  press("Message comes");
  assert_eq!(h.app().unread, 1);
  let line = "On the app's icon: 1";
  assert!(h.find(Role::StaticText, line).is_some(), "no {line:?} in\n{}", h.a11y());
}

/// The menu bar's actions, as its items run them, count in the menu bar block.
#[test]
fn the_menu_bars_actions_count_in_its_block() {
  let mut h = gallery(page("Menu bar"), true);
  for a in [Track::Play, Track::Play, Track::New, Track::Settings] {
    h.app_mut().chose(a);
  }

  h.redraw();
  h.frame();
  let line = "Track ▸ Play: 2 · File ▸ New Track: 1 · Settings: 1";
  assert!(h.find(Role::StaticText, line).is_some(), "no {line:?} in\n{}", h.a11y());
}

/// One rule for the accent of a disabled picker: the theme's segments and the custom chips both
/// keep it on the selected option, dimmed, as AppKit's segments do, in both appearances.
#[test]
fn disabled_pickers_keep_the_accent_dimmed() {
  for (look, _) in LOOKS {
    for block in ["Segmented picker", "Custom picker style"] {
      let mut h = Harness::new(Gallery::on(page(block), true), Size::new(WIDTH, 300.0), 2.0);
      h.event(Event::Appearance(look));
      h.frame();

      let img = h.render();
      // How much bluer than red the most blue option of a line is, 4 in from its left edge.
      let blue = |r: &Rect| {
        let c = img.pixel(r.x + 4.0, r.y + r.h / 2.0);
        i32::from(c[2]) - i32::from(c[0])
      };
      let all: Vec<Rect> = h.find_all(Role::RadioButton).iter().map(|n| n.rect).collect();
      assert_eq!(all.len(), 6, "{block}: two lines of three");
      let (on, off) = (all[..3].iter().map(blue).max(), all[3..].iter().map(blue).max());
      let (on, off) = (on.unwrap(), off.unwrap());
      assert!(off > 20 && off < on, "{block} {look:?}: {on} enabled, {off} disabled");
    }
  }
}

/// The attention block's buttons ask for the kind clicked, as the block says; on the main thread
/// in a window (its proxy posts it), nowhere in the harness.
#[test]
fn the_attention_block_asks_for_the_kind_clicked() {
  use nimbo::UserAttentionType::{Critical, Informational};

  let mut h = gallery(page("App attention"), true);
  let says = |h: &H, line: &str| {
    assert!(h.find(Role::StaticText, line).is_some(), "no {line:?} in\n{}", h.a11y());
  };
  says(&h, "Asks 3 s after a click: time to switch to another app");
  h.click_id(find(&h, Role::Button, "Informational"));
  h.frame();
  assert_eq!(h.app().asked, Some(Informational));
  says(&h, "Informational: asks 3 s after the click");
  h.click_id(find(&h, Role::Button, "Critical"));
  h.frame();
  assert_eq!(h.app().asked, Some(Critical));
}

/// The keychain block stores the field's secret, reads it back, deletes it; in the harness the
/// keychain is the thread's in memory, never the user's.
#[test]
fn the_keychain_block_stores_reads_and_deletes() {
  let mut h = gallery(page("Keychain"), true);
  let says = |h: &mut H, button: &str, line: &str| {
    h.click_id(find(h, Role::Button, button));
    h.frame();
    assert!(h.find(Role::StaticText, line).is_some(), "{button}: no {line:?} in\n{}", h.a11y());
  };

  says(&mut h, "Read", "Nothing stored");
  says(&mut h, "Save", "Saved in the keychain");
  says(&mut h, "Read", "Read: secret");
  assert_eq!(keychain::get("com.example.gallery", "ann"), Ok(Some(b"secret".to_vec())));
  says(&mut h, "Delete", "Deleted");
  says(&mut h, "Read", "Nothing stored");
}

/// The window control block's buttons ask the gallery's window, which the harness plays on a
/// 1440 × 900 screen: it moves while placed, zooms and goes full screen over the screen and back
/// as it was, and minimizes; the line under them follows.
#[test]
fn the_window_block_moves_zooms_and_minimizes_the_window() {
  let mut h = gallery(page("Window control"), false);
  let press = |h: &mut H, name: &str| {
    let id = find(h, Role::Button, name);
    h.click_id(id);
    h.frame();
    h.window().0
  };
  let (size, corner) = (Size::new(720.0, 600.0), Some(Point::new(0.0, 0.0)));
  let s = press(&mut h, "Top Left");
  assert_eq!((s.position, s.size), (Some(Point::new(40.0, 40.0)), size));
  assert_eq!(press(&mut h, "Center").position, Some(Point::new(360.0, 150.0)));

  let s = press(&mut h, "Zoom");
  assert_eq!((s.zoomed, s.size, s.position), (true, Size::new(1440.0, 900.0), corner));
  let line = "At 0, 0 · 1440 × 900 · zoomed";
  assert!(h.find(Role::StaticText, line).is_some(), "no {line:?} in\n{}", h.a11y());
  assert_eq!(press(&mut h, "Top Left").position, corner, "zoomed, it stays");
  let s = press(&mut h, "Zoom");
  assert_eq!((s.zoomed, s.size, s.position), (false, size, Some(Point::new(360.0, 150.0))));

  let s = press(&mut h, "Full Screen");
  assert_eq!((s.full_screen, s.size), (true, Size::new(1440.0, 900.0)));
  assert!(!press(&mut h, "Zoom").zoomed, "no zoom in full screen");
  let s = press(&mut h, "Full Screen");
  assert_eq!((s.full_screen, s.size), (false, size));
  assert!(press(&mut h, "Minimize").minimized);
}

/// The block's field titles the gallery's window as it is typed in.
#[test]
fn the_window_block_titles_the_window() {
  let mut h = gallery(page("Window control"), false);
  assert_eq!(h.window().1, "Gallery");
  let (_, r) = node(&h, Role::TextField, "Title");
  h.click(r.x + r.w - 4.0, r.y + r.h / 2.0);
  h.type_text(" 2");
  h.frame();
  assert_eq!(h.window().1, "Gallery 2");
}

/// What the OS tells of the window shows in the block's line: the view read it, so a move
/// redraws it.
#[test]
fn the_window_block_shows_the_window_as_told() {
  let mut h = gallery(page("Window control"), false);
  let mut s = h.window().0;
  s.position = Some(Point::new(12.0, 34.0));
  assert!(h.event(Event::Window(s)));
  assert!(h.needs_frame());
  h.frame();
  let line = "At 12, 34 · 720 × 600";
  assert!(h.find(Role::StaticText, line).is_some(), "no {line:?} in\n{}", h.a11y());
}

/// What the OS opens the gallery with shows in the Open URL block, a file by its path and a link
/// as it is, the latest first; the whole gallery turns to that page for it.
#[test]
fn what_the_gallery_is_opened_with_shows_in_its_block() {
  let mut h = gallery(page("Open URL"), true);
  let hint = "Open a .nimbo file or a nimbo-gallery:// link with the gallery.";
  assert!(h.find(Role::StaticText, hint).is_some(), "no hint in\n{}", h.a11y());
  let file = std::env::temp_dir().join("note.nimbo");
  let link = "nimbo-gallery://block/switch";
  h.app_mut().open(&[Opened::File(file.clone()), Opened::Url(link.into())]);
  h.redraw();
  h.frame();
  assert!(h.find(Role::StaticText, hint).is_none());
  let (path, link) =
    (h.find(Role::StaticText, &file.display().to_string()), h.find(Role::StaticText, link));
  let (path, link) = (path.expect("the file"), link.expect("the link"));
  assert!(link.rect.y < path.rect.y, "the latest first");

  let mut h = gallery(page("Button"), false);
  h.app_mut().open(&[Opened::Url("nimbo-gallery://x".into())]);
  h.redraw();
  h.frame();
  assert_eq!(h.app().page, page("Open URL"));
  assert!(h.find(Role::StaticText, "nimbo-gallery://x").is_some(), "{}", h.a11y());
}

/// The system changes block reads the lock and the network again as their changes come, lists
/// each change with what it said and when, and keeps the last [LOG]; every window hears them, on
/// any page.
#[test]
fn the_system_block_lists_each_change() {
  let mut h = gallery(page("System changes"), true);
  let line = |h: &H, text: &str| h.find(Role::StaticText, text).is_some();
  assert!(line(&h, "Screen locked: not read · Online: not read"), "{}", h.a11y());
  h.app_mut().system.read = |c| Some(c == Change::ScreenLock);
  h.wait(Duration::from_millis(1500));
  assert!(h.event(Event::System(Change::ScreenLock)));
  assert!(h.event(Event::System(Change::Network)));
  h.frame();
  assert!(line(&h, "Screen locked: yes · Online: no"), "{}", h.a11y());
  assert!(line(&h, "1.5 s · Locked") && line(&h, "1.5 s · Offline"), "{}", h.a11y());

  for _ in 0..LOG {
    h.event(Event::System(Change::Sleep));
  }

  h.frame();
  assert_eq!(h.app().system.log.len(), LOG);
  assert!(!line(&h, "1.5 s · Locked"), "the oldest dropped: {}", h.a11y());

  let mut other = gallery(page("Button"), false);
  assert!(other.event(Event::System(Change::Wake)), "redrawn on another page");
  assert_eq!(other.app().system.log.last().map(|l| l.1), Some("Wake"));
}

/// The draggable block's tiles each begin a drag out of the window with what they carry, past
/// the threshold, their look cut to their corners its image: the sunset's file, the text, the
/// sunset as a PNG.
#[test]
fn the_draggable_tiles_drag_a_file_a_text_and_an_image() {
  let mut h = gallery(page("Draggable"), true);
  let file = h.find(Role::StaticText, "sunset.png").unwrap().rect;
  let text = h.find(Role::StaticText, "“Hello”").unwrap().rect;
  let image = (text.x + text.w + 60.0, text.y + text.h / 2.0);
  let drag = |h: &mut H, (x, y): (f32, f32)| {
    h.press(x, y);
    h.move_to(x + 20.0, y);
    h.release(x + 20.0, y);
    h.dragged().expect("a drag")
  };

  let (item, shot) = drag(&mut h, mid(file));
  assert_eq!(item.files, [std::env::temp_dir().join("sunset.png")]);
  assert_eq!(std::fs::read(&item.files[0]).unwrap(), SUNSET_PNG);
  assert!(shot.size().w > file.w && shot.size().h == 56.0, "the chip: {:?}", shot.size());
  let (corner, inside) = (shot.pixel(0.5, 0.5), shot.pixel(8.0, 28.0));
  assert_eq!((corner[3], inside[3]), (0, 255), "cut to the chip's corners");
  let (item, _) = drag(&mut h, mid(text));
  assert_eq!(item.text.as_deref(), Some("Hello from nimbo"));
  let (item, shot) = drag(&mut h, image);
  assert_eq!(item.png.as_deref(), Some(SUNSET_PNG));
  assert_eq!(shot.size(), Size::new(84.0, 56.0), "the photo");
}

/// The context menu block's menu as the platform gets it: its items' icons, Paste with none; the
/// item chosen runs.
#[test]
fn the_context_menus_icons_go_to_the_platform() {
  let mut h = gallery(page("Context menu"), true);
  h.set_native_menus(true);
  let (_, r) = node(&h, Role::Button, "Right-click me");
  h.right_click(r.x + 20.0, r.y + r.h / 2.0);
  h.frame();
  let (_, menu) = h.context_menu(Some("Copy")).expect("a menu asked for");
  let icons: Vec<_> = menu.items().iter().map(|it| it.image()).collect();
  assert_eq!(icons, [Some(Icon::COPY), None, None, Some(Icon::TRASH)]);
  h.frame();
  assert_eq!(h.app().copied, 1);
}

/// Drawn where the platform shows none, the menu's icons stand before their labels in the
/// text's colour, on the accent's in the highlight; Paste's label lines up with Copy's.
#[test]
fn the_drawn_context_menu_shows_its_icons() {
  let mut h = Harness::new(Gallery::on(page("Context menu"), true), Size::new(WIDTH, 300.0), 2.0);
  h.event(Event::Appearance(Appearance::LIGHT));
  h.frame();
  let (_, r) = node(&h, Role::Button, "Right-click me");
  h.right_click(r.x + 20.0, r.y + r.h / 2.0);
  h.frame();

  let (copy, paste) = (node(&h, Role::MenuItem, "Copy").1, node(&h, Role::MenuItem, "Paste").1);
  let img = h.render();
  let dark = |p: [u8; 4]| p.iter().take(3).all(|&c| c < 120);
  // The first dark point of row `r` from `x0` on, by half points.
  let ink = |img: &Image, r: Rect, x0: f32| {
    (0..(r.w * 2.0) as usize)
      .map(|i| x0 + i as f32 / 2.0)
      .find(|&x| (-4..=4).any(|dy| dark(img.pixel(x, r.y + r.h / 2.0 + dy as f32))))
  };

  let icon = ink(&img, copy, copy.x).expect("Copy drawn");
  assert!(icon < copy.x + 16.0, "Copy's icon at {icon}, the row at {}", copy.x);
  let label = ink(&img, copy, copy.x + 28.0).unwrap();
  let pasted = ink(&img, paste, paste.x).unwrap();
  assert!(pasted > copy.x + 26.0, "Paste has no icon: its ink at {pasted}");
  assert!((label - pasted).abs() <= 1.0, "labels at {label} and {pasted}");

  // Highlighted, the icon takes the label's colour on the accent: no dark ink left in it.
  h.move_to(copy.x + copy.w / 2.0, copy.y + copy.h / 2.0);
  h.frame();
  let img = h.render();
  assert_eq!(ink(&img, Rect::new(copy.x, copy.y, 28.0, copy.h), copy.x), None);
  let light = (0..56).map(|i| img.pixel(copy.x + 8.0 + i as f32 / 4.0, copy.y + copy.h / 2.0));
  assert!(light.into_iter().any(|p| p.iter().take(3).all(|&c| c > 220)), "a white icon");
}

/// The menu blocks' buttons have room for the indicator after their labels, as macOS's pull-down
/// buttons; the menu indicator block's are the plain ones, a text's 24 narrower, an icon's a
/// square; each named by its label.
#[test]
fn the_menu_indicator_block_leaves_the_plain_buttons() {
  let button = |block: &str, name: &str| node(&gallery(page(block), true), Role::Button, name).1;
  let (menu, plain) = (button("Menu", "Actions"), button("Menu indicator", "Actions"));
  assert_eq!((menu.w - plain.w, menu.h), (24.0, plain.h));
  let (gear, more) = (button("Icon menu", "Settings"), button("Menu indicator", "More"));
  assert_eq!((gear.w, more.w), (63.0, more.h));
}

/// The window the gallery's tray icon opens fills its size with the theme's ground, its switch
/// switches, and the block's card on the page shows the same, as the app keeps it.
#[test]
fn the_menu_bar_extra_keeps_its_settings() {
  let mut w = Harness::new(Extra, Size::new(EXTRA.0, EXTRA.1), 1.0);
  w.event(Event::Appearance(Appearance::DARK));
  w.frame();
  let ground = px(Theme::PLATES_DARK.bg());
  assert_eq!(diff(w.render().pixel(2.0, EXTRA.1 - 2.0), ground), 0);
  let switch =
    |dump: &str| dump.lines().find(|l| l.contains("Focus")).map(str::trim).map(String::from);
  let before = switch(&w.a11y());
  let id = w.find(Role::Switch, "Focus").unwrap_or_else(|| panic!("{}", w.a11y())).id;
  w.click_id(id);
  w.frame();
  let after = switch(&w.a11y());
  assert_ne!(before, after, "\n{}", w.a11y());

  let h = gallery(page("Menu bar extra"), true);
  assert_eq!(switch(&h.a11y()), after, "\n{}", h.a11y());
}

/// The overlay card takes the pointer ([nimbo::Config::allows_hit_testing]): over its button the
/// pointing hand and a hover, a click counts, and Close closes it.
#[test]
fn the_overlay_card_takes_clicks_and_hover() {
  let cfg = &CARD_CONFIG;
  assert_eq!((cfg.get_overlay(), cfg.is_hit_testable()), (Some(Anchor::Top(8.0)), true));
  let mut h = Harness::new(Card, cfg.size(), 2.0);
  h.set_transparent(true);
  h.frame();
  assert_eq!(h.render().pixel(1.0, 1.0), [0; 4], "clear around the card");
  let click = h.find(Role::Button, "Click").unwrap_or_else(|| panic!("{}", h.a11y()));
  let (x, y) = (click.rect.x + 4.0, click.rect.y + 4.0);
  let rest = h.render().pixel(x, y);

  h.move_to(mid(click.rect).0, mid(click.rect).1);
  h.wait(Duration::from_millis(300));
  assert_eq!((h.hover().contains(&click.id), h.cursor()), (true, nimbo::Cursor::Pointer));
  assert_ne!(h.render().pixel(x, y), rest, "the hover");

  h.click_id(click.id);
  h.frame();
  reads(&h.a11y(), &["static text \"Clicks: 1; the keys stay where you type\""]);
  let close = h.find(Role::Button, "Close").unwrap_or_else(|| panic!("{}", h.a11y()));
  h.click_id(close.id);
  assert!(h.is_closed());
}

/// At the tray icon the overlay card points at it, its arrow's tip under the icon's middle at
/// the window's top; its text moves the window and its buttons don't; away from the icon, no
/// arrow.
#[test]
fn the_overlay_card_points_at_its_icon_and_moves_its_window() {
  let mut h = Harness::new(Card, CARD_CONFIG.size(), 2.0);
  h.set_transparent(true);
  let icon = Rect::new(175.0, -24.0, 22.0, 24.0);
  for (at, arrow) in [(Some(icon), true), (None, false)] {
    h.set_tray_icon(at);
    h.frame();
    h.frame();
    let tip = h.render().pixel(icon.x + icon.w / 2.0, 4.0);
    assert_eq!(tip[3] == 255, arrow, "{at:?}: {tip:?}");
  }

  let text = h.find(Role::StaticText, "Over every app").unwrap_or_else(|| panic!("{}", h.a11y()));
  let click = h.find(Role::Button, "Click").unwrap();
  assert!(h.drags_window(mid(text.rect).0, mid(text.rect).1), "the card moves the window");
  assert!(!h.drags_window(mid(click.rect).0, mid(click.rect).1), "its button is clicked");
}

/// The time block, staged at 9:41:05 on its day, writes the harness's ISO date and 24-hour clock
/// and its relative dates in English, then in Russian from nimbo's own catalog beside the app's;
/// live, it draws again within a second.
#[test]
fn the_time_block_writes_times_and_relative_dates() {
  let mut h = gallery(page("Time and relative date"), true);
  stage(&mut h);
  let texts = ["2026-11-27 09:41:05", "00:05", "18:45", "5 minutes ago", "in 2 hours", "yesterday"];
  for s in texts.into_iter().chain(["3 days ago", "last week", "next year"]) {
    assert!(h.find(Role::StaticText, s).is_some(), "no {s:?} in\n{}", h.a11y());
  }

  h.set_locale(Locale::Tag("ru"), LOCALES);
  h.redraw();
  h.frame();
  for s in ["5 минут назад", "через 2 часа", "вчера", "3 дня назад", "в следующем году"]
  {
    assert!(h.find(Role::StaticText, s).is_some(), "no {s:?} in\n{}", h.a11y());
  }

  h.app_mut().now = None;
  h.redraw();
  h.frame();
  assert!(h.wait(Duration::from_millis(1100)) >= 1, "a second on, a frame");
}

/// The popover opens under its button with the field focused, in both looks, and Return in the
/// field renames the button and closes it.
#[test]
fn the_popover_renames() {
  for (look, _) in LOOKS {
    let mut h = on("Popover", look);
    let them = find(&h, Role::Button, "Untitled");
    assert!(h.act(them, Action::Press));
    h.frame();
    h.frame();
    let (b, card) = (h.rect(them).unwrap(), h.rect(them.key("popover")).unwrap());
    assert!(card.y > b.y + b.h && card.x < b.x + b.w / 2.0 && card.x + card.w > b.x + b.w / 2.0);
    if let Some(dir) = std::env::var_os("NIMBO_SHOTS") {
      h.shot(&PathBuf::from(dir).join(format!("popover-{look:?}.png"))).unwrap();
    }

    h.type_text("Notes");
    h.key(NamedKey::Enter, Modifiers::empty());
    h.frame();
    assert!(!h.app().naming);
    assert_eq!(h.app().new_name, "Notes");
  }
}

/// The monospaced digits block: in its monospaced column `1,111.11` is as wide as `8,888.88` and
/// the amounts end in line; in the proportional one, on macOS (SF Pro's digits are proportional),
/// the ones are narrower.
#[test]
fn monospaced_digits_line_up_their_amounts() {
  let h = gallery(page("Monospaced digits"), true);
  let texts = h.find_all(Role::StaticText);
  let at = |s: &str| texts.iter().filter(|n| n.name == s).map(|n| n.rect).collect::<Vec<_>>();
  let (ones, eights) = (at("1,111.11"), at("8,888.88"));
  assert!(ones.len() == 2 && eights.len() == 2, "{}", h.a11y());
  assert!((ones[1].w - eights[1].w).abs() < 0.01, "{ones:?} {eights:?}");
  assert!((ones[1].x + ones[1].w - eights[1].x - eights[1].w).abs() < 0.01);
  assert!(cfg!(not(target_os = "macos")) || eights[0].w - ones[0].w > 2.0, "{ones:?} {eights:?}");
}

/// The bar under the pointer stands out with its figure over it; the line chart reads the time
/// and the value where the pointer is on its axes.
#[test]
fn a_chart_shows_what_is_under_the_pointer() {
  for (name, id) in [("Bar chart", "hours"), ("Line chart", "readings")] {
    for (look, _) in LOOKS {
      let mut h = on(name, look);
      let r = h.rect(Id::of(id)).unwrap_or_else(|| panic!("no {id}"));
      let before = h.render();

      h.move_to(r.x + r.w * 0.62, r.y + r.h * 0.6);
      h.frame();
      let picked = if id == "hours" { h.app().hour } else { h.app().reading };
      assert!(picked.is_some(), "{name}");

      // A callout, or readings on the axes and a crosshair: more than a bar's dimming.
      let after = h.render();
      let (xs, ys) = ((0..r.w as usize).step_by(2), (0..r.h as usize).step_by(2));
      let at = |x: usize, y: usize| (r.x + x as f32, r.y + y as f32);
      let changed = ys
        .flat_map(|y| xs.clone().map(move |x| at(x, y)))
        .filter(|(x, y)| diff(after.pixel(*x, *y), before.pixel(*x, *y)) > 60)
        .count();
      assert!(changed > 40, "{name}: {changed}");
    }
  }
}
