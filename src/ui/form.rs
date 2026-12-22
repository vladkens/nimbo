// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Settings windows in macOS 26 System Settings' look ([FormStyle::plates], measured from
//! its screenshots), as SwiftUI's `Form` with `.formStyle(.grouped)`: toolbar tabs of an icon
//! over a label ([Ui::toolbar_tabs]), and pages of sections ([Ui::form_section], SwiftUI's
//! `Section { } header: { } footer: { }`), each a bold header over a grey rounded plate of rows
//! and an optional grey footer under it. A row ([Ui::form_row], SwiftUI's `LabeledContent`) is
//! its label and a grey description under it at the left, both a text or what a closure builds
//! ([Content]: a name and badges, an ⓘ with [Ui::help] on it), the controls at the right, a
//! leading tile (letters or an icon) when it lists things, and a hairline above it inset from both
//! sides of the plate. A footer row under the last plate holds the page's buttons and a round "?"
//! that opens its help ([Ui::form_footer]). Rows pitch 36 points, 52 with a one-line
//! description, over [super::Sizes::PLATES]; draw it with [super::Theme::PLATES_LIGHT] or
//! [super::Theme::PLATES_DARK], or the OS's of the two ([super::Theme::system], the default).
//!
//! The controls keep their own width ([super::Dim::Rigid]) and sit at the row's right edge
//! whatever is beside them, centred on the row's height; the label and its description
//! take the rest and wrap onto as many lines as they need, the row growing taller, as System
//! Settings does.
//!
//! ```ignore
//! let fs = FormStyle::plates(&ui.theme());
//! ui.set_window_size(680.0, self.page.height());
//! ui.id("tabs").toolbar_tabs(&fs, &mut self.page, &[Tag::new(Page::General, "General").icon(Icon::GEAR), ..]);
//! ui.id(("page", self.page as u8)).form_scroll(&fs, Style::new().w(grow()).h(grow()), |ui| ui.col(fs.page(), |ui| {
//!   ui.form_section(&fs, "Startup", |ui| {
//!     let label = |ui: &mut Ui, s: TextStyle| {
//!       ui.text("On launch", s);
//!       ui.help("What opens when the app starts…").info_button();
//!     };
//!     ui.form_row(&fs, FormRow::new(label), |ui| ui.id("launch").picker(&mut self.launch, &LAUNCH));
//!     let row = FormRow::new("Language").caption("Applies after a restart.");
//!     ui.form_row(&fs, row, |ui| ui.picker(&mut self.lang, &LANGS));
//!   });
//!   ui.form_footer(&fs, |_| {});
//! }));
//! ```
//!
//! A disabled row ([Ui::disabled] on it) dims its label and disables every widget in it but its
//! ⓘ or warning mark, dimmed with it, whose tooltip reads all the same. A row marked invalid
//! ([Ui::invalid] on it) shows the message under its controls, its field in the theme's invalid
//! look, the controls and the label where they were, the row growing. The toolbar is a pick
//! ([Ui::pick_behavior]): a click, or the arrows while it has focus (Tab), choose a tab.

use std::cell::Cell;
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use super::a11y::LabeledPairRole;
use super::containers::popup::InFormRow;
use super::theme::Theme;
use super::widgets::MarkShift;
use super::{
  Align, Content, Cursor, Enabled, Icon, Id, InnerResponse, Invalid, Response, Role, Shadow, State,
  Style, Tag, TextStyle, Transition, Ui, grow, px, rigid,
};
use crate::locale::Localized;
use crate::scene::{Color, Frame, Point, Quad, Rect, alpha, mix, rgb};
use crate::text::{Font, Weight};

/// A settings window's look; see the module's docs. Read and changed as the theme is:
/// `FormStyle::plates(t).with_inset([0.0, 0.0])`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormStyle {
  pub(crate) head: TextStyle,
  pub(crate) note: TextStyle,
  pub(crate) head_pad: [f32; 4],
  pub(crate) subtitle: TextStyle,
  pub(crate) subtitle_gap: f32,
  pub(crate) foot_pad: [f32; 4],
  pub(crate) group: Style,
  pub(crate) row: Style,
  pub(crate) pad_y: f32,
  pub(crate) gap: f32,
  pub(crate) divider: Color,
  pub(crate) hairline: f32,
  pub(crate) inset: [f32; 2],
  pub(crate) label: TextStyle,
  pub(crate) caption: TextStyle,
  pub(crate) tile: Style,
  pub(crate) tile_x: f32,
  pub(crate) tile_text: TextStyle,
  pub(crate) tile_icon: f32,
  pub(crate) page: Style,
  pub(crate) toolbar: Style,
  pub(crate) title: TextStyle,
  pub(crate) tab: Style,
  pub(crate) tab_text: TextStyle,
  pub(crate) tab_icon: f32,
  pub(crate) tab_stroke: f32,
  pub(crate) tab_on: Style,
  pub(crate) tab_glass: Option<Glass>,
  pub(crate) footer: Style,
  pub(crate) bg: Color,
  pub(crate) fade: f32,
}

impl FormStyle {
  /// A section's title, and the note at its right ("4 files · 2.2 GB").
  pub const fn head(&self) -> TextStyle {
    self.head
  }

  pub const fn with_head(self, head: TextStyle) -> Self {
    Self { head, ..self }
  }

  pub const fn note(&self) -> TextStyle {
    self.note
  }

  pub const fn with_note(self, note: TextStyle) -> Self {
    Self { note, ..self }
  }

  /// Around a section's title: top, right, bottom, left; in by the row's padding, so the title
  /// lines up with the labels. The page's first section has no top.
  pub const fn head_pad(&self) -> [f32; 4] {
    self.head_pad
  }

  pub const fn with_head_pad(self, head_pad: [f32; 4]) -> Self {
    Self { head_pad, ..self }
  }

  /// A grey line under a section's title in its header ([Section]), this far below it.
  pub const fn subtitle(&self) -> TextStyle {
    self.subtitle
  }

  pub const fn with_subtitle(self, subtitle: TextStyle) -> Self {
    Self { subtitle, ..self }
  }

  pub const fn subtitle_gap(&self) -> f32 {
    self.subtitle_gap
  }

  pub const fn with_subtitle_gap(self, subtitle_gap: f32) -> Self {
    Self { subtitle_gap, ..self }
  }

  /// Around a section's footer ([Section::footer]): top, right, bottom, left.
  pub const fn foot_pad(&self) -> [f32; 4] {
    self.foot_pad
  }

  pub const fn with_foot_pad(self, foot_pad: [f32; 4]) -> Self {
    Self { foot_pad, ..self }
  }

  /// A section's plate of rows: fill and radius.
  pub const fn group(&self) -> Style {
    self.group
  }

  pub const fn with_group(self, group: Style) -> Self {
    Self { group, ..self }
  }

  /// A row's box: least height (the hairline over its top), padding at the sides, gap between
  /// the tile, the label and the controls.
  pub const fn row(&self) -> Style {
    self.row
  }

  pub const fn with_row(self, row: Style) -> Self {
    Self { row, ..self }
  }

  /// Above and below the label and its description; the controls centre on the label's first
  /// line, as far from the row's top.
  pub const fn pad_y(&self) -> f32 {
    self.pad_y
  }

  pub const fn with_pad_y(self, pad_y: f32) -> Self {
    Self { pad_y, ..self }
  }

  /// Between the controls at a row's right.
  pub const fn gap(&self) -> f32 {
    self.gap
  }

  pub const fn with_gap(self, gap: f32) -> Self {
    Self { gap, ..self }
  }

  /// The hairline above every row but the first: its colour and thickness, in from the plate's
  /// left and right.
  pub const fn divider(&self) -> Color {
    self.divider
  }

  pub const fn with_divider(self, divider: Color) -> Self {
    Self { divider, ..self }
  }

  pub const fn hairline(&self) -> f32 {
    self.hairline
  }

  pub const fn with_hairline(self, hairline: f32) -> Self {
    Self { hairline, ..self }
  }

  pub const fn inset(&self) -> [f32; 2] {
    self.inset
  }

  pub const fn with_inset(self, inset: [f32; 2]) -> Self {
    Self { inset, ..self }
  }

  /// The label; it wraps (`label.line_limit(1)` keeps one line).
  pub const fn label(&self) -> TextStyle {
    self.label
  }

  pub const fn with_label(self, label: TextStyle) -> Self {
    Self { label, ..self }
  }

  /// The grey description under a label; it wraps.
  pub const fn caption(&self) -> TextStyle {
    self.caption
  }

  pub const fn with_caption(self, caption: TextStyle) -> Self {
    Self { caption, ..self }
  }

  /// A row's leading tile ([FormRow::tile]): its box, centred in the row, [FormStyle::tile_x] in
  /// from the plate; its text, and an icon's size (in the text's colour).
  pub const fn tile(&self) -> Style {
    self.tile
  }

  pub const fn with_tile(self, tile: Style) -> Self {
    Self { tile, ..self }
  }

  pub const fn tile_x(&self) -> f32 {
    self.tile_x
  }

  pub const fn with_tile_x(self, tile_x: f32) -> Self {
    Self { tile_x, ..self }
  }

  pub const fn tile_text(&self) -> TextStyle {
    self.tile_text
  }

  pub const fn with_tile_text(self, tile_text: TextStyle) -> Self {
    Self { tile_text, ..self }
  }

  pub const fn tile_icon(&self) -> f32 {
    self.tile_icon
  }

  pub const fn with_tile_icon(self, tile_icon: f32) -> Self {
    Self { tile_icon, ..self }
  }

  /// The page under the toolbar: padding and the gap between sections.
  pub const fn page(&self) -> Style {
    self.page
  }

  pub const fn with_page(self, page: Style) -> Self {
    Self { page, ..self }
  }

  /// The toolbar of tabs, and a tab: its box, label, icon size and stroke, and the selected
  /// one: the tab on a raised tile (fill, hairline, shadow), or on a glass one when
  /// `tab_glass` is set, its icon and label in the accent. A grey tile under the pointer. Under
  /// a title bar the app draws ([crate::Config::unified]) the toolbar starts with the title,
  /// centred in a line as high as the title bar, and the tabs right under it, without the top
  /// padding.
  pub const fn toolbar(&self) -> Style {
    self.toolbar
  }

  pub const fn with_toolbar(self, toolbar: Style) -> Self {
    Self { toolbar, ..self }
  }

  pub const fn title(&self) -> TextStyle {
    self.title
  }

  pub const fn with_title(self, title: TextStyle) -> Self {
    Self { title, ..self }
  }

  pub const fn tab(&self) -> Style {
    self.tab
  }

  pub const fn with_tab(self, tab: Style) -> Self {
    Self { tab, ..self }
  }

  pub const fn tab_text(&self) -> TextStyle {
    self.tab_text
  }

  pub const fn with_tab_text(self, tab_text: TextStyle) -> Self {
    Self { tab_text, ..self }
  }

  pub const fn tab_icon(&self) -> f32 {
    self.tab_icon
  }

  pub const fn with_tab_icon(self, tab_icon: f32) -> Self {
    Self { tab_icon, ..self }
  }

  pub const fn tab_stroke(&self) -> f32 {
    self.tab_stroke
  }

  pub const fn with_tab_stroke(self, tab_stroke: f32) -> Self {
    Self { tab_stroke, ..self }
  }

  pub const fn tab_on(&self) -> Style {
    self.tab_on
  }

  pub const fn with_tab_on(self, tab_on: Style) -> Self {
    Self { tab_on, ..self }
  }

  pub const fn tab_glass(&self) -> Option<Glass> {
    self.tab_glass
  }

  pub const fn with_tab_glass(self, tab_glass: Option<Glass>) -> Self {
    Self { tab_glass, ..self }
  }

  /// The page's footer under the last plate ([Ui::form_footer]): its box, right-aligned buttons
  /// and their gap.
  pub const fn footer(&self) -> Style {
    self.footer
  }

  pub const fn with_footer(self, footer: Style) -> Self {
    Self { footer, ..self }
  }

  /// The window's ground, under the page.
  pub const fn bg(&self) -> Color {
    self.bg
  }

  pub const fn with_bg(self, bg: Color) -> Self {
    Self { bg, ..self }
  }

