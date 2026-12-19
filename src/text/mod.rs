// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! Text: shaping through the platform's text backend (`platform::text`: CoreText on
//! macOS) with a shaped-line cache, glyphs rasterized by it into an R8 atlas and colour glyphs
//! (emoji) into an RGBA one (`atlas`). Fonts are shaped at their point size; only glyph bitmaps
//! are made at the pixel size. A line longer than [LONG] is shaped, measured and drawn in pieces
//! cut by its content ([TextSystem::pieces]), so typing into a megabyte on one line shapes the
//! piece it types in, not the line. A font's features ([Font::monospaced_digit]) are its face's:
//! the backend makes a face of its own for them, so shaped lines, kept by face, key on them.
//! Everything here but the backend is portable.

mod atlas;
pub(crate) mod edit;
mod memo;

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;

pub(crate) use atlas::{ATLAS_SIZE, AtlasGlyph, COLOR_ATLAS_SIZE, Upload};

use self::atlas::Atlas;
pub(crate) use self::memo::Memo;
use crate::geom::Color;
use crate::platform::text::{self as sys, Face};

/// Shaped lines kept before eviction starts dropping those not drawn in the last frame.
const LINE_CAP: usize = 4096;
/// A line longer than this, in bytes, is shaped in pieces ([pieces]), each kept apart: an edit
/// of a megabyte on one line shapes the piece it is in, not the line.
pub(crate) const LONG: usize = 8 << 10;
/// Long lines kept whole besides their pieces: a long line edited makes one per keystroke, each
/// as big as its text.
const LONG_KEPT: usize = 4;
/// Faces kept (fonts at every size asked, and their fallbacks) before the text system starts
/// over: an app animating a font size makes a face per size.
const FACE_CAP: usize = 256;
/// Font smoothing by default: it matched AppKit's text best in a side-by-side comparison.
pub(crate) const SMOOTH: bool = true;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Weight {
  Regular,
  Medium,
  Semibold,
  Bold,
}

/// The system font's design, as SwiftUI's `Font.Design`: SF Pro or SF Mono on macOS.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Design {
  #[default]
  Default,
  Monospaced,
}

/// The system UI font in a [Design]; `size` in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
  pub(crate) size: f32,
  pub(crate) weight: Weight,
  pub(crate) design: Design,
  pub(crate) italic: bool,
  /// Its digits all one width ([Font::monospaced_digit]).
  pub(crate) monospaced_digit: bool,
}

impl Font {
  pub const fn ui(size: f32) -> Self {
    let (weight, design) = (Weight::Regular, Design::Default);
    Self { size, weight, design, italic: false, monospaced_digit: false }
  }

  /// The monospaced system font, as SwiftUI's `.monospaced()`.
  pub const fn mono(size: f32) -> Self {
    Self { design: Design::Monospaced, ..Self::ui(size) }
  }

  pub const fn weight(self, weight: Weight) -> Self {
    Self { weight, ..self }
  }

  /// The font's italic, as SwiftUI's `.italic()`: SF Pro's and SF Mono's own, Segoe UI's, the
  /// family's italic face fontconfig finds on Linux (upright where it has none).
  pub const fn italic(self) -> Self {
    Self { italic: true, ..self }
  }

  /// The font with digits of one width (its tabular figures), letters still proportional, as
  /// SwiftUI's `.monospacedDigit()`: a timer or a counter keeps its width as its number changes, a
  /// column of numbers lines up.
  pub const fn monospaced_digit(self) -> Self {
    Self { monospaced_digit: true, ..self }
  }

  /// The same font in `size` points: a title from the bold body font.
  pub const fn size(self, size: f32) -> Self {
    Self { size, ..self }
  }

  pub const fn get_size(&self) -> f32 {
    self.size
  }
}

/// Vertical metrics of a font in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct Metrics {
  pub ascent: f32,
  pub descent: f32,
  pub leading: f32,
  /// Heights of the capitals and the lowercase letters above the baseline: where a mark set
  /// beside the text centres.
  pub cap_height: f32,
  pub x_height: f32,
}

impl Metrics {
  /// The distance between baselines, rounded up to whole points.
  pub fn line_height(&self) -> f32 {
    (self.ascent + self.descent + self.leading).ceil()
  }
}

/// A glyph's bitmap in pixels, from the backend: `left` right of the pen position and `bottom`
/// above the baseline (y up), `w` x `h` pixels with rows top-down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct GlyphBox {
  pub left: i32,
  pub bottom: i32,
  pub w: usize,
  pub h: usize,
}

/// How glyphs are rasterized; each backend reads what it uses (macOS no `text`, Linux no `smooth`
/// or `dark`).
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
  not(target_os = "windows"),
  expect(dead_code, reason = "Windows alone reads every field")
)]
pub(crate) struct Raster {
  pub scale: f32,
  /// Font smoothing (CoreGraphics' stem darkening on current macOS).
  pub smooth: bool,
  /// With smoothing: rasterize for dark text on a light background, which CoreGraphics
  /// darkens less than light text on dark.
  pub dark: bool,
  /// The text's sRGB colour, for a colour glyph's layers drawn in it ([sys::color_glyph]).
  pub text: [u8; 3],
}

