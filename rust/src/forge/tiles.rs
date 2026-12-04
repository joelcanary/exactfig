//! Tiles: the Rust port of `exactfig/forge/tiles.py`: stone (Voronoi), terrain (fBm in world coordinates) and cave
//! (cellular automaton).

use super::{new_canvas, ramp};
use crate::canvas::{distance_to_edge, Canvas, Mask};
use crate::dither::to_ramp_ordered;
use crate::palette::Palette;
use crate::pxmath::{self as m, py_max, py_min};
use crate::registry::Params;
use crate::rng::{seed_int, Rng};
use std::collections::HashMap;
use std::sync::Arc;

/// Generator forge.tile.stone: Voronoi slabs with mortar where F2 − F1 is small, a bevel lit from the top-left, fBm
/// grain and ridged cracks.
pub fn stone(seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let s = seed_int(seed, "stone") as i64;
    let (cells, jitter, mortar) = (p.int("cells"), p.float("jitter"), p.float("mortar"));
    let r = ramp(pal, p.str("ramp"))?;
    let joint = ramp(pal, p.str("joint_ramp"))?[0];
    let cracks = p.float("cracks");
    let mut cv = new_canvas(w, h, pal)?;
    let (mut field, mut body) = (vec![0.0; w * h], vec![false; w * h]);
    for y in 0..h {
        for x in 0..w {
            let u = (x as f64 + 0.5) * cells as f64 / w as f64;
            let v = (y as f64 + 0.5) * cells as f64 / h as f64;
            let wo = m::worley(u, v, s, jitter, Some(cells));
            let i = y * w + x;
            if wo.f2 - wo.f1 < mortar {
                continue;
            }
            body[i] = true;
            let mut t = 0.30 + 0.35 * m::hash2(wo.cell.0, wo.cell.1, s + 3);
            t += -(wo.dx + wo.dy) * 0.55;
            if wo.f2 - wo.f1 < mortar * 2.2 {
                t -= 0.12;
            }
            t += (m::fbm(u * 3.0, v * 3.0, s + 9, 3, 2.0, 0.5, Some(cells * 3)) - 0.5) * 0.35;
            if m::ridged(u * 2.0, v * 2.0, s + 17, 3, Some(cells * 2)) > 1.0 - cracks * 0.12 {
                t -= 0.35;
            }
            field[i] = t;
        }
    }
    let q = to_ramp_ordered(&field, w, h, r, 4);
    for i in 0..w * h {
        cv.px[i] = Some(if body[i] { q[i] } else { joint } as u8);
    }
    Ok(cv)
}

/// Tone i of a ramp, or its last tone when the ramp is shorter (ink and bone have one tone; a palette of the recipe may
/// have short ramps too).
fn at(r: &[usize], i: usize) -> usize {
    r[i.min(r.len() - 1)]
}

/// Generator forge.tile.terrain: height = warped fBm in WORLD coordinates → deep water, water, sand, grass, forest,
/// rock; two tones per band with Bayer 4×4 between them.
pub fn terrain(seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let s = seed_int(seed, "terrain") as i64;
    let (ox, oy, sc) = (
        p.int("world_x") * w as i64,
        p.int("world_y") * h as i64,
        p.float("scale"),
    );
    let (water, sand, forest, rock) = (p.float("water"), p.float("sand"), p.float("forest"), p.float("rock"));
    let (sea, sun, moss, st) = (
        ramp(pal, "sea")?,
        ramp(pal, "sun")?,
        ramp(pal, "moss")?,
        ramp(pal, "stone")?,
    );
    let bands = [
        (water - 0.10, at(sea, 0), at(sea, 1)),
        (water, at(sea, 1), at(sea, 2)),
        (water + sand, at(sun, 3), at(sun, 4)),
        (forest, at(moss, 3), at(moss, 2)),
        (rock, at(moss, 1), at(moss, 0)),
        (1.01, at(st, 2), at(st, 4)),
    ];
    let mut cv = new_canvas(w, h, pal)?;
    for y in 0..h as i64 {
        for x in 0..w as i64 {
            let (wx, wy) = m::warp((ox + x) as f64 / sc, (oy + y) as f64 / sc, s, 0.6, 2.0);
            let e = m::fbm(wx, wy, s, 5, 2.0, 0.5, None);
            let e = py_min(1.0, py_max(0.0, (e - 0.5) * 1.6 + 0.5));
            let mut lo = 0.0;
            for &(top, a, b) in &bands {
                if e < top {
                    let t = (e - lo) / py_max(1e-9, top - lo);
                    let c = if t > 0.5 + 0.5 * (m::bayer(ox + x, oy + y, 4) - 0.5) {
                        b
                    } else {
                        a
                    };
                    cv.px[(y * w as i64 + x) as usize] = Some(c as u8);
                    break;
                }
                lo = top;
            }
        }
    }
    Ok(cv)
}