  /// How far the page's content fades out under the edges of its scroll area
  /// ([Ui::form_scroll], [Ui::fade_edges]); 0 for none.
  pub const fn fade(&self) -> f32 {
    self.fade
  }

  pub const fn with_fade(self, fade: f32) -> Self {
    Self { fade, ..self }
  }
}

/// The selected toolbar tab as macOS 26's Liquid Glass in dark ([Theme::glass]), measured
/// from an AppKit preferences window (Shottr's, at 2x over a `#1e1e1e` bar): a tile filled
/// `#1a1a1a`; its rim lit to `#595959` along the top and bottom edges, a point thick, the light
/// fading round the corners into a half-point `#060606` down the sides; inside the lit edges a
/// glow from `#282828` that fades into the fill within 6 points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glass {
  pub(crate) ground: Color,
  pub(crate) fill: Color,
  pub(crate) rim: Color,
  pub(crate) light: Color,
  pub(crate) glow: Color,
}

impl Glass {
  /// The bar under the tile.
  pub const fn ground(&self) -> Color {
    self.ground
  }

  pub const fn with_ground(self, ground: Color) -> Self {
    Self { ground, ..self }
  }

  /// The tile inside its rim, opaque.
  pub const fn fill(&self) -> Color {
    self.fill
  }

  pub const fn with_fill(self, fill: Color) -> Self {
    Self { fill, ..self }
  }

  /// The rim down the sides.
  pub const fn rim(&self) -> Color {
    self.rim
  }

  pub const fn with_rim(self, rim: Color) -> Self {
    Self { rim, ..self }
  }

  /// The light along the top and bottom edges and the glow inside them, at their brightest.
  pub const fn light(&self) -> Color {
    self.light
  }

  pub const fn with_light(self, light: Color) -> Self {
    Self { light, ..self }
  }

  pub const fn glow(&self) -> Color {
    self.glow
  }

  pub const fn with_glow(self, glow: Color) -> Self {
    Self { glow, ..self }
  }
}

impl Glass {
  /// Draws the tile in `r`, its corners `radius`, at `opacity`. The light and the glow are the
  /// soft shadows of strips beyond the top and bottom edges, so they fade round the corners and
  /// down the sides; the tile's rect clips them and a ring of the ground clears its corners.
  pub fn paint(&self, f: &mut Frame, r: Rect, radius: f32, opacity: f32) {
    let o = |c: Color| alpha(c, c[3] * opacity);
    let edges = |f: &mut Frame, r: Rect, inset: f32, blur: f32, c: Color| {
      let (x, w) = (r.x + inset, r.w - 2.0 * inset);
      f.quad(Quad::new(Rect::new(x, r.y - 10.0, w, 10.0), c).blur(blur));
      f.quad(Quad::new(Rect::new(x, r.y + r.h, w, 10.0), c).blur(blur));
    };
    f.push_clip(r);
    f.quad(Quad::new(r, o(self.rim)).radius(radius));
    edges(f, r, 2.5, 6.0, o(self.light));

    let inner = Rect::new(r.x + 0.5, r.y + 0.75, r.w - 1.0, r.h - 1.5);
    let fill = mix(self.ground, self.fill, opacity);
    f.quad(Quad::new(inner, fill).radius(radius - 0.6));
    edges(f, inner, radius, 6.0, o(self.glow));

    let m = 4.0;
    let ring = Rect::new(r.x - m, r.y - m, r.w + 2.0 * m, r.h + 2.0 * m);
    f.quad(Quad::new(ring, [0.0; 4]).radius(radius + m).border(m, self.ground));
    f.pop_clip();
  }
}

/// A row's piece of a section's plate, as a grouped form's row and a grouped list's
/// ([super::InsetGroupedListStyle]) draw it: a fill over the whole piece, rounded where the plate
/// is (`radii`), and the hairline at its top, [FormStyle::inset] in from the plate's sides.
#[derive(Clone, Copy)]
pub(crate) struct Piece {
  pub fill: Color,
  pub radii: [f32; 4],
  pub line: Color,
  pub inset: [f32; 2],
  pub hair: f32,
}

impl Piece {
  pub fn paint(&self, f: &mut Frame, at: Rect) {
    if self.fill[3] > 0.0 {
      f.quad(Quad::new(at, self.fill).radii(self.radii));
    }

    if self.line[3] > 0.0 {
      let [l, r] = self.inset;
      f.rect(Rect::new(at.x + l, at.y, (at.w - l - r).max(0.0), self.hair), self.line, 0.0);
    }
  }
}

/// What a section's plate tells the rows built on it ([Ui::form_section]): the row held down
/// last, by the node count its build ended at, and where it puts its bottom radius. A row built
/// right after it, the count unchanged, is the one under it; the plate ends with it when the
/// section's rows end at that count, nothing built after it.
#[derive(Default)]
struct Plate {
  held: Option<(usize, Rc<Cell<f32>>)>,
}

const WHITE: Color = [1.0; 4];
const BLACK: Color = [0.0, 0.0, 0.0, 1.0];
/// Between a form row's controls and its message ([Ui::invalid]).
const ERROR_GAP: f32 = 4.0;

impl FormStyle {
  /// macOS 26 System Settings' plates under toolbar tabs, as measured and put on the 4-point
  /// grid: bold 13-point titles 8 over plates of `#f8f8f8` (radius 12, no border), 12 apart;
  /// rows padded 12 at the sides and 8 around the label, at least 36 high with the hairline
  /// over their top, 52 with a one-line 11-point description 4 under the label; hairlines of
  /// black 4% (white 5%) inset 12; a 24-point tile at 12; a footer 12 under the last plate, and
  /// 20 under the page. The toolbar as an AppKit preferences window's (Shottr's, macOS 26): the
  /// title bold 13 in the labels' grey, centred in the title bar; tabs 48 high and at least 56
  /// wide, right under the title bar (8 under the window's own) and 8 over a half-point line; a
  /// 24-point icon 4 from the tab's top, the label 11-point medium (AppKit's labels read that
  /// heavy); the selected tab on [Glass] in dark ([Theme::glass]).
  pub const fn plates(t: &Theme) -> Self {
    let h = t.sizes.control_h;
    let small = t.small;
    let tab = Style::new()
      .min_w(56.0)
      .h(px(48.0))
      .pads([4.0, 8.0, 0.0, 8.0])
      .align(Align::Center, Align::Start)
      .radius(8.0);
    let lift = Shadow::new(1.0, 2.5, alpha(t.shadow, t.shadow[3] * 0.7));
    let (ink, rim) = if t.scheme.is_dark() { (WHITE, 0.12) } else { (BLACK, 0.11) };
    let glass = Glass {
      ground: t.bg,
      fill: mix(t.bg, BLACK, 0.13),
      rim: alpha(BLACK, 0.8),
      light: alpha(WHITE, 0.6),
      glow: alpha(WHITE, 0.13),
    };
    let (tab_on, tab_glass) = match t.glass && t.scheme.is_dark() {
      true => (tab, Some(glass)),
      false => (tab.bg(t.tab_tile()).border(0.5, alpha(ink, rim)).shadow(lift), None),
    };

    let (divider, toolbar_line) = match t.scheme.is_dark() {
      true => (alpha(WHITE, 0.05), rgb(0x323232)),
      false => (alpha(BLACK, 0.04), rgb(0xe8e8e8)),
    };

    Self {
      head: TextStyle::new(t.bold, t.text).line_limit(1),
      note: TextStyle::new(small, t.secondary).nowrap(),
      head_pad: [20.0, 12.0, 8.0, 12.0],
      subtitle: TextStyle::new(small, t.secondary).line_h(16.0),
      subtitle_gap: 2.0,
      foot_pad: [8.0, 12.0, 0.0, 12.0],
      group: Style::new().w(grow()).bg(t.plate).radius(12.0),
      row: Style::new().w(grow()).min_h(36.0).pad_xy(12.0, 0.0).gap(12.0),
      pad_y: 8.0,
      gap: 8.0,
      divider,
      hairline: 1.0,
      inset: [12.0, 12.0],
      label: TextStyle::new(t.font, t.text).line_h(16.0),
      caption: TextStyle::new(small, t.secondary).line_h(16.0),
      tile: Style::new().w(px(h)).h(px(h)).center().radius(6.0).bg(t.raised),
      tile_x: 12.0,
      tile_text: TextStyle::new(
        Font { size: 11.0, ..t.font }.weight(Weight::Semibold),
        t.secondary,
      )
      .nowrap(),
      tile_icon: 16.0,
      page: Style::new().w(grow()).pads([12.0, 20.0, 20.0, 20.0]).gap(12.0),
      toolbar: Style::new()
        .w(grow())
        .pads([8.0, 0.0, 8.0, 0.0])
        .center()
        .bg(t.bg)
        .borders([0.0, 0.0, 0.5, 0.0], toolbar_line),
      title: TextStyle::new(t.bold, t.secondary).nowrap(),
      tab,
      tab_text: TextStyle::new(Font { size: 11.0, ..t.font }.weight(Weight::Medium), t.secondary)
        .nowrap(),
      tab_icon: 24.0,
      tab_stroke: 1.4,
      tab_on,
      tab_glass,
      footer: Style::new()
        .w(grow())
        .pads([12.0, 0.0, 0.0, 0.0])
        .gap(12.0)
        .align(Align::End, Align::Center),
      bg: t.bg,
      fade: 14.0,
    }
  }
}

/// A row of a form section ([Ui::form_row]), as SwiftUI's `LabeledContent`: its label,
/// description, leading tile and footer, each [Content].
#[derive(Debug, Default)]
pub struct FormRow<'s> {
  label: Content<'s>,
  caption: Content<'s>,
  tile: Content<'s>,
  footer: Content<'s>,
  /// Held down: a [Ui::form_disclosure]'s.
  pressed: bool,
}

impl<'s> FormRow<'s> {
  /// A row labelled by a text or what a closure builds on the label's line in the label's style
  /// ([FormStyle::label]), as SwiftUI's label of views: a name, then tags of what the row is
  /// (a [Ui::badge] at [super::ControlSize::Small] keeps the row's height), then an ⓘ or a
  /// warning mark with its tip ([Ui::info_button], [Ui::warning_button] with [Ui::help]), which
  /// sits on the middle of the name's capitals. Its plain texts (those with no [Ui::help] and in
  /// no widget) are its name: they name the row's first control with no name of its own, and are
  /// not read again; what else it holds is read after that control, in its order.
  ///
  /// ```ignore
  /// FormRow::new(|ui: &mut Ui, s: TextStyle| {
  ///   ui.text("gigaam-v3", s.line_limit(1));
  ///   ui.help("Best in Russian").control_size(ControlSize::Small).badge("Recommended", Tone::Accent);
  /// })
  /// ```
  pub fn new(label: impl Into<Content<'s>>) -> Self {
    Self { label: label.into(), ..Self::default() }
  }

  /// The description under the label in [FormStyle::caption], wrapping onto as many lines as it
  /// needs: a text or what a closure builds (a term with a tooltip, a task's progress under its
  /// text). Its plain texts describe the control the label names, as its name, and are not read
  /// again; what else it holds is read after that control.
  ///
  /// ```ignore
  /// FormRow::new("parakeet-ultra").caption(|ui: &mut Ui, s: TextStyle| {
  ///   ui.help("Errors per 100 words").text("WER 4.7%", s.underline(LinePattern::Dot));
  ///   ui.text(" · 740 MB", s);
  /// })
  /// ```
  pub fn caption(self, caption: impl Into<Content<'s>>) -> Self {
    Self { caption: caption.into(), ..self }
  }

  /// A tile before the label, as SwiftUI's `Label`'s icon: letters (an account's initials) in
  /// [FormStyle::tile_text], an [Icon](super::Icon) [FormStyle::tile_icon] points square in its
  /// colour, or what a closure builds.
  pub fn tile(self, tile: impl Into<Content<'s>>) -> Self {
    Self { tile: tile.into(), ..self }
  }

