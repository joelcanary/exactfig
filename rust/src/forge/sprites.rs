//! Critters: the Rust port of `exactfig/forge/sprites.py`. A sheet of small symmetric creatures, each from its own
//! forked seed, kept only if it differs enough from the ones before (signature distance).

use super::{new_canvas, ramp};
use crate::canvas::{distance, signature, Canvas, Mask, Signature};
use crate::palette::Palette;
use crate::pxmath::{self as m, py_round};
use crate::registry::Params;
use crate::rng::Rng;
use std::sync::Arc;

fn one(rng: &mut Rng, pal: &Arc<Palette>, n: usize, ramps: &[&str], ink: i64, eye: i64) -> Result<Canvas, String> {
    let core = n - 2;
    let half = core.div_ceil(2);
    let mut grid = vec![false; core * core];
    for y in 0..core {
        for x in 0..half {
            let spine = x as f64 / 1.max(half as i64 - 1) as f64;
            let mid = 1.0 - (y as f64 / 1.max(core as i64 - 1) as f64 - 0.5).abs() * 2.0;
            grid[y * core + x] = rng.random() < 0.05 + 0.60 * spine + 0.35 * mid;
        }
    }
    for y in 0..core {
        for x in 0..half {
            grid[y * core + (core - 1 - x)] = grid[y * core + x];
        }
    }
    for _ in 0..2 {
        grid = m::cave_step(&grid, core, core, 5, 3, false);
    }
    let mut cv = new_canvas(n, n, pal)?;
    let mut mask: Mask = Mask::new();
    for y in 0..core {
        for x in 0..core {
            if grid[y * core + x] {
                mask.insert((x as i64 + 1, y as i64 + 1));
            }
        }
    }
    if mask.len() < core {
        let nf = n as f64;
        let drop = cv
            .ellipse(nf / 2.0 - 0.5, nf / 2.0, nf / 4.0, nf / 3.0, None)
            .map_err(|e| e.0)?;
        mask.extend(drop);
    }
    let name = *rng.pick(ramps);
    let r: Vec<i64> = ramp(pal, name)?.iter().map(|&k| k as i64).collect();
    cv.shade_by_light(&mask, &r, (-1.0, -1.0), true).map_err(|e| e.0)?;
    // eyes: on the highest row where the pair fits with body around it (above and to the sides), in ink with a glint
    let cx = (n as f64 - 1.0) / 2.0;
    let gap = rng.randint(0, 0.max(n as i64 / 8));
    for y in 2..n as i64 - 3 {
        let xl = (cx - 1.0 - gap as f64) as i64;
        let xr = py_round(2.0 * cx - xl as f64);
        let fits = [xl, xr].iter().all(|&x| {
            [(x, y), (x, y - 1), (x - 1, y), (x + 1, y), (x, y + 1)]
                .iter()
                .all(|q| mask.contains(q))
        });
        if fits {
            for x in [xl, xr] {
                cv.set(x, y, Some(ink)).map_err(|e| e.0)?;
                if n >= 16 {
                    cv.set(x, y - 1, Some(eye)).map_err(|e| e.0)?;
                }
            }
            break;
        }
    }
    cv.outline(ink).map_err(|e| e.0)?;
    Ok(cv)
}

/// Generator forge.sprite.critters.
pub fn critters(seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let (n, cols, count) = (p.int("cell") as usize, p.int("cols") as usize, p.int("count") as usize);
    let rows = count.div_ceil(cols);
    if w != n * cols || h != n * rows {
        return Err(format!(
            "size must be [{}, {}] for {count} critters of {n}px in {cols} columns",
            n * cols,
            n * rows
        ));
    }
    let ramps = p.strlist("ramps");
    let (ink, eye) = (ramp(pal, "ink")?[0] as i64, ramp(pal, "bone")?[0] as i64);
    let variety = p.float("variety");
    let mut sheet = new_canvas(w, h, pal)?;
    let mut seen: Vec<Signature> = Vec::new();
    for k in 0..count {
        let base = Rng::new(&format!("critter:{seed}:{k}"));
        let mut cv = None;
        let mut sig = None;
        for attempt in 0..24 {
            let c = one(&mut base.fork(&attempt.to_string()), pal, n, &ramps, ink, eye)?;
            let s = signature(&c, 8);
            let ok = seen.iter().all(|t| distance(&s, t) >= variety);
            cv = Some(c);
            sig = Some(s);
            if ok {
                break;
            }
        }
        seen.push(sig.unwrap());
        sheet
            .paste(&cv.unwrap(), ((k % cols) * n) as i64, ((k / cols) * n) as i64)
            .map_err(|e| e.0)?;
    }
    Ok(sheet)
}
