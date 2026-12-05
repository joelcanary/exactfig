//! data.triangle: right triangles with rational sides (congruent numbers), checked exactly before they are drawn
//! (`forge/triangle.py`): a, b, c > 0, a² + b² = c² and a·b/2 = n in exact fractions, n squarefree and not repeated.
//! Each triangle is drawn in its own tile, legs on the axes and the right angle at the bottom left, scaled by an exact
//! fraction so that its shape is true.

use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::dataio::Data;
use crate::fmath as fm;
use crate::palette::Palette;
use crate::rational::Rational;
use crate::registry::Params;
use std::collections::BTreeMap;
use std::sync::Arc;

/// n of at most 18 digits: trial division up to its cube root, at most 10^6 steps (`triangle.MAX_SQUAREFREE`).
pub const MAX_SQUAREFREE: u64 = 1_000_000_000_000_000_000;
/// Trial divisions in all, for the whole file (`triangle.MAX_SQUAREFREE_WORK`).
pub const MAX_SQUAREFREE_WORK: u64 = 10_000_000;

fn isqrt(m: u64) -> u64 {
    let mut r = (m as f64).sqrt() as u64;
    while r * r > m {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= m {
        r += 1;
    }
    r
}

/// `triangle.squarefree`: (no square d² > 1 divides n ≥ 1, the trial divisions made). Every prime up to the cube root
/// of n is divided out once; what is left has at most two prime factors, so it has a square factor only if it is a
/// square.
pub fn squarefree(n: u64) -> (bool, u64) {
    if n < 1 {
        return (false, 0);
    }
    let (mut m, mut d, mut steps) = (n, 2u64, 0u64);
    while d * d * d <= n {
        steps += 1;
        if m % d == 0 {
            m /= d;
            if m % d == 0 {
                return (false, steps);
            }
        }
        d += 1;
    }
    let r = isqrt(m);
    (!(m > 1 && r * r == m), steps)
}

/// `triangle.check_squarefree` with a budget of `max_work` trial divisions shared through `spent`.
pub fn check_squarefree_within(n: &BigInt, at: &str, spent: &mut u64, max_work: u64) -> Result<(), String> {
    if *n >= BigInt::from_i64(MAX_SQUAREFREE as i64) {
        return Err(format!(
            "{at}: more than 18 digits, too many to check that n is squarefree (set squarefree: false)"
        ));
    }
    let (ok, steps) = match n.to_string().parse::<u64>() {
        Ok(v) => squarefree(v),
        Err(_) => (false, 0), // n < 0
    };
    *spent += steps;
    if *spent > max_work {
        return Err(format!(
            "{at}: checking that every n is squarefree takes more than {max_work} trial divisions (set squarefree: false)"
        ));
    }
    if !ok {
        return Err(format!(
            "{at}: {n} is not squarefree (state the squarefree part, or set squarefree: false)"
        ));
    }
    Ok(())
}

/// `triangle.check_squarefree`: n squarefree, within MAX_SQUAREFREE and the work left for the file.
pub fn check_squarefree(n: &BigInt, at: &str, spent: &mut u64) -> Result<(), String> {
    check_squarefree_within(n, at, spent, MAX_SQUAREFREE_WORK)
}

/// `triangle.check`: every triangle, in exact fractions, before anything is drawn. The areas as integers.
fn check(tris: &[[Rational; 4]], p: &Params) -> Result<Vec<BigInt>, String> {
    if p.int("count") != 0 && tris.len() as i64 != p.int("count") {
        return Err(format!(
            "{} triangles in the file, the recipe states {}",
            tris.len(),
            p.int("count")
        ));
    }
    let (one, two) = (Rational::from_i64(1), Rational::from_i64(2));
    let mut seen: BTreeMap<BigInt, usize> = BTreeMap::new();
    let mut spent = 0u64;
    let mut areas = Vec::with_capacity(tris.len());
    for (k, [n, a, b, c]) in tris.iter().enumerate() {
        let k = k + 1;
        let at = || format!("triangle {k} (n = {n})"); // the reduced text of n: written only into a refusal
        if !n.is_integer() || *n < one {
            return Err(format!("{}: the area n must be a positive integer", at()));
        }
        if a.signum() <= 0 || b.signum() <= 0 || c.signum() <= 0 {
            return Err(format!("{}: sides must be positive", at()));
        }
        let (aa, bb, cc) = (a.mul(a), b.mul(b), c.mul(c));
        if aa.add(&bb) != cc {
            return Err(format!(
                "{}: a² + b² − c² = {}, not 0: not a right triangle",
                at(),
                aa.add(&bb).sub(&cc)
            ));
        }
        let ab = a.mul(b);
        if ab != two.mul(n) {
            return Err(format!("{}: a·b/2 = {}, not {n}", at(), ab.div(&two)));
        }
        let ni = n.floor();
        if p.bool("squarefree") {
            check_squarefree(&ni, &at(), &mut spent)?;
        }
        if p.bool("distinct") {
            if let Some(first) = seen.get(&ni) {
                return Err(format!("{}: n = {n} already appears as triangle {first}", at()));
            }
            seen.insert(ni.clone(), k);
        }
        areas.push(ni);
    }
    Ok(areas)
}

fn small(v: &BigInt) -> i64 {
    v.to_string().parse().expect("at most a tile")
}

/// Generator data.triangle: check, then one triangle per tile, legs on the axes, right angle at the bottom left, filled
/// by the order of n along the light part of the ramp, the edges in `edge_ramp`.
pub fn triangles(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Triangles(tris) = data else {
        return Err("data.triangle needs triangles".into());
    };
    let areas = check(tris, p)?;
    let (wi, hi) = (w as i64, h as i64);
    let k = tris.len() as i64;
    let cols = match p.int("columns") {
        0 => {
            let c = fm::floor(fm::sqrt((k * wi) as f64 / hi as f64) + 0.5) as i64;
            c.min(k).max(1)
        }
        c => c,
    };
    let rows = (k + cols - 1) / cols;
    let tile = (wi / cols).min(hi / rows);
    let pad = (tile / 10).max(1);
    if tile - 2 * pad < 4 {
        return Err(format!(
            "data.triangle: {k} triangles do not fit in {w}x{h}; give a larger size"
        ));
    }
    let fills = ramp(pal, p.str("ramp"))?;
    let edge = ramp(pal, p.str("edge_ramp"))?[0] as i64;
    let mut cv = new_canvas(w, h, pal)?;
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        cv.rect(0.0, 0.0, (wi - 1) as f64, (hi - 1) as f64, Some(bg))
            .map_err(|e| e.0)?;
    }
    // colour by the order of n, not by its size
    let order: BTreeMap<&BigInt, i64> = {
        let mut ns: Vec<&BigInt> = areas.iter().collect();
        ns.sort();
        ns.dedup();
        ns.into_iter().enumerate().map(|(r, n)| (n, r as i64)).collect()
    };
    let top = (order.len() as i64 - 1).max(1);
    let (ox, oy) = ((wi - cols * tile) / 2, (hi - rows * tile) / 2);
    let side = tile - 2 * pad - 1;
    for (i, ([_, a, b, _], n)) in tris.iter().zip(&areas).enumerate() {
        let i = i as i64;
        // the exact scale side / max(a, b): the longer leg fills the tile, floors of exact rationals
        let longer = if a >= b { a } else { b };
        let s = Rational::from_i64(side).div(longer);
        let (aw, bh) = (small(&a.mul(&s).floor()), small(&b.mul(&s).floor()));
        let x0 = ox + (i % cols) * tile + pad;
        let y0 = oy + (i / cols) * tile + pad + side; // bottom-left corner (the right angle)
        let t = 0.4 + 0.6 * order[n] as f64 / top as f64;
        let fill = fills[fm::floor(t * (fills.len() - 1) as f64 + 0.5) as usize] as i64;
        for yy in 0..=bh {
            let xmax = if bh != 0 { aw * (bh - yy) / bh } else { aw }; // x ≤ a·(1 − y/b)
            for xx in 0..=xmax {
                cv.set(x0 + xx, y0 - yy, Some(fill)).map_err(|e| e.0)?;
            }
        }
        let line = |cv: &mut Canvas, x0: i64, y0: i64, x1: i64, y1: i64| {
            cv.line(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(edge))
                .map(|_| ())
                .map_err(|e| e.0)
        };
        line(&mut cv, x0, y0, x0 + aw, y0)?;
        line(&mut cv, x0, y0, x0, y0 - bh)?;
        line(&mut cv, x0 + aw, y0, x0, y0 - bh)?;
    }
    Ok(cv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squarefree_as_python() {
        // tests/test_tricol_inputs.py: the same answers and the same budget message
        assert!(!squarefree(999_983 * 999_983).0 && squarefree(999_983 * 1_000_003).0);
        let mut spent = 0;
        for n in [7919, 7907] {
            check_squarefree_within(&BigInt::from_i64(n), "w", &mut spent, 50).unwrap();
        }
        assert_eq!(
            check_squarefree_within(&BigInt::from_i64(7901), "triangle 1 (n = N)", &mut spent, 50).unwrap_err(),
            "triangle 1 (n = N): checking that every n is squarefree takes more than 50 trial divisions (set \
             squarefree: false)"
        );
        for n in 1..30_000u64 {
            let old = (2..).take_while(|d| d * d <= n).all(|d| n % (d * d) != 0);
            assert_eq!(squarefree(n).0, old, "{n}");
        }
    }
}
