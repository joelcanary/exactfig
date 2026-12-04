//! Pictures of classical mathematics: the Rust port of `exactfig/forge/mathviz.py` (domain colouring, the logistic
//! map, the Ulam spiral, the times-table circle, Fourier partial sums). Direct computations, no data, no randomness.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::field::contours;
use crate::fmath::{self as fm, PI, TAU};
use crate::json::py_int;
use crate::palette::Palette;
use crate::registry::Params;
use std::sync::Arc;

type C = (f64, f64);

fn e(r: Result<f64, fm::DomainError>) -> Result<f64, String> {
    r.map_err(|x| x.0)
}

/// Python's float `%`: the result takes the sign of the divisor.
fn py_fmod(a: f64, b: f64) -> f64 {
    let m = a % b;
    if m != 0.0 {
        if (b < 0.0) != (m < 0.0) {
            m + b
        } else {
            m
        }
    } else {
        0f64.copysign(b)
    }
}

/// The background of a picture: the first tone of a ramp, or transparent for "".
fn background(pal: &Arc<Palette>, name: &str) -> Result<Option<i64>, String> {
    Ok(if name.is_empty() {
        None
    } else {
        Some(ramp(pal, name)?[0] as i64)
    })
}

fn fill(cv: &mut Canvas, c: Option<i64>) {
    let v = c.map(|i| i as u8);
    cv.px.iter_mut().for_each(|p| *p = v);
}

// ------------------------------------------------------------------------------------------------ complex functions

