// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The menu bar: an NSMenu built from the bar's model ([crate::commands]), the standard items on
//! AppKit's own actions, sent to the first responder (Edit's to our view, which runs the command
//! their key would: [super::view]), the app's items to the app delegate's `chosen:`; AppKit fills
//! Services, the Window menu and Help's search, and enables the items as they can act. About
//! goes to the delegate's `about:`, which shows AppKit's standard panel with the app's version
//! and credits ([about]).

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker, sel};
use objc2_app_kit::{
  NSAboutPanelOptionApplicationVersion, NSAboutPanelOptionCredits, NSAboutPanelOptionVersion,
  NSApplication, NSColor, NSFont, NSFontAttributeName, NSForegroundColorAttributeName,
  NSLinkAttributeName, NSMenu, NSMenuItem, NSMutableParagraphStyle, NSParagraphStyleAttributeName,
  NSTextAlignment,
};
use objc2_foundation::{
  NSAttributedString, NSAttributedStringKey, NSDictionary, NSMutableAttributedString, NSString,
  NSURL,
};

use super::app::menu::{chooses, fill};
use crate::commands::{Bar, Standard};
use crate::keys::Command;
use crate::{AppInfo, Credit};

/// The bar of `bar`: Quit, About and the app's items go to `delegate`, which has `quit:`,
/// `about:` and `chosen:`.
pub fn menu(
  mtm: MainThreadMarker,
  (menu, standard): Bar,
  delegate: &AnyObject,
) -> Retained<NSMenu> {
  let ns_app = NSApplication::sharedApplication(mtm);
  let bar = NSMenu::new(mtm);
  let chosen = chooses(delegate);
  fill(mtm, &bar, &menu.items, &|item, n| match standard[n] {
    Some(s) => set(mtm, &ns_app, item, s, delegate),
    // A disabled item has no action: AppKit enables the bar's items that have one.
    None if item.isEnabled() => chosen(item, n),
    None => {}
  });
  for menu in bar.itemArray().iter().filter_map(|m| m.submenu()) {
    menu.setAutoenablesItems(true);
  }

  let last = |back: isize| bar.itemAtIndex(bar.numberOfItems() - 1 - back)?.submenu();
  ns_app.setWindowsMenu(last(1).as_deref());
  ns_app.setHelpMenu(last(0).as_deref());
  bar
}

/// Gives a standard item its action: to the first responder (a window, our view, the app) unless
/// it is Quit or About, which go to `delegate`; Services gets the menu AppKit fills.
fn set(
  mtm: MainThreadMarker,
  ns_app: &NSApplication,
  item: &NSMenuItem,
  s: Standard,
  delegate: &AnyObject,
) {
  use Standard as S;
  let action = match s {
    S::About => sel!(about:),
    S::Services => {
      let services = NSMenu::new(mtm);
      item.setSubmenu(Some(&services));
      return ns_app.setServicesMenu(Some(&services));
    }
    S::Hide => sel!(hide:),
    S::HideOthers => sel!(hideOtherApplications:),
    S::ShowAll => sel!(unhideAllApplications:),
    S::Quit => sel!(quit:),
    S::Close => sel!(performClose:),
    S::Edit(Command::Undo) => sel!(undo:),
    S::Edit(Command::Redo) => sel!(redo:),
    S::Edit(Command::Cut) => sel!(cut:),
    S::Edit(Command::Copy) => sel!(copy:),
    S::Edit(Command::Paste) => sel!(paste:),
    S::Edit(Command::SelectAll) => sel!(selectAll:),
    S::Edit(_) => return,
    S::FullScreen => sel!(toggleFullScreen:),
    S::Minimize => sel!(performMiniaturize:),
    S::Zoom => sel!(performZoom:),
    S::BringAllToFront => sel!(arrangeInFront:),
  };
  // SAFETY: AppKit's actions, sent along the responder chain; Quit's and About's to the
  // delegate, which has them and lives as long as the app.
  unsafe {
    item.setAction(Some(action));
    if matches!(s, S::Quit | S::About) {
      item.setTarget(Some(delegate));
    }
  }
}