  /// What goes under the label and the controls, in the row across its whole width with no
  /// hairline between, as a `VStack` of a control and a view under it is one row of SwiftUI's
  /// grouped form: a text in [FormStyle::caption], or what a closure builds (a slider over the
  /// row's width setting what the row's switch turns on).
  ///
  /// ```ignore
  /// let row = FormRow::new("Turn off below 50%").footer(|ui: &mut Ui, _: TextStyle| {
  ///   ui.disabled(!on).slider(&mut level, 10.0..=90.0);
  /// });
  /// ui.form_row(&fs, row, |ui| ui.toggle(&mut on, ()));
  /// ```
  pub fn footer(self, footer: impl Into<Content<'s>>) -> Self {
    Self { footer: footer.into(), ..self }
  }
}

/// A form section's header and footer ([Ui::form_section]), as SwiftUI's
/// `Section { } header: { } footer: { }`: each [Content], the header in [FormStyle::head] on the
/// title's line (a title, a note at the right after a [Ui::spacer], a grey line under it), the
/// footer in [FormStyle::caption] under the plate. A string is a section with that title.
#[derive(Debug, Default)]
pub struct Section<'s> {
  header: Content<'s>,
  footer: Content<'s>,
}

impl<'s> Section<'s> {
  pub fn new(header: impl Into<Content<'s>>) -> Self {
    Self { header: header.into(), footer: Content::None }
  }

  pub fn footer(self, footer: impl Into<Content<'s>>) -> Self {
    Self { footer: footer.into(), ..self }
  }
}

impl<'s> From<&'s str> for Section<'s> {
  fn from(title: &'s str) -> Self {
    Section::new(title)
  }
}

impl From<Localized> for Section<'_> {
  fn from(title: Localized) -> Self {
    Section::new(title)
  }
}

impl<'s> From<&'s String> for Section<'s> {
  fn from(title: &'s String) -> Self {
    Section::new(title)
  }
}

