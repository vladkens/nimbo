// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! The count on the app's icon as a picture, for an OS that takes one there (Windows' taskbar
//! overlay; macOS's Dock and Linux's docks draw their own): a red disc with the number in white,
//! drawn by nimbo's renderer at the size the OS asks for.

use std::time::Duration;

use crate::cpu::Renderer;
use crate::scene::{Frame, Images, Rect, Scene, Size};
use crate::text::{Font, TextSystem, Weight};
use crate::{Color, rgb};

/// The disc's red, Windows' own for alerts (its close button's hover).
const RED: Color = rgb(0xE81123);
const WHITE: Color = [1.0; 4];

/// What the badge reads: the number, "99+" past 99, as two digits fill the small icon.
pub(crate) fn label(count: u32) -> String {
  match count {
    0..=99 => count.to_string(),
    _ => "99+".into(),
  }
}

/// The badge for `count`, `side` pixels square: straight RGBA, rows top-down, transparent outside
/// the disc. The number in the system's bold UI font, as large as its widest fits the disc, its
/// digits centred on the disc's middle.
pub(crate) fn pixels(count: u32, side: u32) -> Vec<u8> {
  let s = side as f32;
  let (mut scene, mut text, mut images) =
    (Scene::default(), TextSystem::new(1.0), Images::default());
  let mut f = Frame {
    size: Size::new(s, s),
    scale: 1.0,
    mouse: None,
    now: Duration::ZERO,
    scene: &mut scene,
    text: &mut text,
    images: &mut images,
    animate: false,
  };
  f.rect(Rect::new(0.0, 0.0, s, s), RED, s / 2.0);
  let label = label(count);
  let font = Font::ui(s * 0.7).weight(Weight::Bold);
  // Two digits an eighth in from the edges, three nearer them, where the disc is widest.
  let room = s * if label.len() > 2 { 0.86 } else { 0.76 };
  let w = f.measure(&label, font);
  let font = if w > room { font.size(font.get_size() * room / w) } else { font };
  let cap = f.metrics(font).cap_height;
  f.text_at(s / 2.0, ((s + cap) / 2.0).round(), &label, font, WHITE, 0.5);

  let mut r = Renderer::new();
  (r.threads, r.transparent) = (1, true);
  r.sync(&mut text, &mut images);
  let px = r.snapshot(&scene, Size::new(s, s), 1.0);
  // Premultiplied BGRA to straight RGBA.
  let straight = |c: u8, a: u8| (c as u32 * 255 + a as u32 / 2).checked_div(a as u32);
  let pixel = |&[b, g, r, a]: &[u8; 4]| {
    [r, g, b].map(|c| straight(c, a).map_or(0, |c| c.min(255) as u8)).into_iter().chain([a])
  };
  px.data.as_chunks::<4>().0.iter().flat_map(pixel).collect()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn labels() {
    assert_eq!([1, 9, 10, 99, 100, 12345].map(label), ["1", "9", "10", "99", "99+", "99+"]);
  }

  /// The disc fills the square, transparent at its corners, red at its edge's middle; the
  /// number's white is at its centre, in the disc, at every size and length.
  #[test]
  fn a_red_disc_with_the_number_in_white() {
    for side in [16, 20, 24, 32] {
      for count in [7, 42, 100] {
        let px = pixels(count, side);
        assert_eq!(px.len(), (side * side * 4) as usize);
        let at = |x: u32, y: u32| {
          let i = ((y * side + x) * 4) as usize;
          [px[i], px[i + 1], px[i + 2], px[i + 3]]
        };

        assert_eq!(at(0, 0)[3], 0, "{side} {count}: a corner");
        assert_eq!(at(side - 1, side - 1)[3], 0, "{side} {count}: a corner");
        assert_eq!(at(side / 2, 1), [0xE8, 0x11, 0x23, 255], "{side} {count}: the top");

        let white = (0..side * side).filter(|&i| at(i % side, i / side)[1] > 200).count();
        let share = white as f32 / (side * side) as f32;
        assert!((0.05..0.3).contains(&share), "{side} {count}: {share} white");
        // The ink's rows, centred on the disc's middle within a pixel.
        let rows: Vec<u32> = (0..side).filter(|&y| (0..side).any(|x| at(x, y)[1] > 200)).collect();
        let mid = (rows[0] + rows[rows.len() - 1] + 1) as f32 / 2.0;
        assert!((mid - side as f32 / 2.0).abs() <= 1.0, "{side} {count}: rows {rows:?}");
      }
    }
  }
}