/// AppKit's About panel: the bundle's name and icon, [AppInfo::version] (else the bundle's) once,
/// an empty Version dropping the build AppKit adds in parentheses, and [AppInfo::credits],
/// translated now.
pub fn about(mtm: MainThreadMarker, info: &AppInfo) {
  let empty = NSString::new();
  let version = info.get_version().map(NSString::from_str);
  let credits = (!info.get_credits().is_empty()).then(|| credits(info.get_credits()));
  // SAFETY: AppKit's keys, static strings.
  let keys = unsafe {
    (NSAboutPanelOptionVersion, NSAboutPanelOptionApplicationVersion, NSAboutPanelOptionCredits)
  };
  let mut options: Vec<(&NSString, &AnyObject)> = vec![(keys.0, empty.as_ref())];
  options.extend(version.as_deref().map(|v| (keys.1, v.as_ref())));
  options.extend(credits.as_deref().map(|c| (keys.2, c.as_ref())));

  let (keys, values): (Vec<_>, Vec<_>) = options.into_iter().unzip();
  let options = NSDictionary::from_slices(&keys, &values);
  // SAFETY: AppKit's keys with the values they take: strings, an attributed string.
  unsafe {
    NSApplication::sharedApplication(mtm).orderFrontStandardAboutPanelWithOptions(&options)
  };
}

/// The credits as the About panel shows them, centred in the small system font: each name in
/// bold, a link to its page (in the colour the panel gives links), what it gives under it in the
/// secondary label colour, and a little room above each name but the first.
fn credits(credits: &[Credit]) -> Retained<NSAttributedString> {
  type Attrs<'a> = [(&'a NSAttributedStringKey, &'a AnyObject)];
  let size = NSFont::smallSystemFontSize();
  let paragraph = |before: f64| {
    let p = NSMutableParagraphStyle::new();
    p.setAlignment(NSTextAlignment::Center);
    p.setParagraphSpacingBefore(before);
    p
  };
  let (tight, apart) = (paragraph(0.0), paragraph((size * 0.6).round()));
  let (bold, regular) = (NSFont::boldSystemFontOfSize(size), NSFont::systemFontOfSize(size));
  let (label, secondary) = (NSColor::labelColor(), NSColor::secondaryLabelColor());
  // SAFETY: AppKit's attribute keys, static strings.
  let (font, color, para, link) = unsafe {
    (
      NSFontAttributeName,
      NSForegroundColorAttributeName,
      NSParagraphStyleAttributeName,
      NSLinkAttributeName,
    )
  };

  let out = NSMutableAttributedString::new();
  let run = |text: &str, attrs: &Attrs| {
    let (keys, values): (Vec<_>, Vec<_>) = attrs.iter().copied().unzip();
    let attrs = NSDictionary::from_slices(&keys, &values);
    let text = NSString::from_str(text);
    // SAFETY: AppKit's attribute keys with the values they take: a font, a colour, a paragraph
    // style, a URL.
    let run = unsafe {
      NSAttributedString::initWithString_attributes(
        NSAttributedString::alloc(),
        &text,
        Some(&attrs),
      )
    };
    out.appendAttributedString(&run);
  };

  let what: &Attrs =
    &[(font, regular.as_ref()), (color, secondary.as_ref()), (para, tight.as_ref())];
  for (i, c) in credits.iter().enumerate() {
    if i > 0 {
      run("\n", what);
    }

    let style = if i == 0 { &tight } else { &apart };
    let url = NSURL::URLWithString(&NSString::from_str(c.url));
    let mut name: Vec<_> =
      vec![(font, bold.as_ref()), (color, label.as_ref()), (para, style.as_ref())];
    name.extend(url.as_deref().map(|u| (link, u.as_ref())));
    run(&c.name, &name);
    run(&format!("\n{}", c.what), what);
  }

  out.into_super()
}

#[cfg(test)]
mod tests {
  use objc2_foundation::NSRange;

  use super::*;
  use crate::Localized;

  /// The credits read a name, then what it gives, a paragraph each; each name and only the name
  /// links to its page.
  #[test]
  fn credits_link_each_name() {
    const CREDITS: [Credit; 2] = [
      Credit::new(Localized::new("serde"), Localized::new("Settings files"), "https://serde.rs/"),
      Credit::new(
        Localized::new("The icons"),
        Localized::new("By their designers"),
        "https://a.b/",
      ),
    ];
    let text = credits(&CREDITS);
    assert_eq!(text.string().to_string(), "serde\nSettings files\nThe icons\nBy their designers");

    let link = |at: usize| {
      let mut range = NSRange::new(0, 0);
      // SAFETY: a static key; `at` is inside the string; the range is written back.
      let url =
        unsafe { text.attribute_atIndex_effectiveRange(NSLinkAttributeName, at, &mut range) };
      let url = url.and_then(|u| u.downcast::<NSURL>().ok()?.absoluteString());
      (url.map(|u| u.to_string()), range)
    };
    assert_eq!(link(0), (Some("https://serde.rs/".into()), NSRange::new(0, 5)));
    assert_eq!(link(6).0, None, "what it gives");
    assert_eq!(link(21), (Some("https://a.b/".into()), NSRange::new(21, 9)));
  }
}
