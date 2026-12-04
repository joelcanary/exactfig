//! Scalar fields on the pixel grid: the Rust port of the parts of `exactfig/data/field.py` ported so far.

/// The segments of each marching-squares case (corners tl = 1, tr = 2, br = 4, bl = 8 at or above the level), as pairs
/// of edges (0 top, 1 right, 2 bottom, 3 left). 5 and 10 are the saddles, decided by the centre.
const CASES: [&[(u8, u8)]; 16] = [
    &[],
    &[(3, 0)],
    &[(0, 1)],
    &[(3, 1)],
    &[(1, 2)],
    &[],
    &[(0, 2)],
    &[(3, 2)],
    &[(2, 3)],
    &[(2, 0)],
    &[],
    &[(2, 1)],
    &[(1, 3)],
    &[(1, 0)],
    &[(0, 3)],
    &[],
];
/// Saddles: if the centre is above too, the two corners below are cut off, else the two above.
const CUT_TR_BL: &[(u8, u8)] = &[(0, 1), (2, 3)];
const CUT_TL_BR: &[(u8, u8)] = &[(3, 0), (1, 2)];

/// Segments (x0, y0, x1, y1) of the iso-line z = level, in pixel coordinates (pixel centres at i + 0.5). Cells with a
/// NaN corner are skipped.
pub fn contours(z: &[f64], w: usize, h: usize, level: f64) -> Vec<(f64, f64, f64, f64)> {
    let mut segs = Vec::new();
    for y in 0..h.saturating_sub(1) {
        for x in 0..w.saturating_sub(1) {
            let (tl, tr) = (z[y * w + x], z[y * w + x + 1]);
            let (bl, br) = (z[(y + 1) * w + x], z[(y + 1) * w + x + 1]);
            if tl.is_nan() || tr.is_nan() || bl.is_nan() || br.is_nan() {
                continue;
            }
            let k = (tl >= level) as usize
                | ((tr >= level) as usize) << 1
                | ((br >= level) as usize) << 2
                | ((bl >= level) as usize) << 3;
            if k == 0 || k == 15 {
                continue;
            }
            let (xf, yf) = (x as f64, y as f64);
            let cross = |e: u8| -> (f64, f64) {
                let (a, b, p, q) = match e {
                    0 => (tl, tr, (xf, yf), (xf + 1.0, yf)),
                    1 => (tr, br, (xf + 1.0, yf), (xf + 1.0, yf + 1.0)),
                    2 => (bl, br, (xf, yf + 1.0), (xf + 1.0, yf + 1.0)),
                    _ => (tl, bl, (xf, yf), (xf, yf + 1.0)),
                };
                let t = (level - a) / (b - a);
                (p.0 + (q.0 - p.0) * t + 0.5, p.1 + (q.1 - p.1) * t + 0.5)
            };
            let pairs = if k == 5 || k == 10 {
                let centre_above = (tl + tr + bl + br) * 0.25 >= level;
                if centre_above == (k == 5) {
                    CUT_TR_BL
                } else {
                    CUT_TL_BR
                }
            } else {
                CASES[k]
            };
            for &(e0, e1) in pairs {
                let (a, b) = (cross(e0), cross(e1));
                segs.push((a.0, a.1, b.0, b.1));
            }
        }
    }
    segs
}

use crate::dataio::Grid;
use crate::fmath as fm;
use crate::pxmath::{py_max, py_min};
use std::cmp::Ordering;

/// Row-major w×h values; pixel (i, j) samples the grid at its centre, the grid's cells being centred on integers:
/// nearest, or bilinear over the finite neighbours only (a missing cell never leaks into its neighbours as a number).
pub fn sample(g: &Grid, w: usize, h: usize, nearest: bool) -> Vec<f64> {
    let mut out = vec![f64::NAN; w * h];
    let (sx, sy) = (g.width as f64 / w as f64, g.height as f64 / h as f64);
    let (gw, gh) = (g.width as i64, g.height as i64);
    let clamp = |v: i64, n: i64| (n - 1).min(0.max(v)) as usize;
    for j in 0..h {
        let gy = (j as f64 + 0.5) * sy - 0.5;
        for i in 0..w {
            let gx = (i as f64 + 0.5) * sx - 0.5;
            if nearest {
                let x = clamp(fm::floor(gx + 0.5) as i64, gw);
                let y = clamp(fm::floor(gy + 0.5) as i64, gh);
                out[j * w + i] = g.at(x, y);
                continue;
            }
            let (x0, y0) = (fm::floor(gx) as i64, fm::floor(gy) as i64);
            let (fx, fy) = (gx - x0 as f64, gy - y0 as f64);
            let (mut acc, mut wsum) = (0.0, 0.0);
            for (dy, wy) in [(0, 1.0 - fy), (1, fy)] {
                let yy = clamp(y0 + dy, gh);
                for (dx, wx) in [(0, 1.0 - fx), (1, fx)] {
                    let xx = clamp(x0 + dx, gw);
                    let v = g.at(xx, yy);
                    let wt = wx * wy;
                    if !v.is_nan() && wt > 0.0 {
                        acc += v * wt;
                        wsum += wt;
                    }
                }
            }
            if wsum > 0.0 {
                out[j * w + i] = acc / wsum;
            }
        }
    }
    out
}

