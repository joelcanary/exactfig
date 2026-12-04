//! The identity of the sandpile group, checked before it is drawn: the Rust port of `exactfig/forge/sandpile.py`.
//!
//! On an n × n grid whose border leaks grains to a sink, a cell with 4 or more grains topples, giving one to each
//! neighbour. The identity of the group of recurrent configurations is e = stab(2·m − stab(2·m)) with m = 3 everywhere
//! (Creutz). Before drawing: every cell of e holds 0..3 grains, stab(e + e) = e, and, if `order` is stated, it equals
//! the determinant of the reduced Laplacian (matrix-tree theorem), computed exactly by Bareiss's fraction-free
//! elimination for n up to 14.

use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::json::{py_int_big, py_str_repr};
use crate::palette::Palette;
use crate::registry::Params;
use std::sync::Arc;

pub const MAX_N: i64 = 160;
pub const MAX_N_ORDER: usize = 14;

fn neighbours(i: usize, n: usize) -> [(usize, bool); 4] {
    let (y, x) = (i / n, i % n);
    [
        (i.wrapping_sub(1), x > 0),
        (i + 1, x < n - 1),
        (i.wrapping_sub(n), y > 0),
        (i + n, y < n - 1),
    ]
}

/// Topple until every cell holds at most 3 grains; grains leaving the border are lost (the sink). By the abelian
/// property the result does not depend on the order of the topplings.
pub fn stabilise(cells: &[i64], n: usize) -> Vec<i64> {
    let mut c = cells.to_vec();
    let mut todo: Vec<usize> = (0..c.len()).filter(|&i| c[i] >= 4).collect();
    while !todo.is_empty() {
        let mut nxt = Vec::new();
        for &i in &todo {
            let v = c[i];
            if v < 4 {
                continue;
            }
            let q = v >> 2;
            c[i] = v & 3;
            for (j, ok) in neighbours(i, n) {
                if ok {
                    c[j] += q;
                    if c[j] >= 4 {
                        nxt.push(j);
                    }
                }
            }
        }
        todo = nxt;
    }
    c
}

pub fn identity(n: usize) -> Vec<i64> {
    let s = stabilise(&vec![6; n * n], n);
    stabilise(&s.iter().map(|v| 6 - v).collect::<Vec<_>>(), n)
}

/// det of the reduced Laplacian of the n × n grid with sink, exactly (Bareiss): the number of spanning trees.
pub fn group_order(n: usize) -> BigInt {
    let big = BigInt::from_i64;
    let nn = n * n;
    let mut a: Vec<Vec<BigInt>> = vec![vec![BigInt::zero(); nn]; nn];
    for (i, row) in a.iter_mut().enumerate() {
        row[i] = big(4);
        for (j, ok) in neighbours(i, n) {
            if ok {
                row[j] = big(-1);
            }
        }
    }
    let mut prev = big(1);
    for k in 0..nn.saturating_sub(1) {
        let piv = a[k][k].clone(); // the reduced Laplacian is positive definite: pivots are > 0
        let rk = a[k].clone();
        for row in a.iter_mut().skip(k + 1) {
            let f = row[k].clone();
            for j in k + 1..nn {
                row[j] = row[j].mul(&piv).sub(&f.mul(&rk[j])).div_floor(&prev);
            }
            row[k] = BigInt::zero();
        }
        prev = piv;
    }
    a[nn - 1][nn - 1].clone()
}

fn check(e: &[i64], n: usize, p: &Params) -> Result<(), String> {
    if e.iter().any(|&v| !(0..=3).contains(&v)) {
        return Err("the identity is not stable".into()); // cannot happen: stabilise guarantees it
    }
    let twice = stabilise(&e.iter().map(|v| 2 * v).collect::<Vec<_>>(), n);
    if let Some(k) = (0..e.len()).find(|&i| twice[i] != e[i]) {
        return Err(format!("stab(e + e) differs from e at cell ({}, {})", k / n, k % n));
    }
    let order = p.str("order");
    if !order.is_empty() {
        if n > MAX_N_ORDER {
            return Err(format!(
                "order is checked for n up to {MAX_N_ORDER} (the determinant grows as n⁶); n = {n}"
            ));
        }
        let stated = py_int_big(order).map_err(|_| format!("order {} must be an integer", py_str_repr(order)))?;
        let got = group_order(n);
        if got != stated {
            return Err(format!(
                "the sandpile group of the {n}x{n} grid has order {got}, the recipe states {stated}"
            ));
        }
    }
    Ok(())
}

/// Generator math.sandpile: the identity of the n × n sandpile group, checked, one square per cell.
pub fn sandpile(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let n = p.int("n") as usize;
    let e = identity(n);
    check(&e, n, p)?;
    let r = ramp(pal, p.str("ramp"))?;
    let tone: Vec<i64> = (0..4).map(|k| r[(k * (r.len() - 1)) / 3] as i64).collect();
    let cell = (w / n).min(h / n);
    if cell < 1 {
        return Err(format!("math.sandpile: an {n}x{n} grid needs at least {n}x{n} pixels"));
    }
    let mut cv = new_canvas(w, h, pal)?;
    let (ox, oy) = ((w - n * cell) / 2, (h - n * cell) / 2);
    let bg = p.str("background");
    if !bg.is_empty() {
        let c = ramp(pal, bg)?[0] as i64;
        cv.rect(0.0, 0.0, w as f64 - 1.0, h as f64 - 1.0, Some(c))
            .map_err(|e| e.0)?;
    }
    for (i, &v) in e.iter().enumerate() {
        let (y, x) = (i / n, i % n);
        let (x0, y0) = ((ox + x * cell) as f64, (oy + y * cell) as f64);
        cv.rect(
            x0,
            y0,
            x0 + cell as f64 - 1.0,
            y0 + cell as f64 - 1.0,
            Some(tone[v as usize]),
        )
        .map_err(|e| e.0)?;
    }
    Ok(cv)
}
