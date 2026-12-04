//! L-system trees: the Rust port of `exactfig/forge/flora.py`. A stochastic grammar, a turtle, Bresenham branches and
//! leaf clusters on a Vogel spiral shaded like spheres lit from the top-left.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::fmath as fm;
use crate::palette::Palette;
use crate::pxmath::{self as m, py_max, py_min, py_round};
use crate::registry::Params;
use crate::rng::seed_int;
use std::collections::BTreeSet;
use std::sync::Arc;

/// The names of the presets, in the order of `PRESETS` in flora.py (the schema lists them in this order).
pub const PRESET_NAMES: [&str; 4] = ["bush", "weeping", "fern", "sapling"];

type Rules = &'static [(char, &'static [&'static str])];

fn preset(name: &str) -> (&'static str, Rules) {
    match name {
        "bush" => ("X", &[('X', &["F[+X][-X]FX", "F[-X]FX", "F[+X]FX"]), ('F', &["FF"])]),
        "weeping" => ("X", &[('X', &["F[++X]F[-X]+X", "F[+X]F[--X]-X"]), ('F', &["FF"])]),
        "fern" => ("X", &[('X', &["F+[[X]-X]-F[-FX]+X"]), ('F', &["FF"])]),
        _ => ("F", &[('F', &["F[+F]F[-F]F", "F[+F]F", "F[-F]F"])]),
    }
}

/// Apply the productions `iterations` times; where a symbol has several, the choice is hash2(iteration, position,
/// seed). Stops growing past 200 000 symbols.
pub fn rewrite(axiom: &str, rules: Rules, iterations: i64, seed: i64) -> Result<String, String> {
    let mut s: Vec<char> = axiom.chars().collect();
    for it in 0..iterations {
        let mut out = Vec::with_capacity(s.len() * 4);
        for (i, &ch) in s.iter().enumerate() {
            match rules.iter().find(|(k, _)| *k == ch) {
                Some((_, opts)) => {
                    let pick = (m::hash2(it, i as i64, seed) * opts.len() as f64) as usize;
                    out.extend(opts[pick].chars());
                }
                None => out.push(ch),
            }
        }
        s = out;
        if s.len() > 200_000 {
            return Err("L-system string too long: lower `iterations`".into());
        }
    }
    Ok(s.into_iter().collect())
}

type Seg = (f64, f64, f64, f64, i64);
type Walk = (Vec<Seg>, Vec<(f64, f64)>);

fn walk(s: &str, angle: f64, sway: f64, seed: i64) -> Result<Walk, String> {
    let (mut x, mut y, mut a) = (0.0f64, 0.0f64, -90.0f64);
    let mut depth = 0i64;
    let (mut stack, mut segs, mut tips) = (Vec::new(), Vec::new(), Vec::new());
    for (i, ch) in s.chars().enumerate() {
        match ch {
            'F' => {
                let jitter = (m::hash2(i as i64, 7, seed) - 0.5) * sway;
                let r = fm::radians(a + jitter);
                let (nx, ny) = (x + fm::cos(r).map_err(|e| e.0)?, y + fm::sin(r).map_err(|e| e.0)?);
                segs.push((x, y, nx, ny, depth));
                (x, y) = (nx, ny);
            }
            '+' => a += angle,
            '-' => a -= angle,
            '[' => {
                stack.push((x, y, a, depth));
                depth += 1;
            }
            ']' => {
                tips.push((x, y));
                (x, y, a, depth) = stack.pop().ok_or("unbalanced ] in the L-system string")?;
            }
            _ => {}
        }
    }
    tips.push((x, y));
    Ok((segs, tips))
}

fn py_max_of(v: &[f64]) -> f64 {
    v[1..].iter().fold(v[0], |acc, &x| if x > acc { x } else { acc })
}

fn py_min_of(v: &[f64]) -> f64 {
    v[1..].iter().fold(v[0], |acc, &x| if x < acc { x } else { acc })
}

/// Generator forge.flora.tree: interpret the rewritten string with a turtle, then add leaves.
pub fn tree(seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let sd = seed_int(seed, "tree") as i64;
    let (axiom, rules) = preset(p.str("preset"));
    let s = rewrite(axiom, rules, p.int("iterations"), sd)?;
    let (segs, tips) = walk(&s, p.float("angle"), p.float("sway"), sd)?;
    let mut xs: Vec<f64> = segs.iter().flat_map(|g| [g.0, g.2]).collect();
    let mut ys: Vec<f64> = segs.iter().flat_map(|g| [g.1, g.3]).collect();
    if xs.is_empty() {
        xs.push(0.0);
        ys.push(0.0);
    }
    let leaf_r = p.float("leaf_size");
    let pad = leaf_r + 2.0;
    let (wf, hf) = (w as f64, h as f64);
    let (x_hi, x_lo, y_hi, y_lo) = (py_max_of(&xs), py_min_of(&xs), py_max_of(&ys), py_min_of(&ys));
    // never below 0: on a canvas narrower than the crown's padding k was negative and, with a straight trunk, about
    // -1e9 (lines of billions of points)
    let k = py_max(
        0.0,
        py_min(
            (wf - 2.0 * pad) / py_max(1e-9, x_hi - x_lo),
            (hf - pad - 1.0) / py_max(1e-9, y_hi - y_lo),
        ),
    );
    let (bx, by) = ((wf - 1.0) / 2.0 - k * (x_hi + x_lo) / 2.0, hf - 1.0 - k * y_hi);
    let tr = |px: f64, py: f64| (py_round(bx + k * px), py_round(by + k * py));
    let (wood, leaf) = (ramp(pal, p.str("wood_ramp"))?, ramp(pal, p.str("leaf_ramp"))?);
    let ink = ramp(pal, "ink")?[0] as i64;
    let mut cv = new_canvas(w, h, pal)?;
    let maxd = match segs.iter().map(|g| g.4).max() {
        None | Some(0) => 1,
        Some(d) => d,
    };
    for &(x0, y0, x1, y1, d) in &segs {
        let (a, b) = (tr(x0, y0), tr(x1, y1));
        let thick = (d as f64) <= maxd as f64 * 0.4;
        let tone = wood[(wood.len() - 1).min(1 + ((d as f64) > maxd as f64 * 0.5) as usize)] as i64;
        // the Mask is a BTreeSet, so this is the sorted order of flora.py
        let pts = cv
            .line(a.0 as f64, a.1 as f64, b.0 as f64, b.1 as f64, None)
            .map_err(|e| e.0)?;
        for (x, y) in pts {
            cv.set(x, y, Some(tone)).map_err(|e| e.0)?;
            if thick {
                cv.set(x + 1, y, Some(wood[0] as i64)).map_err(|e| e.0)?;
            }
        }
    }
    // crowns: Vogel clusters at the tips, shaded like spheres (light from the top-left); leaf_size 0 means no leaves
    if leaf_r > 0.0 {
        let n_leaf = 3.max((leaf_r * leaf_r * 1.6) as i64);
        let spots = m::vogel(n_leaf, leaf_r / fm::sqrt(n_leaf as f64));
        let mut seen: BTreeSet<(i64, i64)> = BTreeSet::new();
        let n = leaf.len() as i64;
        for (i, &(tx, ty)) in tips.iter().enumerate() {
            let (cxp, cyp) = tr(tx, ty);
            if seen.contains(&(cxp, cyp)) || m::hash2(i as i64, 3, sd) > p.float("foliage") {
                continue;
            }
            seen.insert((cxp, cyp));
            for &(vx, vy) in &spots {
                let (x, y) = (py_round(cxp as f64 + vx), py_round(cyp as f64 + vy));
                let (nx, ny) = (vx / leaf_r, vy / leaf_r);
                let lit = 0.55 - 0.45 * (nx + ny) / 1.4;
                let level = 0.max((n - 1).min((lit * n as f64) as i64));
                cv.set(x, y, Some(leaf[level as usize] as i64)).map_err(|e| e.0)?;
            }
        }
    }
    cv.outline(ink).map_err(|e| e.0)?;
    Ok(cv)
}
