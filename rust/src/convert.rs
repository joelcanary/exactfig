//! Image conversion: the Rust port of the part of `exactfig/pixel/convert.py` that `data.image` uses.
//!
//!   resample   to the target size: `nearest` (the source pixel under each target centre) or `area` (the exact
//!              area-weighted mean of the source pixels each target pixel covers, in LINEAR light)
//!   lightness  OKLab L of each pixel (NaN where transparent)
//!   sobel      the gradient magnitude by the 3 × 3 Sobel operator (edges for an outline layer)
//!
//! The order of every sum is Python's, so the floats are the same to the bit.

use crate::fmath as fm;
use crate::palette::{lin, oklab, srgb};
use crate::pxmath::{py_max, py_min};
use std::sync::OnceLock;

/// sRGB byte → linear light (`convert._LUT_LIN`).
fn lut() -> &'static [f64; 256] {
    static LUT: OnceLock<[f64; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0.0; 256];
        for (v, x) in t.iter_mut().enumerate() {
            *x = lin(v as f64);
        }
        t
    })
}

/// `convert.resample`: w×h colours (r, g, b) in 0..255, or None where the result is transparent (alpha below a half).
pub fn resample(w0: usize, h0: usize, rgba: &[u8], w: usize, h: usize, nearest: bool) -> Vec<Option<[f64; 3]>> {
    let mut out = Vec::with_capacity(w * h);
    if nearest {
        for j in 0..h {
            let y = (h0 - 1).min(((j as f64 + 0.5) * h0 as f64 / h as f64) as usize);
            for i in 0..w {
                let x = (w0 - 1).min(((i as f64 + 0.5) * w0 as f64 / w as f64) as usize);
                let q = (y * w0 + x) * 4;
                out.push(if rgba[q + 3] < 128 {
                    None
                } else {
                    Some([rgba[q] as f64, rgba[q + 1] as f64, rgba[q + 2] as f64])
                });
            }
        }
        return out;
    }
    let lut = lut();
    let (sx, sy) = (w0 as f64 / w as f64, h0 as f64 / h as f64);
    for j in 0..h {
        let (ya, yb) = (j as f64 * sy, (j + 1) as f64 * sy);
        let y_end = (h0 as i64).min(fm::floor(yb - 1e-12) as i64 + 1);
        for i in 0..w {
            let (xa, xb) = (i as f64 * sx, (i + 1) as f64 * sx);
            let x_end = (w0 as i64).min(fm::floor(xb - 1e-12) as i64 + 1);
            let mut acc = [0.0f64; 3];
            let (mut wa, mut area) = (0.0f64, 0.0f64);
            for y in (fm::floor(ya) as i64)..y_end {
                let cy = py_min(yb, (y + 1) as f64) - py_max(ya, y as f64);
                for x in (fm::floor(xa) as i64)..x_end {
                    let cover = (py_min(xb, (x + 1) as f64) - py_max(xa, x as f64)) * cy;
                    let q = (y as usize * w0 + x as usize) * 4;
                    let a = rgba[q + 3] as f64 / 255.0;
                    area += cover;
                    wa += cover * a;
                    for k in 0..3 {
                        acc[k] += cover * a * lut[rgba[q + k] as usize]; // premultiplied, linear light
                    }
                }
            }
            if wa < 0.5 * area || wa == 0.0 {
                out.push(None);
            } else {
                out.push(Some([srgb(acc[0] / wa), srgb(acc[1] / wa), srgb(acc[2] / wa)]));
            }
        }
    }
    out
}

/// `convert.lightness`: OKLab L of each pixel, NaN where transparent.
pub fn lightness(pixels: &[Option<[f64; 3]>]) -> Vec<f64> {
    pixels.iter().map(|p| p.map_or(f64::NAN, |c| oklab(c)[0])).collect()
}

/// `convert.sobel`: |∇f| by the Sobel operator, edges reusing the nearest pixel; NaN where the centre is NaN (missing
/// neighbours count as the centre).
pub fn sobel(field: &[f64], w: usize, h: usize) -> Vec<f64> {
    let mut out = vec![f64::NAN; w * h];
    let at = |x: i64, y: i64, c: f64| {
        let x = (w as i64 - 1).min(x.max(0)) as usize;
        let y = (h as i64 - 1).min(y.max(0)) as usize;
        let v = field[y * w + x];
        if v.is_nan() {
            c
        } else {
            v
        }
    };
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let c = field[y as usize * w + x as usize];
            if c.is_nan() {
                continue;
            }
            let (a, b, d) = (at(x - 1, y - 1, c), at(x, y - 1, c), at(x + 1, y - 1, c));
            let (e, f) = (at(x - 1, y, c), at(x + 1, y, c));
            let (g, hh, i) = (at(x - 1, y + 1, c), at(x, y + 1, c), at(x + 1, y + 1, c));
            let gx = (d + 2.0 * f + i) - (a + 2.0 * e + g);
            let gy = (g + 2.0 * hh + i) - (a + 2.0 * b + d);
            out[y as usize * w + x as usize] = fm::sqrt(gx * gx + gy * gy);
        }
    }
    out
}
