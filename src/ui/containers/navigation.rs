// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Pages pushed inside a view, as SwiftUI's `NavigationStack(path:)` on the Mac: a root (a list
//! of meetings) and over it the page of the path's last value (one meeting), which starts with
//! its bar ([Ui::navigation_bar]): a back button, its title and its actions.
//!
//! ```ignore
//! ui.id("meetings").navigation_stack(self.path.len(), |ui| match self.path.last().copied() {
//!   None => self.list(ui), // a row's click: self.path.push(row)
//!   Some(m) => {
//!     if ui.navigation_bar(&self.titles[m], |ui| _ = ui.button("Copy")).clicked {
//!       self.path.pop();
//!     }
//!     self.page(ui, m);
//!   }
//! });
//! ```
//!
//! The app keeps the path, as SwiftUI's binding: it pushes a value when a row is clicked
//! (`NavigationLink(value:)`) and pops one when the back button is, or when the page's subject
//! goes (deleted). Only the page on top is built; the pages under it keep their state (a list's
//! scroll offset and selection) by being retained ([Ui::retain]), as a tab view's hidden pages
//! do, and the one a pop uncovers gets back the focus it had when the page over it was pushed.
//! A page popped drops its state, so pushed again it starts afresh. A page shows at once, as a
//! toolbar tab's does.

use crate::ui::icon::Icon;
use crate::ui::{Align, Content, Id, Response, Style, TextStyle, Ui, grow};

/// Between the back button, the title and the actions.
const GAP: f32 = 10.0;

/// What a stack keeps between frames: the focus each page under the top one had when the page
/// over it was pushed, the root's first.
#[derive(Default)]
struct Stack {
  focus: Vec<Option<Id>>,
}

impl Ui<'_> {
  /// A stack of pages `depth` deep over its root (the length of the app's path: 0 shows the
  /// root), as SwiftUI's `NavigationStack(path:)`: `content` builds the page on top, the root or
  /// the page of the path's last value, in a column that grows, keyed by its depth
  /// (`id.key(depth)`). The pages under it keep their state; the page a pop uncovers gets back the
  /// focus it had when the page over it was pushed.
  pub fn navigation_stack<R>(
    &mut self,
    depth: usize,
    content: impl FnOnce(&mut Self) -> R,
  ) -> Response {
    let id = self.take_id();
    let mut s = std::mem::take(self.state::<Stack>(id));
    if depth > s.focus.len() {
      let focus = self.focus_id();
      s.focus.resize(depth, focus);
    } else if depth < s.focus.len() {
      let back = s.focus[depth];
      s.focus.truncate(depth);
      if back.is_some() {
        self.focus(back);
      }
    }

    *self.state::<Stack>(id) = s;
    for d in 0..depth {
      self.retain(id.key(d));
    }

    self.with_id(id.key(depth)).col(Style::new().grow(), content)
  }

  /// The bar a pushed page starts with ([Ui::navigation_stack]), as a navigation stack's toolbar
  /// on the Mac: a back button (`id.key("back")`, [Icon::CHEVRON_LEFT] in the environment's
  /// button style, read as "Back"), the page's `title` beside it in the theme's bold, cut with
  /// "…" (a closure builds more in that style: a title over a subtitle), and what `actions`
  /// builds at the trailing end, all centred on the row. The response is the back button's: its
  /// click is the app's to pop the path.
  pub fn navigation_bar<'s>(
    &mut self,
    title: impl Into<Content<'s>>,
    actions: impl FnOnce(&mut Self),
  ) -> Response {
    let (t, id) = (self.theme(), self.take_id());
    let style = TextStyle::new(t.bold, t.text).line_limit(1);
    let bar = Style::new().w(grow()).gap(GAP).align(Align::Start, Align::Center);
    let mut back = Response::default();
    self.with_id(id).row(bar, |ui| {
      back = ui.with_id(id.key("back")).button(Icon::CHEVRON_LEFT);
      ui.col(Style::new().w(grow()).min_w(0.0), |ui| title.into().build(ui, style));
      actions(ui);
    });
    back
  }
}

#[cfg(test)]
mod tests {
  use crate::a11y::Role;
  use crate::app::App;
  use crate::scene::Size;
  use crate::ui::input::ScrollState;
  use crate::ui::{Id, Style, Ui, px};
  use crate::{Harness, Modifiers};

  /// A list of two meetings in a scroll area; a meeting's page, a scroll area too, under its bar.
  #[derive(Default)]
  struct Meetings {
    path: Vec<usize>,
  }

  impl App for Meetings {
    fn view(&mut self, ui: &mut Ui) {
      let path = &mut self.path;
      let tall = Style::new().w(px(10.0)).h(px(1000.0));
      ui.id("nav").navigation_stack(path.len(), |ui| match path.last().copied() {
        None => {
          _ = ui.id("list").scroll_area(Style::new().grow(), |ui| {
            for m in 0..2 {
              if ui.id(("row", m)).button("Open").clicked {
                path.push(m);
              }
            }

            ui.el(tall);
          })
        }
        Some(_) => {
          if ui.id("bar").navigation_bar("Standup", |_| {}).clicked {
            path.pop();
          }

          ui.id("page").scroll_area(Style::new().grow(), |ui| _ = ui.el(tall));
        }
      });
    }
  }

  fn harness() -> Harness<Meetings> {
    let mut h = Harness::new(Meetings::default(), Size::new(300.0, 200.0), 1.0);
    h.frame();
    h
  }

  fn scroll_to(h: &mut Harness<Meetings>, id: Id, y: f64) {
    h.rt.ui.store.raw::<ScrollState>(id).offset[1] = y;
    h.redraw();
    h.frame();
  }

  /// A row's push shows the page over the list, its back button read as "Back"; its click pops
  /// back to the list, which kept its scroll offset and gets back the focus it had.
  #[test]
  fn a_pushed_page_pops_back_to_the_list_as_it_was() {
    let mut h = harness();
    let (list, row) = (Id::of("list"), Id::of(("row", 1usize)));
    scroll_to(&mut h, list, 40.0);
    h.set_focus(Some(row));
    h.key(' ', Modifiers::empty());
    h.frame();
    assert_eq!(h.app().path, [1]);
    assert!(h.rect(list).is_none() && h.rect(Id::of("page")).is_some());
    assert!(h.find(Role::Button, "Back").is_some(), "{}", h.a11y());

    h.set_focus(None);
    h.click_id(Id::of("bar").key("back"));
    h.frame();
    assert_eq!(h.app().path, [0usize; 0]);
    assert_eq!(h.scroll(list).unwrap().offset.y, 40.0);
    assert_eq!(h.focus_id(), Some(row));
  }

  /// A popped page drops its state once the list shows: pushed again, it starts at its top.
  #[test]
  fn a_popped_page_starts_afresh() {
    let mut h = harness();
    let page = Id::of("page");
    h.click_id(Id::of(("row", 0usize)));
    h.frame();
    scroll_to(&mut h, page, 60.0);
    assert_eq!(h.scroll(page).unwrap().offset.y, 60.0);

    h.click_id(Id::of("bar").key("back"));
    h.frame();
    h.redraw();
    h.frame();
    h.click_id(Id::of(("row", 0usize)));
    h.frame();
    assert_eq!(h.scroll(page).unwrap().offset.y, 0.0);
  }
}
