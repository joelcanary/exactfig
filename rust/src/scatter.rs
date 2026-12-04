//! Scattered data: the Rust port of `exactfig/data/scatter.py`.
//!
//! delaunay  the Delaunay triangulation: a sweep builds a triangulation of the convex hull, then Lawson's flips make every
//!           edge locally Delaunay. The orientation and in-circle predicates are decided EXACTLY, as Python decides them
//!           with its integers: a floating-point evaluation with Shewchuk's error bound answers when its sign is certain,
//!           and otherwise the coordinates are scaled to integers (every double is an integer times a power of two) and
//!           the determinant is computed with big integers. Ties are broken by the input order, as in Python.
//! linear    piecewise-linear interpolation on that triangulation; NaN outside the convex hull
//! nearest   the value of the nearest sample (squared distances, ties to the lower index), by a bucket grid

use crate::bigint::BigInt;
use std::collections::HashMap;

pub const MAX_TRIANGULATE: usize = 20_000;

/// (x0, x1, y0, y1) of the samples, or the message when they span no area.
pub fn bbox(xs: &[f64], ys: &[f64]) -> Result<(f64, f64, f64, f64), String> {
    let lo = |v: &[f64]| v.iter().copied().fold(v[0], crate::pxmath::py_min);
    let hi = |v: &[f64]| v.iter().copied().fold(v[0], crate::pxmath::py_max);
    let (x0, x1, y0, y1) = (lo(xs), hi(xs), lo(ys), hi(ys));
    if !(x1 > x0 && y1 > y0) {
        return Err("the samples span no area".into());
    }
    Ok((x0, x1, y0, y1))
}

/// The samples in pixel coordinates of a w×h raster over `bbox` (y pointing down), or the message when the extent
/// cannot be divided into pixels (a span past the largest double, or a pixel 0 wide).
fn raster(xs: &[f64], ys: &[f64], w: usize, h: usize, b: (f64, f64, f64, f64)) -> Result<(Vec<f64>, Vec<f64>), String> {
    let (x0, x1, y0, y1) = b;
    let (sx, sy) = ((x1 - x0) / w as f64, (y1 - y0) / h as f64);
    if !(0.0 < sx && sx < f64::INFINITY && 0.0 < sy && sy < f64::INFINITY) {
        return Err(format!(
            "the samples span {} × {}, which cannot be divided into {w}×{h} pixels",
            crate::fmath::py_repr(x1 - x0),
            crate::fmath::py_repr(y1 - y0)
        ));
    }
    Ok((
        xs.iter().map(|&p| (p - x0) / sx).collect(),
        ys.iter().map(|&p| (y1 - p) / sy).collect(),
    ))
}

/// The value x = m · 2^e with m odd (or x = 0): sign, |m|, e.
fn split(x: f64) -> (bool, u64, i32) {
    let bits = x.to_bits();
    let neg = bits >> 63 == 1;
    let exp = ((bits >> 52) & 0x7ff) as i32;
    let frac = bits & ((1 << 52) - 1);
    let (mut m, mut e) = if exp == 0 {
        (frac, -1074)
    } else {
        (frac | (1 << 52), exp - 1075)
    };
    if m == 0 {
        return (false, 0, 0);
    }
    let tz = m.trailing_zeros();
    m >>= tz;
    e += tz as i32;
    (neg, m, e)
}

struct Exact {
    x: Vec<f64>,
    y: Vec<f64>,
    bx: Vec<BigInt>,
    by: Vec<BigInt>,
}

const EPS: f64 = 1.1102230246251565e-16; // 2^-53
const CCW_BOUND: f64 = (3.0 + 16.0 * EPS) * EPS;
const ICC_BOUND: f64 = (10.0 + 96.0 * EPS) * EPS;

/// A difference the error bounds hold for: no overflow, no underflow in the products that follow.
fn safe(d: f64) -> bool {
    d == 0.0 || (1e-60..=1e60).contains(&d.abs())
}

impl Exact {
    /// Coordinates scaled by one power of two 2^K that makes all of them integers (`scatter._exact`).
    fn new(xs: &[f64], ys: &[f64]) -> Exact {
        let parts: Vec<(bool, u64, i32)> = xs.iter().chain(ys).map(|&v| split(v)).collect();
        let k = parts
            .iter()
            .filter(|p| p.1 != 0)
            .map(|p| -p.2)
            .max()
            .unwrap_or(0)
            .max(0);
        let big = |p: &(bool, u64, i32)| {
            let m = BigInt::from_i64(p.1 as i64); // m < 2^53
            let m = if p.0 { m.neg() } else { m };
            if p.1 == 0 {
                BigInt::zero()
            } else {
                m.shl((p.2 + k) as usize)
            }
        };
        let n = xs.len();
        Exact {
            x: xs.to_vec(),
            y: ys.to_vec(),
            bx: parts[..n].iter().map(big).collect(),
            by: parts[n..].iter().map(big).collect(),
        }
    }

