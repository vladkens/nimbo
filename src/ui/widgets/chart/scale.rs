// Copyright (c) vladkens | MIT License | https://github.com/vladkens/nimbo

//! A chart's scales: the domain an axis shows and its round ticks, 1, 2, 2.5 or 5 times a power
//! of ten, as Swift Charts picks them.

/// A round step for about `n` intervals over `span`.
pub(super) fn step(span: f32, n: f32) -> f32 {
  let raw = span / n;
  if !(raw.is_finite() && raw > 0.0) {
    return 1.0;
  }

  let mag = 10f32.powf(raw.log10().floor());
  let fits = |k: &f32| k * mag >= raw * 0.999;
  [1.0, 2.0, 2.5, 5.0, 10.0].into_iter().find(fits).unwrap_or(10.0) * mag
}

/// `lo`..`hi` widened to whole steps of about `n` intervals; an empty span grows to one.
pub(super) fn nice(lo: f32, hi: f32, n: f32) -> (f32, f32) {
  let (lo, hi) = widened(lo, hi);
  let s = step(hi - lo, n);
  ((lo / s).floor() * s, (hi / s).ceil() * s)
}

/// `lo`..`hi`, an empty span grown to one around it; a reversed one stays reversed.
pub(super) fn widened(lo: f32, hi: f32) -> (f32, f32) {
  match (hi - lo).abs() {
    d if d > f32::EPSILON * hi.abs().max(1.0) => (lo, hi),
    _ if lo == 0.0 => (0.0, 1.0),
    _ => (lo - 0.5, hi + 0.5),
  }
}

/// The multiples of a round step for about `n` intervals that lie in `lo`..=`hi`, and the step;
/// none over an infinite span.
pub(super) fn ticks(lo: f32, hi: f32, n: f32) -> (Vec<f32>, f32) {
  let s = step(hi - lo, n);
  let (a, b) = ((lo / s - 1e-3).ceil() as i64, (hi / s + 1e-3).floor() as i64);
  // A span past f32's range has no round steps to show.
  if !(hi - lo).is_finite() || b - a > 100 {
    return (vec![], s);
  }

  // `+ 0.0` turns -0 into 0, so no label reads "-0".
  ((a..=b).map(|i| (i as f64 * f64::from(s)) as f32 + 0.0).collect(), s)
}

/// Decimals that show every value of a scale stepping by `step`: none for whole steps.
pub(super) fn decimals(step: f32) -> usize {
  (0..3).find(|d| ((step * 10f32.powi(*d)).fract()).abs() < 1e-3).unwrap_or(3) as usize
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn steps_are_round() {
    assert_eq!(step(60.0, 3.0), 20.0);
    assert_eq!(step(7.0, 3.0), 2.5);
    assert_eq!(step(0.9, 3.0), 0.5);
    assert_eq!(step(100.0, 4.0), 25.0);
  }

  #[test]
  fn a_domain_widens_to_whole_steps_and_an_empty_one_to_one() {
    assert_eq!(nice(0.0, 42.0, 3.0), (0.0, 60.0));
    assert_eq!(nice(71.3, 72.9, 3.0), (71.0, 73.0));
    assert_eq!(nice(0.0, 0.0, 3.0), (0.0, 1.0));
    assert_eq!(widened(5.0, 5.0), (4.5, 5.5));
    assert_eq!(widened(60.0, 0.0), (60.0, 0.0));
  }

  #[test]
  fn ticks_lie_inside_and_read_without_minus_zero() {
    assert_eq!(ticks(0.0, 60.0, 3.0), (vec![0.0, 20.0, 40.0, 60.0], 20.0));
    assert_eq!(ticks(-0.3, 0.7, 3.0), (vec![0.0, 0.5], 0.5));
    assert_eq!(format!("{:.0}", ticks(-1.0, 1.0, 2.0).0[1]), "0");
    assert!(ticks(0.0, f32::INFINITY, 3.0).0.is_empty());
    assert!(ticks(-f32::MAX, f32::MAX, 3.0).0.is_empty());
  }

  #[test]
  fn decimals_follow_the_step() {
    assert_eq!([decimals(20.0), decimals(0.5), decimals(0.25), decimals(2.5)], [0, 1, 2, 1]);
  }
}
