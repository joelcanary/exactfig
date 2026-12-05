//! Animated generators: the Rust port of `anim.life`, `anim.wave`, `anim.lorenz` and `anim.diffuse` in
//! `exactfig/forge/motion.py`. Each returns its frames as (delay in milliseconds, canvas).
//!
//! life     Life-like cellular automata, any rule written B…/S…, on a torus or a bounded board, from a seeded soup or a
//!          classic pattern; live cells coloured by age along a ramp
//! wave     the 2-D wave equation by the leapfrog scheme, with a periodic source, reflecting walls and an absorbing
//!          sponge at the border
//! lorenz   the Lorenz system by classical Runge–Kutta, drawn as a trail whose colour shows recency
//! diffuse  the heat equation (FTCS, reflecting borders) on a data grid
//!
//! The arithmetic is Python's, operation for operation, so every frame is the same pixels.

use super::annotate;
use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::dataio::Data;
use crate::field as f;
use crate::fmath as fm;
use crate::json::py_str_repr;
use crate::palette::Palette;
use crate::registry::Params;
use crate::rng::Rng;
use std::sync::Arc;

/// Frames of an animation: (delay in milliseconds, canvas).
pub type Frames = Vec<(i64, Canvas)>;

/// The classic small patterns of `anim.life`, as (x, y) cell offsets.
pub const PATTERNS: [(&str, &[(i64, i64)]); 5] = [
    ("glider", &[(1, 0), (2, 1), (0, 2), (1, 2), (2, 2)]),
    ("r-pentomino", &[(1, 0), (2, 0), (0, 1), (1, 1), (1, 2)]),
    ("acorn", &[(1, 0), (3, 1), (0, 2), (1, 2), (4, 2), (5, 2), (6, 2)]),
    ("diehard", &[(6, 0), (0, 1), (1, 1), (1, 2), (5, 2), (6, 2), (7, 2)]),
    ("blinker", &[(0, 0), (1, 0), (2, 0)]),
];
/// Line segments `anim.lorenz` may draw in all.
pub const MAX_TRAIL_SEGMENTS: i64 = 20_000_000;
/// |x|, |y|, |z| of a Lorenz orbit that has not blown up.
pub const LORENZ_BOUND: f64 = 1e6;

pub(crate) fn check_delay(d: i64) -> Result<(), String> {
    if d % 10 != 0 {
        return Err("delay must be a multiple of 10 ms (GIF stores hundredths of a second)".into());
    }
    Ok(())
}

/// Python's `max(0.0, min(1.0, …))` as written: `min(1.0, max(0.0, x))`.
fn clamp01(x: f64) -> f64 {
    let a = if x > 0.0 { x } else { 0.0 };
    if a < 1.0 {
        a
    } else {
        1.0
    }
}

fn level(ramp: &[usize], v: f64) -> i64 {
    let steps = (ramp.len() - 1) as f64;
    ramp[fm::floor(v * steps + 0.5) as usize] as i64
}

fn background(pal: &Palette, name: &str) -> Result<Option<i64>, String> {
    Ok(if name.is_empty() {
        None
    } else {
        Some(ramp(pal, name)?[0] as i64)
    })
}

/// (birth, survive) neighbour counts as 9-entry tables, from a rule written B…/S…; the message of Python otherwise.
pub fn parse_rule(rule: &str) -> Result<([bool; 9], [bool; 9]), String> {
    let bad = || {
        format!(
            "rule {} must look like B3/S23 (digits 0-8, each at most once)",
            py_str_repr(rule)
        )
    };
    let body = rule.strip_prefix('B').ok_or_else(bad)?;
    let (b, s) = body.split_once("/S").ok_or_else(bad)?;
    let digits = |t: &str| t.bytes().all(|c| (b'0'..=b'8').contains(&c));
    if !digits(b) || !digits(s) {
        return Err(bad());
    }
    let table = |t: &str| -> Option<[bool; 9]> {
        let mut out = [false; 9];
        for c in t.bytes() {
            let k = (c - b'0') as usize;
            if out[k] {
                return None;
            }
            out[k] = true;
        }
        Some(out)
    };
    match (table(b), table(s)) {
        (Some(b), Some(s)) => Ok((b, s)),
        _ => Err(format!("rule {}: a digit appears twice", py_str_repr(rule))),
    }
}