/// A shaped glyph: `face` indexes the text system's faces (the run's font after fallback), `x`
/// is the pen position in points from the line start, `y` how far the shaper raised it above
/// the baseline (a mark on a capital, or on another mark).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Glyph {
  pub face: u16,
  pub id: u16,
  pub x: f32,
  pub y: f32,
}

/// How far a line's ink reaches, in points: `left` and `right` of any of its glyphs' pen
/// positions, `up` above and `down` below the baseline (a glyph the shaper raised included).
/// Drawing culls the glyphs out of view by it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Ink {
  pub left: f32,
  pub right: f32,
  pub up: f32,
  pub down: f32,
}

impl Ink {
  /// Each side the farther of the two.
  pub(crate) fn max(self, o: Ink) -> Ink {
    let (a, b) = (self, o);
    Ink {
      left: a.left.max(b.left),
      right: a.right.max(b.right),
      up: a.up.max(b.up),
      down: a.down.max(b.down),
    }
  }
}

#[derive(Debug)]
pub(crate) struct Line {
  pub glyphs: Vec<Glyph>,
  /// Per glyph, the byte offset in the line's text where its cluster starts (apart from the
  /// glyphs, which drawing walks).
  pub clusters: Vec<u32>,
  /// Advance width in points.
  pub width: f32,
  /// Its glyphs' ink bounds: [TextSystem::layout] fills them in.
  pub ink: Ink,
}

struct Entry {
  face: u16,
  text: Box<str>,
  line: Rc<Line>,
  /// The last frame that used it.
  frame: u64,
}

pub(crate) struct TextSystem {
  scale: f32,
  /// Requested fonts and the face each resolved to: a few, searched in order (a hash lookup
  /// cost more per text element); bounded by [FACE_CAP].
  fonts: Vec<(Font, u16)>,
  pub(crate) faces: Vec<Face>,
  /// Per face.
  metrics: Vec<Metrics>,
  /// Per face: its glyphs are colour bitmaps (Apple Color Emoji).
  color_faces: Vec<bool>,
  /// Per glyph of a colour face: how it draws ([sys::color_glyph]).
  color_glyphs: HashMap<(u16, u16), Option<bool>, BuildHasherDefault<FxHasher>>,
  /// Per glyph (face, id): its ink box in points (left, right, top, bottom; y up), from the
  /// backend's pixel box at the scale it was first asked at, padding included.
  ink: HashMap<(u16, u16), Option<[f32; 4]>, BuildHasherDefault<FxHasher>>,
  /// Keyed by a hash of (face, text); the entry keeps the text to rule out collisions, so a hit
  /// allocates nothing.
  lines: HashMap<u64, Entry, BuildHasherDefault<FxHasher>>,
  line_cap: usize,
  /// The keys of the long lines in `lines`, the oldest first; at most [LONG_KEPT].
  long: Vec<u64>,
  /// The pieces of the long lines asked last ([TextSystem::pieces]), the newest first; at most
  /// [LONG_KEPT].
  cuts: Vec<(Box<str>, Pieces)>,
  atlas: Atlas,
  color_atlas: Atlas,
  uploads: Vec<Upload>,
  smooth: bool,
  frame: u64,
  /// The last frame reset a full atlas and asked to be drawn again: if the redrawn frame fills
  /// it too (its own glyphs don't fit), it is not drawn a third time.
  refilled: bool,
  /// Text formatted for drawing ([crate::Frame::text_at]), kept so a steady frame allocates
  /// nothing.
  pub(crate) scratch: String,
}

impl TextSystem {
  pub(crate) fn new(scale: f32) -> Self {
    Self {
      scale,
      fonts: Vec::new(),
      faces: Vec::new(),
      metrics: Vec::new(),
      color_faces: Vec::new(),
      color_glyphs: HashMap::default(),
      ink: HashMap::default(),
      lines: HashMap::default(),
      line_cap: LINE_CAP,
      long: Vec::new(),
      cuts: Vec::new(),
      atlas: Atlas::new(ATLAS_SIZE, false),
      color_atlas: Atlas::new(COLOR_ATLAS_SIZE, true),
      uploads: Vec::new(),
      smooth: SMOOTH,
      frame: 0,
      refilled: false,
      scratch: String::new(),
    }
  }

  pub(crate) fn scale(&self) -> f32 {
    self.scale
  }

  /// Drops the glyph bitmaps made at the old scale; the atlas refills from the start. Shaped
  /// lines are in points and stay.
  pub(crate) fn set_scale(&mut self, scale: f32) {
    if scale == self.scale {
      return;
    }

    self.scale = scale;
    self.atlas.reset();
    self.color_atlas.reset();
  }

  #[cfg(test)]
  pub(crate) fn smoothing(&self) -> bool {
    self.smooth
  }

  /// Turns font smoothing of coverage glyphs on or off (on by default); the atlas refills.
  #[cfg(test)]
  pub(crate) fn set_smoothing(&mut self, smooth: bool) {
    if smooth == self.smooth {
      return;
    }

    self.smooth = smooth;
    self.atlas.reset();
  }