impl Ui<'_> {
  /// The page's scroll area ([Ui::scroll_area] in `style`), its content fading out under the
  /// edges into the ground ([FormStyle::fade]).
  pub fn form_scroll<R>(
    &mut self,
    fs: &FormStyle,
    style: Style,
    f: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<R> {
    if fs.fade > 0.0 {
      self.fade_edges(fs.bg, fs.fade);
    }

    self.scroll_area(style, f)
  }

  /// A section: its header ([Section], or a title) over a plate of the rows `rows` builds
  /// ([Ui::form_row]), its footer under it, as SwiftUI's `Section { } header: { } footer: { }`
  /// in a grouped form. An empty header shows none. [Ui::disabled] on it dims its header and
  /// footer as a disabled control, and disables its rows ([Ui::form_row]).
  pub fn form_section<'s, R>(
    &mut self,
    fs: &FormStyle,
    section: impl Into<Section<'s>>,
    rows: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<R> {
    let (fs, Section { header, footer }) = (*fs, section.into());
    // The page's first section starts at the page's top; the others 30 under the plate above.
    let first = self.child_count() == 0;
    let id = self.take_id();
    let off = !self.environment_value::<Enabled>().0;
    let dim = if off { self.theme().disabled } else { 1.0 };
    self.with_id(id).col(Style::new().w(grow()), |ui| {
      if !header.is_empty() {
        let [top, r, b, l] = fs.head_pad;
        let head = Style::new().w(grow()).pads([if first { 0.0 } else { top }, r, b, l]);
        let head = head.gap(12.0).align(Align::Start, Align::Center).opacity(dim);
        let line = ui.head_line(&fs);
        ui.row(head.min_h(line), |ui| header.build(ui.with_id(id.key("header")), fs.head));
      }

      let outer = ui.set_slot(Some(Plate::default()));
      let (inner, n) = ui.col(fs.group.clip(), |ui| (rows(ui), ui.child_count())).inner;
      // A row held down that the plate ends with, nothing built after it, rounds its fill as
      // the plate.
      if let Some((_, end)) = ui.set_slot(outer).and_then(|p| p.held).filter(|h| h.0 == n) {
        end.set(fs.group.radii[0]);
      }

      if !footer.is_empty() {
        let pad = Style::new().w(grow()).pads(fs.foot_pad).opacity(dim);
        ui.col(pad, |ui| footer.build(ui.with_id(id.key("footer")), fs.caption));
      }

      inner
    })
  }

  /// `content` on a form's plate ([FormStyle::group]), as SwiftUI's `GroupBox`: a card of figures,
  /// a chart. Its `label`, unless empty, is its first line in a section header's style; all of it
  /// inset as a row's text, [FormStyle::gap] apart. Plates side by side share their row.
  pub fn group_box<'s, R>(
    &mut self,
    fs: &FormStyle,
    label: impl Into<Content<'s>>,
    content: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<R> {
    let (fs, label) = (*fs, label.into());
    let id = self.take_id();
    let plate = fs.group.pad_xy(fs.inset[0], fs.pad_y).gap(fs.gap);
    self.with_id(id).col(plate, |ui| {
      if !label.is_empty() {
        let line = ui.head_line(&fs);
        let head = Style::new().w(grow()).min_h(line).align(Align::Start, Align::Center);
        ui.row(head, |ui| label.build(ui.with_id(id.key("label")), fs.head));
      }

      content(ui)
    })
  }

  /// A section title's line height.
  fn head_line(&mut self, fs: &FormStyle) -> f32 {
    self.line_height(fs.head)
  }

  /// Row `id`'s message ([Ui::error_message]) on a line under its controls, `pad` under it: as
  /// wide as they were last frame (settled) or wider, ending at their right edge.
  fn error_line(&mut self, id: Id, error: &str, pad: f32, style: TextStyle) {
    let controls = id.key("controls");
    self.settle(controls);
    let w = self.rect(controls).map_or(0.0, |r| r.w);
    let line =
      Style::new().w(grow()).pads([ERROR_GAP, 0.0, pad, 0.0]).align(Align::End, Align::Start);
    self.row(line, |ui| ui.error_message(id, error, Style::new().min_w(w), style));
  }

  /// A form row's or a dialog's message ([Ui::invalid]): a warning mark, then the text in `style`,
  /// in a row styled `row`; pair `pair`'s error ([LabeledPairRole::Error]), `pair.key("error")`.
  pub(super) fn error_message(&mut self, pair: Id, error: &str, row: Style, style: TextStyle) {
    let (line_h, size, ink) = (self.line_height(style), style.font.size, style.color);
    let mark = Style::new().h(px(line_h)).align(Align::Start, Align::Center);
    // In the text's colour, dimmed with it, not again as a disabled image.
    let paint = move |f: &mut Frame, r: Rect| Icon::WARNING.default_stroke(2.0).draw(f, r, ink);
    self.row(row.gap(4.0).align(Align::Start, Align::Start), |ui| {
      ui.row(mark, |ui| ui.canvas(Style::new().w(px(size)).h(px(size)), paint));
      ui.a11y_labeled_pair(LabeledPairRole::Error, pair, |ui| {
        ui.with_id(pair.key("error")).text(error, style)
      });
    });
  }

  /// A row of the section being built, as SwiftUI's `LabeledContent` in a grouped form: the
  /// tile, the label and its description at the left ([FormRow]), what `control` builds at the
  /// right, 8 apart, the row's footer under them across its width, and a hairline above it unless
  /// it is the first, held down (a [Ui::form_disclosure]'s) or right under a row held down. The
  /// controls keep their width and place at the right edge, centred on the row's height; the label
  /// and description wrap in what is left, the row growing taller. [Ui::disabled] on it dims its
  /// label and description to [super::Theme::tertiary], its tile as a disabled image
  /// ([Ui::icon]), and disables its widgets but an ⓘ or warning
  /// mark (in a row a click selects, assistive technology reads it disabled with its row). A text
  /// label is `id.key("label")` of the row's id, a text description `id.key("caption")`, a text
  /// or icon tile `id.key("tile")`, a text footer `id.key("footer")`. The row takes no input, its
  /// controls do, unless [FormStyle::row] is [Style::hit]: then it is a row a click selects, named
  /// by its label's plain texts and described by its description's. Else the first control recorded
  /// in it with no name of its own takes them ([Ui::a11y_labeled_pair], the row's id); either way
  /// they are not read again, and the label's and description's other elements are read after the
  /// one they name. [Ui::invalid] on it marks its controls invalid and shows the message on a
  /// line of its own under them, from their left edge, after a warning mark, in the description's
  /// font in [super::Theme::danger], wrapping at the row's width: the controls keep their width
  /// and place, the row grows. The text is `id.key("error")`, and the error of the control that
  /// takes the label, not read again.
  pub fn form_row<R>(
    &mut self,
    fs: &FormStyle,
    row: FormRow,
    control: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<R> {
    let fs = *fs;
    let t = self.theme();
    let id = self.take_id();
    let off = !self.environment_value::<Enabled>().0;
    let first = self.child_count() == 0;
    let dim = |s: TextStyle| if off { s.color(t.tertiary) } else { s };
    // The tile dims as a disabled image does ([Ui::icon]), letters and icon alike; an icon is as
    // high as the text's line.
    let tile_text = fs.tile_text.color(self.dim(fs.tile_text.color, off)).line_h(fs.tile_icon);

    // Held down, a fill over its whole piece of the plate, as a grouped list's selection:
    // rounded at the plate's top when first, at its bottom when the plate ends with it (the
    // section says so once its rows are built); no hairline beside it.
    let pressed = row.pressed;
    let end = pressed.then(|| Rc::new(Cell::new(0.0)));
    let held = end.clone();
    let at = self.child_count();
    let plate = self.slot::<Plate>().and_then(|p| p.held.as_ref());
    let above = plate.is_some_and(|h| h.0 == at);

    let corner = if first { fs.group.radii[0] } else { 0.0 };
    let piece = Piece {
      fill: if pressed { t.pressed } else { [0.0; 4] },
      radii: [corner; 4],
      line: if first || pressed || above { [0.0; 4] } else { fs.divider },
      inset: fs.inset,
      hair: fs.hairline,
    };
    let hairline = move |f: &mut Frame, at: Rect| {
      let end = end.as_ref().map_or(0.0, |e| e.get());
      Piece { radii: [corner, corner, end, end], ..piece }.paint(f, at)
    };
    // The hairline over the row's top, in its padding: rows pitch their height, on the grid.
    let style = fs.row.align(Align::Start, Align::Start);
    // The first line's height: the least the controls' slot is, with the padding around it.
    let line_h = self.line_height(fs.label);

    let (pad_x, shift) = (fs.row.pad[3], self.mark_shift(fs.label));
    let FormRow { label, caption, tile, footer, .. } = row;
    let error = self.environment_value::<Invalid>().0.filter(|e| !e.is_empty());

    // The line of the tile, label and controls, the footer under it. With a footer the line ends
    // at the description, the controls centred on it; with a message, right under the controls
    // as high as last frame (settled), nothing on the line moved, a taller field (Segoe UI's) too.
    let controls_h = self.rect(id.key("controls")).map_or(t.sizes().control_h(), |r| r.h);
    let below = match (footer.is_empty(), &error) {
      (false, _) => 0.0,
      (true, Some(_)) => ((controls_h - line_h) / 2.0).clamp(0.0, fs.pad_y),
      (true, None) => fs.pad_y,
    };

    let over = fs.pad_y - below;
    // The label and the controls centre on each other: in a row's least height, beside a taller
    // control, over a footer.
    let line = Style::new().w(grow()).min_h(style.min[1] - fs.pad_y + below).gap(style.gap);
    let line = line.align(Align::Start, Align::Center);

    // Disabled as its own, it is the row's scope; a pop-up button in it is borderless.
    let r = self.environment(InFormRow(true)).with_id(id).allows_hit_testing(style.hit);
    let r = r.canvas_col(style.gap(0.0), hairline, |ui| {
      let inner = ui.row(line, |ui| {
        if !tile.is_empty() {
          let x = (fs.tile_x - pad_x).max(0.0);
          let slot =
            Style::new().h(grow()).pads([over, x, 0.0, x]).align(Align::Start, Align::Center);
          ui.row(slot, |ui| {
            ui.row(fs.tile, |ui| tile.build(ui.with_id(id.key("tile")), tile_text))
          });
        }

        let col = Style::new().w(grow()).gap(4.0).pads([fs.pad_y, 0.0, below, 0.0]);
        ui.col(col, |ui| {
          ui.row(Style::new().w(grow()).gap(8.0).align(Align::Start, Align::Center), |ui| {
            // A mark on the line sits on the capitals' middle.
            let outer = ui.set_slot(Some(MarkShift(shift)));
            ui.a11y_labeled_pair(LabeledPairRole::Label, id, |ui| {
              label.build(ui.with_id(id.key("label")), dim(fs.label))
            });
            ui.set_slot(outer);
          });

          ui.a11y_labeled_pair(LabeledPairRole::Description, id, |ui| {
            caption.build(ui.with_id(id.key("caption")), dim(fs.caption))
          });
        });

        // A row a click selects takes them; else its first control, in the line or the footer.
        if fs.row.hit {
          ui.a11y_labeled_pair(LabeledPairRole::Content, id, |ui| {
            ui.a11y(id, Role::Row).state(State::Disabled, off);
          });
        }

        // A slot as high as the row, at least the label's first line and the padding around
        // it, holding the controls centred: on the label and its description, as the tile.
        let slot = Style::new()
          .w(rigid())
          .h(grow())
          .min_h(fs.pad_y + below + line_h)
          .pads([over, 0.0, 0.0, 0.0])
          .align(Align::End, Align::Center);
        ui.a11y_labeled_pair(LabeledPairRole::Content, id, |ui| {
          // Named for its size ([Ui::invalid]'s message), a click on it the row's.
          let controls = Style::new().gap(fs.gap).align(Align::Start, Align::Center);
          ui.col(slot, |ui| {
            let ui = ui.with_id(id.key("controls")).allows_hit_testing(false);
            ui.row(controls, control).inner
          })
          .inner
        })
      });
      if let Some(e) = &error {
        let pad = if footer.is_empty() { fs.pad_y } else { 0.0 };
        ui.error_line(id, e, pad, dim(fs.caption.color(t.danger)));
      }

      if !footer.is_empty() {
        // Right under the description, 2 apart as it is from the label, and under the controls.
        // Keyed, so a message over it doesn't move its controls' ids.
        let pad = Style::new().w(grow()).pads([2.0, 0.0, fs.pad_y, 0.0]);
        ui.a11y_labeled_pair(LabeledPairRole::Content, id, |ui| {
          ui.key("below").col(pad, |ui| footer.build(ui.with_id(id.key("footer")), dim(fs.caption)))
        });
      }

      inner.inner
    });
    // Held down, its place among the plate's rows, for the row under it and the section's end.
    let n = self.child_count();
    if let Some(p) = self.slot::<Plate>() {
      p.held = held.map(|end| (n, end));
    }

    r
  }

  /// A row that shows the rows `rows` builds under it, in its plate, while expanded, as SwiftUI's
  /// `DisclosureGroup` in a `Form`: [Ui::form_row]'s label, description and tile, a chevron at
  /// the right turning from right to down ([super::Theme::fade]), the pointing hand and, held
  /// down, a fill over its piece of the plate as a grouped list's selection, as System
  /// Settings' rows that open more, which show no hover. A click, or Space while it has focus,
  /// toggles it; it starts collapsed and keeps its state under its id, the chevron
  /// `id.key("chevron")`. The rows show and go at once, not sliding as SwiftUI's. Disabled
  /// ([Ui::disabled] on it or a container around it), it dims, takes no focus and doesn't toggle.
  /// Assistive technology reads a disclosure triangle ([Ui::disclosure_behavior]) named by the
  /// label's plain texts, described by the description's, on and [State::Expanded] while open,
  /// disabled with it; it holds them, so their other elements (a badge) are not read. `changed`
  /// when it toggled; what `rows` returned while expanded.
  pub fn form_disclosure<R>(
    &mut self,
    fs: &FormStyle,
    row: FormRow,
    rows: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<Option<R>> {
    // The values put for it reach the rows under it too.
    self.group(|ui| ui.disclosure(fs, row, rows))
  }

  fn disclosure<R>(
    &mut self,
    fs: &FormStyle,
    row: FormRow,
    rows: impl FnOnce(&mut Self) -> R,
  ) -> InnerResponse<Option<R>> {
    let (id, t) = (self.take_id(), self.theme());
    // Disabled before the behaviour: it reads so and lets go of the focus.
    let mut open = self.state::<Disclosed>(id).0;
    let b = self.disclosure_behavior(id, &mut open);
    self.state::<Disclosed>(id).0 = open;
    let (off, clicked, pressed) = (b.disabled, b.clicked, b.pressed);
    let tr = if self.accessibility_reduce_motion() { Transition::linear(0.0) } else { t.fade };
    let turn = self.animate(id.key("turn"), if open { 1.0 } else { 0.0 }, tr);
    let style = match off {
      true => fs.row.hit(),
      false => fs.row.hit().tab_focusable().cursor(Cursor::Pointer),
    };

    let ink = if off { t.tertiary } else { t.secondary };
    let row = FormRow { pressed, ..row };
    let fs = FormStyle { row: style, ..*fs };
    let mut r = self.with_id(id).form_row(&fs, row, |ui| {
      // Unnamed, a click on it is the row's.
      ui.with_id(id.key("chevron"))
        .allows_hit_testing(false)
        .canvas(Style::new().w(px(16.0)).h(px(16.0)), move |f, r| chevron(f, r, turn, ink))
    });
    // The row records itself by the same id: the behaviour's role again.
    self.a11y(id, Role::DisclosureTriangle);

    r.response.changed = clicked;
    InnerResponse { response: r.response, inner: open.then(|| rows(self)) }
  }

  /// How far below the middle of a one-line label in `style` a mark centred beside it goes to
  /// sit on the middle of its capitals (the cap height), where the row's controls centre: on
  /// the x-height a circle reads dropped below a label with capitals and ascenders.
  fn mark_shift(&mut self, style: TextStyle) -> f32 {
    let m = self.metrics(style.font);
    if m.ascent == 0.0 {
      return 0.0;
    }

    let line = style.line_h.unwrap_or(m.line_height());
    let baseline = (line - m.ascent - m.descent) / 2.0 + m.ascent;
    baseline - m.cap_height / 2.0 - line / 2.0
  }

  /// The page's footer under its last plate ([FormStyle::footer]): what `buttons` builds,
  /// right-aligned, then the round "?" ([Ui::help_button]) at the plate's right edge, as System
  /// Settings ends a pane, SwiftUI's `HelpLink`. The response is the "?"'s: `clicked` opens the
  /// page's help; [Ui::help] on the footer is the "?"'s tip.
  pub fn form_footer(&mut self, fs: &FormStyle, buttons: impl FnOnce(&mut Self)) -> Response {
    let (id, help) = (self.take_id(), self.take_help());
    // The row by a key of its own: the "?" has the id.
    let ui = self.with_id(id.key("footer")).allows_hit_testing(fs.footer.hit);
    let r = ui.row(fs.footer, |ui| {
      buttons(ui);
      if let Some(tip) = &help {
        ui.help(tip);
      }

      ui.with_id(id).help_button()
    });
    r.inner
  }

  /// A toolbar of tabs, one per [Tag], centred, as a `TabView` of `.tabItem`s in a `Settings`
  /// scene: the icon ([Tag::icon]) over the label, the one equal to `cur` raised on a tile, in the
  /// accent ([FormStyle::tab_on]); no hover fill, as System Settings' toolbar, only the pointing
  /// hand. A click picks a tab; so do Left and Right while the toolbar has focus (Tab gives it,
  /// ringing the selected tab). `changed` when `cur` changed. Tabs are `id.key(i)`. Under a title
  /// bar the app draws ([Ui::titlebar]) the window's title tops it, and a press on it anywhere but
  /// a tab moves the window. The page under it is the app's: keyed by its tab (`ui.id(("page",
  /// tab))`), each tab's widgets keep their own state, so a switch doesn't slide from another tab's
  /// on a change.
  pub fn toolbar_tabs<T: PartialEq + Copy>(
    &mut self,
    fs: &FormStyle,
    cur: &mut T,
    items: &[Tag<'_, T>],
  ) -> Response {
    let fs = *fs;
    let (t, key) = (self.theme(), self.window_focused());
    let id = self.take_id();
    let mut at = items.iter().position(|o| o.value == *cur);
    let b = self.pick_behavior(id, items.len(), |i| id.key(i), &mut at);
    if b.changed
      && let Some(i) = at
    {
      *cur = items[i].value;
    }
    let titlebar = self.titlebar();
    let mut head = Style { gap: 0.0, ..fs.toolbar };
    if titlebar.is_some() {
      head.pad[0] = 0.0;
      self.drags_window();
    }

    let bar = Style::new().w(grow()).gap(fs.toolbar.gap).align(Align::Center, Align::Start);
    let bar = match b.disabled {
      true => bar.opacity(t.disabled),
      false => bar.tab_focusable_quiet(),
    };

    let ring = b.focused.then_some((t.focus_ring().color, t.focus_ring().width));
    let r = self.with_id(id.key("head")).allows_hit_testing(head.hit).col(head, |ui| {
      if let Some(bar) = titlebar {
        let line = Style::new().w(grow()).h(px(bar.height)).center().clip();
        ui.row(line, |ui| ui.text(bar.title, fs.title));
        // Beside the tabs the bar of them moves the window too.
        ui.drags_window();
      }

      ui.with_id(id).row(bar, |ui| {
        for (i, &Tag { value: v, icon, label, .. }) in items.iter().enumerate() {
          let tab = id.key(i);
          let on = v == *cur;
          // No hover fill, as System Settings' toolbar: the pointing hand says it's a tab.
          let (tile, color) = match on {
            true if key => (fs.tab_on, t.accent),
            true => (fs.tab_on, fs.tab_text.color),
            false => (fs.tab, fs.tab_text.color),
          };

          let radius = fs.tab.radii[0];
          let ring = ring.filter(|_| on);
          let glass = fs.tab_glass.filter(|_| on);
          let opacity = if b.disabled { t.disabled } else { 1.0 };
          let paint = move |f: &mut Frame, r: Rect| {
            if let Some(g) = glass {
              g.paint(f, r, radius, opacity);
            }

            if let Some((c, w)) = ring {
              let o = Rect::new(r.x - w, r.y - w, r.w + 2.0 * w, r.h + 2.0 * w);
              f.quad(Quad::new(o, [0.0; 4]).radius(radius + w).border(w, c));
            }
          };
          let s = b.pointer(tile);
          ui.with_id(tab).canvas_col(s, paint, |ui| {
            // Canvases draw past the bar's opacity: the icon dims itself.
            if let Some(icon) = icon {
              ui.disabled(b.disabled).icon(icon.default_stroke(fs.tab_stroke), fs.tab_icon, color);
            }

            ui.text(label, fs.tab_text.color(color));
          });
        }
      })
    });
    let mut r = r.inner.response;
    (r.changed, r.clicked) = (b.changed, b.changed);
    r
  }
}

/// Whether a [Ui::form_disclosure] is expanded, under its id.
#[derive(Default)]
struct Disclosed(bool);

/// A chevron pointing right in the middle of `r`, `turn` of the way to pointing down.
pub(crate) fn chevron(f: &mut Frame, r: Rect, turn: f32, color: Color) {
  let (c, (sin, cos)) =
    (Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0), (turn * FRAC_PI_2).sin_cos());
  let at = |x: f32, y: f32| Point::new(c.x + x * cos - y * sin, c.y + x * sin + y * cos);
  f.polyline(&[at(-1.5, -4.0), at(2.5, 0.0), at(-1.5, 4.0)], 1.5, color);
}

#[cfg(test)]
mod tests {
  use std::collections::HashSet;
  use std::time::Duration;

  use super::*;
  use crate::app::App;
  use crate::harness::mac_titlebar;
  use crate::keys::Key;
  use crate::scene::{Point, Size};
  use crate::ui::layout::Kind;
  use crate::ui::{ControlSize, Dim, Icon, Id, LinePattern, SegmentedPickerStyle, Theme, Tone};
  use crate::{Harness, Modifiers, NamedKey};

  /// A section of one row, an ⓘ and a warning on its label, and a footer with the "?" alone,
  /// nothing named but the row's switch.
  #[derive(Default)]
  struct Page(bool);

  impl App for Page {
    fn view(&mut self, ui: &mut Ui) {
      let fs = FormStyle::plates(&ui.theme());
      let label = |ui: &mut Ui, s: TextStyle| {
        ui.text("Row", s);
        ui.help("What it does").info_button();
        ui.help("What is wrong").warning_button();
      };
      ui.col(fs.page, |ui| {
        ui.form_section(&fs, "Section", |ui| {
          ui.disabled(true)
            .form_row(&fs, FormRow::new(label), |ui| ui.id("t").toggle(&mut self.0, ()));
        });
        ui.form_footer(&fs, |_| {});
      });
    }
  }

  /// Two cards side by side, one labelled, over a form's section.
  struct Cards;

  impl App for Cards {
    fn view(&mut self, ui: &mut Ui) {
      let fs = FormStyle::plates(&ui.theme());
      ui.col(fs.page, |ui| {
        ui.row(Style::new().w(grow()).gap(fs.gap), |ui| {
          ui.id("a").group_box(&fs, "Total", |ui| ui.id("v").label("7h 42m"));
          ui.id("b").group_box(&fs, "", |ui| ui.id("w").label("No label"));
        });
        ui.form_section(&fs, "", |ui| ui.form_row(&fs, FormRow::new("Row"), |_| {}));
      });
    }
  }

  #[test]
  fn group_boxes_share_a_row_inset_as_a_sections_rows() {
    let h = Harness::new(Cards, Size::new(400.0, 300.0), 1.0);
    let fs = FormStyle::plates(&Theme::PLATES_LIGHT);
    let r = |s: &str| h.rect(Id::of(s)).unwrap();
    assert_eq!(r("a").w, r("b").w, "halves of the row");
    assert_eq!(r("a").y, r("b").y);
    assert_eq!(r("v").x, r("a").x + fs.inset[0], "inset as a row's text");
    assert_eq!(h.text(Id::of("a").key("label")), Some("Total"));
    assert!(r("v").y > r("a").y + fs.pad_y, "under its label");
    assert_eq!(r("w").y, r("b").y + fs.pad_y, "no label, no line");
  }

  #[test]
  fn an_unnamed_footer_and_a_disabled_row() {
    let mut h = Harness::new(Page::default(), Size::new(400.0, 300.0), 1.0);
    // The row's control is disabled with it.
    h.click_id(Id::of("t"));
    assert!(!h.app().0);
  }

  /// Marks no one named on a row's label, as apps write them: each has an id of its own, apart
  /// from the box that sets it on the line, and reads with its tip.
  #[test]
  fn unnamed_marks_on_a_label_have_ids_of_their_own() {
    let h = Harness::new(Page::default(), Size::new(400.0, 300.0), 1.0);
    let nodes = &h.rt.ui.last.nodes;
    let ids: HashSet<Id> = nodes.iter().map(|n| n.id).collect();
    assert_eq!(ids.len(), nodes.len(), "one id each");
    let a = h.a11y();
    for (name, tip) in [("Info", "What it does"), ("Warning", "What is wrong")] {
      let read = format!("button {name:?} desc {tip:?}");
      assert!(a.lines().any(|l| l.trim() == read), "{read}\n{a}");
    }
  }

  /// A row labelled by a name and badges after it, one with a tooltip, over one with the name
  /// alone, `.0` the name; each with `.1`'s control.
  struct Badged(&'static str, Ctl);

  /// The control of [Badged]'s rows: a button with a label, a switch, or a group.
  #[derive(Clone, Copy, PartialEq)]
  enum Ctl {
    Use,
    Switch,
    Segments,
  }

  impl App for Badged {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(Theme::PLATES_LIGHT);
      let fs = FormStyle::plates(&ui.theme());
      let (name, ctl) = (self.0, self.1);
      let label = |ui: &mut Ui, s: TextStyle| {
        ui.id("name").text(name, s.line_limit(1));
        ui.control_size(ControlSize::Small).id("new").badge("New", Tone::Accent);
        let ui = ui.help("In testing").control_size(ControlSize::Small);
        ui.id("beta").badge("Beta", Tone::Neutral);
      };
      let control = |ui: &mut Ui, id: &str| match ctl {
        Ctl::Switch => ui.id(id).toggle(&mut false, ()),
        Ctl::Segments => {
          let options = [Tag::new(0, "Light"), Tag::new(1, "Dark")];
          ui.picker_style(&SegmentedPickerStyle).id(id).picker(&mut 0, &options)
        }
        Ctl::Use => ui.id(id).button("Use"),
      };

      ui.col(fs.page, |ui| {
        ui.form_section(&fs, "Section", |ui| {
          let badged = FormRow::new(label).caption("Under it");
          ui.id("badged").form_row(&fs, badged, |ui| control(ui, "use"));
          let plain = |ui: &mut Ui, s: TextStyle| ui.text(name, s.line_limit(1));
          let plain = FormRow::new(plain).caption("Under it");
          ui.id("plain").form_row(&fs, plain, |ui| control(ui, "other"));
        });
      });
    }
  }

  /// Rows with a description: one with a switch, one with a control as high as the row, as an
  /// app centres a link's ↗ in its whole row, then that one with a slider in its footer, and a
  /// row with no controls and a slider in its footer.
  struct Tall;

  impl App for Tall {
    fn view(&mut self, ui: &mut Ui) {
      let fs = FormStyle::plates(&ui.theme());
      let row_h = 2.0 * fs.pad_y + ui.line_height(fs.label) + 2.0 + ui.line_height(fs.caption);
      ui.col(fs.page, |ui| {
        ui.form_section(&fs, Section::default(), |ui| {
          let row = FormRow::new("Switch").caption("What it does");
          ui.id("switch").form_row(&fs, row, |ui| ui.toggle(&mut false, ()));

          let tall = |ui: &mut Ui, id: &str| {
            let slot = Style::new().h(px(row_h)).align(Align::Center, Align::Center);
            ui.id(id)
              .col(slot, |ui| ui.control_size(ControlSize::Large).icon_button(Icon::EXTERNAL))
          };
          let row = FormRow::new("Link").caption("Where it goes");
          ui.id("tall").form_row(&fs, row, |ui| tall(ui, "link"));

          let slider = |id: &'static str| {
            move |ui: &mut Ui, _: TextStyle| {
              ui.id(id).slider(&mut 0.5, 0.0..=1.0);
            }
          };
          let row = FormRow::new("Link").caption("Where it goes").footer(slider("under"));
          ui.id("footed").form_row(&fs, row, |ui| tall(ui, "over"));
          let row = FormRow::new("Volume").caption("How loud").footer(slider("volume"));
          ui.form_row(&fs, row, |_| {});
        });
      });
    }
  }

  /// A row with a name field marked invalid by `.0` ([Ui::invalid]) under a valid one, and one
  /// with a long message over a slider in its footer; the fields 120 wide.
  /// Its message, the name typed and the name field's height (the theme's when `None`).
  struct Named(Option<&'static str>, String, Option<f32>);

  /// Long enough to wrap under the last field.
  const LONG: &str = "A message long enough to wrap onto lines of its own under the field";

  impl App for Named {
    fn view(&mut self, ui: &mut Ui) {
      let fs = FormStyle::plates(&ui.theme());
      let field = |ui: &mut Ui, id: &str, text: &mut String, h: Option<f32>| {
        ui.frame(px(120.0), h.map(px)).id(id).text_field(text, "");
      };
      let slider = |ui: &mut Ui, _: TextStyle| _ = ui.slider(&mut 0.5, 0.0..=1.0);
      ui.col(fs.page, |ui| {
        ui.form_section(&fs, "Section", |ui| {
          ui.id("valid")
            .form_row(&fs, FormRow::new("Valid"), |ui| field(ui, "v", &mut "".into(), None));
          let row = FormRow::new("Name");
          ui.invalid(self.0)
            .id("named")
            .form_row(&fs, row, |ui| field(ui, "f", &mut self.1, self.2));
          let row = FormRow::new("Long").footer(slider);
          ui.invalid(LONG).id("long").form_row(&fs, row, |ui| field(ui, "l", &mut "".into(), None));
        });
      });
    }
  }

  /// A message goes on a line under the controls, from their left edge: the row grows, nothing
  /// above moves, the field keeps the focus; a long one wraps in the row. The field reads it as
  /// its error, the text not again; every element has an id of its own.
  #[test]
  fn a_rows_message_goes_under_its_controls() {
    let mut h = Harness::new(Named(None, String::new(), None), Size::new(400.0, 400.0), 2.0);
    h.frame();
    let r = |h: &Harness<Named>, id: Id| h.rect(id).unwrap();
    let (row, field) = (r(&h, Id::of("named")), r(&h, Id::of("f")));
    let label = r(&h, Id::of("named").key("label"));
    h.click_id(Id::of("f"));
    h.app_mut().0 = Some("Taken");
    h.frame();

    let (grown, error) = (r(&h, Id::of("named")), r(&h, Id::of("named").key("error")));
    assert_eq!(r(&h, Id::of("f")), field, "the field stays");
    assert_eq!(r(&h, Id::of("named").key("label")), label, "the label stays");
    assert_eq!(h.focus_id(), Some(Id::of("f")));
    assert!(grown.h > row.h + error.h, "{row:?} {grown:?}");
    assert!(error.y >= field.y + field.h && error.x > field.x && error.x < field.x + 20.0);
    let fs = FormStyle::plates(&Theme::PLATES_DARK);
    assert_eq!(grown.y + grown.h, error.y + error.h + fs.pad_y, "the padding under it");

    // The long one wraps inside the row, the field and the footer's slider over and under it.
    let (row, field, error) =
      (r(&h, Id::of("long")), r(&h, Id::of("l")), r(&h, Id::of("long").key("error")));
    assert_eq!(field.w, 120.0);
    assert!(error.h > 20.0, "wrapped on lines of 14: {error:?}");
    assert!(error.x >= row.x && error.x + error.w <= row.x + row.w, "{row:?} {error:?}");
    assert!(error.y >= field.y + field.h);

    let tree = h.a11y();
    reads_line(&tree, r#"text field "Name" value "" focused invalid error "Taken""#);
    reads_line(&tree, &format!("text field \"Long\" value \"\" invalid error {LONG:?}"));
    assert!(!tree.contains("static text \"Taken\""), "read once:\n{tree}");
    let nodes = &h.rt.ui.last.nodes;
    let ids: HashSet<Id> = nodes.iter().map(|n| n.id).collect();
    assert_eq!(ids.len(), nodes.len(), "one id each");
  }

  /// A field taller than the theme's (Segoe UI's, 26 points) stays where it was when its message
  /// shows, at any height and scale: the message goes under what the row holds, not under a
  /// control of the theme's height.
  #[test]
  fn a_taller_field_stays_when_its_message_shows() {
    for (h, scale) in [21.0, 26.0, 27.0, 30.5].into_iter().flat_map(|h| [(h, 1.0), (h, 2.0)]) {
      let mut hs =
        Harness::new(Named(None, String::new(), Some(h)), Size::new(400.0, 400.0), scale);
      hs.frame();
      let field = hs.rect(Id::of("f")).unwrap();
      hs.app_mut().0 = Some("Taken");
      hs.frame();
      assert_eq!(hs.rect(Id::of("f")).unwrap(), field, "{h} at {scale}x");
      let error = hs.rect(Id::of("named").key("error")).unwrap();
      assert!(error.y >= field.y + field.h, "{h} at {scale}x: {field:?} {error:?}");
    }
  }

  fn reads_line(tree: &str, line: &str) {
    assert!(tree.lines().any(|l| l.trim() == line), "no {line:?} in\n{tree}");
  }

  /// Two rows with switches in different sections sit the same way in their rows at 1x,
  /// whatever the rows around them are.
  struct Aligned;

  impl App for Aligned {
    fn view(&mut self, ui: &mut Ui) {
      let fs = FormStyle::plates(&ui.theme());
      ui.col(fs.page, |ui| {
        ui.form_section(&fs, "One", |ui| {
          ui.form_row(&fs, FormRow::new("A"), |_| {});
          ui.id("one").form_row(&fs, FormRow::new("B"), |ui| ui.id("a").toggle(&mut false, ()));
        });
        ui.form_section(&fs, "Two", |ui| {
          ui.form_row(&fs, FormRow::new("C"), |_| {});
          ui.form_row(&fs, FormRow::new("D"), |_| {});
          ui.id("two").form_row(&fs, FormRow::new("E"), |ui| ui.id("b").toggle(&mut false, ()));
        });
      });
    }
  }

  #[test]
  fn switches_keep_their_place_in_rows_at_one_x() {
    for scale in [1.0, 2.0] {
      let h = Harness::new(Aligned, Size::new(400.0, 500.0), scale);
      let row = |id: &str| h.rect(Id::of(id)).unwrap();
      let (r1, r2, a, b) = (row("one"), row("two"), row("a"), row("b"));
      let place = |r: Rect, c: Rect| (c.y - r.y, r.y + r.h - c.y - c.h);
      assert_eq!(r1.h, r2.h, "row heights at {scale}: {r1:?} {r2:?}");
      assert_eq!(
        place(r1, a),
        place(r2, b),
        "switches in rows at {scale}: {r1:?} {a:?} {r2:?} {b:?}"
      );
    }
  }

  /// The plates' layout lies on the 4-point grid, 2 only in tight spots: sizes, padding, gaps and
  /// line heights, of the forms and of the controls in them. Radii, strokes, type sizes and
  /// fades are drawing, not layout.
  #[test]
  fn the_plates_lie_on_the_four_point_grid() {
    let px = |d: Dim| if let Dim::Px(v) = d { v } else { 0.0 };
    let line = |s: TextStyle| s.line_h.unwrap_or(0.0);
    let boxed =
      |s: Style| [s.pad.as_slice(), &[s.gap, s.min[0], s.min[1]], &s.size.map(px)].concat();
    for t in [Theme::PLATES_LIGHT, Theme::PLATES_DARK] {
      let (fs, s) = (FormStyle::plates(&t), t.sizes);
      let sw = [s.switch, s.switch_small, s.switch_large];
      let mut all = vec![fs.subtitle_gap, fs.pad_y, fs.gap, fs.tile_x, fs.tile_icon, fs.tab_icon];
      all.extend([line(fs.label), line(fs.caption), line(fs.subtitle), ERROR_GAP]);
      all.extend(fs.head_pad.iter().chain(&fs.foot_pad).chain(&fs.inset));
      for b in [fs.row, fs.tile, fs.page, fs.toolbar, fs.tab, fs.footer] {
        all.extend(boxed(b));
      }

      all.extend([s.control_h, s.small_h, s.item_h, s.menu_w, s.check, s.badge_h]);
      all.extend(s.knob.iter().chain(sw.iter().flat_map(|w| w.track.iter().chain(&w.knob))));
      // A knob as far in from its track's ends as from its top, on the grid too.
      all.extend(sw.map(|w| (w.track[1] - w.knob[1]) / 2.0));
      for v in all {
        assert!(v % 4.0 == 0.0 || v == 2.0, "{v} off the grid");
      }
    }
  }

  /// A row's label sits on its switch's middle, at every scale.
  #[test]
  fn a_label_centres_on_its_control() {
    for scale in [1.0, 1.5, 2.0] {
      let h = Harness::new(Aligned, Size::new(400.0, 500.0), scale);
      let (label, switch) = (h.rect(Id::of("one").key("label")), h.rect(Id::of("a")));
      let (label, switch) = (label.unwrap(), switch.unwrap());
      let mid = |r: Rect| r.y + r.h / 2.0;
      assert!((mid(label) - mid(switch)).abs() <= 0.5, "at {scale}x: {label:?} {switch:?}");
    }
  }

  /// At 1x, as on a Windows or Linux screen at 100%, and at 1.25x, 1.5x and 2x, the two switches
  /// draw pixel for pixel the same: no knob nearer its track's top in one row.
  #[test]
  fn switches_draw_the_same_in_every_row() {
    for scale in [1.0, 1.25, 1.5, 2.0] {
      let mut h = Harness::new(Aligned, Size::new(400.0, 500.0), scale);
      let img = h.render();
      let (a, b) = (h.rect(Id::of("a")).unwrap(), h.rect(Id::of("b")).unwrap());
      assert_eq!((a.w, a.h), (b.w, b.h), "at {scale}x");
      // Each pixel's middle, from the rects' pixels: points at 1.25x aren't exact in `f32`.
      let at = |v: f32, k: usize| ((v * scale).round() + k as f32 + 0.5) / scale;
      for i in 0..(a.w * scale).round() as usize {
        for j in 0..(a.h * scale).round() as usize {
          let (p, q) = (img.pixel(at(a.x, i), at(a.y, j)), img.pixel(at(b.x, i), at(b.y, j)));
          assert_eq!(p, q, "at {scale}x, pixel ({i}, {j}) in {a:?} and {b:?}");
        }
      }
    }
  }

  #[test]
  fn a_control_as_high_as_the_row_keeps_its_height() {
    let h = Harness::new(Tall, Size::new(400.0, 300.0), 2.0);
    let (switch, tall) = (h.rect(Id::of("switch")).unwrap(), h.rect(Id::of("tall")).unwrap());
    assert_eq!(switch.h, tall.h);
  }

  /// A footer starts under a control taller than the label and description; a slider in the
  /// footer of a row with no controls takes the row's name and description.
  #[test]
  fn a_footer_follows_the_controls_and_takes_the_name() {
    let h = Harness::new(Tall, Size::new(400.0, 500.0), 2.0);
    let (over, under) = (h.rect(Id::of("over")).unwrap(), h.rect(Id::of("under")).unwrap());
    assert!(under.y >= over.y + over.h, "{over:?} {under:?}");
    let read = r#"slider "Volume" 0.5 in 0..1 desc "How loud""#;
    assert!(h.a11y().lines().any(|l| l.trim() == read), "{}", h.a11y());
  }

  /// A label of a name and badges: the badges follow the name on its line, in order, clear of
  /// the controls, read after it, the one with a tooltip with its tip; the row keeps the height
  /// of one with the name alone; a long name ends in "…" before them.
  #[test]
  fn badges_follow_the_label_on_its_line() {
    let long = "A label long enough to run under the badges and the button at the right";
    for label in ["Row", long] {
      let mut h = Harness::new(Badged(label, Ctl::Use), Size::new(400.0, 300.0), 2.0);
      let (badged, plain) = (h.rect(Id::of("badged")).unwrap(), h.rect(Id::of("plain")).unwrap());
      assert_eq!(badged.h, plain.h, "{label}: one height");

      // The label's line as laid out: the text before its "…".
      let tree = &h.rt.ui.last;
      let text = Id::of("name");
      let Kind::Text { lines, .. } = tree.get(text).unwrap().kind else { panic!("{label}") };
      let line = tree.lines[lines.0 as usize];
      let shown = tree.str(line.start, line.end);
      assert_eq!(shown.len() < label.len(), label == long, "{label}: shown {shown:?}");

      // The accent pill's tint just after the label, on the line's middle, not on the plain's;
      // the second badge ends before Use.
      let text = h.rect(text).unwrap();
      let new = h.rect(Id::of("new")).unwrap();
      assert_eq!(new.h, 16.0, "{label}: small");
      let (img, y) = (h.render(), text.y - badged.y + text.h / 2.0);
      let at = |r: Rect| img.pixel(text.x + text.w + 12.0, r.y + y);
      let (tint, ground) = (at(badged), at(plain));
      assert!(
        tint[2] > tint[0].saturating_add(10) && ground[0] == ground[2],
        "{label}: {tint:?} {ground:?}"
      );

      let a11y = h.a11y();
      let (r, n, b) =
        (a11y.find(label), a11y.find("\"New\""), a11y.find(r#""Beta" desc "In testing""#));
      assert!(r < n && n < b && r.is_some(), "{label}: read in order\n{a11y}");
      let clear = |x: f32| img.pixel(x, badged.y + y) == img.pixel(x, plain.y + y);
      let at_use = h.rect(Id::of("use")).unwrap().x;
      assert!((1..=8).all(|dx| clear(at_use - dx as f32 / 2.0)), "{label}: clear before Use");
    }
  }

  /// A switch takes the name and the description from a composed label's and caption's plain
  /// texts, which are not read again; the badges, read on their own, come after the switch, beside
  /// it: a group (a segmented control) named so doesn't take them in.
  #[test]
  fn a_composed_label_names_its_control_then_its_tags() {
    let name = "Download in the background";
    for (ctl, read) in [(Ctl::Switch, "switch"), (Ctl::Segments, "radio group")] {
      let h = Harness::new(Badged(name, ctl), Size::new(500.0, 300.0), 1.0);

      let tree = h.a11y();
      let lines: Vec<&str> = tree.lines().map(str::trim).collect();
      let at = |l: &str| lines.iter().position(|x| x.starts_with(l));
      let control = at(&format!("{read} {name:?}"));
      let (new, beta) = (at(r#"static text "New""#), at(r#"static text "Beta" desc "In testing""#));
      assert!(control.is_some() && control < new && new < beta, "name, then tags:\n{tree}");
      let texts = lines.iter().filter(|l| l.contains(name)).count();
      assert_eq!(texts, 2, "the names read once a row:\n{tree}");
      assert!(!lines.contains(&r#"static text "Under it""#), "{tree}");

      // The tags beside the control, under the same parent.
      let t = h.a11y_tree();
      let node = |s: &str| t.nodes.iter().find(|n| t.str(n.props.name) == s).unwrap();
      let (control, new) = (node(name), node("New"));
      assert_eq!(new.parent, control.parent, "{read}: beside it\n{tree}");
    }
  }

  /// A row with its caption composed of texts, one with a tooltip, under one with the same
  /// caption whole.
  struct Composed;

  impl App for Composed {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(Theme::PLATES_LIGHT);
      let fs = FormStyle::plates(&ui.theme());
      let muted = ui.theme().secondary;

      // With `widgets` an icon and a button after the texts.
      let caption = |wer: &'static str, widgets: bool| {
        move |ui: &mut Ui, s: TextStyle| {
          ui.row(Style::new().w(grow()).gap(4.0), |ui| {
            let s_dot = s.underline(LinePattern::Dot);
            ui.id(wer).help("Errors per 100 words").text("WER 4.5%", s_dot);
            ui.id((wer, "size")).text(" · 274 MB", s);
            if widgets {
              ui.id((wer, "icon")).icon(Icon::INFO, 12.0, muted);
              _ = ui.control_size(ControlSize::Small).id((wer, "go")).button("Go");
            }
          });
        }
      };

      ui.col(fs.page, |ui| {
        ui.form_section(&fs, "Section", |ui| {
          ui.id("whole").form_row(&fs, FormRow::new("A").caption("WER 4.5% · 274 MB"), |_| {});
          ui.id("parts").form_row(&fs, FormRow::new("A").caption(caption("wer", false)), |_| {});
          ui.form_row(&fs, FormRow::new("B").caption(caption("on", true)), |_| {});
          let off = FormRow::new("B").caption(caption("off", true));
          ui.disabled(true).form_row(&fs, off, |_| {});

          // A text caption and the same widgets as controls, in a disabled row.
          let off = FormRow::new("C").caption("WER 4.5% · 274 MB");
          ui.disabled(true).id("dim").form_row(&fs, off, |ui| {
            ui.id(("dim", "icon")).icon(Icon::INFO, 12.0, muted);
            _ = ui.control_size(ControlSize::Small).id(("dim", "go")).button("Go");
          });
        });
      });
    }
  }

  /// The composed caption lies where the whole one does, the row as high; in a disabled row its
  /// text dims as a text caption, its icon and button once, as among the controls; its term shows
  /// its tooltip and reads it as its description, where it stands.
  #[test]
  fn a_caption_composed_reads_as_one() {
    let mut h = Harness::new(Composed, Size::new(400.0, 500.0), 2.0);
    let (whole, parts) = (h.rect(Id::of("whole")).unwrap(), h.rect(Id::of("parts")).unwrap());
    assert_eq!(whole.h, parts.h, "as high");
    let caption = h.rect(Id::of("whole").key("caption")).unwrap();
    let (a, b) = (h.rect(Id::of("wer")).unwrap(), h.rect(Id::of(("wer", "size"))).unwrap());
    let at = (caption.x, caption.y - whole.y);
    assert_eq!((a.x, a.y - parts.y), at, "where the caption is");
    assert!(a.x + a.w <= b.x && a.y == b.y, "on one line: {a:?} {b:?}");
    let read = r#"static text "WER 4.5%" desc "Errors per 100 words""#;
    assert!(h.a11y().lines().any(|l| l.trim() == read), "{}", h.a11y());

    // The darkest of a text's ink: the disabled row's lighter.
    let ink = |h: &mut Harness<Composed>, id: Id| {
      let r = h.rect(id).unwrap();
      let img = h.render();
      let px = (0..(r.w * 2.0) as i32).flat_map(|x| (0..(r.h * 2.0) as i32).map(move |y| (x, y)));
      px.map(|(x, y)| img.pixel(r.x + x as f32 / 2.0, r.y + y as f32 / 2.0)[0]).min().unwrap()
    };
    let (on, off) = (ink(&mut h, Id::of("wer")), ink(&mut h, Id::of("off")));
    let (whole, dim) =
      (ink(&mut h, Id::of("whole").key("caption")), ink(&mut h, Id::of("dim").key("caption")));
    assert!(
      on == whole && off == dim && off > on + 40,
      "dimmed: {on} {off}, as text {whole} {dim}"
    );
    // An icon and a button in it dim once, as they do among the row's controls.
    for part in ["icon", "go"] {
      let (was, now) = (ink(&mut h, Id::of(("off", part))), ink(&mut h, Id::of(("dim", part))));
      assert_eq!(was, now, "{part}: dimmed once");
      assert!(ink(&mut h, Id::of(("on", part))) < was, "{part}: dimmed");
    }

    h.move_to(a.x + 4.0, a.y + a.h / 2.0);
    h.wait(Duration::from_millis(400));
    assert_eq!(h.text(Id::of("wer").key("tip").nth(0)), Some("Errors per 100 words"));
  }

  /// A disclosure of two rows in a section, under a plain row, disabled by [Ui::disabled] when
  /// `.1`; `.0` the toggles.
  #[derive(Default)]
  struct Fold(usize, bool);

  impl App for Fold {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(Theme::PLATES_LIGHT);
      let fs = FormStyle::plates(&ui.theme());
      ui.col(fs.page, |ui| {
        ui.form_section(&fs, "Section", |ui| {
          ui.form_row(&fs, FormRow::new("Shown"), |_| {});
          let row = FormRow::new("Other models").caption("2 more");
          let r = ui.disabled(self.1).id("fold").form_disclosure(&fs, row, |ui| {
            ui.id("a").form_row(&fs, FormRow::new("A"), |_| {});
            ui.id("b").form_row(&fs, FormRow::new("B"), |_| {});
          });
          self.0 += r.response.changed as usize;

          let (off, c) = (FormRow::new("Off"), FormRow::new("Off"));
          let r = ui
            .disabled(true)
            .id("off")
            .form_disclosure(&fs, off, |ui| ui.id("c").form_row(&fs, c, |_| {}));
          self.0 += r.response.changed as usize;
        });
      });
    }
  }

  /// A click opens it, its rows under it and its chevron turning down; Space while focused
  /// closes it; assistive technology reads a disclosure triangle expanded or not.
  #[test]
  fn a_disclosure_opens_by_click_and_closes_by_space() {
    let mut h = Harness::new(Fold::default(), Size::new(400.0, 300.0), 2.0);
    let fold = Id::of("fold");
    let read =
      |h: &Harness<Fold>| h.a11y().lines().find(|l| l.contains("Other models")).map(str::to_owned);
    assert!(h.rect(Id::of("a")).is_none(), "collapsed at first");
    assert_eq!(
      read(&h).as_deref().map(str::trim),
      Some(r#"disclosure triangle "Other models" off desc "2 more""#)
    );
    let (r, c) = (h.rect(fold).unwrap(), h.rect(fold.key("chevron")).unwrap());
    let chevron = |h: &mut Harness<Fold>| {
      let img = h.render();
      // Ink at the end of the chevron's upper stroke pointing right, then pointing down.
      let (x, y) = (c.x + c.w / 2.0, c.y + c.h / 2.0);
      (img.pixel(x - 1.5, y - 4.0)[0], img.pixel(x + 4.0, y - 1.5)[0])
    };
    let right = chevron(&mut h);

    h.click_id(fold);
    h.frame();
    h.wait(Duration::from_millis(400));
    assert_eq!(h.app().0, 1);
    let (a, b) = (h.rect(Id::of("a")).unwrap(), h.rect(Id::of("b")).unwrap());
    assert!(r.y + r.h <= a.y && a.y + a.h <= b.y, "its rows under it: {r:?} {a:?} {b:?}");
    assert_eq!(
      read(&h).as_deref().map(str::trim),
      Some(r#"disclosure triangle "Other models" on expanded desc "2 more""#)
    );
    let down = chevron(&mut h);
    assert!(right.0 < right.1 && down.1 < down.0, "the chevron turned: {right:?} {down:?}");

    h.set_focus(Some(fold));
    h.key(Key::Char(' '), Modifiers::empty());
    h.frame();
    assert_eq!(h.app().0, 2);
    assert!(h.rect(Id::of("a")).is_none(), "closed by Space");

    // No hover fill; held down, one over its piece of the plate, to the plate's edge and its
    // corners, square in the plate's middle.
    let at = |h: &mut Harness<Fold>| {
      let img = h.render();
      let y = r.y + r.h / 2.0;
      [img.pixel(r.x + r.w - 40.0, y), img.pixel(r.x + 0.5, y), img.pixel(r.x + 0.5, r.y + 0.5)]
    };

    h.leave();
    h.wait(Duration::from_millis(400));
    let rest = at(&mut h);
    h.move_to(r.x + r.w - 40.0, r.y + r.h / 2.0);
    h.wait(Duration::from_millis(400));
    assert_eq!(at(&mut h), rest, "no hover fill");

    h.press(r.x + r.w - 40.0, r.y + r.h / 2.0);
    h.frame();
    let held = at(&mut h);
    assert!(held[0] != rest[0] && held == [held[0]; 3], "pressed, full: {held:?} {rest:?}");
    h.release(r.x + r.w - 40.0, r.y + r.h / 2.0);
    h.frame();

    let n = h.app().0;
    h.click_id(Id::of("off"));
    h.frame();
    assert!(h.rect(Id::of("c")).is_none() && h.app().0 == n, "disabled");
  }

  /// A disclosure in its section, on the window's ground, alone or with a row of the app's own
  /// under it in the plate (`.0`).
  struct Held(bool);

  impl App for Held {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(Theme::PLATES_LIGHT);
      let fs = FormStyle::plates(&ui.theme());
      let after = self.0;
      ui.col(fs.page.w(grow()).h(grow()).bg(fs.bg), |ui| {
        ui.form_section(&fs, "Section", |ui| {
          ui.id("fold").form_disclosure(&fs, FormRow::new("Other models"), |_| {});
          if after {
            ui.row(Style::new().w(grow()).min_h(40.0), |_| {});
          }
        });
      });
    }
  }

  /// Held down, the plate's only row is filled to its edges and rounded at all four corners
  /// as the plate: at the top as the first row, at the bottom as the one the section ends with.
  #[test]
  fn a_held_rows_fill_is_rounded_where_the_plate_is() {
    let mut h = Harness::new(Held(false), Size::new(400.0, 200.0), 2.0);
    let r = h.rect(Id::of("fold")).unwrap();
    let (x, y) = (r.x + r.w - 40.0, r.y + r.h / 2.0);
    h.press(x, y);
    h.frame();
    let img = h.render();
    let (fill, ground) = (img.pixel(x, y), img.pixel(r.x - 4.0, y));
    assert_ne!(fill, ground);
    assert_eq!((img.pixel(r.x + 0.5, y), img.pixel(r.x + r.w - 0.5, y)), (fill, fill));

    // A point in from each corner of the row's box: the ground, the corner cut off.
    let (l, rr, t, b) = (r.x + 0.5, r.x + r.w - 0.5, r.y + 0.5, r.y + r.h - 0.5);
    for (cx, cy) in [(l, t), (rr, t), (l, b), (rr, b)] {
      assert_eq!(img.pixel(cx, cy), ground, "rounded at ({cx}, {cy})");
    }
  }

  /// Held down with a row of the app's own under it in the plate, a row's fill keeps square
  /// bottom corners: the plate goes on under it.
  #[test]
  fn a_held_row_above_more_of_the_plate_is_square_at_its_bottom() {
    let mut h = Harness::new(Held(true), Size::new(400.0, 200.0), 2.0);
    let r = h.rect(Id::of("fold")).unwrap();
    let (x, y) = (r.x + r.w - 40.0, r.y + r.h / 2.0);
    h.press(x, y);
    h.frame();
    let img = h.render();
    let (fill, ground) = (img.pixel(x, y), img.pixel(r.x - 4.0, y));
    assert_ne!(fill, ground);
    let (l, rr, t, b) = (r.x + 0.5, r.x + r.w - 0.5, r.y + 0.5, r.y + r.h - 0.5);
    for (cx, cy) in [(l, t), (rr, t)] {
      assert_eq!(img.pixel(cx, cy), ground, "rounded at ({cx}, {cy})");
    }

    for (cx, cy) in [(l, b), (rr, b)] {
      assert_eq!(img.pixel(cx, cy), fill, "square at ({cx}, {cy})");
    }
  }

  /// A click on the chevron toggles its row. Disabled, by the row or by [Ui::disabled] while it
  /// has focus: dimmed, read disabled, out of the Tab order, the focus let go, Space ignored.
  #[test]
  fn a_disclosure_toggles_by_its_chevron_and_disabled_takes_nothing() {
    let mut h = Harness::new(Fold::default(), Size::new(400.0, 300.0), 2.0);
    let (fold, off) = (Id::of("fold"), Id::of("off"));
    h.click_id(fold.key("chevron"));
    h.frame();
    assert!(h.app().0 == 1 && h.rect(Id::of("a")).is_some(), "the chevron's click");

    let read = |h: &Harness<Fold>, name: &str| {
      let tree = h.a11y();
      tree.lines().map(str::trim).find(|l| l.contains(name)).unwrap_or_default().to_owned()
    };
    assert!(read(&h, "\"Off\"").contains("disabled"), "{}", read(&h, "\"Off\""));
    assert!(!read(&h, "\"Other models\"").contains("disabled"));

    // Its label in the tertiary colour, the other's in the text's.
    let ink = |h: &mut Harness<Fold>, id: Id| {
      let r = h.rect(id.key("label")).unwrap();
      let img = h.render();
      let px = (0..(r.w * 2.0) as i32).flat_map(|x| (0..(r.h * 2.0) as i32).map(move |y| (x, y)));
      px.map(|(x, y)| img.pixel(r.x + x as f32 / 2.0, r.y + y as f32 / 2.0)[0]).min().unwrap()
    };
    let (on_ink, off_ink) = (ink(&mut h, fold), ink(&mut h, off));
    assert!(off_ink > on_ink + 60, "dimmed: {on_ink} {off_ink}");

    h.set_focus(Some(fold));
    for _ in 0..3 {
      h.key(NamedKey::Tab, Modifiers::empty());
      assert_ne!(h.focus_id(), Some(off), "out of the Tab order");
    }

    h.set_focus(Some(fold));
    h.app_mut().1 = true;
    h.frame();
    assert_eq!(h.focus_id(), None, "the focus let go");
    assert!(read(&h, "\"Other models\"").contains("disabled"));
    h.key(Key::Char(' '), Modifiers::empty());
    h.frame();
    assert_eq!(h.app().0, 1, "Space ignored");
  }

  /// Toolbar tabs, disabled or not, in the light theme.
  struct Bar(bool);

  impl App for Bar {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(Theme::PLATES_LIGHT);
      let fs = FormStyle::plates(&ui.theme());
      let tabs = [Tag::new(0, "General").icon(Icon::GEAR), Tag::new(1, "About").icon(Icon::INFO)];
      ui.col(Style::new().w(grow()).h(grow()).bg(fs.bg), |ui| {
        ui.disabled(self.0).id("bar").toolbar_tabs(&fs, &mut 0, &tabs);
      });
    }
  }

  /// A section titled by a string, one with a header built of a title and a note and a footer
  /// (disabled when `.0`), and one with an empty title.
  struct Sections(bool);

  impl App for Sections {
    fn view(&mut self, ui: &mut Ui) {
      ui.set_theme(Theme::PLATES_LIGHT);
      let fs = FormStyle::plates(&ui.theme());
      ui.col(fs.page.bg(fs.bg), |ui| {
        ui.id("a").form_section(&fs, "Startup", |ui| ui.form_row(&fs, FormRow::new("A"), |_| {}));
        let head = |ui: &mut Ui, s: TextStyle| {
          ui.id("title").text("Storage", s);
          ui.spacer();
          ui.id("note").text("640 MB used", fs.note);
        };
        let section = Section::new(head).footer("Kept until you clear it.");
        let b = ui.disabled(self.0).id("b");
        b.form_section(&fs, section, |ui| ui.form_row(&fs, FormRow::new("B"), |_| {}));
        ui.id("c")
          .form_section(&fs, "", |ui| ui.id("row").form_row(&fs, FormRow::new("C"), |_| {}));
      });
    }
  }

  /// The header over the plate, its note at the right on the title's line; the footer under the
  /// plate in the caption's style; an empty title shows no header.
  #[test]
  fn a_section_has_a_header_and_a_footer() {
    let h = Harness::new(Sections(false), Size::new(400.0, 400.0), 1.0);
    let (title, note) = (h.rect(Id::of("b").key("header")), h.rect(Id::of("note")).unwrap());
    assert!(title.is_none(), "a built header has no text of its own");
    let b = h.rect(Id::of("b")).unwrap();
    assert!(note.x + note.w > b.x + b.w - 20.0, "the note at the right: {note:?} in {b:?}");

    let foot = h.rect(Id::of("b").key("footer")).unwrap();
    assert!(foot.y + foot.h <= b.y + b.h && foot.y > note.y + 30.0, "under the plate: {foot:?}");
    let Kind::Text { style, .. } = h.rt.ui.last.get(Id::of("b").key("footer")).unwrap().kind else {
      panic!()
    };
    assert_eq!(style, FormStyle::plates(&Theme::PLATES_LIGHT).caption);

    let (c, row) = (h.rect(Id::of("c")).unwrap(), h.rect(Id::of("row")).unwrap());
    assert_eq!(c.y, row.y, "no header");
    assert!(h.rect(Id::of("a").key("header")).is_some());
  }

  /// A disabled section dims its header, title and note alike, and its footer, as a disabled
  /// control: each lighter on the page than enabled.
  #[test]
  fn a_disabled_section_dims_its_header_and_footer() {
    let darkest = |off: bool, id: Id| {
      let mut h = Harness::new(Sections(off), Size::new(400.0, 400.0), 2.0);
      let (r, img) = (h.rect(id).unwrap(), h.render());
      let px = (0..(r.w * 2.0) as i32).flat_map(|x| (0..(r.h * 2.0) as i32).map(move |y| (x, y)));
      px.map(|(x, y)| img.pixel(r.x + x as f32 / 2.0, r.y + y as f32 / 2.0)[0]).min().unwrap()
    };
    for id in [Id::of("title"), Id::of("note"), Id::of("b").key("footer")] {
      let (on, off) = (darkest(false, id), darkest(true, id));
      assert!(off > on + 30, "{id:?}: {on} enabled, {off} disabled");
    }
  }

  /// The disclosure's chevron pointing right, [Icon::CHEVRON_RIGHT] stroked as wide beside it,
  /// and [Icon::CHEVRON_LEFT], each in a box as the disclosure's, black on white.
  struct Chevrons;

  impl App for Chevrons {
    fn view(&mut self, ui: &mut Ui) {
      const INK: Color = [0.0, 0.0, 0.0, 1.0];
      let s = Style::new().w(px(14.0)).h(px(14.0));
      ui.row(Style::new().w(grow()).h(grow()).bg(WHITE), |ui| {
        ui.canvas(s, |f, r| chevron(f, r, 0.0, INK));
        for icon in [Icon::CHEVRON_RIGHT, Icon::CHEVRON_LEFT] {
          ui.canvas(s, move |f, r| icon.stroke(1.5 * 24.0 / 14.0).draw(f, r, INK));
        }
      });
    }
  }

  /// The chevron icons are the disclosure's chevron: the right one draws its pixels, the left
  /// one them mirrored.
  #[test]
  fn the_chevron_icons_are_the_disclosures_chevron() {
    let mut h = Harness::new(Chevrons, Size::new(42.0, 14.0), 2.0);
    let img = h.render();
    let at = |x: usize, y: usize| img.pixel(x as f32 / 2.0, y as f32 / 2.0)[0];
    let px = || (0..28).flat_map(|x| (0..28).map(move |y| (x, y)));
    assert!(px().filter(|&(x, y)| at(x, y) < 128).count() > 20, "the chevron has ink");
    for (x, y) in px() {
      let (drawn, right, left) = (at(x, y), at(28 + x, y), at(56 + 27 - x, y));
      assert!(drawn.abs_diff(right) <= 2, "right at {x}, {y}: {drawn} and {right}");
      assert!(drawn.abs_diff(left) <= 2, "left at {x}, {y}: {drawn} and {left}");
    }
  }

  #[test]
  fn a_disabled_toolbar_dims_its_icons() {
    // The unselected tab's icon, above its label.
    let darkest = |off: bool| {
      let mut h = Harness::new(Bar(off), Size::new(300.0, 80.0), 2.0);
      let r = h.rect(Id::of("bar").key(1)).unwrap();
      let img = h.render();
      let px = (0..(r.w * 2.0) as i32).flat_map(|x| (0..56).map(move |y| (x, y)));
      px.map(|(x, y)| img.pixel(r.x + x as f32 / 2.0, r.y + y as f32 / 2.0)[0]).min().unwrap()
    };
    let (on, off) = (darkest(false), darkest(true));
    assert!(off > on + 30, "the icon at {on} enabled, {off} disabled");
  }

  #[test]
  fn tabs_without_a_name_build_under_a_title_bar() {
    struct Unnamed;
    impl App for Unnamed {
      fn view(&mut self, ui: &mut Ui) {
        let fs = FormStyle::plates(&ui.theme());
        ui.toolbar_tabs(&fs, &mut 0, &[Tag::new(0, "General").icon(Icon::GEAR)]);
      }
    }

    let mut h = Harness::new(Unnamed, Size::new(200.0, 120.0), 1.0);
    h.rt.set_titlebar(Some(mac_titlebar("Preferences", false)));
    h.frame();
    assert!(h.rt.drags_window(Point::new(5.0, 16.0)));
  }

  #[test]
  fn tabs_sit_halfway_under_the_os_title_bar_and_never_drag_the_window() {
    let mut h = Harness::new(Bar(false), Size::new(300.0, 120.0), 2.0);
    let tab = h.rect(Id::of("bar").key(1)).unwrap();
    assert_eq!(tab.y, 8.0, "8 over the tabs");
    // The hairline the last half point of the 8 under them, over the window's ground.
    let img = h.render();
    let at = |dy: f32| img.pixel(5.0, tab.y + tab.h + dy)[0];
    assert!(at(7.75) < at(4.0), "the hairline at {}, the ground at {}", at(7.75), at(4.0));
    assert!(!h.rt.drags_window(Point::new(5.0, 20.0)));
  }

  #[test]
  fn under_its_own_title_bar_the_toolbar_has_the_title_and_drags_the_window() {
    let mut h = Harness::new(Bar(false), Size::new(300.0, 120.0), 2.0);
    h.rt.set_titlebar(Some(mac_titlebar("Preferences", false)));
    h.frame();
    let tab = h.rect(Id::of("bar").key(1)).unwrap();
    assert_eq!(tab.y, 32.0, "the tabs right under the title bar");
    // The title's ink in the middle of the line.
    let img = h.render();
    let ink =
      (0..600).filter_map(|x| (0..64).map(|y| img.pixel(x as f32 / 2.0, y as f32 / 2.0)[0]).min());
    assert!(ink.min().unwrap() < 200, "the title in the title bar");
    assert!(h.rt.drags_window(Point::new(150.0, 16.0)), "the title line drags the window");
    assert!(h.rt.drags_window(Point::new(5.0, tab.y + 10.0)), "so does the bar beside the tabs");
    assert!(!h.rt.drags_window(Point::new(tab.x + 10.0, tab.y + 10.0)), "a tab is clicked");
  }

  #[test]
  fn every_with_sets_its_field() {
    let t = FormStyle::plates(&Theme::PLATES_LIGHT)
      .with_head(TextStyle::new(Font::mono(0.0), rgb(0)))
      .with_note(TextStyle::new(Font::mono(1.0), rgb(1)))
      .with_head_pad([2.0, 0.5, 1.0, 1.5])
      .with_subtitle(TextStyle::new(Font::mono(3.0), rgb(3)))
      .with_subtitle_gap(4.5)
      .with_foot_pad([5.0, 0.5, 1.0, 1.5])
      .with_group(Style::new().pad(6.0))
      .with_row(Style::new().pad(7.0))
      .with_pad_y(8.5)
      .with_gap(9.5)
      .with_divider(rgb(11))
      .with_hairline(11.5)
      .with_inset([12.0, 0.5])
      .with_label(TextStyle::new(Font::mono(13.0), rgb(13)))
      .with_caption(TextStyle::new(Font::mono(14.0), rgb(14)))
      .with_tile(Style::new().pad(15.0))
      .with_tile_x(16.5)
      .with_tile_text(TextStyle::new(Font::mono(17.0), rgb(17)))
      .with_tile_icon(18.5)
      .with_page(Style::new().pad(19.0))
      .with_toolbar(Style::new().pad(20.0))
      .with_title(TextStyle::new(Font::mono(21.0), rgb(21)))
      .with_tab(Style::new().pad(22.0))
      .with_tab_text(TextStyle::new(Font::mono(23.0), rgb(23)))
      .with_tab_icon(24.5)
      .with_tab_stroke(25.5)
      .with_tab_on(Style::new().pad(26.0))
      .with_tab_glass(None)
      .with_footer(Style::new().pad(28.0))
      .with_bg(rgb(30))
      .with_fade(30.5);
    assert_eq!(
      t,
      FormStyle {
        head: TextStyle::new(Font::mono(0.0), rgb(0)),
        note: TextStyle::new(Font::mono(1.0), rgb(1)),
        head_pad: [2.0, 0.5, 1.0, 1.5],
        subtitle: TextStyle::new(Font::mono(3.0), rgb(3)),
        subtitle_gap: 4.5,
        foot_pad: [5.0, 0.5, 1.0, 1.5],
        group: Style::new().pad(6.0),
        row: Style::new().pad(7.0),
        pad_y: 8.5,
        gap: 9.5,
        divider: rgb(11),
        hairline: 11.5,
        inset: [12.0, 0.5],
        label: TextStyle::new(Font::mono(13.0), rgb(13)),
        caption: TextStyle::new(Font::mono(14.0), rgb(14)),
        tile: Style::new().pad(15.0),
        tile_x: 16.5,
        tile_text: TextStyle::new(Font::mono(17.0), rgb(17)),
        tile_icon: 18.5,
        page: Style::new().pad(19.0),
        toolbar: Style::new().pad(20.0),
        title: TextStyle::new(Font::mono(21.0), rgb(21)),
        tab: Style::new().pad(22.0),
        tab_text: TextStyle::new(Font::mono(23.0), rgb(23)),
        tab_icon: 24.5,
        tab_stroke: 25.5,
        tab_on: Style::new().pad(26.0),
        tab_glass: None,
        footer: Style::new().pad(28.0),
        bg: rgb(30),
        fade: 30.5
      }
    );
  }

  #[test]
  fn every_glass_with_sets_its_colour() {
    let t = FormStyle::plates(&Theme::PLATES_DARK)
      .tab_glass()
      .unwrap()
      .with_ground(rgb(1))
      .with_fill(rgb(2))
      .with_rim(rgb(3))
      .with_light(rgb(4))
      .with_glow(rgb(5));
    assert_eq!(t, Glass { ground: rgb(1), fill: rgb(2), rim: rgb(3), light: rgb(4), glow: rgb(5) });
  }
}
