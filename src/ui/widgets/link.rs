// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The link: text that acts on a click, over the button behaviour.

use crate::scene::mix;
use crate::text::Font;
use crate::ui::{ControlSize, Response, Role, Style, Ui};

impl Ui<'_> {
  /// Text that acts on a click, a footer's "Check for updates", as SwiftUI's `Link`: in the link
  /// colour ([crate::Theme::link]), the text colour under the pointer where the theme hovers
  /// controls ([crate::Theme::hover_all]); its font at the control size ([Ui::control_size]).
  pub fn link(&mut self, label: &str) -> Response {
    let t = self.theme();
    let font = match self.environment_value::<ControlSize>() {
      ControlSize::Small => t.small,
      ControlSize::Regular => t.font,
      ControlSize::Large => Font { size: t.font.size + 2.0, ..t.font },
    };

    let style = t.label().font(font).color(t.link);
    let id = self.take_id();
    let b = self.button_behavior(id);
    self.a11y(id, Role::Link);
    let hot = self.ctl_hot(id, b.hovered);
    let text = style.color(mix(style.color, t.text, hot));
    let s = self.dim_style(Style::new().radius(3.0), b.disabled);
    let mut r = self.control(&b).row(s, |ui| ui.text(label, text)).response;
    r.clicked = b.clicked;
    r
  }
}

#[cfg(test)]
mod tests {
  use crate::scene::Size;
  use crate::ui::{ControlSize, Id, Ui};
  use crate::{App, Harness};

  struct Links;

  impl App for Links {
    fn view(&mut self, ui: &mut Ui) {
      for size in [ControlSize::Small, ControlSize::Regular, ControlSize::Large] {
        ui.control_size(size).id(("link", size as usize)).link("Show in Finder");
      }
    }
  }

  /// A link's text follows the control size, as SwiftUI's `Link` under `.controlSize`.
  #[test]
  fn a_links_font_follows_the_control_size() {
    let mut h = Harness::new(Links, Size::new(300.0, 200.0), 1.0);
    h.frame();
    let w = |i: usize| h.rect(Id::of(("link", i))).unwrap().w;
    assert!(w(0) < w(1) && w(1) < w(2), "{} {} {}", w(0), w(1), w(2));
  }
}
