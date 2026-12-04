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