  /// Atlas pixels rasterized since the last call, for the renderer to copy into its textures.
  pub(crate) fn uploads(&mut self) -> std::vec::Drain<'_, Upload> {
    self.uploads.drain(..)
  }

  /// The uploads [Self::uploads] would drain, left in place: a second renderer reads them
  /// first.
  pub(crate) fn pending(&self) -> &[Upload] {
    &self.uploads
  }

  /// Ends a frame: evicts lines it didn't use once the cache is over its cap, starts over when
  /// there are too many faces, and resets a full atlas. Returns true when glyphs were dropped
  /// this frame, so it must be drawn again; not twice in a row, so a frame whose glyphs don't fit
  /// the atlas draws with some missing instead of looping.
  pub(crate) fn end_frame(&mut self) -> bool {
    if self.lines.len() > self.line_cap {
      let frame = self.frame;
      self.lines.retain(|_, e| e.frame == frame);
    }

    self.frame += 1;
    if self.faces.len() > FACE_CAP {
      // Lines and atlas slots name faces by index: they go too.
      self.fonts.clear();
      self.faces.clear();
      self.metrics.clear();
      self.color_faces.clear();
      self.color_glyphs.clear();
      self.ink.clear();
      self.lines.clear();
      self.atlas.reset();
      self.color_atlas.reset();

      // Drawn again once, not over and over when every frame asks for this many.
      let again = !self.refilled;
      self.refilled = again;
      return again;
    }

    let full = self.atlas.full || self.color_atlas.full;
    let dropped = full && !self.refilled;
    if dropped {
      for atlas in [&mut self.atlas, &mut self.color_atlas] {
        if atlas.full {
          atlas.reset();
        }
      }
    }

    self.refilled = dropped;
    dropped
  }

  pub(crate) fn measure(&mut self, s: &str, font: Font) -> f32 {
    self.extent(s, font).0
  }

  /// The pieces a line longer than [LONG] is shaped, measured and drawn in ([cut]), kept for the
  /// last few lines asked: a frame asks for its line several times.
  pub(crate) fn pieces(&mut self, s: &str) -> Pieces {
    if let Some(k) = self.cuts.iter().position(|(t, _)| **t == *s) {
      let e = self.cuts.remove(k);
      let r = e.1.clone();
      self.cuts.insert(0, e);
      return r;
    }

    let r: Pieces = cut(s).into();
    self.cuts.insert(0, (s.into(), r.clone()));
    self.cuts.truncate(LONG_KEPT);
    r
  }

  /// The advance width of `s` and how far its ink reaches, as [TextSystem::layout]'s line; a long
  /// line's by its pieces, not joined.
  pub(crate) fn extent(&mut self, s: &str, font: Font) -> (f32, Ink) {
    if s.len() <= LONG {
      let line = self.layout(s, font);
      return (line.width, line.ink);
    }

    let (mut w, mut ink) = (0.0, Ink::default());
    for r in self.pieces(s).iter().cloned() {
      let p = self.layout(&s[r], font);
      (w, ink) = (w + p.width, ink.max(p.ink));
    }

    (w, ink)
  }

  /// Calls `f(offset, x)` for every grapheme boundary of `s` in order, the start and the end
  /// included: where a caret goes, in points from the line start. A boundary inside a glyph
  /// (a ligature) is placed in proportion to its bytes. Left-to-right text only: the
  /// positions of right-to-left runs come out in logical order, not visual.
  pub(crate) fn carets(&mut self, s: &str, font: Font, mut f: impl FnMut(usize, f32)) {
    if s.len() <= LONG {
      return self.line_carets(s, font, &mut f);
    }

    // A long line's by its pieces, each going on from where the one before ends.
    let mut x = 0.0;
    for r in self.pieces(s).iter().cloned() {
      let (at, start) = (r.start, x);
      self.line_carets(&s[r], font, &mut |i, cx| {
        if i > 0 || at == 0 {
          f(at + i, start + cx);
        }

        x = start + cx;
      });
    }
  }

  /// [TextSystem::carets] of `s` shaped whole.
  fn line_carets(&mut self, s: &str, font: Font, f: &mut dyn FnMut(usize, f32)) {
    let line = self.layout(s, font);
    let (g, at) = (&line.glyphs, &line.clusters);
    // The first glyph of the cluster after glyph `k`.
    let next = |k: usize| (k + 1..g.len()).find(|&j| at[j] != at[k]);
    let mut k = 0;
    // The boundaries in one pass: a run of flags isn't counted back at each.
    for b in std::iter::once(0).chain(edit::graphemes(s).map(|g| g.end)) {
      while let Some(j) = (k < g.len()).then(|| next(k)).flatten()
        && at[j] as usize <= b
      {
        k = j;
      }

      let x = match g.get(k) {
        _ if b >= s.len() => line.width,
        Some(c) if at[k] as usize <= b => {
          let (a0, x0) = (at[k] as usize, c.x);
          let (a1, x1) = next(k).map_or((s.len(), line.width), |j| (at[j] as usize, g[j].x));
          match a1 > a0 && b > a0 {
            true => x0 + (x1 - x0) * (b - a0) as f32 / (a1 - a0) as f32,
            false => x0,
          }
        }
        _ => 0.0,
      };

      f(b, x);
    }
  }

  /// Ascent, descent, leading, cap and x-height of `font` (its primary face, before fallback).
  pub(crate) fn metrics(&mut self, font: Font) -> Metrics {
    let face = self.face(font);
    self.metrics[face as usize]
  }

  /// Shapes `s` (kerning, ligatures, font fallback), cached per (font, text). Its glyphs index
  /// the faces of this frame: a line is not kept past the frame's end, when they may start over.
  pub(crate) fn layout(&mut self, s: &str, font: Font) -> Rc<Line> {
    let face = self.face(font);
    let mut h = FxHasher::default();
    (face, s).hash(&mut h);
    let key = h.finish();
    if let Some(e) = self.lines.get_mut(&key)
      && e.face == face
      && *e.text == *s
    {
      e.frame = self.frame;
      return e.line.clone();
    }

    // A long line by its pieces; a few kept whole, each as big as its text.
    let line =
      Rc::new(if s.len() > LONG { self.joined(s, font, face) } else { self.shape(s, face) });
    let entry = Entry { face, text: s.into(), line: line.clone(), frame: self.frame };
    self.lines.insert(key, entry);
    if s.len() > LONG {
      self.long.push(key);
      if self.long.len() > LONG_KEPT {
        let old = self.long.remove(0);
        self.lines.remove(&old);
      }
    }

    line
  }

  /// A long line's pieces ([pieces]) shaped apart, each cached, and laid side by side; one
  /// piece is shaped whole.
  fn joined(&mut self, s: &str, font: Font, face: u16) -> Line {
    let mut out =
      Line { glyphs: Vec::new(), clusters: Vec::new(), width: 0.0, ink: Ink::default() };
    for r in self.pieces(s).iter().cloned() {
      if r.len() == s.len() {
        return self.shape(s, face);
      }

      let (p, at) = (self.layout(&s[r.clone()], font), r.start as u32);
      let x = out.width;
      out.glyphs.extend(p.glyphs.iter().map(|g| Glyph { x: g.x + x, ..*g }));
      out.clusters.extend(p.clusters.iter().map(|&c| c + at));
      (out.ink, out.width) = (out.ink.max(p.ink), out.width + p.width);
    }

    out
  }

  /// The atlas slot of a glyph at one of 4 horizontal subpixel offsets, `sub` (colour glyphs have
  /// one), rasterized on first use for text of `color`: dark text (on a light background) or
  /// light gets its own coverage, and a colour glyph with layers in the text's colour its own
  /// bitmap per colour. A colour face's monochrome glyph is a coverage one, tinted like text.
  /// `None` for glyphs with no pixels (spaces), when the atlas is full, or for a face there is
  /// no more (a line kept from before the faces started over).
  pub(crate) fn glyph(&mut self, face: u16, id: u16, sub: u8, color: Color) -> Option<AtlasGlyph> {
    let paint = self.paint(face, id);
    let font = self.faces.get(face as usize)?;
    // Rec. 709 luma of the sRGB colour: dark text gets the glyphs smoothed for light grounds.
    // Only smoothing depends on the text's polarity.
    let dark = 0.2126 * color[0] + 0.7152 * color[1] + 0.0722 * color[2] < 0.5 && self.smooth;
    let text = [0, 1, 2].map(|i| (color[i].clamp(0.0, 1.0) * 255.0).round() as u8);
    let raster = Raster { scale: self.scale, smooth: self.smooth, dark, text };
    match paint {
      Some(tinted) => {
        let [r, g, b] = text;
        let variant = match tinted {
          true => 1 << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32,
          false => 0,
        };

        self.color_atlas.glyph(font, raster, (face, id, variant), &mut self.uploads)
      }
      None => {
        let key = (face, id, (sub | (dark as u8) << 2) as u32);
        self.atlas.glyph(font, raster, key, &mut self.uploads)
      }
    }
  }

  /// How a colour face's glyph draws ([sys::color_glyph]); `None` for a coverage glyph.
  fn paint(&mut self, face: u16, id: u16) -> Option<bool> {
    let font = self.faces.get(face as usize).filter(|_| self.color_faces[face as usize])?;
    *self.color_glyphs.entry((face, id)).or_insert_with(|| sys::color_glyph(font, id))
  }

  fn face(&mut self, font: Font) -> u16 {
    if let Some(&(_, face)) = self.fonts.iter().find(|(f, _)| *f == font) {
      return face;
    }

    let face = self.face_index(sys::face(font));
    self.fonts.push((font, face));
    face
  }

  fn face_index(&mut self, face: Face) -> u16 {
    let i = self.faces.iter().position(|f| *f == face).unwrap_or_else(|| {
      self.color_faces.push(sys::is_color(&face));
      self.metrics.push(sys::metrics(&face));
      self.faces.push(face);
      self.faces.len() - 1
    });
    // Faces past the cap start the text system over at the frame's end; this many in one frame
    // would take a font per glyph.
    u16::try_from(i).expect("too many font faces in one frame")
  }

  fn shape(&mut self, s: &str, face: u16) -> Line {
    let base = self.faces[face as usize].clone();
    let line = sys::shape(&base, s, |f| self.face_index(f));
    let ink = self.ink_of(&line.glyphs);
    Line { ink, ..line }
  }

  /// The ink bounds of `glyphs` from each one's box, their shaping offsets applied.
  fn ink_of(&mut self, glyphs: &[Glyph]) -> Ink {
    let mut ink = Ink::default();
    for g in glyphs {
      let Some([l, r, t, b]) = self.glyph_ink(g.face, g.id) else { continue };
      ink.left = ink.left.max(-l);
      ink.right = ink.right.max(r);
      ink.up = ink.up.max(t + g.y);
      ink.down = ink.down.max(-b - g.y);
    }

    ink
  }

  fn glyph_ink(&mut self, face: u16, id: u16) -> Option<[f32; 4]> {
    if let Some(&b) = self.ink.get(&(face, id)) {
      return b;
    }

    let s = self.scale;
    let b = sys::glyph_box(&self.faces[face as usize], id, s, 0).map(|b| {
      let (l, bottom) = (b.left as f32, b.bottom as f32);
      [l / s, (l + b.w as f32) / s, (bottom + b.h as f32) / s, bottom / s]
    });
    self.ink.insert((face, id), b);
    b
  }
}