/// One generation of a Life-like rule on a w×h board of 0/1 cells (row-major), on a torus if `wrap`.
pub fn life_step(cells: &[u8], w: usize, h: usize, birth: &[bool; 9], survive: &[bool; 9], wrap: bool) -> Vec<u8> {
    let (wi, hi) = (w as i64, h as i64);
    let mut out = vec![0u8; w * h];
    for y in 0..hi {
        for x in 0..wi {
            let mut n = 0usize;
            for dy in -1..=1 {
                let mut yy = y + dy;
                if wrap {
                    yy = yy.rem_euclid(hi);
                } else if !(0..hi).contains(&yy) {
                    continue;
                }
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let mut xx = x + dx;
                    if wrap {
                        xx = xx.rem_euclid(wi);
                    } else if !(0..wi).contains(&xx) {
                        continue;
                    }
                    n += cells[(yy * wi + xx) as usize] as usize;
                }
            }
            let i = (y * wi + x) as usize;
            let alive = if cells[i] != 0 { survive[n] } else { birth[n] };
            out[i] = alive as u8;
        }
    }
    out
}

fn life_seed(seed: &str, w: usize, h: usize, p: &Params) -> Result<Vec<u8>, String> {
    let mut cells = vec![0u8; w * h];
    let pattern = p.str("pattern");
    if pattern == "random" {
        let mut r = Rng::new(&format!("life:{seed}"));
        let (bx, fill) = (p.float("box"), p.float("fill"));
        let bw = ((w as f64 * bx) as usize).max(1);
        let bh = ((h as f64 * bx) as usize).max(1);
        let (x0, y0) = ((w - bw) / 2, (h - bh) / 2);
        for y in y0..y0 + bh {
            for x in x0..x0 + bw {
                cells[y * w + x] = (r.random() < fill) as u8;
            }
        }
    } else {
        let pts = PATTERNS.iter().find(|(k, _)| *k == pattern).expect("schema").1;
        let pw = pts.iter().map(|&(x, _)| x).max().unwrap() + 1;
        let ph = pts.iter().map(|&(_, y)| y).max().unwrap() + 1;
        let (wi, hi) = (w as i64, h as i64);
        if pw > wi || ph > hi {
            return Err(format!(
                "pattern {pattern} is {pw}×{ph} cells, larger than the {w}×{h} board"
            ));
        }
        let (x0, y0) = ((wi - pw).div_euclid(2), (hi - ph).div_euclid(2));
        for &(x, y) in pts {
            cells[((y0 + y) * wi + x0 + x) as usize] = 1;
        }
    }
    Ok(cells)
}

