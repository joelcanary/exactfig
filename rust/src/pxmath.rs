//! Math primitives for pixel art: the Rust port of `exactfig/pixel/pxmath.py`.
//!
//! Ordered dithering and error diffusion, value noise, fbm, ridged noise and domain warp, Worley noise, cave automata,
//! escape-time fractals, Bézier curves, Vogel's sunflower, Bresenham lines, midpoint circles, signed distances and
//! Poisson-disc sampling. Every expression keeps the order of operations of the Python source, Python's `round` (ties to
//! even), `int()` (toward zero) and `math.floor`, and Python's `min`/`max` (the first argument wins a tie, and a NaN that
//! is not first never wins).

use crate::fmath as fm;
use crate::rng::Rng;
use std::collections::BTreeSet;

/// Python's `max(a, b)`: `b` only when `b > a`.
pub fn py_max(a: f64, b: f64) -> f64 {
    if b > a {
        b
    } else {
        a
    }
}

/// Python's `min(a, b)`: `b` only when `b < a`.
pub fn py_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// Python's `round(x)` on a float: to the nearest integer, ties to even.
pub fn py_round(x: f64) -> i64 {
    x.round_ties_even() as i64
}

/// Python's `a % b` on integers: the result takes the sign of `b`.
pub fn py_mod(a: i64, b: i64) -> i64 {
    let r = a % b;
    if r != 0 && ((r < 0) != (b < 0)) {
        r + b
    } else {
        r
    }
}

// ------------------------------------------------------------------------------------------------ ordered dithering

