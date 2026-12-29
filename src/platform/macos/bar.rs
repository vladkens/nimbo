// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The menu bar: an NSMenu built from the bar's model ([crate::commands]), the standard items on
//! AppKit's own actions, sent to the first responder (Edit's to our view, which runs the command
//! their key would: [super::view]), the app's items to the app delegate's `chosen:`; AppKit fills
//! Services, the Window menu and Help's search, and enables the items as they can act. About
//! goes to the delegate's `about:`, which shows AppKit's standard panel with the app's version
//! and credits ([about]).

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, MainThreadMarker, Message, class, msg_send, sel};
use objc2_app_kit::{
  NSAboutPanelOptionApplicationIcon, NSAboutPanelOptionApplicationVersion,
  NSAboutPanelOptionCredits, NSAboutPanelOptionVersion, NSApplication, NSColor, NSCursor,
  NSCursorAttributeName, NSFont, NSFontAttributeName, NSForegroundColorAttributeName,
  NSLinkAttributeName, NSMenu, NSMenuItem, NSMutableParagraphStyle, NSParagraphStyleAttributeName,
  NSTextAlignment, NSView,
};
use objc2_foundation::{
  NSAttributedString, NSDictionary, NSMutableAttributedString, NSObjectProtocol, NSRange, NSString,
  NSURL,
};

use super::app::icon;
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

/// AppKit's About panel: the bundle's name, the app's icon ([icon]), [AppInfo::version] (else the
/// bundle's) once, an empty Version dropping the build AppKit adds in parentheses, and
/// [AppInfo::credits], translated now, their links in the link colour but not underlined
/// ([calm_links]).
pub fn about(mtm: MainThreadMarker, info: &AppInfo) {
  let empty = NSString::new();
  let version = info.get_version().map(NSString::from_str);
  let credits = (!info.get_credits().is_empty()).then(|| credits(info.get_credits()));
  let icon = icon();
  // SAFETY: AppKit's keys, static strings.
  let keys = unsafe {
    (
      NSAboutPanelOptionVersion,
      NSAboutPanelOptionApplicationVersion,
      NSAboutPanelOptionCredits,
      NSAboutPanelOptionApplicationIcon,
    )
  };
  let mut options: Vec<(&NSString, &AnyObject)> = vec![(keys.0, empty.as_ref())];
  options.extend(version.as_deref().map(|v| (keys.1, v.as_ref())));
  options.extend(credits.as_deref().map(|c| (keys.2, c.as_ref())));
  options.extend(icon.as_deref().map(|i| (keys.3, i.as_ref())));

  let (keys, values): (Vec<_>, Vec<_>) = options.into_iter().unzip();
  let options = NSDictionary::from_slices(&keys, &values);
  let ns_app = NSApplication::sharedApplication(mtm);
  // SAFETY: AppKit's keys with the values they take: strings, an attributed string, an image.
  unsafe { ns_app.orderFrontStandardAboutPanelWithOptions(&options) };
  if let Some(credits) = credits {
    calm_links(&ns_app, &credits.string());
  }
}

/// The credits as the About panel shows them: a paragraph each, centred in the small system font
/// and the secondary label colour, a little apart; each credit's names link to their pages.
fn credits(credits: &[Credit]) -> Retained<NSAttributedString> {
  let size = NSFont::smallSystemFontSize();
  let paragraph = |before: f64| {
    let p = NSMutableParagraphStyle::new();
    p.setAlignment(NSTextAlignment::Center);
    p.setParagraphSpacingBefore(before);
    p
  };
  let (tight, apart) = (paragraph(0.0), paragraph((size * 0.5).round()));
  let (font, secondary) = (NSFont::systemFontOfSize(size), NSColor::secondaryLabelColor());
  // SAFETY: AppKit's attribute keys, static strings.
  let keys =
    unsafe { (NSFontAttributeName, NSForegroundColorAttributeName, NSParagraphStyleAttributeName) };

  let out = NSMutableAttributedString::new();
  for (i, c) in credits.iter().enumerate() {
    let text = format!("{}{}", if i == 0 { "" } else { "\n" }, c.text);
    let style = if i == 0 { &tight } else { &apart };
    let values: [&AnyObject; 3] = [font.as_ref(), secondary.as_ref(), style.as_ref()];
    let attrs = NSDictionary::from_slices(&[keys.0, keys.1, keys.2], &values);
    let at = out.length();
    // SAFETY: AppKit's attribute keys with the values they take: a font, a colour, a paragraph
    // style.
    let run = unsafe {
      NSAttributedString::initWithString_attributes(
        NSAttributedString::alloc(),
        &NSString::from_str(&text),
        Some(&attrs),
      )
    };
    out.appendAttributedString(&run);
    for &(name, url) in c.links {
      let (Some(start), Some(url)) =
        (text.find(name), NSURL::URLWithString(&NSString::from_str(url)))
      else {
        continue;
      };

      let utf16 = |s: &str| s.encode_utf16().count();
      let range = NSRange::new(at + utf16(&text[..start]), utf16(name));
      // SAFETY: a static key with the URL it takes, over a range of the string.
      unsafe { out.addAttribute_value_range(NSLinkAttributeName, &url, range) };
    }
  }

  out.into_super()
}