    /// The sign of (X[b] − X[a])(Y[c] − Y[a]) − (Y[b] − Y[a])(X[c] − X[a]).
    fn orient(&self, a: usize, b: usize, c: usize) -> i32 {
        let (x, y) = (&self.x, &self.y);
        let (d1, d2, d3, d4) = (x[b] - x[a], y[c] - y[a], y[b] - y[a], x[c] - x[a]);
        if [d1, d2, d3, d4].iter().all(|&d| safe(d)) {
            let (l, r) = (d1 * d2, d3 * d4);
            let det = l - r;
            let bound = CCW_BOUND * (l.abs() + r.abs());
            if det > bound {
                return 1;
            }
            if -det > bound {
                return -1;
            }
        }
        let (x, y) = (&self.bx, &self.by);
        x[b].sub(&x[a])
            .mul(&y[c].sub(&y[a]))
            .sub(&y[b].sub(&y[a]).mul(&x[c].sub(&x[a])))
            .signum()
    }

    /// The sign of the in-circle determinant: > 0 when d is strictly inside the circle through the counter-clockwise
    /// triangle a, b, c.
    fn incircle(&self, a: usize, b: usize, c: usize, d: usize) -> i32 {
        let (x, y) = (&self.x, &self.y);
        let (adx, ady, bdx, bdy, cdx, cdy) = (
            x[a] - x[d],
            y[a] - y[d],
            x[b] - x[d],
            y[b] - y[d],
            x[c] - x[d],
            y[c] - y[d],
        );
        if [adx, ady, bdx, bdy, cdx, cdy].iter().all(|&v| safe(v)) {
            let (bdxcdy, cdxbdy) = (bdx * cdy, cdx * bdy);
            let (cdxady, adxcdy) = (cdx * ady, adx * cdy);
            let (adxbdy, bdxady) = (adx * bdy, bdx * ady);
            let alift = adx * adx + ady * ady;
            let blift = bdx * bdx + bdy * bdy;
            let clift = cdx * cdx + cdy * cdy;
            let det = alift * (bdxcdy - cdxbdy) + blift * (cdxady - adxcdy) + clift * (adxbdy - bdxady);
            let permanent = (bdxcdy.abs() + cdxbdy.abs()) * alift
                + (cdxady.abs() + adxcdy.abs()) * blift
                + (adxbdy.abs() + bdxady.abs()) * clift;
            let bound = ICC_BOUND * permanent;
            if det > bound {
                return 1;
            }
            if -det > bound {
                return -1;
            }
        }
        let (x, y) = (&self.bx, &self.by);
        let (adx, ady) = (x[a].sub(&x[d]), y[a].sub(&y[d]));
        let (bdx, bdy) = (x[b].sub(&x[d]), y[b].sub(&y[d]));
        let (cdx, cdy) = (x[c].sub(&x[d]), y[c].sub(&y[d]));
        let sq = |p: &BigInt, q: &BigInt| p.mul(p).add(&q.mul(q));
        let cross = |p: &BigInt, q: &BigInt, r: &BigInt, s: &BigInt| p.mul(q).sub(&r.mul(s));
        sq(&adx, &ady)
            .mul(&cross(&bdx, &cdy, &cdx, &bdy))
            .sub(&sq(&bdx, &bdy).mul(&cross(&adx, &cdy, &cdx, &ady)))
            .add(&sq(&cdx, &cdy).mul(&cross(&adx, &bdy, &bdx, &ady)))
            .signum()
    }
}

