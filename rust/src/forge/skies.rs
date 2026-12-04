//! Skies and fractals: the Rust port of `exactfig/forge/skies.py`.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::dither::{to_ramp_diffused, to_ramp_ordered};
use crate::fmath as fm;
use crate::palette::Palette;
use crate::pxmath as m;
use crate::registry::Params;
use crate::rng::Rng;
use std::sync::Arc;

/// Generator forge.sky.gradient: a vertical gradient (gamma-shaped) quantised to the ramps, with Poisson-disc stars.
pub fn sky(seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let mut r: Vec<usize> = Vec::new();
    for name in p.strlist("ramps") {
        r.extend_from_slice(ramp(pal, name)?);
    }
    if p.bool("reverse") {
        r.reverse();
    }
    let g = p.float("gamma");
    let mut field = Vec::with_capacity(w * h);
    for y in 0..h {
        let v = fm::pow((y as f64 + 0.5) / h as f64, g).map_err(|e| e.0)?;
        field.extend(std::iter::repeat_n(v, w));
    }
    let q = if p.str("dither") == "bayer" {
        to_ramp_ordered(&field, w, h, &r, 8)
    } else {
        to_ramp_diffused(&field, w, h, &r, p.str("dither"))
    };
    let mut cv = new_canvas(w, h, pal)?;
    for (i, c) in q.into_iter().enumerate() {
        cv.px[i] = Some(c as u8);
    }
    let gap = p.float("star_gap");
    if gap > 0.0 {
        if gap < 1.0 {
            // the work grows as area / gap²: below one pixel it asks for more stars than pixels
            return Err(format!(
                "param 'star_gap': {} is below 1 px (use 0 for no stars, or at least 1)",
                fm::py_repr(gap)
            ));
        }
        let star = ramp(pal, "bone")?[0] as i64;
        let pts = m::poisson_disc(
            w as f64,
            h as f64 * p.float("star_band"),
            gap,
            &mut Rng::new(&format!("sky:{seed}")),
            30,
        )?;
        for (x, y) in pts {
            cv.set(x as i64, y as i64, Some(star)).map_err(|e| e.0)?;
        }
    }
    Ok(cv)
}

/// Generator forge.fractal.julia: escape-time iterations of z ← z² + c, Bayer-dithered between ramp steps.
pub fn julia(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let (cx, cy) = match p.pair("c") {
        Some(c) => c,
        None => m::JULIA_SEEDS[(p.int("preset") as usize) % m::JULIA_SEEDS.len()],
    };
    let r = ramp(pal, p.str("ramp"))?;
    let ink = ramp(pal, "ink")?[0];
    let it = p.int("max_iter");
    let zoom = p.float("zoom");
    let (mut field, mut inside) = (Vec::with_capacity(w * h), Vec::with_capacity(w * h));
    let asp = w as f64 / h as f64;
    for y in 0..h {
        for x in 0..w {
            let zx = ((x as f64 + 0.5) / w as f64 - 0.5) * 3.2 * asp / zoom;
            let zy = ((y as f64 + 0.5) / h as f64 - 0.5) * 3.2 / zoom;
            let n = m::julia(zx, zy, cx, cy, it);
            inside.push(n >= it);
            field.push(fm::sqrt(n as f64 / it as f64));
        }
    }
    let q = to_ramp_ordered(&field, w, h, r, 8);
    let mut cv = new_canvas(w, h, pal)?;
    for (i, c) in q.into_iter().enumerate() {
        cv.px[i] = Some(if inside[i] { ink } else { c } as u8);
    }
    Ok(cv)
}
