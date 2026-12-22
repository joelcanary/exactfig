//! Image conversion: the Rust port of the part of `exactfig/pixel/convert.py` that `data.image` uses.
//!
//!   resample   to the target size: `nearest` (the source pixel under each target centre) or `area` (the exact
//!              area-weighted mean of the source pixels each target pixel covers, in LINEAR light)
//!   lightness  OKLab L of each pixel (NaN where transparent)
//!   sobel      the gradient magnitude by the 3 × 3 Sobel operator (edges for an outline layer)
//!
//! The order of every sum is Python's, so the floats are the same to the bit.

use crate::fmath as fm;
use crate::palette::{lin, oklab, oklab_to_rgb, srgb, to_hex};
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

fn channel_range(bx: &[[i64; 3]], c: usize) -> i64 {
    bx.iter().map(|p| p[c]).max().expect("a colour") - bx.iter().map(|p| p[c]).min().expect("a colour")
}

/// floor(x + 0.5) as an integer: the rounding convert.py uses for colours.
fn round_half_up(x: f64) -> i64 {
    fm::floor(x + 0.5) as i64
}

/// `convert.median_cut`: k (or fewer, if there are fewer distinct colours) RGB colours. Ties are broken by channel
/// order, then by the colours themselves, so the result depends on the set of colours only.
pub fn median_cut(colours: &[Option<[f64; 3]>], k: usize) -> Result<Vec<[i64; 3]>, String> {
    let set: std::collections::BTreeSet<[i64; 3]> = colours
        .iter()
        .flatten()
        .map(|c| [round_half_up(c[0]), round_half_up(c[1]), round_half_up(c[2])])
        .collect();
    if set.is_empty() {
        return Err("the image has no opaque pixel".into());
    }
    let mut boxes: Vec<Vec<[i64; 3]>> = vec![set.into_iter().collect()];
    while boxes.len() < k {
        // the box with the widest channel; on a tie the first
        let best = (0..boxes.len())
            .max_by_key(|&b| {
                (
                    (0..3).map(|c| channel_range(&boxes[b], c)).max().expect("3"),
                    std::cmp::Reverse(b),
                )
            })
            .expect("a box");
        if boxes[best].len() < 2 {
            break;
        }
        let bx = &boxes[best];
        let c = (0..3usize)
            .max_by_key(|&ch| (channel_range(bx, ch), std::cmp::Reverse(ch)))
            .expect("3");
        let mut bx = bx.clone();
        bx.sort_by(|p, q| (p[c], *p).cmp(&(q[c], *q)));
        let mid = bx.len() / 2;
        let (a, b) = (bx[..mid].to_vec(), bx[mid..].to_vec());
        boxes.splice(best..best + 1, [a, b]);
    }
    Ok(boxes
        .iter()
        .map(|b| {
            let mean = |c: usize| round_half_up(b.iter().map(|p| p[c]).sum::<i64>() as f64 / b.len() as f64);
            [mean(0), mean(1), mean(2)]
        })
        .collect())
}

/// `convert.kmeans`: k RGB colours minimising the summed squared OKLab distance of the image's colours to their
/// nearest centre (a local minimum: Lloyd's iterations from the median-cut palette). Every pixel counts.
pub fn kmeans(colours: &[Option<[f64; 3]>], k: usize, iterations: usize) -> Result<Vec<[i64; 3]>, String> {
    let pts: Vec<Option<[f64; 3]>> = colours.iter().filter(|c| c.is_some()).copied().collect();
    let labs: Vec<[f64; 3]> = pts.iter().flatten().map(|&c| oklab(c)).collect();
    let mut centres: Vec<[f64; 3]> = median_cut(&pts, k)?
        .iter()
        .map(|c| oklab([c[0] as f64, c[1] as f64, c[2] as f64]))
        .collect();
    let mut assign = vec![usize::MAX; labs.len()];
    for _ in 0..iterations {
        let mut changed = 0;
        for (i, lab) in labs.iter().enumerate() {
            let mut best = 0;
            let mut bd = fm::dist2(lab, &centres[0]);
            for (c, centre) in centres.iter().enumerate().skip(1) {
                let d = fm::dist2(lab, centre);
                if d < bd {
                    best = c;
                    bd = d;
                }
            }
            if best != assign[i] {
                assign[i] = best;
                changed += 1;
            }
        }
        let mut sums = vec![[0.0f64, 0.0, 0.0, 0.0]; centres.len()];
        for (lab, &a) in labs.iter().zip(&assign) {
            let s = &mut sums[a];
            s[0] += lab[0];
            s[1] += lab[1];
            s[2] += lab[2];
            s[3] += 1.0;
        }
        centres = sums
            .iter()
            .enumerate()
            .map(|(c, s)| {
                if s[3] > 0.0 {
                    [s[0] / s[3], s[1] / s[3], s[2] / s[3]]
                } else {
                    centres[c]
                }
            })
            .collect();
        if changed == 0 {
            break;
        }
    }
    Ok(centres
        .iter()
        .map(|&c| {
            let rgb = oklab_to_rgb(c);
            [round_half_up(rgb[0]), round_half_up(rgb[1]), round_half_up(rgb[2])]
        })
        .collect())
}

/// `convert.palette_object`: a recipe palette {name, colors, ramps} with the colours sorted by OKLab lightness (dark
/// to light): ramp `all` is then a usable dark-to-light ramp, and `ink` / `paper` are its ends.
pub fn palette_object(name: &str, rgb: &[[i64; 3]]) -> crate::json::Json {
    use crate::json::Json;
    let set: std::collections::BTreeSet<[i64; 3]> = rgb.iter().copied().collect();
    let f = |c: &[i64; 3]| [c[0] as f64, c[1] as f64, c[2] as f64];
    let mut order: Vec<[i64; 3]> = set.into_iter().collect();
    order.sort_by(|a, b| {
        oklab(f(a))[0]
            .partial_cmp(&oklab(f(b))[0])
            .expect("finite")
            .then_with(|| a.cmp(b))
    });
    let n = order.len();
    let int = |i: usize| Json::Int(i.to_string());
    Json::Obj(vec![
        ("name".into(), Json::Str(name.into())),
        (
            "colors".into(),
            Json::Arr(order.iter().map(|c| Json::Str(to_hex(f(c)))).collect()),
        ),
        (
            "ramps".into(),
            Json::Obj(vec![
                ("all".into(), Json::Arr((0..n).map(int).collect())),
                ("ink".into(), Json::Arr(vec![int(0)])),
                ("paper".into(), Json::Arr(vec![int(n.saturating_sub(1))])),
            ]),
        ),
    ])
}
