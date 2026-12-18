// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! What a transparent frame draws on: its pixels with alpha above 0, as runs per row, read again
//! only in the rows a frame changed; as rects, the part of an overlay that takes the pointer
//! ([crate::Config::allows_hit_testing]), the rest letting it through.

use crate::cpu::raster::IRect;

/// The drawn part of the frame last read.
#[derive(Debug, Default)]
pub struct Drawn {
  w: usize,
  /// Pixels per unit ([Drawn::rects]).
  scale: f32,
  /// Each row's runs of drawn pixels, `[x0, x1)`.
  rows: Vec<Vec<[i32; 2]>>,
}

impl Drawn {
  /// Reads the rows of `px` (`size` pixels at `scale`, rows `stride` apart, B G R A) that `damage`
  /// covers, every row when the size or the scale is new; whether the drawn part changed.
  pub fn update(
    &mut self,
    px: &[u32],
    stride: usize,
    size: (usize, usize),
    scale: f32,
    damage: &[IRect],
  ) -> bool {
    let (w, h) = size;
    let all = (w, h, scale) != (self.w, self.rows.len(), self.scale);
    if all {
      (self.w, self.scale) = (w, scale);
      self.rows = vec![Vec::new(); h];
    }

    let mut changed = all;
    let mut runs = Vec::new();
    for (y, row) in self.rows.iter_mut().enumerate() {
      let yi = y as i32;
      if !all && !damage.iter().any(|r| r.y0 <= yi && yi < r.y1) {
        continue;
      }

      runs.clear();
      let line = &px[y * stride..y * stride + w];
      let mut x = past(line, 0, false);
      while x < w {
        let x0 = x;
        x = past(line, x, true);
        runs.push([x0 as i32, x as i32]);
        x = past(line, x, false);
      }

      if *row != runs {
        row.clone_from(&runs);
        changed = true;
      }
    }

    changed
  }

  /// The drawn part in units of the scale's pixels (points, GTK's units), each rect rounded out
  /// to whole units: one per run of each band of rows with the same runs.
  pub fn rects(&self) -> Vec<IRect> {
    let lo = |v: i32| (v as f32 / self.scale).floor() as i32;
    let hi = |v: i32| (v as f32 / self.scale).ceil() as i32;
    let mut out = Vec::new();
    let mut y = 0;
    while y < self.rows.len() {
      let runs = &self.rows[y];
      let end = y + self.rows[y..].iter().take_while(|r| *r == runs).count();
      let (y0, y1) = (lo(y as i32), hi(end as i32));
      out.extend(runs.iter().map(|&[x0, x1]| IRect::new(lo(x0), y0, hi(x1), y1)));
      y = end;
    }

    out
  }
}

/// Where the run from `x` of pixels of `line` that are drawn (alpha above 0) if `drawn`, else
/// clear, ends: 16 at a time while all are, which the compiler vectorizes.
fn past(line: &[u32], x: usize, drawn: bool) -> usize {
  let rest = &line[x..];
  let all = |c: &[u32; 16]| match drawn {
    true => c.iter().fold(u32::MAX, |a, p| a.min(p >> 24)) != 0,
    false => c.iter().fold(0, |a, p| a | p >> 24) == 0,
  };
  let skip = rest.as_chunks::<16>().0.iter().take_while(|c| all(c)).count() * 16;
  let left = rest[skip..].iter().position(|p| (p >> 24 != 0) != drawn);
  x + skip + left.unwrap_or(rest.len() - skip)
}

#[cfg(test)]
mod tests {
  use super::*;
  use crate::cpu::Renderer;
  use crate::scene::{Quad, Rect, Scene, Size};

  /// A frame of `w × h` pixels, rows padded to `w + 3`, drawn (opaque white) where `on` says.
  fn frame(w: usize, h: usize, on: impl Fn(usize, usize) -> bool) -> Vec<u32> {
    let stride = w + 3;
    let mut px = vec![0; stride * h];
    for y in 0..h {
      for x in 0..w {
        px[y * stride + x] = if on(x, y) { 0xffff_ffff } else { 0 };
      }
    }

    px
  }