/// The colour range: `given` as [low, high], or the finite minimum and maximum; a constant field gets a range of 1.
pub fn extent(values: &[f64], given: Option<(f64, f64)>) -> Result<(f64, f64), String> {
    let (lo, mut hi) = match given {
        Some(p) => p,
        None => {
            let mut fin = values.iter().copied().filter(|v| !v.is_nan());
            let Some(first) = fin.next() else {
                return Err("no finite values to colour".into());
            };
            fin.fold((first, first), |(lo, hi), v| (py_min(lo, v), py_max(hi, v)))
        }
    };
    if hi.partial_cmp(&lo) != Some(Ordering::Greater) {
        hi = lo + 1.0;
    }
    Ok((lo, hi))
}

/// Values mapped to [0, 1] over [lo, hi], clamped at both ends; NaN (no data) stays NaN.
pub fn unit(values: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    let span = hi - lo;
    values
        .iter()
        .map(|&v| {
            if v.is_nan() {
                f64::NAN
            } else {
                py_min(1.0, py_max(0.0, (v - lo) / span))
            }
        })
        .collect()
}

/// Shade in [0, 1] of the surface z (Horn's 3×3 gradient): azimuth clockwise from up, altitude above the horizon,
/// `cell` the ground size of one pixel in the units of z. Edges reuse the nearest pixel; missing pixels stay NaN.
pub fn hillshade(
    z: &[f64],
    w: usize,
    h: usize,
    cell: f64,
    azimuth: f64,
    altitude: f64,
    zfactor: f64,
) -> Result<Vec<f64>, String> {
    if cell.partial_cmp(&0.0) != Some(Ordering::Greater) {
        // the cell of a scatter, its span ÷ the width, can round to 0
        return Err(format!(
            "the pixel size {} is too small to shade (the slopes are divided by it)",
            crate::fmath::py_repr(cell)
        ));
    }
    let az = fm::radians(360.0 - azimuth + 90.0);
    let zen = fm::radians(90.0 - altitude);
    let (cz, sz) = (fm::cos(zen).unwrap(), fm::sin(zen).unwrap());
    let mut out = vec![f64::NAN; w * h];
    let at = |x: i64, y: i64, centre: f64| {
        let x = (w as i64 - 1).min(0.max(x)) as usize;
        let y = (h as i64 - 1).min(0.max(y)) as usize;
        let v = z[y * w + x];
        if v.is_nan() {
            centre
        } else {
            v
        }
    };
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let c = z[y as usize * w + x as usize];
            if c.is_nan() {
                continue;
            }
            let (a, b, cc) = (at(x - 1, y - 1, c), at(x, y - 1, c), at(x + 1, y - 1, c));
            let (d, f) = (at(x - 1, y, c), at(x + 1, y, c));
            let (g, hh, i) = (at(x - 1, y + 1, c), at(x, y + 1, c), at(x + 1, y + 1, c));
            let dzdx = ((cc + 2.0 * f + i) - (a + 2.0 * d + g)) / (8.0 * cell) * zfactor;
            let dzdy = ((g + 2.0 * hh + i) - (a + 2.0 * b + cc)) / (8.0 * cell) * zfactor;
            let slope = fm::atan(fm::sqrt(dzdx * dzdx + dzdy * dzdy));
            if slope.is_nan() {
                continue; // the gradient is undefined (inf − inf, inf × 0): no shading here
            }
            // Python: `if (dzdx or dzdy)`; both are numbers here, and every angle below is finite
            let aspect = if dzdx != 0.0 || dzdy != 0.0 {
                fm::atan2(dzdy, -dzdx)
            } else {
                0.0
            };
            let s = cz * fm::cos(slope).unwrap() + sz * fm::sin(slope).unwrap() * fm::cos(az - aspect).unwrap();
            out[y as usize * w + x as usize] = py_min(1.0, py_max(0.0, s));
        }
    }
    Ok(out)
}

/// Contour levels strictly inside (lo, hi): every `interval` from a multiple of it, or `n` evenly spaced.
pub fn levels(lo: f64, hi: f64, n: i64, interval: f64) -> Result<Vec<f64>, String> {
    if interval > 0.0 {
        let q = lo / interval;
        if q.abs().partial_cmp(&9007199254740992.0) != Some(Ordering::Less) {
            return Err(format!(
                "interval {} is too small for the colour range {}..{}",
                fm::py_repr(interval),
                fm::py_repr(lo),
                fm::py_repr(hi)
            ));
        }
        let mut k = fm::floor(q) as i64 + 1;
        let mut out = Vec::new();
        while (k as f64) * interval < hi && out.len() < 1000 {
            out.push(k as f64 * interval);
            k += 1;
        }
        return Ok(out);
    }
    Ok((0..n)
        .map(|i| lo + (hi - lo) * (i + 1) as f64 / (n + 1) as f64)
        .collect())
}