/// Counter-clockwise triangles (indices into the points) of the Delaunay triangulation, in Python's order.
pub fn delaunay(xs: &[f64], ys: &[f64]) -> Result<Vec<[usize; 3]>, String> {
    let n = xs.len();
    if n > MAX_TRIANGULATE {
        return Err(format!("{n} points: the triangulation is limited to {MAX_TRIANGULATE}"));
    }
    let ex = Exact::new(xs, ys);
    let mut order: Vec<usize> = (0..n).collect();
    // (X, Y, i): scaling by a positive power of two keeps the order of the doubles, and -0.0 is 0
    order.sort_by(|&i, &j| {
        xs[i]
            .partial_cmp(&xs[j])
            .unwrap()
            .then(ys[i].partial_cmp(&ys[j]).unwrap())
            .then(i.cmp(&j))
    });
    let mut k = 2;
    while k < n && ex.orient(order[0], order[1], order[k]) == 0 {
        k += 1;
    }
    if k >= n {
        return Err("all points are collinear: there is no triangle".into());
    }
    let mut tris: Vec<[usize; 3]> = Vec::new();
    let q = order[k];
    let chain = &order[..k];
    for i in 0..k - 1 {
        let (a, b) = (chain[i], chain[i + 1]);
        tris.push(if ex.orient(a, b, q) > 0 { [a, b, q] } else { [b, a, q] });
    }
    let mut hull: Vec<usize> = if ex.orient(chain[0], chain[k - 1], q) > 0 {
        chain.iter().copied().chain([q]).collect()
    } else {
        [chain[0], q]
            .into_iter()
            .chain(chain[1..].iter().rev().copied())
            .collect()
    };
    for &p in &order[k + 1..] {
        let m = hull.len();
        let vis: Vec<bool> = (0..m).map(|i| ex.orient(hull[i], hull[(i + 1) % m], p) < 0).collect();
        let s = (0..m)
            .find(|&i| vis[i] && !vis[(i + m - 1) % m])
            .ok_or("the sweep found no visible hull edge")?; // Python: StopIteration; cannot happen
        let mut cnt = 0;
        while vis[(s + cnt) % m] {
            let (u, v) = (hull[(s + cnt) % m], hull[(s + cnt + 1) % m]);
            tris.push([v, u, p]);
            cnt += 1;
        }
        hull = (0..m - cnt + 1).map(|i| hull[(s + cnt + i) % m]).chain([p]).collect();
    }
    // Lawson flips; the first stack is built in the dict's insertion order, as Python iterates it
    let mut edge: HashMap<(usize, usize), usize> = HashMap::with_capacity(tris.len() * 3);
    let mut first: Vec<(usize, usize)> = Vec::with_capacity(tris.len() * 3);
    for (t, &[a, b, c]) in tris.iter().enumerate() {
        for e in [(a, b), (b, c), (c, a)] {
            if edge.insert(e, t).is_none() {
                first.push(e);
            }
        }
    }
    let mut stack: Vec<(usize, usize)> = first
        .into_iter()
        .filter(|&(a, b)| a < b && edge.contains_key(&(b, a)))
        .collect();
    while let Some((a, b)) = stack.pop() {
        let (Some(&t1), Some(&t2)) = (edge.get(&(a, b)), edge.get(&(b, a))) else {
            continue;
        };
        let c = *tris[t1].iter().find(|&&v| v != a && v != b).unwrap();
        let d = *tris[t2].iter().find(|&&v| v != a && v != b).unwrap();
        if ex.incircle(a, b, c, d) <= 0 {
            continue;
        }
        for e in [(a, b), (b, c), (c, a), (b, a), (a, d), (d, b)] {
            edge.remove(&e);
        }
        tris[t1] = [a, d, c];
        tris[t2] = [d, b, c];
        for e in [(a, d), (d, c), (c, a)] {
            edge.insert(e, t1);
        }
        for e in [(d, b), (b, c), (c, d)] {
            edge.insert(e, t2);
        }
        stack.extend([(a, d), (d, b), (b, c), (c, a)]);
    }
    Ok(tris)
}

fn min3(a: f64, b: f64, c: f64) -> f64 {
    crate::pxmath::py_min(crate::pxmath::py_min(a, b), c)
}

fn max3(a: f64, b: f64, c: f64) -> f64 {
    crate::pxmath::py_max(crate::pxmath::py_max(a, b), c)
}

