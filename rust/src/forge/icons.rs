//! Gem icons: the Rust port of `exactfig/forge/icons.py`. A signed distance field gives the silhouette, angular sectors
//! give the facets.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::fmath as fm;
use crate::palette::Palette;
use crate::pxmath::{self as m, py_max, py_min, py_round};
use crate::registry::Params;
use std::sync::Arc;

fn sdf(shape: &str, x: f64, y: f64, r: f64) -> f64 {
    match shape {
        "round" => m::sd_circle(x, y, r),
        "square" => m::sd_box(x, y, r * 0.82, r * 0.82),
        "diamond" => x.abs() + y.abs() - r, // its tips are at r, inside the canvas
        "hex" => {
            let (q0, q1) = (x.abs(), y.abs());
            py_max(q0 * 0.866025 + q1 * 0.5, q1) - r * 0.86
        }
        // drop: a disc and the cone from the tip (0, -r) tangent to it (see icons.py)
        _ => py_min(
            m::sd_circle(x, y - r * 0.25, r * 0.72),
            py_max(x.abs() * 0.817449 - (y + r) * 0.576, y + r * 0.16472),
        ),
    }
}

/// Generator forge.icon.gem: a signed-distance shape cut into angular facets lit from `light_deg`.
pub fn gem(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let r_ = ramp(pal, p.str("ramp"))?;
    let (ink, spark) = (ramp(pal, "ink")?[0] as i64, ramp(pal, "bone")?[0] as i64);
    let (shape, facets, table) = (p.str("shape"), p.int("facets"), p.float("table"));
    let (cx, cy) = ((w as f64 - 1.0) / 2.0, (h as f64 - 1.0) / 2.0);
    let r = w.min(h) as f64 / 2.0 - 1.5;
    let la = fm::radians(p.float("light_deg"));
    let mut cv = new_canvas(w, h, pal)?;
    let n = r_.len() as i64;
    for y in 0..h {
        for x in 0..w {
            let (dx, dy) = (x as f64 - cx, y as f64 - cy);
            if sdf(shape, dx, dy, r) >= 0.0 {
                continue;
            }
            let lit = if sdf(shape, dx / table, dy / table, r) < 0.0 {
                0.62 + 0.25 * (-(dx + dy) / (r * 2.0))
            } else {
                let sector = 2.0 * fm::PI / facets as f64;
                let k = ((fm::atan2(dy, dx) + fm::PI) / sector).floor();
                let mid = -fm::PI + (k + 0.5) * sector;
                0.5 + 0.5 * fm::cos(mid - la).map_err(|e| e.0)?
            };
            let level = 0.max((n - 1).min((lit * n as f64) as i64));
            cv.px[y * w + x] = Some(r_[level as usize] as u8);
        }
    }
    // the sparkle: the inner pixel nearest the light, as a cross on icons of 16 px or more
    let sx = py_round(cx + fm::cos(la).map_err(|e| e.0)? * r * 0.45);
    let sy = py_round(cy + fm::sin(la).map_err(|e| e.0)? * r * 0.45);
    if cv.get(sx, sy).is_some() {
        let cross: &[(i64, i64)] = if w >= 16 {
            &[(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
        } else {
            &[(0, 0)]
        };
        for &(ddx, ddy) in cross {
            if cv.get(sx + ddx, sy + ddy).is_some() {
                cv.set(sx + ddx, sy + ddy, Some(spark)).map_err(|e| e.0)?;
            }
        }
    }
    cv.outline(ink).map_err(|e| e.0)?;
    Ok(cv)
}
