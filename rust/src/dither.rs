//! Palette-locked quantisation: the Rust port of `exactfig/pixel/dither.py` (the scalar part; the RGB part comes with
//! the data generators). A continuous field becomes palette indices, never new colours.

use crate::pxmath::{self as m, py_max, py_min};

/// Field in [0, 1] → ramp indices, with Bayer n×n thresholds between consecutive steps.
pub fn to_ramp_ordered(field: &[f64], w: usize, h: usize, ramp: &[usize], n: i64) -> Vec<usize> {
    let steps = ramp.len() as i64 - 1;
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let v = py_min(1.0, py_max(0.0, field[y * w + x])) * steps as f64;
            let mut k = v as i64;
            if k < steps && (v - k as f64) > m::bayer(x as i64, y as i64, n) {
                k += 1;
            }
            out.push(ramp[k.min(steps) as usize]);
        }
    }
    out
}

/// Field in [0, 1] → ramp indices by Floyd–Steinberg (serpentine) or Atkinson error diffusion. A ramp of one colour
/// gives that colour everywhere.
pub fn to_ramp_diffused(field: &[f64], w: usize, h: usize, ramp: &[usize], kernel: &str) -> Vec<usize> {
    if ramp.len() == 1 {
        return vec![ramp[0]; w * h];
    }
    let q = if kernel == "atkinson" {
        m::atkinson(field, w, h, ramp.len() as i64)
    } else {
        m::floyd_steinberg(field, w, h, ramp.len() as i64, true)
    };
    q.expect("two levels or more")
        .into_iter()
        .map(|k| ramp[k as usize])
        .collect()
}