/// Row-major w×h values of the piecewise-linear interpolant at the pixel centres; NaN outside the hull.
pub fn linear(
    xs: &[f64],
    ys: &[f64],
    vs: &[f64],
    w: usize,
    h: usize,
    b: (f64, f64, f64, f64),
) -> Result<Vec<f64>, String> {
    let tris = delaunay(xs, ys)?;
    let (px, py) = raster(xs, ys, w, h, b)?;
    let mut out = vec![f64::NAN; w * h];
    for [a, b, c] in tris {
        let (ax, ay, bx, by, cx, cy) = (px[a], py[a], px[b], py[b], px[c], py[c]);
        let det = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
        if det == 0.0 {
            continue;
        }
        let i0 = 0.max((min3(ax, bx, cx) - 0.5).floor() as i64);
        let i1 = (w as i64 - 1).min((max3(ax, bx, cx) - 0.5).ceil() as i64);
        let j0 = 0.max((min3(ay, by, cy) - 0.5).floor() as i64);
        let j1 = (h as i64 - 1).min((max3(ay, by, cy) - 0.5).ceil() as i64);
        let (va, vb, vc) = (vs[a], vs[b], vs[c]);
        for j in j0..=j1 {
            let qy = j as f64 + 0.5;
            for i in i0..=i1 {
                let qx = i as f64 + 0.5;
                let l1 = ((bx - qx) * (cy - qy) - (by - qy) * (cx - qx)) / det;
                let l2 = ((cx - qx) * (ay - qy) - (cy - qy) * (ax - qx)) / det;
                let l3 = 1.0 - l1 - l2;
                if l1 >= -1e-12 && l2 >= -1e-12 && l3 >= -1e-12 {
                    out[j as usize * w + i as usize] = l1 * va + l2 * vb + l3 * vc;
                }
            }
        }
    }
    Ok(out)
}

/// Row-major w×h values of the nearest sample at each pixel centre (squared distances, ties to the lower index).
pub fn nearest(
    xs: &[f64],
    ys: &[f64],
    vs: &[f64],
    w: usize,
    h: usize,
    b: (f64, f64, f64, f64),
) -> Result<Vec<f64>, String> {
    let (px, py) = raster(xs, ys, w, h, b)?;
    let n = xs.len();
    let g = 1.max((n as f64 / 2.0).sqrt() as i64);
    let (cw, ch) = (w as f64 / g as f64, h as f64 / g as f64);
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); (g * g) as usize];
    for k in 0..n {
        let bx = (g - 1).min(0.max((px[k] / cw) as i64));
        let by = (g - 1).min(0.max((py[k] / ch) as i64));
        buckets[(by * g + bx) as usize].push(k);
    }
    let reach_unit = crate::pxmath::py_min(cw, ch);
    let mut out = vec![f64::NAN; w * h];
    for j in 0..h {
        let qy = j as f64 + 0.5;
        for i in 0..w {
            let qx = i as f64 + 0.5;
            let (bx0, by0) = ((g - 1).min((qx / cw) as i64), (g - 1).min((qy / ch) as i64));
            let (mut best, mut bd, mut r) = (-1i64, f64::INFINITY, 0i64);
            loop {
                for by in by0 - r..=by0 + r {
                    for bx in bx0 - r..=bx0 + r {
                        if (bx - bx0).abs().max((by - by0).abs()) != r || !(0..g).contains(&bx) || !(0..g).contains(&by)
                        {
                            continue;
                        }
                        for &k in &buckets[(by * g + bx) as usize] {
                            let (dx, dy) = (px[k] - qx, py[k] - qy);
                            let d = dx * dx + dy * dy;
                            if d < bd || (d == bd && (k as i64) < best) {
                                best = k as i64;
                                bd = d;
                            }
                        }
                    }
                }
                let reach = r as f64 * reach_unit;
                if best >= 0 && bd <= reach * reach {
                    break;
                }
                if r > g {
                    break;
                }
                r += 1;
            }
            out[j * w + i] = vs[best as usize];
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_scaling() {
        assert_eq!(split(0.75), (false, 3, -2));
        assert_eq!(split(-8.0), (true, 1, 3));
        assert_eq!(split(5e-324), (false, 1, -1074));
        let e = Exact::new(&[0.5, 3.0, -0.25], &[1.0, 0.0, 2.0]);
        assert_eq!(
            e.bx.iter().map(|v| v.to_string()).collect::<Vec<_>>(),
            ["2", "12", "-1"]
        );
        assert_eq!(e.by.iter().map(|v| v.to_string()).collect::<Vec<_>>(), ["4", "0", "8"]);
    }

    #[test]
    fn grid_ties_are_decided_exactly() {
        // a 3×3 grid: every quad is co-circular, the exact predicate says 0 and no edge flips back and forth
        let (mut xs, mut ys) = (vec![], vec![]);
        for y in 0..3 {
            for x in 0..3 {
                xs.push(x as f64 * 0.1);
                ys.push(y as f64 * 0.1);
            }
        }
        let t = delaunay(&xs, &ys).unwrap();
        assert_eq!(t.len(), 8);
    }
}