/// The links of the About panel's credits, found by their `text` among the app's windows: in the
/// link colour with the pointing hand, as AppKit gives them, but not underlined, which an
/// `NSTextView`'s link attributes are by default. A panel laid out otherwise keeps AppKit's.
fn calm_links(ns_app: &NSApplication, text: &NSString) {
  fn find(view: &NSView, text: &NSString) -> Option<Retained<NSView>> {
    if view.isKindOfClass(class!(NSTextView)) {
      // SAFETY: an `NSTextView`'s `string`, an NSString.
      let shown: Retained<NSString> = unsafe { msg_send![view, string] };
      if shown.isEqualToString(text) {
        return Some(view.retain());
      }
    }

    view.subviews().iter().find_map(|v| find(&v, text))
  }

  let view = ns_app.windows().iter().find_map(|w| find(&*w.contentView()?, text));
  let Some(view) = view else { return };
  // SAFETY: AppKit's attribute keys, static strings.
  let keys = unsafe { [NSForegroundColorAttributeName, NSCursorAttributeName] };
  let (color, hand) = (NSColor::linkColor(), NSCursor::pointingHandCursor());
  let values: [&AnyObject; 2] = [color.as_ref(), hand.as_ref()];
  let attrs = NSDictionary::from_slices(&keys, &values);
  // SAFETY: an `NSTextView`'s link attributes, a dictionary of attributes and their values.
  let _: () = unsafe { msg_send![&*view, setLinkTextAttributes: &*attrs] };
}

#[cfg(test)]
mod tests {
  use objc2_app_kit::NSFontDescriptorSymbolicTraits;

  use super::*;
  use crate::Localized;

  /// The credits read a paragraph each, in the small system font and the secondary colour; each
  /// name links to its page where the text has it, a name it lacks nowhere.
  #[test]
  fn credits_link_their_names() {
    const CREDITS: [Credit; 2] = [
      Credit::new(
        Localized::new("Settings read by serde, ünïcode."),
        &[("serde", "https://serde.rs/"), ("toml", "https://toml.io/")],
      ),
      Credit::new(Localized::new("Иконки: Lucide."), &[("Lucide", "https://lucide.dev/")]),
    ];
    let text = credits(&CREDITS);
    let plain = "Settings read by serde, ünïcode.\nИконки: Lucide.";
    assert_eq!(text.string().to_string(), plain);

    let link = |at: usize| {
      let mut range = NSRange::new(0, 0);
      // SAFETY: a static key; `at` is inside the string; the range is written back.
      let url =
        unsafe { text.attribute_atIndex_effectiveRange(NSLinkAttributeName, at, &mut range) };
      let url = url.and_then(|u| u.downcast::<NSURL>().ok()?.absoluteString());
      (url.map(|u| u.to_string()), range)
    };
    assert_eq!(link(17), (Some("https://serde.rs/".into()), NSRange::new(17, 5)));
    assert_eq!(link(0).0, None, "the text around it");
    assert_eq!(link(41), (Some("https://lucide.dev/".into()), NSRange::new(41, 6)), "UTF-16");

    // SAFETY: static keys; the index is inside the string.
    let (font, color) = unsafe {
      let attr = |key| text.attribute_atIndex_effectiveRange(key, 41, std::ptr::null_mut());
      (attr(NSFontAttributeName), attr(NSForegroundColorAttributeName))
    };
    let font = font.and_then(|f| f.downcast::<NSFont>().ok()).unwrap();
    assert_eq!(font.pointSize(), NSFont::smallSystemFontSize());
    assert!(
      !font.fontDescriptor().symbolicTraits().contains(NSFontDescriptorSymbolicTraits::TraitBold)
    );
    let color = color.and_then(|c| c.downcast::<NSColor>().ok()).unwrap();
    assert_eq!(color, NSColor::secondaryLabelColor(), "a name too");
  }
}