fn mul(a: C, b: C) -> C {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn div(a: C, b: C) -> C {
    let d = b.0 * b.0 + b.1 * b.1;
    if d == 0.0 {
        return (f64::INFINITY, 0.0);
    }
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}

fn cexp(a: C) -> Result<C, String> {
    let m = fm::exp(a.0);
    Ok((m * e(fm::cos(a.1))?, m * e(fm::sin(a.1))?))
}

fn csin(a: C) -> Result<C, String> {
    // sin(x + iy) = sin x cosh y + i cos x sinh y
    let (ey, emy) = (fm::exp(a.1), fm::exp(-a.1));
    Ok((e(fm::sin(a.0))? * (ey + emy) / 2.0, e(fm::cos(a.0))? * (ey - emy) / 2.0))
}

fn wegert(z: C) -> C {
    let z2 = mul(z, z);
    let t = mul((z.0 - 2.0, z.1 - 1.0), (z.0 - 2.0, z.1 - 1.0));
    div(mul((z2.0 - 1.0, z2.1), t), (z2.0 + 2.0, z2.1 + 2.0))
}

/// The functions of math.domain, in the order of `FUNCTIONS` in mathviz.py.
pub const FUNCTIONS: [&str; 6] = [
    "z",
    "z^3-1",
    "(z^2-1)(z-2-i)^2/(z^2+2+2i)",
    "sin(z)",
    "exp(1/z)",
    "z^5+z^2+1",
];

fn apply(name: &str, z: C) -> Result<C, String> {
    Ok(match name {
        "z" => z,
        "z^3-1" => {
            let z3 = mul(mul(z, z), z);
            (z3.0 - 1.0, z3.1)
        }
        "(z^2-1)(z-2-i)^2/(z^2+2+2i)" => wegert(z),
        "sin(z)" => csin(z)?,
        "exp(1/z)" => {
            if z.0 != 0.0 || z.1 != 0.0 {
                cexp(div((1.0, 0.0), z))?
            } else {
                (f64::NAN, f64::NAN)
            }
        }
        _ => {
            let z2 = mul(z, z);
            let z5 = mul(mul(z2, z2), z);
            (z5.0 + z2.0 + 1.0, z5.1 + z2.1)
        }
    })
}

/// Generator math.domain: phase of f on the cyclic ramp, iso-lines of log2|f| at every integer.
pub fn domain(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let f = p.str("function");
    let centre = p.pair("centre").expect("centre has a default");
    let span = p.float("span");
    let sx = span / w as f64;
    let x0 = centre.0 - span / 2.0;
    let y1 = centre.1 + sx * h as f64 / 2.0;
    let r = ramp(pal, p.str("ramp"))?;
    let n = r.len() as i64;
    let mut cv = new_canvas(w, h, pal)?;
    let mut logmod = vec![f64::NAN; w * h];
    for j in 0..h {
        for i in 0..w {
            let z = (x0 + (i as f64 + 0.5) * sx, y1 - (j as f64 + 0.5) * sx);
            let fz = apply(f, z)?;
            if !(fz.0.is_finite() && fz.1.is_finite()) {
                continue;
            }
            let mod2 = fz.0 * fz.0 + fz.1 * fz.1;
            if mod2 == 0.0 {
                cv.px[j * w + i] = Some(r[0] as u8);
                continue;
            }
            let t = py_fmod(fm::atan2(fz.1, fz.0) / TAU, 1.0); // phase in turns, [0, 1)
            cv.px[j * w + i] = Some(r[(n - 1).min(fm::floor(t * n as f64) as i64) as usize] as u8);
            if mod2.is_finite() {
                // |f|² can overflow where f is finite (exp(1/z) near 0)
                logmod[j * w + i] = 0.5 * e(fm::log2(mod2))?;
            }
        }
    }
    if p.bool("modulus_lines") {
        let ink = ramp(pal, p.str("line_ramp"))?[0] as i64;
        let fin: Vec<f64> = logmod.iter().copied().filter(|v| !v.is_nan()).collect();
        if !fin.is_empty() {
            let lo_v = fin[1..].iter().fold(fin[0], |a, &x| if x < a { x } else { a });
            let hi_v = fin[1..].iter().fold(fin[0], |a, &x| if x > a { x } else { a });
            let (lo, hi) = (
                (-30i64).max(fm::floor(lo_v) as i64),
                30i64.min(fm::floor(hi_v) as i64 + 1),
            );
            for level in lo..=hi {
                for (x0, y0, x1, y1) in contours(&logmod, w, h, level as f64) {
                    cv.line(fm::floor(x0), fm::floor(y0), fm::floor(x1), fm::floor(y1), Some(ink))
                        .map_err(|e| e.0)?;
                }
            }
        }
    }
    Ok(cv)
}

// ------------------------------------------------------------------------------------------------ logistic map

/// `n` points of the orbit of x0 under x ← r·x·(1 − x), after `warmup` discarded steps.
pub fn logistic_orbit(r: f64, x0: f64, warmup: i64, n: i64) -> Vec<f64> {
    let mut x = x0;
    for _ in 0..warmup {
        x = r * x * (1.0 - x);
    }
    (0..n)
        .map(|_| {
            x = r * x * (1.0 - x);
            x
        })
        .collect()
}

/// Generator math.logistic: per column r, visit counts of the orbit per pixel, coloured by log count.
pub fn logistic(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let (r0, r1) = p.pair("r").expect("r has a default");
    let (x0, x1) = p.pair("x").expect("x has a default");
    if x0.partial_cmp(&x1) != Some(std::cmp::Ordering::Less) {
        return Err(format!(
            "param 'x': the range must go up, from a lower to a higher value, not {}",
            p.get("x").py_repr()
        ));
    }
    let mut counts = vec![0i64; w * h];
    for i in 0..w {
        let r = r0 + (i as f64 + 0.5) / w as f64 * (r1 - r0);
        for x in logistic_orbit(r, p.float("x0"), p.int("warmup"), p.int("samples")) {
            if x0 <= x && x <= x1 {
                let j = (h as i64 - 1).min(fm::floor((x1 - x) / (x1 - x0) * h as f64) as i64);
                counts[j as usize * w + i] += 1;
            }
        }
    }
    let top = match counts.iter().copied().max() {
        None | Some(0) => 1,
        Some(t) => t,
    };
    let rr = ramp(pal, p.str("ramp"))?;
    let bg = background(pal, p.str("background"))?;
    let steps = rr.len() as i64 - 1;
    let norm = e(fm::log(1.0 + top as f64))?;
    let mut cv = new_canvas(w, h, pal)?;
    for (k, &c) in counts.iter().enumerate() {
        cv.px[k] = if c == 0 {
            bg.map(|b| b as u8)
        } else {
            let level = fm::floor(e(fm::log(1.0 + c as f64))? / norm * steps as f64 + 0.5) as i64;
            Some(rr[steps.min(level) as usize] as u8)
        };
    }
    Ok(cv)
}

// ------------------------------------------------------------------------------------------------ Ulam spiral

/// Positions of 1..n on the square spiral (1 at (0, 0), 2 at (1, 0), then up, left, down…; y up).
pub fn ulam_positions(n: usize) -> Vec<(i64, i64)> {
    let mut out = vec![(0, 0)];
    let (mut x, mut y) = (0i64, 0i64);
    let (mut step, mut d) = (1, 0usize);
    const DIRS: [(i64, i64); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    while out.len() < n {
        for _ in 0..2 {
            let (dx, dy) = DIRS[d % 4];
            for _ in 0..step {
                if out.len() >= n {
                    break;
                }
                x += dx;
                y += dy;
                out.push((x, y));
            }
            d += 1;
        }
        step += 1;
    }
    out
}

/// Sieve of Eratosthenes: entry k is true exactly when k ≤ n is prime.
pub fn primes_upto(n: usize) -> Vec<bool> {
    let mut sieve = vec![true; n + 1];
    sieve[0] = false;
    if n >= 1 {
        sieve[1] = false;
    }
    let mut q = 2;
    while q * q <= n {
        if sieve[q] {
            let mut m = q * q;
            while m <= n {
                sieve[m] = false;
                m += q;
            }
        }
        q += 1;
    }
    sieve
}

/// Generator math.ulam: 1..w·h on the square spiral centred on the canvas; primes or residues mod m.
pub fn ulam(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let n = w * h;
    let pos = ulam_positions(n);
    let (cx, cy) = ((w as i64 - 1).div_euclid(2), h as i64 / 2);
    let mut cv = new_canvas(w, h, pal)?;
    fill(&mut cv, background(pal, p.str("background"))?);
    let r = ramp(pal, p.str("ramp"))?;
    let sieve = if p.str("mode") == "primes" {
        Some(primes_upto(n))
    } else {
        None
    };
    let m = p.int("modulus") as usize;
    for (k0, &(x, y)) in pos.iter().enumerate() {
        let k = k0 + 1;
        let (i, j) = (cx + x, cy - y);
        if !(0 <= i && i < w as i64 && 0 <= j && j < h as i64) {
            continue;
        }
        let at = j as usize * w + i as usize;
        match &sieve {
            Some(s) => {
                if s[k] {
                    cv.px[at] = Some(r[r.len() - 1] as u8);
                }
            }
            None => cv.px[at] = Some(r[(k % m) * r.len() / m] as u8),
        }
    }
    Ok(cv)
}

// ------------------------------------------------------------------------------------------------ times-table circle

/// The chord from point j to point k·j (mod n), as angles in turns, j = 0..n−1 (point 0 on the left).
pub fn modmult_chords(n: i64, k: f64) -> Vec<(f64, f64)> {
    (0..n)
        .map(|j| (j as f64 / n as f64, py_fmod(k * j as f64, n as f64) / n as f64))
        .collect()
}

/// Generator math.modmult: the n chords j → k·j mod n, coloured by j along the ramp.
pub fn modmult(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let mut cv = new_canvas(w, h, pal)?;
    fill(&mut cv, background(pal, p.str("background"))?);
    let (cx, cy) = ((w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0);
    let rad = (w.min(h) as f64 - 3.0) / 2.0;
    let r = ramp(pal, p.str("ramp"))?;
    let n = p.int("n");
    let pt = |turn: f64| -> Result<(f64, f64), String> {
        let a = PI + TAU * turn; // 0 on the left, counter-clockwise on screen
        Ok((cx + rad * e(fm::cos(a))?, cy - rad * e(fm::sin(a))?))
    };
    for (j, (a, b)) in modmult_chords(n, p.float("k")).into_iter().enumerate() {
        let ((x0, y0), (x1, y1)) = (pt(a)?, pt(b)?);
        let c = r[j * r.len() / n as usize] as i64;
        cv.line(x0, y0, x1, y1, Some(c)).map_err(|e| e.0)?;
    }
    if !p.str("circle_ramp").is_empty() {
        let c = ramp(pal, p.str("circle_ramp"))?[0] as i64;
        let (ix, iy, ir) = (fm::floor(cx + 0.5), fm::floor(cy + 0.5), fm::floor(rad + 0.5));
        cv.circle(ix, iy, ir, Some(c)).map_err(|e| e.0)?;
    }
    Ok(cv)
}

// ------------------------------------------------------------------------------------------------ Fourier series

/// The n-term Fourier partial sum at x of a 2π-periodic wave of amplitude 1 (square, sawtooth or triangle).
pub fn fourier_partial(wave: &str, n: i64, x: f64) -> Result<f64, String> {
    let mut s = 0.0;
    match wave {
        "square" => {
            for k in 1..=n {
                let m = 2 * k - 1;
                s += e(fm::sin(m as f64 * x))? / m as f64;
            }
            Ok(4.0 / PI * s)
        }
        "sawtooth" => {
            for k in 1..=n {
                let sign = if k % 2 != 0 { 1.0 } else { -1.0 };
                s += sign * e(fm::sin(k as f64 * x))? / k as f64;
            }
            Ok(2.0 / PI * s)
        }
        _ => {
            for k in 0..n {
                let m = 2 * k + 1;
                let sign = if k % 2 == 0 { 1.0 } else { -1.0 };
                s += sign * e(fm::sin(m as f64 * x))? / (m * m) as f64;
            }
            Ok(8.0 / (PI * PI) * s)
        }
    }
}

/// The wave itself on (−π, π].
pub fn fourier_target(wave: &str, x: f64) -> f64 {
    match wave {
        "square" => {
            if x == 0.0 || x.abs() == PI {
                0.0
            } else if x > 0.0 {
                1.0
            } else {
                -1.0
            }
        }
        "sawtooth" => x / PI,
        _ => {
            if x.abs() <= PI {
                2.0 / PI * (PI / 2.0 - (x.abs() - PI / 2.0).abs()) * if x >= 0.0 { 1.0 } else { -1.0 }
            } else {
                0.0
            }
        }
    }
}

/// Generator math.fourier: the wave and its partial sums for each order in `orders`, with the axes (Gibbs phenomenon).
pub fn fourier(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let mut orders = Vec::new();
    let mut in_range = true;
    for t in p.str("orders").split(',') {
        match py_int(t)? {
            Some(v) if (1..=2000).contains(&v) => orders.push(v),
            _ => in_range = false,
        }
    }
    if !in_range {
        return Err("orders: comma-separated term counts, each 1..2000".into());
    }
    let mut cv = new_canvas(w, h, pal)?;
    fill(&mut cv, background(pal, p.str("background"))?);
    let axis_ramp = ramp(pal, p.str("axis_ramp"))?;
    let axis = Some(axis_ramp[axis_ramp.len() / 2] as i64); // mid-tone: visible on a dark or light ground
    let (wf, hf) = (w as f64, h as f64);
    let xx = |x: f64| (x + PI) / (2.0 * PI) * (wf - 1.0);
    let yy = |y: f64| (1.4 - y) / 2.8 * (hf - 1.0);
    let err = |e: crate::canvas::CanvasError| e.0;
    cv.line(0.0, yy(0.0), wf - 1.0, yy(0.0), axis).map_err(err)?;
    cv.line(xx(0.0), 0.0, xx(0.0), hf - 1.0, axis).map_err(err)?;
    for y in [-1.0, 1.0] {
        for i in (0..w).step_by(4) {
            cv.set_f(i as f64, yy(y), axis).map_err(err)?;
        }
    }
    // a canvas 1 px wide: x = −π only
    let xs: Vec<f64> = (0..w)
        .map(|i| -PI + 2.0 * PI * i as f64 / (w.max(2) - 1) as f64)
        .collect();
    let wave = p.str("wave");
    let mut prev: Option<(f64, f64)> = None;
    for &x in &xs {
        let pt = (xx(x), yy(fourier_target(wave, x)));
        if let Some(q) = prev {
            if (pt.1 - q.1).abs() < hf / 4.0 {
                cv.line(q.0, q.1, pt.0, pt.1, axis).map_err(err)?;
            }
        }
        prev = Some(pt);
    }
    let r = ramp(pal, p.str("ramp"))?;
    for (k, &n) in orders.iter().enumerate() {
        let c = Some(r[(r.len() - 1).min((k + 1) * (r.len() - 1) / orders.len())] as i64);
        let mut prev: Option<(f64, f64)> = None;
        for &x in &xs {
            let pt = (xx(x), yy(fourier_partial(wave, n, x)?));
            if let Some(q) = prev {
                cv.line(q.0, q.1, pt.0, pt.1, c).map_err(err)?;
            }
            prev = Some(pt);
        }
    }
    Ok(cv)
}