/// Generator forge.tile.cave: random rock, a few steps of the cave automaton (wrapping, so the tile repeats), walls
/// shaded by depth, floor with fBm and moss next to the walls.
pub fn cave(seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let mut rng = Rng::new(&format!("cave:{seed}"));
    let s = seed_int(seed, "cave") as i64;
    let fill = p.float("fill");
    let mut rock: Vec<bool> = (0..w * h).map(|_| rng.random() < fill).collect();
    let (wi, hi) = (w as i64, h as i64);
    for _ in 0..p.int("steps") {
        let mut out = vec![false; w * h];
        for y in 0..hi {
            for x in 0..wi {
                let mut n = 0;
                for dy in [-1i64, 0, 1] {
                    for dx in [-1i64, 0, 1] {
                        if dx != 0 || dy != 0 {
                            n += rock[(m::py_mod(y + dy, hi) * wi + m::py_mod(x + dx, wi)) as usize] as i64;
                        }
                    }
                }
                let i = (y * wi + x) as usize;
                out[i] = if rock[i] { n >= 4 } else { n >= 5 };
            }
        }
        rock = out;
    }
    let (wall, floor_r, moss) = (
        ramp(pal, p.str("ramp"))?,
        ramp(pal, p.str("floor_ramp"))?,
        ramp(pal, "moss")?,
    );
    let mut floor = Mask::new();
    let mut solid = Mask::new();
    for y in 0..hi {
        for x in 0..wi {
            if rock[(y * wi + x) as usize] {
                solid.insert((x, y));
            } else {
                floor.insert((x, y));
            }
        }
    }
    let depth: HashMap<(i64, i64), i64> = if solid.is_empty() {
        HashMap::new()
    } else {
        distance_to_edge(&solid)
    };
    let moss_level = p.float("moss");
    let mut cv = new_canvas(w, h, pal)?;
    // every pixel is written once, so the order of these two loops does not matter
    for (&(x, y), &d) in &depth {
        let lit = floor.contains(&(x, y + 1)) || floor.contains(&(x - 1, y));
        let c = if lit && d == 1 {
            at(wall, 3)
        } else {
            at(wall, 0.max(2 - d.div_euclid(2)) as usize)
        };
        cv.px[(y * wi + x) as usize] = Some(c as u8);
    }
    for &(x, y) in &floor {
        let t = m::fbm(x as f64 / 6.0, y as f64 / 6.0, s, 3, 2.0, 0.5, None);
        let near = [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .iter()
            .filter(|(dx, dy)| solid.contains(&(x + dx, y + dy)))
            .count();
        let mut c = if t < 0.5 + 0.2 * (m::bayer(x, y, 4) - 0.5) {
            at(floor_r, 1)
        } else {
            at(floor_r, 2)
        };
        if near > 0 && m::fbm(x as f64 / 3.0, y as f64 / 3.0, s + 5, 2, 2.0, 0.5, None) > 1.0 - moss_level {
            c = at(moss, 2);
        }
        cv.px[(y * wi + x) as usize] = Some(c as u8);
    }
    Ok(cv)
}