  /// Rows with the same runs are one band; a row of two runs gives two rects; clear rows none.
  #[test]
  fn bands_of_rows_with_the_same_runs_are_one_rect() {
    let (w, h) = (10, 6);
    let px = frame(w, h, |x, y| match y {
      0 | 5 => false,
      1..=3 => (2..8).contains(&x),
      _ => x < 2 || x == 9,
    });
    let mut d = Drawn::default();
    assert!(d.update(&px, w + 3, (w, h), 1.0, &[]));
    let want = [IRect::new(2, 1, 8, 4), IRect::new(0, 4, 2, 5), IRect::new(9, 4, 10, 5)];
    assert_eq!(d.rects(), want);
  }

  /// A frame that draws nothing takes nothing; a pixel barely drawn (alpha 1) takes its rect.
  #[test]
  fn only_fully_clear_pixels_are_left_out() {
    let (w, h) = (4, 2);
    let mut px = frame(w, h, |_, _| false);
    let mut d = Drawn::default();
    d.update(&px, w + 3, (w, h), 1.0, &[]);
    assert_eq!(d.rects(), []);

    // Premultiplied, so a faint shadow's pixel is all but black: its alpha counts.
    px[w + 3 + 1] = 0x0100_0000;
    assert!(d.update(&px, w + 3, (w, h), 1.0, &[IRect::new(0, 0, w as i32, h as i32)]));
    assert_eq!(d.rects(), [IRect::new(1, 1, 2, 2)]);
  }

  /// Only the damaged rows are read again; a frame that changes nothing drawn says so.
  #[test]
  fn only_damaged_rows_are_read_again() {
    let (w, h) = (8, 8);
    let mut d = Drawn::default();
    d.update(&frame(w, h, |x, _| x < 4), w + 3, (w, h), 1.0, &[]);
    let wider = frame(w, h, |x, _| x < 6);
    assert!(!d.update(&wider, w + 3, (w, h), 1.0, &[]), "nothing damaged, nothing read");
    assert!(d.update(&wider, w + 3, (w, h), 1.0, &[IRect::new(0, 2, 8, 4)]));
    let want = [IRect::new(0, 0, 4, 2), IRect::new(0, 2, 6, 4), IRect::new(0, 4, 4, 8)];
    assert_eq!(d.rects(), want);
    assert!(
      !d.update(&wider, w + 3, (w, h), 1.0, &[IRect::new(0, 2, 8, 4)]),
      "the same drawn part"
    );

    // A new size reads every row, and a new scale gives new rects of the same runs.
    assert!(d.update(&wider, w + 3, (w, h - 1), 1.0, &[]));
    assert_eq!(d.rects(), [IRect::new(0, 0, 6, 7)]);
    assert!(d.update(&wider, w + 3, (w, h - 1), 2.0, &[]));
    assert_eq!(d.rects(), [IRect::new(0, 0, 3, 4)]);
  }

  /// In units of 2 pixels a rect takes every unit it touches.
  #[test]
  fn rects_round_out_to_whole_units() {
    let (w, h) = (9, 5);
    let px = frame(w, h, |x, y| (3..7).contains(&x) && (1..4).contains(&y));
    let mut d = Drawn::default();
    d.update(&px, w + 3, (w, h), 2.0, &[]);
    assert_eq!(d.rects(), [IRect::new(1, 0, 4, 2)]);
  }

  /// A card with a soft shadow, as an overlay draws it: the frame's corners and the margin past
  /// the shadow are left out, the card and its shadow taken.
  #[test]
  fn a_card_takes_itself_and_its_shadow() {
    let (size, scale) = (Size::new(372.0, 130.0), 2.0);
    let card = Rect::new(16.0, 16.0, 340.0, 98.0);
    let mut s = Scene::default();
    let shadow = Rect::new(16.0, 18.0, 340.0, 98.0);
    s.quad(Quad::new(shadow, [0.0, 0.0, 0.0, 0.2]).radius(12.0).blur(12.0));
    s.quad(Quad::new(card, [1.0; 4]).radius(12.0));
    let mut r = Renderer::new();
    r.transparent = true;
    let p = r.snapshot(&s, size, scale);
    let px: Vec<u32> =
      p.data.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();

    let mut d = Drawn::default();
    d.update(&px, p.w, (p.w, p.h), scale, &[]);
    let rects = d.rects();
    let hit = |x: i32, y: i32| rects.iter().any(|r| r.x0 <= x && x < r.x1 && r.y0 <= y && y < r.y1);
    assert!(hit(186, 65) && hit(17, 17), "the card");
    assert!(hit(10, 65), "its shadow");
    assert!(!hit(0, 0) && !hit(371, 129) && !hit(0, 65), "the clear corners and edge");
  }
}
