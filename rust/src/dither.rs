//! Palette-locked quantisation: the Rust port of `exactfig/pixel/dither.py`. A continuous field (or an RGB picture)
//! becomes palette indices, never new colours.

use crate::palette::Palette;
use crate::pxmath::{self as m, py_max, py_min};

/// `dither.rgb_ordered`: RGB field → nearest palette colour (OKLab) after a Bayer offset of ±spread/2.
#[allow(clippy::too_many_arguments)]
pub fn rgb_ordered(
    rgb: &[[f64; 3]],
    w: usize,
    h: usize,
    pal: &Palette,
    spread: f64,
    n: i64,
    among: Option<&[usize]>,
) -> Vec<usize> {
    let mut out = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let o = (m::bayer(x as i64, y as i64, n) - 0.5) * spread;
            let c = rgb[y * w + x];
            let t = |v: f64| py_min(255.0, py_max(0.0, v + o));
            out.push(pal.nearest([t(c[0]), t(c[1]), t(c[2])], among));
        }
    }
    out
}

/// `dither.rgb_diffused`: RGB field → nearest palette colour with serpentine Floyd–Steinberg diffusion of the RGB error.
/// The colour asked is rounded half to even, as Python's round() does: the errors are sixteenths, so halves happen.
pub fn rgb_diffused(rgb: &[[f64; 3]], w: usize, h: usize, pal: &Palette, among: Option<&[usize]>) -> Vec<usize> {
    let mut err: Vec<[f64; 3]> = rgb.to_vec();
    let mut out = vec![0usize; w * h];
    for y in 0..h {
        let rtl = y % 2 == 1;
        let d: i64 = if rtl { -1 } else { 1 };
        for k in 0..w {
            let x = if rtl { w - 1 - k } else { k };
            let i = y * w + x;
            let c = err[i].map(|v| py_min(255.0, py_max(0.0, v)));
            let q = pal.nearest(c.map(f64::round_ties_even), among);
            out[i] = q;
            let e = [0, 1, 2].map(|k| c[k] - pal.rgb[q][k] as f64);
            for (dx, dy, f) in [
                (d, 0, 7.0 / 16.0),
                (-d, 1, 3.0 / 16.0),
                (0, 1, 5.0 / 16.0),
                (d, 1, 1.0 / 16.0),
            ] {
                let (xx, yy) = (x as i64 + dx, y + dy);
                if 0 <= xx && xx < w as i64 && yy < h {
                    let t = &mut err[yy * w + xx as usize];
                    for k in 0..3 {
                        t[k] += e[k] * f;
                    }
                }
            }
        }
    }
    out
}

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