/// The pieces a long line is shaped in ([TextSystem::pieces]), cut by content, not by place, so an
/// edit moves the bounds of its own piece alone: after a space ending a word whose hash picks it,
/// at least [PIECE] bytes on (one word in 64, more the longer the piece); with no such space, at
/// a grapheme boundary the hash of the bytes before it picks, 4 × [PIECE] on; past [LONG] bytes
/// at any boundary, so no piece is a long line itself (a run of `=`, of flags). Shaping stops at
/// the cuts: no kerning across them, and right-to-left words keep the pieces' order.
fn cut(s: &str) -> Vec<Range<usize>> {
  // FxHash's high bits: its low ones follow the last bytes alone.
  let hash = |x: &[u8]| {
    let mut h = FxHasher::default();
    h.write(x);
    h.finish() >> 32
  };

  let b = s.as_bytes();
  let (mut out, mut start, mut word) = (Vec::new(), 0, 0);
  for (i, &c) in b.iter().enumerate() {
    let end = i + 1;
    let cut = match c {
      // The longer the piece, the more words pick a cut: text of few words in a loop still
      // gets one.
      b' ' => {
        let odds = (64 * PIECE / (end - start).max(1)).max(1) as u64;
        let picked = end - start >= PIECE && hash(&b[word..i]) % odds == 0;
        word = end;
        picked
      }
      _ => end - start >= 4 * PIECE && end < b.len() && hash(&b[end - 8..end]) % 1024 == 0,
    } || end - start >= LONG && end < b.len();

    if cut && s.is_char_boundary(end) && edit::is_boundary(s, end) {
      out.push(start..end);
      start = end;
    }
  }

  if start < s.len() || out.is_empty() {
    out.push(start..s.len());
  }

  out
}