/// Generator anim.life: `frames` frames, `every` generations apart, live cells coloured by age.
pub fn life(seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Frames, String> {
    check_delay(p.int("delay"))?;
    let (birth, survive) = parse_rule(p.str("rule"))?;
    let mut cells = life_seed(seed, w, h, p)?;
    let mut age: Vec<i64> = cells.iter().map(|&c| c as i64).collect();
    let r = ramp(pal, p.str("ramp"))?.to_vec();
    let bg = background(pal, p.str("background"))?;
    let (nframes, every, age_step, wrap) = (p.int("frames"), p.int("every"), p.int("age_step"), p.bool("wrap"));
    let n = r.len() as i64;
    let mut frames = Vec::with_capacity(nframes as usize);
    for k in 0..nframes {
        let mut cv = new_canvas(w, h, pal)?;
        for (i, &c) in cells.iter().enumerate() {
            cv.px[i] = if c != 0 {
                let a = (n - 1).min((age[i] - 1).div_euclid(age_step));
                Some(r[(n - 1 - a) as usize] as u8) // newborn cells at the bright end, old ones darker
            } else {
                bg.map(|b| b as u8)
            };
        }
        frames.push((p.int("delay"), cv));
        if k == nframes - 1 {
            break;
        }
        for _ in 0..every {
            cells = life_step(&cells, w, h, &birth, &survive, wrap);
            for (a, &c) in age.iter_mut().zip(&cells) {
                *a = if c != 0 { *a + 1 } else { 0 };
            }
        }
    }
    Ok(frames)
}

fn slits(scene: &str) -> bool {
    scene == "double-slit" || scene == "single-slit"
}

fn walls(w: usize, h: usize, p: &Params) -> Vec<u8> {
    let mut wall = vec![0u8; w * h];
    let scene = p.str("scene");
    if slits(scene) {
        let x0 = w / 4;
        let cy = h as f64 / 2.0;
        let sep = p.float("separation");
        let holes: Vec<f64> = if scene == "double-slit" {
            vec![cy - sep / 2.0, cy + sep / 2.0]
        } else {
            vec![cy]
        };
        let open = p.float("opening") / 2.0;
        for y in 0..h {
            if holes.iter().any(|&c| (y as f64 + 0.5 - c).abs() < open) {
                continue;
            }
            for x in x0..x0 + 2 {
                wall[y * w + x] = 1;
            }
        }
    }
    wall
}

/// Generator anim.wave: leapfrog steps of the 2-D wave equation with the chosen source, walls and sponge.
pub fn wave(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Frames, String> {
    check_delay(p.int("delay"))?;
    if w < 8 || h < 8 {
        return Err(format!("anim.wave needs a board of at least 8×8 cells, not {w}×{h}"));
    }
    let scene = p.str("scene");
    let half = (p.float("separation") / 2.0) as usize; // int(): truncation of a positive number
    if scene == "two-sources" && h / 2 + half >= h {
        return Err(format!(
            "anim.wave: sources {half} cells either side of the middle do not fit in a board {h} cells high"
        ));
    }
    let speed = p.float("speed");
    let c2 = speed * speed;
    let omega = fm::TAU / p.float("period");
    let wall = walls(w, h, p);
    let sponge = p.int("sponge");
    let mut damp = vec![1.0f64; w * h];
    let (wi, hi) = (w as i64, h as i64);
    for y in 0..hi {
        for x in 0..wi {
            let d = x.min(y).min(wi - 1 - x).min(hi - 1 - y);
            if d < sponge && !(slits(scene) && x < 3) {
                let t = (sponge - d) as f64 / sponge as f64;
                damp[(y * wi + x) as usize] = 1.0 - 0.12 * t * t;
            }
        }
    }
    let mut u = vec![0.0f64; w * h];
    let mut prev = vec![0.0f64; w * h];
    let r = ramp(pal, p.str("ramp"))?.to_vec();
    let ink = ramp(pal, p.str("wall_ramp"))?[0] as u8;
    let gain = p.float("contrast");
    let (nframes, every) = (p.int("frames"), p.int("every"));
    let mut frames = Vec::with_capacity(nframes as usize);
    let mut step: i64 = 0;
    for k in 0..nframes {
        let mut cv = new_canvas(w, h, pal)?;
        for (i, &v) in u.iter().enumerate() {
            let t = clamp01(0.5 + 0.5 * v * gain);
            cv.px[i] = Some(if wall[i] != 0 { ink } else { level(&r, t) as u8 });
        }
        frames.push((p.int("delay"), cv));
        if k == nframes - 1 {
            break;
        }
        for _ in 0..every {
            let s = fm::sin(omega * step as f64).map_err(|e| e.0)?;
            let mut nxt = vec![0.0f64; w * h];
            for y in 1..h - 1 {
                let row = y * w;
                for x in 1..w - 1 {
                    let i = row + x;
                    if wall[i] != 0 {
                        continue;
                    }
                    let lap = (u[i - w] + u[i + w]) + (u[i - 1] + u[i + 1]) - 4.0 * u[i];
                    nxt[i] = (2.0 * u[i] - prev[i] + c2 * lap) * damp[i];
                }
            }
            if slits(scene) {
                for y in 1..h - 1 {
                    nxt[y * w + 2] = s; // a plane wave enters from the left
                }
            } else if scene == "point" {
                nxt[(h / 2) * w + w / 2] = s;
            } else {
                nxt[(h / 2 - half) * w + w / 3] = s;
                nxt[(h / 2 + half) * w + w / 3] = s;
            }
            prev = std::mem::replace(&mut u, nxt);
            step += 1;
        }
    }
    Ok(frames)
}

fn lorenz_f(x: f64, y: f64, z: f64, s: f64, r: f64, b: f64) -> [f64; 3] {
    [s * (y - x), x * (r - z) - y, x * y - b * z]
}

/// n RK4 steps of the Lorenz system from `start` (the n + 1 points), stopping with the message of Python at the first
/// point outside |x|, |y|, |z| ≤ 10⁶.
pub fn lorenz_path(n: usize, dt: f64, s: f64, r: f64, b: f64, start: [f64; 3]) -> Result<Vec<[f64; 3]>, String> {
    let blown = |q: usize| {
        format!("anim.lorenz: the orbit leaves |x|, |y|, |z| ≤ 10⁶ at step {q}: dt is too large for these sigma, rho and beta")
    };
    let ok = |pt: &[f64; 3]| pt.iter().all(|v| v.abs() <= LORENZ_BOUND);
    let [mut x, mut y, mut z] = start;
    let mut out = Vec::with_capacity(n + 1);
    out.push(start);
    if !ok(&start) {
        return Err(blown(0));
    }
    let h = 0.5 * dt;
    for q in 1..=n {
        let k1 = lorenz_f(x, y, z, s, r, b);
        let k2 = lorenz_f(x + h * k1[0], y + h * k1[1], z + h * k1[2], s, r, b);
        let k3 = lorenz_f(x + h * k2[0], y + h * k2[1], z + h * k2[2], s, r, b);
        let k4 = lorenz_f(x + dt * k3[0], y + dt * k3[1], z + dt * k3[2], s, r, b);
        let sixth = dt / 6.0;
        x += sixth * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]);
        y += sixth * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]);
        z += sixth * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2]);
        let pt = [x, y, z];
        if !ok(&pt) {
            return Err(blown(q));
        }
        out.push(pt);
    }
    Ok(out)
}