pub const BAYER4: [[u8; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];

/// Bayer 8×8 by interleaving the bits of (x ⊕ y, y), reversed: the first row is 0, 32, 8, 40, 2, 34, 10, 42.
pub const BAYER8: [[u8; 8]; 8] = bayer8();

const fn bayer8() -> [[u8; 8]; 8] {
    let mut rows = [[0u8; 8]; 8];
    let mut y = 0;
    while y < 8 {
        let mut x = 0;
        while x < 8 {
            let mut v = 0u8;
            let mut b = 0;
            while b < 3 {
                v |= ((((x ^ y) >> b) & 1) << (2 * (2 - b) + 1)) as u8 | (((y >> b) & 1) << (2 * (2 - b))) as u8;
                b += 1;
            }
            rows[y][x] = v;
            x += 1;
        }
        y += 1;
    }
    rows
}

/// The Bayer threshold in (0, 1) of pixel (x, y) with the n×n matrix (8, or 4 for anything else).
pub fn bayer(x: i64, y: i64, n: i64) -> f64 {
    if n == 8 {
        return (BAYER8[(y & 7) as usize][(x & 7) as usize] as f64 + 0.5) / 64.0;
    }
    (BAYER4[(y & 3) as usize][(x & 3) as usize] as f64 + 0.5) / 16.0
}

/// Ordered dithering: does this pixel take the next tone? `t` in [0, 1] is the proportion.
pub fn dither(x: i64, y: i64, t: f64) -> bool {
    t * 16.0 > BAYER4[(y & 3) as usize][(x & 3) as usize] as f64 + 0.5
}

fn quantise(e: f64, top: i64) -> (f64, i64) {
    let v = py_min(1.0, py_max(0.0, e)) * top as f64;
    (v, py_round(v).clamp(0, top))
}

/// Floyd–Steinberg error diffusion of a [0, 1] field to `levels` levels (7/16, 3/16, 5/16, 1/16), serpentine if asked.
/// `levels` must be at least 2 (it divides by `levels − 1`).
pub fn floyd_steinberg(field: &[f64], w: usize, h: usize, levels: i64, serpentine: bool) -> Result<Vec<i64>, String> {
    if levels < 2 {
        return Err(format!("error diffusion needs at least 2 levels, not {levels}"));
    }
    let mut err = field.to_vec();
    let mut out = vec![0i64; w * h];
    let top = levels - 1;
    let (wi, w1) = (w as i64, w);
    for y in 0..h {
        let rtl = serpentine && y % 2 == 1;
        let d: i64 = if rtl { -1 } else { 1 };
        for k in 0..w {
            let x = if rtl { w - 1 - k } else { k } as i64;
            let i = y * w1 + x as usize;
            let (v, q) = quantise(err[i], top);
            out[i] = q;
            let e = (v - q as f64) / top as f64;
            if 0 <= x + d && x + d < wi {
                err[(i as i64 + d) as usize] += e * 7.0 / 16.0;
            }
            if y + 1 < h {
                if 0 <= x - d && x - d < wi {
                    err[(i as i64 + wi - d) as usize] += e * 3.0 / 16.0;
                }
                err[i + w1] += e * 5.0 / 16.0;
                if 0 <= x + d && x + d < wi {
                    err[(i as i64 + wi + d) as usize] += e * 1.0 / 16.0;
                }
            }
        }
    }
    Ok(out)
}

/// Atkinson error diffusion (6/8 of the error to six neighbours). `levels` must be at least 2.
pub fn atkinson(field: &[f64], w: usize, h: usize, levels: i64) -> Result<Vec<i64>, String> {
    if levels < 2 {
        return Err(format!("error diffusion needs at least 2 levels, not {levels}"));
    }
    let mut err = field.to_vec();
    let mut out = vec![0i64; w * h];
    let top = levels - 1;
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let i = (y * w as i64 + x) as usize;
            let (v, q) = quantise(err[i], top);
            out[i] = q;
            let e = (v - q as f64) / top as f64 / 8.0;
            for (dx, dy) in [(1, 0), (2, 0), (-1, 1), (0, 1), (1, 1), (0, 2)] {
                let (xx, yy) = (x + dx, y + dy);
                if 0 <= xx && xx < w as i64 && yy < h as i64 {
                    err[(yy * w as i64 + xx) as usize] += e;
                }
            }
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------ noise

/// Linear interpolation a + (b − a)·t.
pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// A hash of two integers and a seed, in [0, 1). Python works on unbounded integers and keeps the low 32 bits; the low
/// 32 bits of a product or a sum only depend on the low bits of the operands, so 64-bit wrapping arithmetic agrees.
pub fn hash2(ix: i64, iy: i64, seed: i64) -> f64 {
    let h = (ix as u64)
        .wrapping_mul(374761393)
        .wrapping_add((iy as u64).wrapping_mul(668265263))
        .wrapping_add((seed as u64).wrapping_mul(2246822519))
        & 0xFFFF_FFFF;
    let h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFF_FFFF;
    (h ^ (h >> 16)) as f64 / 4294967296.0
}

fn wrap(i: i64, period: Option<i64>) -> i64 {
    match period {
        Some(p) if p != 0 => py_mod(i, p),
        _ => i,
    }
}

fn floor_i(x: f64) -> i64 {
    x.floor() as i64
}

/// Value noise with smoothstep between the corners of the grid: 0..1. `period` makes the grid repeat (tileable).
pub fn value_noise(x: f64, y: f64, seed: i64, period: Option<i64>) -> f64 {
    let (ix, iy) = (floor_i(x), floor_i(y));
    let (fx, fy) = (x - ix as f64, y - iy as f64);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (x0, x1, y0, y1) = (
        wrap(ix, period),
        wrap(ix + 1, period),
        wrap(iy, period),
        wrap(iy + 1, period),
    );
    let (a, b) = (hash2(x0, y0, seed), hash2(x1, y0, seed));
    let (c, d) = (hash2(x0, y1, seed), hash2(x1, y1, seed));
    lerp(lerp(a, b, sx), lerp(c, d, sx), sy)
}

/// Fractional Brownian motion: octaves of value noise, 0..1. With `period` (and an integer lacunarity) every octave
/// repeats at once.
pub fn fbm(x: f64, y: f64, seed: i64, octaves: i64, lacunarity: f64, gain: f64, period: Option<i64>) -> f64 {
    let (mut total, mut amp, mut freq, mut norm) = (0.0, 1.0, 1.0, 0.0);
    for o in 0..octaves {
        let p = match period {
            Some(q) if q != 0 => Some((q as f64 * freq) as i64),
            _ => None,
        };
        total += amp * value_noise(x * freq, y * freq, seed + o * 101, p);
        norm += amp;
        amp *= gain;
        freq *= lacunarity;
    }
    total / norm
}

/// Ridged fractal 1 − |2·fbm − 1| (lacunarity 2, gain 0.5).
pub fn ridged(x: f64, y: f64, seed: i64, octaves: i64, period: Option<i64>) -> f64 {
    1.0 - (2.0 * fbm(x, y, seed, octaves, 2.0, 0.5, period) - 1.0).abs()
}

/// Domain warp: the point moved by two fbm.
pub fn warp(x: f64, y: f64, seed: i64, amount: f64, scale: f64) -> (f64, f64) {
    (
        x + (fbm(x / scale, y / scale, seed + 11, 2, 2.0, 0.5, None) - 0.5) * 2.0 * amount,
        y + (fbm(x / scale, y / scale, seed + 23, 2, 2.0, 0.5, None) - 0.5) * 2.0 * amount,
    )
}

/// What `worley` returns: the nearest and second distances, the nearest cell (wrapped) and the vector to its seed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Worley {
    pub f1: f64,
    pub f2: f64,
    pub cell: (i64, i64),
    pub dx: f64,
    pub dy: f64,
}

/// Cellular (Worley) noise in cell units.
pub fn worley(x: f64, y: f64, seed: i64, jitter: f64, period: Option<i64>) -> Worley {
    let (ix, iy) = (floor_i(x), floor_i(y));
    let (mut f1, mut f2) = (1e9, 1e9);
    let mut best = (ix, iy);
    let (mut bdx, mut bdy) = (0.0, 0.0);
    for oy in [-1, 0, 1] {
        for ox in [-1, 0, 1] {
            let (cx, cy) = (ix + ox, iy + oy);
            let (hx, hy) = (wrap(cx, period), wrap(cy, period));
            let px = cx as f64 + 0.5 + (hash2(hx, hy, seed) - 0.5) * jitter;
            let py = cy as f64 + 0.5 + (hash2(hx, hy, seed + 7919) - 0.5) * jitter;
            let (dx, dy) = (x - px, y - py);
            let d = fm::hypot(dx, dy);
            if d < f1 {
                f2 = f1;
                f1 = d;
                best = (hx, hy);
                bdx = dx;
                bdy = dy;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    Worley {
        f1,
        f2,
        cell: best,
        dx: bdx,
        dy: bdy,
    }
}

// ------------------------------------------------------------------------------------------------ automata

/// One step of the cave automaton on a flat grid: born with ≥ birth rock neighbours (of 8), survives with ≥ survive.
pub fn cave_step(rock: &[bool], w: usize, h: usize, birth: i64, survive: i64, outside: bool) -> Vec<bool> {
    let mut out = vec![false; w * h];
    let (wi, hi) = (w as i64, h as i64);
    for y in 0..hi {
        for x in 0..wi {
            let mut n = 0;
            for dy in [-1, 0, 1] {
                for dx in [-1, 0, 1] {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let (xx, yy) = (x + dx, y + dy);
                    let r = if xx < 0 || yy < 0 || xx >= wi || yy >= hi {
                        outside
                    } else {
                        rock[(yy * wi + xx) as usize]
                    };
                    n += r as i64;
                }
            }
            let i = (y * wi + x) as usize;
            out[i] = if rock[i] { n >= survive } else { n >= birth };
        }
    }
    out
}

/// The cave automaton on sets: the live cells after `steps` steps, from a fill drawn row by row.
pub fn cellular(
    w: i64,
    h: i64,
    rng: &mut Rng,
    fill: f64,
    steps: i64,
    birth: i64,
    survive: i64,
) -> BTreeSet<(i64, i64)> {
    let mut alive = BTreeSet::new();
    for y in 0..h {
        for x in 0..w {
            if rng.random() < fill {
                alive.insert((x, y));
            }
        }
    }
    for _ in 0..steps {
        let mut nxt = BTreeSet::new();
        for y in 0..h {
            for x in 0..w {
                let mut n = 0;
                for dx in [-1, 0, 1] {
                    for dy in [-1, 0, 1] {
                        if (dx != 0 || dy != 0) && alive.contains(&(x + dx, y + dy)) {
                            n += 1;
                        }
                    }
                }
                let here = alive.contains(&(x, y));
                if (here && n >= survive) || (!here && n >= birth) {
                    nxt.insert((x, y));
                }
            }
        }
        alive = nxt;
    }
    alive
}

// ------------------------------------------------------------------------------------------------ fractals

pub const JULIA_SEEDS: [(f64, f64); 7] = [
    (-0.8, 0.156),
    (-0.7269, 0.1889),
    (0.285, 0.01),
    (-0.4, 0.6),
    (0.355, 0.355),
    (-0.123, 0.745),
    (-0.70176, -0.3842),
];

/// Escape iterations of z ← z² + c (max_iter if it does not escape).
pub fn julia(mut zx: f64, mut zy: f64, cx: f64, cy: f64, max_iter: i64) -> i64 {
    for i in 0..max_iter {
        let (x2, y2) = (zx * zx, zy * zy);
        if x2 + y2 > 4.0 {
            return i;
        }
        let nx = x2 - y2 + cx;
        zy = 2.0 * zx * zy + cy;
        zx = nx;
    }
    max_iter
}

/// Escape iterations of the Mandelbrot set at c.
pub fn mandelbrot(cx: f64, cy: f64, max_iter: i64) -> i64 {
    julia(0.0, 0.0, cx, cy, max_iter)
}

/// The Sierpiński triangle, bit by bit: (x AND y) == 0.
pub fn sierpinski(x: i64, y: i64) -> bool {
    (x & y) == 0
}

// ------------------------------------------------------------------------------------------------ curves

pub type P2 = (f64, f64);

/// A point of a cubic Bézier curve (Bernstein form).
pub fn bezier(p0: P2, p1: P2, p2: P2, p3: P2, t: f64) -> P2 {
    let u = 1.0 - t;
    let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * p0.0 + b * p1.0 + c * p2.0 + d * p3.0,
        a * p0.1 + b * p1.1 + c * p2.1 + d * p3.1,
    )
}

/// The derivative of the cubic Bézier curve at t.
pub fn bezier_tangent(p0: P2, p1: P2, p2: P2, p3: P2, t: f64) -> P2 {
    let u = 1.0 - t;
    (
        3.0 * u * u * (p1.0 - p0.0) + 6.0 * u * t * (p2.0 - p1.0) + 3.0 * t * t * (p3.0 - p2.0),
        3.0 * u * u * (p1.1 - p0.1) + 6.0 * u * t * (p2.1 - p1.1) + 3.0 * t * t * (p3.1 - p2.1),
    )
}

fn dist(a: P2, b: P2) -> f64 {
    fm::dist(&[a.0, a.1], &[b.0, b.1])
}

/// The integer pixels of the curve, consecutive repeats removed.
pub fn bezier_points(p0: P2, p1: P2, p2: P2, p3: P2) -> Vec<(i64, i64)> {
    let n = 8.max(((dist(p0, p1) + dist(p1, p2) + dist(p2, p3)) * 2.0) as i64);
    let mut out: Vec<(i64, i64)> = Vec::new();
    for k in 0..=n {
        let (x, y) = bezier(p0, p1, p2, p3, k as f64 / n as f64);
        let p = (py_round(x), py_round(y));
        if out.last() != Some(&p) {
            out.push(p);
        }
    }
    out
}

/// π·(3 − √5), the golden angle.
pub fn golden_angle() -> f64 {
    fm::PI * (3.0 - 5f64.sqrt())
}

/// Vogel's sunflower: the k-th point at radius scale·√k and angle k times the golden angle.
pub fn vogel(n: i64, scale: f64) -> Vec<P2> {
    let ga = golden_angle();
    (0..n.max(0))
        .map(|k| {
            let r = scale * (k as f64).sqrt();
            (r * fm::cos(k as f64 * ga).unwrap(), r * fm::sin(k as f64 * ga).unwrap())
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------ discrete geometry

/// Bresenham's line, both ends included.
pub fn line(mut x0: i64, mut y0: i64, x1: i64, y1: i64) -> Vec<(i64, i64)> {
    let mut pts = Vec::new();
    let (dx, sx) = ((x1 - x0).abs(), if x0 < x1 { 1 } else { -1 });
    let (dy, sy) = (-(y1 - y0).abs(), if y0 < y1 { 1 } else { -1 });
    let mut err = dx + dy;
    loop {
        pts.push((x0, y0));
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
    pts
}

/// The midpoint circle of radius r (all eight octants, sorted, without repeats).
pub fn circle(r: i64) -> Vec<(i64, i64)> {
    let mut pts = BTreeSet::new();
    let (mut x, mut y, mut d) = (r, 0i64, 1 - r);
    while x >= y {
        for p in [(x, y), (y, x), (-y, x), (-x, y), (-x, -y), (-y, -x), (y, -x), (x, -y)] {
            pts.insert(p);
        }
        y += 1;
        if d < 0 {
            d += 2 * y + 1;
        } else {
            x -= 1;
            d += 2 * (y - x) + 1;
        }
    }
    pts.into_iter().collect()
}

/// Signed distance to a circle of radius r at the origin (negative inside).
pub fn sd_circle(x: f64, y: f64, r: f64) -> f64 {
    fm::hypot(x, y) - r
}

/// Signed distance to an axis-aligned box of half-sizes (bx, by) at the origin.
pub fn sd_box(x: f64, y: f64, bx: f64, by: f64) -> f64 {
    let (qx, qy) = (x.abs() - bx, y.abs() - by);
    fm::hypot(py_max(qx, 0.0), py_max(qy, 0.0)) + py_min(py_max(qx, qy), 0.0)
}

/// Distance from (px, py) to the segment from (ax, ay) to (bx, by).
pub fn sd_segment(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let (pax, pay, bax, bay) = (px - ax, py - ay, bx - ax, by - ay);
    let h = py_max(
        0.0,
        py_min(1.0, (pax * bax + pay * bay) / py_max(1e-9, bax * bax + bay * bay)),
    );
    fm::hypot(pax - bax * h, pay - bay * h)
}

// ------------------------------------------------------------------------------------------------ Poisson disc

/// Poisson-disc sampling (Bridson, 2007): random points never closer than r, drawn from `rng` as Python does.
/// An empty area (w or h ≤ 0) has no points; r must be positive.
pub fn poisson_disc(w: f64, h: f64, r: f64, rng: &mut Rng, k: i64) -> Result<Vec<P2>, String> {
    if r.is_nan() || r <= 0.0 {
        return Err(format!(
            "poisson_disc: the distance r must be positive, not {}",
            fm::py_repr(r)
        ));
    }
    if !(w > 0.0 && h > 0.0) {
        return Ok(Vec::new());
    }
    let cell = r / 2f64.sqrt();
    let (gw, gh) = ((w / cell).ceil() as i64, (h / cell).ceil() as i64);
    let mut grid: Vec<Option<usize>> = vec![None; (gw * gh).max(0) as usize];
    let mut pts: Vec<P2> = Vec::new();
    let mut active: Vec<usize> = Vec::new();
    let add = |p: P2, pts: &mut Vec<P2>, grid: &mut Vec<Option<usize>>, active: &mut Vec<usize>| {
        pts.push(p);
        grid[((p.1 / cell) as i64 * gw + (p.0 / cell) as i64) as usize] = Some(pts.len() - 1);
        active.push(pts.len() - 1);
    };
    let first = (rng.random() * w, rng.random() * h);
    add(first, &mut pts, &mut grid, &mut active);
    while !active.is_empty() {
        let i = (rng.random() * active.len() as f64) as usize;
        let (px, py) = pts[active[i]];
        let mut placed = false;
        for _ in 0..k {
            let ang = rng.random() * 2.0 * fm::PI;
            let rad = r * (1.0 + rng.random());
            let q = (px + rad * fm::cos(ang).unwrap(), py + rad * fm::sin(ang).unwrap());
            if !(0.0 <= q.0 && q.0 < w && 0.0 <= q.1 && q.1 < h) {
                continue;
            }
            let (gx, gy) = ((q.0 / cell) as i64, (q.1 / cell) as i64);
            let mut free = true;
            'scan: for yy in (gy - 2).max(0)..gh.min(gy + 3) {
                for xx in (gx - 2).max(0)..gw.min(gx + 3) {
                    if let Some(j) = grid[(yy * gw + xx) as usize] {
                        if dist(q, pts[j]) < r {
                            free = false;
                            break 'scan;
                        }
                    }
                }
            }
            if free {
                add(q, &mut pts, &mut grid, &mut active);
                placed = true;
                break;
            }
        }
        if !placed {
            active.remove(i);
        }
    }
    Ok(pts)
}