/// A long line's pieces, byte ranges of it in order ([TextSystem::pieces]).
pub(crate) type Pieces = Rc<[Range<usize>]>;

/// One piece, all of a line `0..len`.
pub(crate) fn whole(len: usize) -> Pieces {
  std::iter::once(0..len).collect()
}

/// The least bytes of a piece of a long line that ends at a space ([cut]).
const PIECE: usize = 1 << 10;

/// FxHash (rustc's hasher): a multiply and a rotate per word, enough for cache keys.
#[derive(Clone, Copy, Default)]
pub(crate) struct FxHasher(u64);

impl FxHasher {
  fn add(&mut self, word: u64) {
    self.0 = (self.0.rotate_left(5) ^ word).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
  }
}

impl Hasher for FxHasher {
  fn write(&mut self, bytes: &[u8]) {
    let (words, rest) = bytes.as_chunks::<8>();
    for w in words {
      self.add(u64::from_le_bytes(*w));
    }

    for &b in rest {
      self.add(b as u64);
    }
  }

  fn write_u8(&mut self, i: u8) {
    self.add(i as u64);
  }

  fn write_u16(&mut self, i: u16) {
    self.add(i as u64);
  }

  fn write_u64(&mut self, i: u64) {
    self.add(i);
  }

  fn write_usize(&mut self, i: usize) {
    self.add(i as u64);
  }

