// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What an element's builder returns: its [Response] (the pointer on it, the value a widget
//! edits), and a container's [InnerResponse], its response with what its closure returned.

use super::Id;
#[cfg(doc)]
use super::Ui;

/// What an interactive element got from the pointer, as its builder returns it. Hover and press
/// are known before building, from the last frame: query them first with [Ui::hovered] and
/// [Ui::pressed] to pick the element's style. [Ui::click] has the details of a click.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct Response {
  pub id: Id,
  pub hovered: bool,
  pub pressed: bool,
  pub focused: bool,
  /// Clicked with the left button; seen once.
  pub clicked: bool,
  /// The person changed the value a widget edits: a text field's text. A list's
  /// ([crate::ListResponse::changed]) hears the app's own changes of its selection too.
  pub changed: bool,
  /// Enter in a single-line text field.
  pub submitted: bool,
  /// Escape in a text field.
  pub cancelled: bool,
  /// A text field lost focus since the view last built it.
  pub blurred: bool,
}

/// A container's [Response] and what its closure returned (`inner`), as [Ui::row] and every
/// container whose closure builds its content return them (`None` inside for content shown at
/// times, a disclosure's or a menu's): a field's answer out of the column that sizes it. The two
/// are named apart (`.response.clicked`, `.inner.submitted`), so the container's flags are never
/// read for its content's.
///
/// ```ignore
/// let r = ui.col(Style::new().w(px(120.0)).gap(4.0), |ui| {
///   ui.text("Name", t.label());
///   ui.text_field(&mut self.name, "")
/// });
/// if r.inner.submitted { self.save() }
/// ```
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InnerResponse<R> {
  pub response: Response,
  pub inner: R,
}
