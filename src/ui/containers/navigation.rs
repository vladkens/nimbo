// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Pages pushed inside a view, as SwiftUI's `NavigationStack(path:)` on the Mac: a root (a list
//! of documents) and over it the page of the path's last value (one document), which starts with
//! its bar ([Ui::navigation_bar]): a back button, its title and its actions.
//!
//! ```ignore
//! ui.id("documents").navigation_stack(&self.path.clone(), |ui| match self.path.last().copied() {
//!   None => self.list(ui), // a row's click: self.path.push(row)
//!   Some(d) => {
//!     if ui.navigation_bar(&self.titles[d], |ui| _ = ui.button("Copy")).clicked {
//!       self.path.pop();
//!     }
//!     self.page(ui, d);
//!   }
//! });
//! ```
//!
//! The app keeps the path, as SwiftUI's binding: it pushes a value when a row is clicked
//! (`NavigationLink(value:)`) and pops one when the back button is, or when the page's subject
//! goes (deleted), and replaces it to open another (`path = vec![d]`). A page is the path up to
//! it, as SwiftUI's: only the one on top is built; the pages under it keep their state (a list's
//! scroll offset and selection) by being retained ([Ui::retain]), as a tab view's hidden pages
//! do, and the one a pop uncovers gets back the focus it had when the page over it was pushed.
//! A page popped or replaced drops its state, so shown again it starts afresh. A page shows at
//! once, as a toolbar tab's does.

use std::hash::Hash;

use crate::ui::icon::Icon;
use crate::ui::{Align, Content, Id, InnerResponse, Response, Style, TextStyle, Ui, grow};

/// Between the back button, the title and the actions.
const GAP: f32 = 10.0;

/// What a stack keeps between frames: the pages it showed, the root first, each with the focus it
/// had when the page over it was pushed.
#[derive(Default)]
struct Stack {
  pages: Vec<(Id, Option<Id>)>,
}

impl Ui<'_> {
  /// A stack of pages over its root, as SwiftUI's `NavigationStack(path:)`: `path` is the app's
  /// (a copy, as `content` pushes to it). `content` builds the page on top in a column that grows,
  /// keyed by the path up to it (`id.key(&path[..n])` for the page `n` deep); the pages under it
  /// keep their state, and the one a pop uncovers gets back the focus it had.
  pub fn navigation_stack<K: Hash, R>(
    &mut self,
    path: &[K],
    content: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<R> {
    let (id, focus) = (self.take_id(), self.focus_id());
    let last = std::mem::take(&mut self.state::<Stack>(id).pages);
    let at = |p: Id| last.iter().position(|l| l.0 == p);
    // A page keeps the focus it had when covered; the top keeps the focus now, for a push.
    let page = |d: usize| {
      let p = id.key(&path[..d]);
      (p, at(p).and_then(|i| if i + 1 == last.len() { focus } else { last[i].1 }))
    };

    let pages: Vec<(Id, Option<Id>)> = (0..=path.len()).map(page).collect();
    let top = pages[path.len()].0;
    if let Some(i) = at(top)
      && i + 1 < last.len()
      && let Some(back) = last[i].1
    {
      self.focus(Some(back));
    }

    for &(p, _) in &pages[..path.len()] {
      self.retain(p);
    }

    self.state::<Stack>(id).pages = pages;
    self.with_id(top).col(Style::new().size(grow(), grow()), content)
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
    let back = self.with_id(id).row(bar, |ui| {
      let back = ui.with_id(id.key("back")).button(Icon::CHEVRON_LEFT);
      ui.col(Style::new().w(grow()).min_w(0.0), |ui| title.into().build(ui, style));
      actions(ui);
      back
    });
    back.inner
  }
}

#[cfg(test)]
mod tests {
  use crate::a11y::Role;
  use crate::app::App;
  use crate::scene::Size;
  use crate::ui::input::ScrollState;
  use crate::ui::{Id, Style, Ui, grow, px};
  use crate::{Harness, Modifiers};

  /// A list of two documents in a scroll area; a document's page, a scroll area too, under its bar.
  #[derive(Default)]
  struct Documents {
    path: Vec<usize>,
  }

  impl App for Documents {
    fn view(&mut self, ui: &mut Ui) {
      let path = &mut self.path;
      let tall = Style::new().size(px(10.0), px(1000.0));
      ui.id("nav").navigation_stack(&path.clone(), |ui| match path.last().copied() {
        None => {
          _ = ui.id("list").scroll_area(Style::new().size(grow(), grow()), |ui| {
            for d in 0..2 {
              if ui.id(("row", d)).button("Open").clicked {
                path.push(d);
              }
            }

            ui.el(tall);
          })
        }
        Some(_) => {
          if ui.id("bar").navigation_bar("Report", |_| {}).clicked {
            path.pop();
          }

          ui.scroll_area(Style::new().size(grow(), grow()), |ui| _ = ui.el(tall));
        }
      });
    }
  }

  /// A document's page's scroll area, the page's second element.
  fn page(d: usize) -> Id {
    Id::of("nav").key(&[d][..]).nth(1)
  }

  fn harness() -> Harness<Documents> {
    Harness::new(Documents::default(), Size::new(300.0, 200.0), 1.0)
  }

  fn scroll_to(h: &mut Harness<Documents>, id: Id, y: f64) {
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
    assert!(h.rect(list).is_none() && h.rect(page(1)).is_some());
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
    h.click_id(Id::of(("row", 0usize)));
    h.frame();
    scroll_to(&mut h, page(0), 60.0);
    assert_eq!(h.scroll(page(0)).unwrap().offset.y, 60.0);

    h.click_id(Id::of("bar").key("back"));
    h.frame();
    h.redraw();
    h.frame();
    h.click_id(Id::of(("row", 0usize)));
    h.frame();
    assert_eq!(h.scroll(page(0)).unwrap().offset.y, 0.0);
  }

  /// Another document opened over the one shown (the path replaced) is a page of its own: it
  /// starts at its top, and the one it replaced drops its state.
  #[test]
  fn a_replaced_page_starts_afresh() {
    let mut h = harness();
    h.click_id(Id::of(("row", 0usize)));
    h.frame();
    scroll_to(&mut h, page(0), 60.0);

    h.app_mut().path = vec![1];
    h.redraw();
    h.frame();
    assert_eq!(h.scroll(page(1)).unwrap().offset.y, 0.0);
    h.redraw();
    h.frame();
    h.app_mut().path = vec![0];
    h.redraw();
    h.frame();
    assert_eq!(h.scroll(page(0)).unwrap().offset.y, 0.0);
  }
}