/// Generator anim.lorenz: the orbit after `warmup`, drawn as a trail of the last `trail` steps per frame.
pub fn lorenz(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Frames, String> {
    check_delay(p.int("delay"))?;
    let (per, skip, trail, nframes) = (
        p.int("steps_per_frame"),
        p.int("warmup"),
        p.int("trail"),
        p.int("frames"),
    );
    let segments: i64 = (0..nframes).map(|k| (k * per).min(trail)).sum();
    if segments > MAX_TRAIL_SEGMENTS {
        return Err(format!(
            "anim.lorenz: {segments} trail segments in all is more than {MAX_TRAIL_SEGMENTS}: use fewer frames, a \
             shorter trail or fewer steps per frame"
        ));
    }
    let (sx, sy) = p.pair("start").expect("schema: start is a pair");
    let path = lorenz_path(
        (skip + per * (nframes - 1)) as usize,
        p.float("dt"),
        p.float("sigma"),
        p.float("rho"),
        p.float("beta"),
        [sx, sy, p.float("start_z")],
    )?;
    let path = &path[skip as usize..];
    let (a, b) = match p.str("view") {
        "xz" => (0, 2),
        "xy" => (0, 1),
        _ => (1, 2),
    };
    let lo = [-25.0, -30.0, 0.0];
    let hi = [25.0, 30.0, 55.0];
    let r = ramp(pal, p.str("ramp"))?.to_vec();
    let bg = background(pal, p.str("background"))?;
    let head = ramp(pal, p.str("head_ramp"))?[0] as i64;
    let n = r.len() as i64;
    let mut frames = Vec::with_capacity(nframes as usize);
    for k in 0..nframes {
        let mut cv = new_canvas(w, h, pal)?;
        if let Some(c) = bg {
            cv.px.iter_mut().for_each(|px| *px = Some(c as u8));
        }
        let end = k * per;
        let start = (end - trail).max(0);
        let mut prev: Option<(f64, f64)> = None;
        for q in start..=end {
            let pt = path[q as usize];
            let px = (pt[a] - lo[a]) / (hi[a] - lo[a]) * (w - 1) as f64;
            let py = (1.0 - (pt[b] - lo[b]) / (hi[b] - lo[b])) * (h - 1) as f64;
            let age = (end - q) as f64 / trail.max(1) as f64;
            let c = r[(n - 1 - (n - 1).min((age * n as f64) as i64)) as usize] as i64;
            if let Some((x0, y0)) = prev {
                annotate::line(&mut cv, x0, y0, px, py, c)?; // Canvas.line's pixels, on the canvas only
            }
            prev = Some((px, py));
        }
        if let Some((x, y)) = prev {
            cv.disc(x, y, 1.0, Some(head)).map_err(|e| e.0)?;
        }
        frames.push((p.int("delay"), cv));
    }
    Ok(frames)
}

/// Generator anim.diffuse: FTCS steps of the heat equation on the resampled grid, colours on a fixed range.
pub fn diffuse(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Frames, String> {
    check_delay(p.int("delay"))?;
    let Data::Grid(grid) = data else {
        unreachable!("anim.diffuse reads a grid")
    };
    let mut z = f::sample(grid, w, h, false);
    let finite: Vec<f64> = z.iter().copied().filter(|v| !v.is_nan()).collect();
    let (lo, hi) = f::extent(&finite, p.pair("range"))?;
    let a = p.float("alpha");
    let r = ramp(pal, p.str("ramp"))?.to_vec();
    let (nframes, every) = (p.int("frames"), p.int("every"));
    let (wi, hi_) = (w as i64, h as i64);
    let mut frames = Vec::with_capacity(nframes as usize);
    for k in 0..nframes {
        let mut cv = new_canvas(w, h, pal)?;
        for (i, v) in f::unit(&z, lo, hi).into_iter().enumerate() {
            cv.px[i] = if v.is_nan() { None } else { Some(level(&r, v) as u8) };
        }
        frames.push((p.int("delay"), cv));
        if k == nframes - 1 {
            break;
        }
        for _ in 0..every {
            let mut nz = z.clone();
            for y in 0..hi_ {
                for x in 0..wi {
                    let i = (y * wi + x) as usize;
                    let c = z[i];
                    if c.is_nan() {
                        continue;
                    }
                    let mut acc = 0.0;
                    for (xx, yy) in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                        if 0 <= xx && xx < wi && 0 <= yy && yy < hi_ {
                            let v = z[(yy * wi + xx) as usize];
                            if !v.is_nan() {
                                acc += v - c; // a missing or outside neighbour exchanges nothing: reflecting
                            }
                        }
                    }
                    nz[i] = c + a * acc;
                }
            }
            z = nz;
        }
    }
    Ok(frames)
}

/// The curves of `anim.epicycles`.
pub const CURVES: [&str; 4] = ["heart", "trefoil", "square", "lissajous"];

/// Python's `x % 1.0`: in [0, 1), with the sign of the divisor.
fn mod1(x: f64) -> f64 {
    let r = x % 1.0;
    if r != 0.0 {
        if r < 0.0 {
            r + 1.0
        } else {
            r
        }
    } else {
        0.0
    }
}

fn trig(a: f64) -> Result<(f64, f64), String> {
    Ok((fm::cos(a).map_err(|e| e.0)?, fm::sin(a).map_err(|e| e.0)?))
}

/// m points of a closed curve at equal parameter steps, scaled to fit [−1, 1]² (y up).
pub fn closed_curve(name: &str, m: usize) -> Result<Vec<(f64, f64)>, String> {
    let mut pts = Vec::with_capacity(m);
    for j in 0..m {
        let t = fm::TAU * j as f64 / m as f64;
        let (x, y) = match name {
            "heart" => {
                let s = fm::sin(t).map_err(|e| e.0)?;
                let c = |k: f64| fm::cos(k * t).map_err(|e| e.0);
                (
                    16.0 * s * s * s,
                    13.0 * c(1.0)? - 5.0 * c(2.0)? - 2.0 * c(3.0)? - c(4.0)?,
                )
            }
            "trefoil" => {
                let (c1, s1) = trig(t)?;
                let (c2, s2) = trig(2.0 * t)?;
                (s1 + 2.0 * s2, c1 - 2.0 * c2)
            }
            "lissajous" => (fm::sin(3.0 * t).map_err(|e| e.0)?, fm::sin(2.0 * t).map_err(|e| e.0)?),
            _ => {
                // square, walked at constant speed
                let u = 4.0 * j as f64 / m as f64;
                let side = u as usize;
                let f = u - side as f64;
                [
                    (-1.0 + 2.0 * f, -1.0),
                    (1.0, -1.0 + 2.0 * f),
                    (1.0 - 2.0 * f, 1.0),
                    (-1.0, 1.0 - 2.0 * f),
                ][side]
            }
        };
        pts.push((x, y));
    }
    // max() keeps the first of equal values; the value is what matters
    let mut r = f64::NEG_INFINITY;
    for &(x, y) in &pts {
        let v = if y.abs() > x.abs() { y.abs() } else { x.abs() };
        if v > r {
            r = v;
        }
    }
    Ok(pts.into_iter().map(|(x, y)| (x / r, y / r)).collect())
}

/// Discrete Fourier coefficients c_k = (1/M) Σ z_m e^(−2πi k m / M) of the points as z = x + iy, for k = −M/2 …
/// M/2 − 1, as (k, re, im).
pub fn dft(points: &[(f64, f64)]) -> Result<Vec<(i64, f64, f64)>, String> {
    let m = points.len() as i64;
    let mut out = Vec::with_capacity(m as usize);
    for k in -(m / 2)..m - m / 2 {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (j, &(x, y)) in points.iter().enumerate() {
            let a = -fm::TAU * (k * j as i64).rem_euclid(m) as f64 / m as f64;
            let (c, s) = trig(a)?;
            re += x * c - y * s;
            im += x * s + y * c;
        }
        out.push((k, re / m as f64, im / m as f64));
    }
    Ok(out)
}

/// The chain of circle centres at time t ∈ [0, 1): partial sums of the coefficients, from 0; the last is the pen.
pub fn epicycle_position(coeffs: &[(i64, f64, f64)], t: f64) -> Result<Vec<(f64, f64)>, String> {
    let (mut x, mut y) = (0.0f64, 0.0f64);
    let mut chain = vec![(0.0, 0.0)];
    for &(k, re, im) in coeffs {
        let (c, s) = trig(fm::TAU * mod1(k as f64 * t))?;
        x += re * c - im * s;
        y += re * s + im * c;
        chain.push((x, y));
    }
    Ok(chain)
}

/// Generator anim.epicycles: the curve's DFT, its `terms` largest coefficients as rotating circles (largest first,
/// ties to the lower frequency), the pen tracing the curve; the target curve underneath.
pub fn epicycles(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Frames, String> {
    check_delay(p.int("delay"))?;
    let pts = closed_curve(p.str("curve"), p.int("samples") as usize)?;
    let mut coeffs = dft(&pts)?;
    let key = |c: &(i64, f64, f64)| -(c.1 * c.1 + c.2 * c.2);
    coeffs.sort_by(|a, b| {
        key(a)
            .partial_cmp(&key(b))
            .expect("finite")
            .then(a.0.abs().cmp(&b.0.abs()))
            .then(a.0.cmp(&b.0))
    });
    coeffs.truncate(p.int("terms") as usize);
    let (cx, cy) = ((w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0);
    let sc = (w.min(h) as f64 - 4.0) / 2.0 / 1.25;
    let at = |q: (f64, f64)| (cx + q.0 * sc, cy - q.1 * sc);
    let bg = background(pal, p.str("background"))?;
    let mid = |name: &str| -> Result<i64, String> {
        let r = ramp(pal, name)?;
        Ok(r[r.len() / 2] as i64) // the middle tone: visible on a dark or light ground
    };
    let grey = mid(p.str("curve_ramp"))?;
    let ring = mid(p.str("circle_ramp"))?;
    let pen = ramp(pal, p.str("ramp"))?;
    let pen = pen[pen.len() / 2..].to_vec(); // the trace fades from mid-tone to the bright end
    let nframes = p.int("frames");
    let mut trace: Vec<(f64, f64)> = Vec::new();
    let mut frames = Vec::with_capacity(nframes as usize);
    let line = |cv: &mut Canvas, a: (f64, f64), b: (f64, f64), c: i64| -> Result<(), String> {
        let ((x0, y0), (x1, y1)) = (at(a), at(b));
        cv.line(x0, y0, x1, y1, Some(c)).map(|_| ()).map_err(|e| e.0)
    };
    for f in 0..nframes {
        let t = f as f64 / nframes as f64;
        let chain = epicycle_position(&coeffs, t)?;
        trace.push(*chain.last().unwrap());
        let mut cv = new_canvas(w, h, pal)?;
        if let Some(c) = bg {
            cv.px.iter_mut().for_each(|px| *px = Some(c as u8));
        }
        for (i, &a) in pts.iter().enumerate() {
            line(&mut cv, a, pts[(i + 1) % pts.len()], grey)?;
        }
        for (&(_, re, im), &centre) in coeffs.iter().zip(&chain) {
            let r = fm::sqrt(re * re + im * im) * sc;
            if r >= 1.5 {
                let (x0, y0) = at(centre);
                let rd = |v: f64| fm::floor(v + 0.5);
                cv.circle(rd(x0), rd(y0), rd(r), Some(ring)).map_err(|e| e.0)?;
            }
        }
        for pair in chain.windows(2) {
            line(&mut cv, pair[0], pair[1], ring)?;
        }
        for (q, pair) in trace.windows(2).enumerate() {
            let c = pen[(pen.len() - 1).min((q + 1) * pen.len() / trace.len())] as i64;
            line(&mut cv, pair[0], pair[1], c)?;
        }
        frames.push((p.int("delay"), cv));
    }
    Ok(frames)
}

/// Generator anim.frames: each grid of the file resampled (nearest cell) to w×h and coloured along `ramp` over one
/// range for all frames.
pub fn frames(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Frames, String> {
    check_delay(p.int("delay"))?;
    let Data::Frames(grids) = data else {
        unreachable!("anim.frames reads frames")
    };
    let all: Vec<f64> = grids.iter().flat_map(|g| g.finite()).collect();
    let (lo, hi) = f::extent(&all, p.pair("range"))?;
    let r = ramp(pal, p.str("ramp"))?.to_vec();
    let mut out = Vec::with_capacity(grids.len());
    for g in grids {
        let mut cv = new_canvas(w, h, pal)?;
        for (i, v) in f::unit(&f::sample(g, w, h, true), lo, hi).into_iter().enumerate() {
            cv.px[i] = if v.is_nan() { None } else { Some(level(&r, v) as u8) };
        }
        out.push((p.int("delay"), cv));
    }
    Ok(out)
}