  fn finish(&self) -> u64 {
    self.0
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn line_cache_hits_and_evicts() {
    let mut ts = TextSystem::new(2.0);
    let font = Font::ui(13.0);
    let a = ts.layout("hello", font);
    assert!(a.width > 0.0);
    assert!(Rc::ptr_eq(&a, &ts.layout("hello", font)));
    assert!(!Rc::ptr_eq(&a, &ts.layout("hello", Font::mono(13.0))));
    assert_eq!(ts.measure("hello", font), a.width);

    ts.line_cap = 2;
    ts.end_frame();
    ts.layout("world", font);
    assert_eq!(ts.lines.len(), 3);
    ts.end_frame();
    assert_eq!(ts.lines.len(), 1);
    assert!(!Rc::ptr_eq(&a, &ts.layout("hello", font)));
  }

  /// `n` bytes of words of 2 to 17 letters, or with `spaces` off one word of letters and flags,
  /// the same for a seed.
  fn words(n: usize, spaces: bool) -> String {
    let (mut s, mut x) = (String::new(), 7u64);
    while s.len() < n {
      x = x.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
      for k in 0..2 + (x >> 60) as usize {
        s.push((b'a' + ((x >> (k * 3)) % 26) as u8) as char);
      }

      s.push_str(if spaces {
        " "
      } else if x % 7 == 0 {
        "🇺🇦"
      } else {
        ""
      });
    }

    s
  }

  /// A long line is cut by its content: the pieces cover it, end where a grapheme does, and an
  /// edit inside one leaves the others as they were, those after it moved along.
  #[test]
  fn a_long_line_is_cut_by_its_content() {
    for spaces in [true, false] {
      let s = words(256 << 10, spaces);
      let old = cut(&s);
      assert!(old.len() > 8, "{} pieces", old.len());
      assert!(old.windows(2).all(|w| w[0].end == w[1].start) && old.last().unwrap().end == s.len());
      assert!(old.iter().all(|r| edit::is_boundary(&s, r.end)));

      // One letter typed in the middle of the fourth piece.
      let at = (old[3].start + old[3].end) / 2;
      let at = (at..).find(|&i| s.is_char_boundary(i)).unwrap();
      let t = format!("{}x{}", &s[..at], &s[at..]);
      let texts = |s: &str, r: &[Range<usize>]| r.iter().map(|r| s[r.clone()].to_owned()).collect();
      let (was, now): (Vec<String>, Vec<String>) = (texts(&s, &old), texts(&t, &cut(&t)));
      let new = now.iter().filter(|p| !was.contains(p)).count();
      assert!(new <= 2, "spaces {spaces}: {new} pieces changed");
    }

    assert!(cut("short").iter().eq(std::iter::once(&(0..5))));
  }

  /// Text no hash cuts (a run of one character, of flags) is cut past [LONG] bytes, so each piece
  /// stays shaped from frame to frame: one taken for a long line would be shaped again whole.
  #[test]
  fn a_piece_is_never_a_long_line() {
    let (mut ts, font) = (TextSystem::new(2.0), Font::ui(13.0));
    for run in ["=", "🇺🇦"] {
      let s = (0..6).map(|_| run.repeat((24 << 10) / run.len()) + " wK ").collect::<String>();
      let pieces = ts.pieces(&s);
      assert!(pieces.len() >= 18 && pieces.iter().all(|r| r.len() <= LONG + 8), "{pieces:?}");
      assert!(pieces.iter().all(|r| edit::is_boundary(&s, r.end)));

      let line =
        |ts: &mut TextSystem| pieces.iter().map(|r| ts.layout(&s[r.clone()], font)).collect();
      let (was, now): (Vec<_>, Vec<_>) = (line(&mut ts), line(&mut ts));
      assert!(was.iter().zip(&now).all(|(a, b)| Rc::ptr_eq(a, b)));
    }
  }

  /// A long line is measured, stopped at and shaped by its pieces: an edit shapes the piece it
  /// is in, and its caret stops run on from piece to piece up to its width.
  #[test]
  fn an_edit_of_a_long_line_shapes_one_piece() {
    let (mut ts, font) = (TextSystem::new(2.0), Font::ui(13.0));
    let s = words(64 << 10, true);
    let (w, _) = ts.extent(&s, font);
    let mut stops = Vec::new();
    ts.carets(&s, font, |i, x| stops.push((i, x)));
    assert_eq!(stops.len(), edit::graphemes(&s).count() + 1);
    assert!(stops.windows(2).all(|p| p[0].0 < p[1].0 && p[0].1 <= p[1].1));
    assert_eq!(stops.last().copied(), Some((s.len(), w)));

    let shaped = ts.lines.len();
    let t = format!("{}x{}", &s[..s.len() / 2], &s[s.len() / 2..]);
    ts.extent(&t, font);
    assert!(ts.lines.len() - shaped <= 2, "{} shaped", ts.lines.len() - shaped);
  }

  #[test]
  fn caret_stops_at_grapheme_boundaries() {
    let mut ts = TextSystem::new(2.0);
    let font = Font::ui(13.0);
    let stops = |ts: &mut TextSystem, s: &str| {
      let mut v = Vec::new();
      ts.carets(s, font, |i, x| v.push((i, x)));
      v
    };
    // Every byte of ASCII, at the prefix widths.
    let s = "Wave fi";
    let v = stops(&mut ts, s);
    assert_eq!(v.iter().map(|p| p.0).collect::<Vec<_>>(), (0..=s.len()).collect::<Vec<_>>());
    for &(i, x) in &v {
      let w = ts.measure(&s[..i], font);
      assert!((x - w).abs() < 1.0, "{i}: {x} vs {w}");
    }

    // Clusters: an accent with its letter, an emoji with its tone, a flag.
    let s = "e\u{301}👍🏽🇺🇸x";
    let v = stops(&mut ts, s);
    assert_eq!(v.iter().map(|p| p.0).collect::<Vec<_>>(), [0, 3, 11, 19, 20]);
    assert!(v.windows(2).all(|w| w[1].1 > w[0].1), "{v:?}");
    assert_eq!(v[4].1, ts.measure(s, font));
    // A long run of flags in one pass.
    let s = "🇺🇦".repeat(5_000);
    let t = std::time::Instant::now();
    assert_eq!(stops(&mut ts, &s).len(), 5_001);
    assert!(t.elapsed().as_millis() < 1500, "{:?}", t.elapsed());
  }

  #[test]
  fn metrics_of_system_font() {
    let mut ts = TextSystem::new(2.0);
    let m = ts.metrics(Font::ui(13.0));
    // SF Pro's ascent is 0.95 em, Segoe UI's 1.08.
    assert!(m.ascent > 11.0 && m.ascent < 14.5 && m.descent > 2.0 && m.descent < 5.0, "{m:?}");
    assert_eq!(m.line_height(), (m.ascent + m.descent + m.leading).ceil());
  }

  /// With monospaced digits `1111` is as wide as `8888`, which on macOS it is not without them
  /// (SF Pro's digits are proportional, `1` narrower), and letters keep their widths; a face of
  /// its own, so the line cache keeps the two apart.
  #[test]
  fn monospaced_digits_are_one_width() {
    let mut ts = TextSystem::new(2.0);
    for font in [Font::ui(13.0), Font::ui(22.0).weight(Weight::Bold).italic()] {
      let digits = font.monospaced_digit();
      let (ones, eights) = (ts.measure("1111", digits), ts.measure("8888", digits));
      assert!((ones - eights).abs() < 0.01, "{font:?}: {ones} vs {eights}");
      let (ones, eights) = (ts.measure("1111", font), ts.measure("8888", font));
      assert!(cfg!(not(target_os = "macos")) || eights - ones > 1.0, "{ones} vs {eights}");
      assert_eq!(ts.measure("Wave", digits), ts.measure("Wave", font));

      let (plain, tabular) = (ts.layout("1111", font), ts.layout("1111", digits));
      assert_ne!(plain.glyphs[0].face, tabular.glyphs[0].face);
      assert!(!Rc::ptr_eq(&plain, &tabular));
    }

    // SF Mono's digits are one width already.
    let mono = Font::mono(13.0).monospaced_digit();
    assert!((ts.measure("1111", mono) - ts.measure("8888", Font::mono(13.0))).abs() < 0.01);
  }

  /// Glyphs start at the clusters of the text: the accent's cluster is the e's or its own. A mark
  /// on a capital is raised above the baseline, unlike the base.
  #[test]
  fn clusters_and_raised_marks() {
    let mut ts = TextSystem::new(2.0);
    let font = Font::ui(13.0);
    let line = ts.layout("cafe\u{301}", font);
    assert!(line.clusters.iter().all(|&c| "cafe\u{301}".is_char_boundary(c as usize)));
    let q = ts.layout("Q\u{302}", font);
    assert_eq!(q.glyphs[0].y, 0.0);
    assert!(q.glyphs.len() == 1 || q.glyphs[1].y > 1.0, "{:?}", q.glyphs);
  }

  /// Italic is the font's own italic face, where the system has one (Linux's fonts may not).
  #[test]
  fn italic_is_a_face_of_its_own() {
    let mut ts = TextSystem::new(2.0);
    let up = ts.layout("a", Font::ui(13.0)).glyphs[0];
    let it = ts.layout("a", Font::ui(13.0).italic()).glyphs[0];
    if cfg!(target_os = "linux") && up.face == it.face {
      eprintln!("no italic face for sans-serif: skipped");
      return;
    }

    assert_ne!(up.face, it.face);
    let mono = ts.layout("a", Font::mono(13.0).italic()).glyphs[0];
    assert_ne!(mono.face, it.face);
  }

  #[test]
  fn runs_share_faces() {
    let mut ts = TextSystem::new(2.0);
    let font = Font::ui(13.0);
    let rocket = ts.layout("\u{1F680}", font).glyphs[0];
    if cfg!(target_os = "linux") && !ts.color_faces[rocket.face as usize] {
      eprintln!("no colour emoji font (fonts-noto-color-emoji): skipped");
      return;
    }

    for s in ["a", "b", "a\u{1F680}", "b\u{1F680}", "\u{1F680}c"] {
      ts.layout(s, font);
    }

    assert_eq!(ts.faces.len(), 2);
  }

  #[test]
  fn glyphs_rasterize_once() {
    let mut ts = TextSystem::new(2.0);
    let line = ts.layout("ab ", Font::ui(13.0));
    assert_eq!(line.glyphs.len(), 3);
    let g = line.glyphs[0];
    let a = ts.glyph(g.face, g.id, 0, [1.0; 4]).unwrap();
    assert_eq!(ts.uploads().count(), 1);
    assert_eq!(ts.glyph(g.face, g.id, 0, [1.0; 4]).unwrap().uv, a.uv);
    assert_eq!(ts.uploads().count(), 0);
    let space = line.glyphs[2];
    assert!(ts.glyph(space.face, space.id, 0, [1.0; 4]).is_none());
  }

  #[test]
  fn polarity_keeps_the_glyph_in_place() {
    let mut ts = TextSystem::new(2.0);
    let g = ts.layout("H", Font::ui(13.0)).glyphs[0];
    let at = |a: AtlasGlyph| (a.left, a.top, a.uv.w, a.uv.h);
    let light = ts.glyph(g.face, g.id, 1, [1.0; 4]).unwrap();
    let dark = ts.glyph(g.face, g.id, 1, [0.0, 0.0, 0.0, 1.0]).unwrap();
    assert_eq!(at(light), at(dark));
  }

  #[test]
  fn emoji_go_to_the_color_atlas() {
    let mut ts = TextSystem::new(2.0);
    let line = ts.layout("a\u{1F680}", Font::ui(13.0));
    let (a, rocket) = (line.glyphs[0], line.glyphs[1]);
    if cfg!(target_os = "linux") && !ts.color_faces[rocket.face as usize] {
      eprintln!("no colour emoji font (fonts-noto-color-emoji): skipped");
      return;
    }

    assert_ne!(a.face, rocket.face);
    assert!(!ts.glyph(a.face, a.id, 1, [1.0; 4]).unwrap().color);
    let g = ts.glyph(rocket.face, rocket.id, 3, [1.0; 4]).unwrap();
    assert!(g.color);
    let ups: Vec<_> = ts.uploads().collect();
    assert_eq!(ups.len(), 2);
    let up = &ups[1];
    assert!(up.color && up.data.len() == up.w * up.h * 4);
    // Colourful: some pixel has channels far apart.
    let colorful = up.data.as_chunks::<4>().0.iter().any(|p| p[0].abs_diff(p[2]) > 64);
    assert!(colorful);
    // One variant for every subpixel offset.
    assert_eq!(ts.glyph(rocket.face, rocket.id, 0, [1.0; 4]).unwrap().uv, g.uv);
  }

  #[test]
  fn color_faces_monochrome_glyphs_take_the_text_colour() {
    // Apple Color Emoji draws "1\u{FE0F}" from an outline: white text must not come out black.
    let mut ts = TextSystem::new(2.0);
    let one = ts.layout("1\u{FE0F}", Font::ui(13.0)).glyphs[0];
    let Some(g) = ts.glyph(one.face, one.id, 0, [1.0; 4]) else { return };
    let up = ts.uploads().next().unwrap();
    let lit = match g.color {
      true => up.data.as_chunks::<4>().0.iter().any(|p| p[0].max(p[1]).max(p[2]) > 128),
      false => up.data.iter().any(|&a| a > 128),
    };

    assert!(lit, "drawn black: color {}", g.color);
  }

  #[test]
  fn atlas_reset_bumps_epoch() {
    let mut ts = TextSystem::new(2.0);
    let g = ts.layout("x", Font::ui(13.0)).glyphs[0];
    ts.glyph(g.face, g.id, 0, [1.0; 4]);
    assert_eq!(ts.uploads().next().unwrap().epoch, 0);
    ts.set_smoothing(!ts.smoothing());
    ts.glyph(g.face, g.id, 0, [1.0; 4]);
    assert_eq!(ts.uploads().next().unwrap().epoch, 1);
  }

  #[test]
  fn full_atlas_redraws_once() {
    let mut ts = TextSystem::new(2.0);
    ts.atlas = Atlas::new(64, false);
    let line = ts.layout("abcdefghijklmnop", Font::ui(13.0));
    let frame = |ts: &mut TextSystem| {
      for g in &line.glyphs {
        ts.glyph(g.face, g.id, 0, [1.0; 4]);
      }

      ts.end_frame()
    };
    // Full: reset and draw again; full again in that frame: no third draw; the next frame may.
    assert!(frame(&mut ts));
    assert!(!frame(&mut ts));
    assert!(frame(&mut ts));
    // A glyph larger than the atlas is left out without filling it.
    let big = ts.layout("W", Font::ui(200.0)).glyphs[0];
    ts.atlas.reset();
    assert!(ts.glyph(big.face, big.id, 0, [1.0; 4]).is_none());
    assert!(!ts.atlas.full && !ts.end_frame());
  }

  #[test]
  fn faces_start_over_past_the_cap() {
    let mut ts = TextSystem::new(2.0);
    let fill = |ts: &mut TextSystem| {
      for i in 0..=FACE_CAP {
        ts.metrics(Font::ui(8.0 + i as f32 * 0.25));
      }
    };
    fill(&mut ts);
    assert_eq!(ts.metrics(Font::ui(8.0)), ts.metrics(Font::ui(8.0)));
    assert!(ts.faces.len() > FACE_CAP);
    assert!(ts.end_frame());
    assert!(ts.faces.is_empty() && ts.fonts.is_empty() && ts.lines.is_empty());

    // The frame drawn again asks for as many: it starts over without a third draw.
    fill(&mut ts);
    assert!(!ts.end_frame());
    assert!(ts.faces.is_empty());
    let g = ts.layout("x", Font::ui(13.0)).glyphs[0];
    assert!(ts.glyph(g.face, g.id, 0, [1.0; 4]).is_some());
    assert!(!ts.end_frame());
  }

  #[test]
  fn kept_lines_draw_nothing_once_faces_start_over() {
    let mut ts = TextSystem::new(2.0);
    // A line far into the faces, kept by its caller.
    for i in 0..FACE_CAP {
      ts.metrics(Font::ui(8.0 + i as f32 * 0.25));
    }

    let kept = ts.layout("kept", Font::ui(100.0));
    ts.metrics(Font::ui(101.0));
    assert!(ts.end_frame(), "past the cap: the faces start over");
    let g = kept.glyphs[0];
    assert!(ts.glyph(g.face, g.id, 0, [1.0; 4]).is_none(), "no panic on a face gone");
    let fresh = ts.layout("kept", Font::ui(100.0));
    let g = fresh.glyphs[0];
    assert!(ts.glyph(g.face, g.id, 0, [1.0; 4]).is_some());
  }

  #[test]
  fn scale_change_keeps_lines() {
    let mut ts = TextSystem::new(1.0);
    let line = ts.layout("scale", Font::ui(13.0));
    let g = line.glyphs[0];
    let small = ts.glyph(g.face, g.id, 0, [1.0; 4]).unwrap();
    ts.set_scale(2.0);
    assert!(Rc::ptr_eq(&line, &ts.layout("scale", Font::ui(13.0))));
    let big = ts.glyph(g.face, g.id, 0, [1.0; 4]).unwrap();
    assert!(big.uv.h > small.uv.h * 1.5, "{big:?} vs {small:?}");
  }
}
