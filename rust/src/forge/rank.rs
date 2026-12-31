//! data.rank: lower bounds for the rank of the congruent-number curves y² = x³ − n²x, checked in exact fractions before
//! they are drawn (`forge/rank.py`). k rational points prove rank ≥ k when every non-empty sum of them plus every
//! torsion point has a coordinate x, x − n or x + n that is not a square, with a witness: its sign, or an odd prime p
//! modulo which it is not a square. With `exact`, the 2-descent of `descent` must give the same number as an upper bound.
//! Each curve is drawn as a table of those witnesses, one row per combination.

use super::annotate::{text, text_width};
use super::descent::selmer_bound;
use super::triangle::check_squarefree;
use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::dataio::{Curve, Data};
use crate::palette::Palette;
use crate::rational::Rational;
use crate::registry::Params;
use std::collections::BTreeMap;
use std::sync::Arc;

const NAMES: [&str; 3] = ["X", "X-N", "X+N"];
const TORSION_NAMES: [&str; 4] = ["+O", "+(0,0)", "+(N,0)", "+(-N,0)"];

/// A point of the curve, None the point at infinity O; coordinates in lowest terms, as `Fraction` keeps them.
type Point = Option<(Rational, Rational)>;

/// Why a number is not a square: its sign, or an odd prime.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Witness {
    Sign,
    Prime(u32),
}

/// A cell of a table: the coordinate (0 = x, 1 = x − n, 2 = x + n) and its witness.
type Cell = (usize, Witness);
type Row = (String, Vec<Cell>);

fn q(v: i64) -> Rational {
    Rational::from_i64(v)
}

fn on_curve(x: &Rational, y: &Rational, n: &Rational) -> bool {
    y.mul(y) == x.mul(x).mul(x).sub(&n.mul(n).mul(x))
}

/// `rank.add`: P + Q on y² = x³ − n²x, every result reduced as `Fraction` reduces it.
fn add(p: &Point, o: &Point, n: &Rational) -> Point {
    let (Some((x1, y1)), Some((x2, y2))) = (p, o) else {
        return if p.is_none() { o.clone() } else { p.clone() };
    };
    let m = if x1 == x2 {
        if y1.add(y2).signum() == 0 {
            return None;
        }
        q(3).mul(x1).mul(x1).sub(&n.mul(n)).div(&q(2).mul(y1))
    } else {
        y2.sub(y1).div(&x2.sub(x1))
    }
    .normalized();
    let x3 = m.mul(&m).sub(x1).sub(x2).normalized();
    let y3 = m.mul(&x1.sub(&x3)).sub(y1).normalized();
    Some((x3, y3))
}

/// `rank.odd_primes`: the odd primes up to `limit` (a sieve).
fn odd_primes(limit: usize) -> Vec<u32> {
    let mut sieve = vec![true; limit + 1];
    sieve[0] = false;
    sieve[1] = false;
    let mut i = 2;
    while i * i <= limit {
        if sieve[i] {
            (i * i..=limit).step_by(i).for_each(|j| sieve[j] = false);
        }
        i += 1;
    }
    (3..=limit).filter(|&p| sieve[p]).map(|p| p as u32).collect()
}

fn pow_mod(mut a: u64, mut e: u64, p: u64) -> u64 {
    let mut r = 1u64;
    a %= p;
    while e > 0 {
        if e & 1 == 1 {
            r = r * a % p;
        }
        a = a * a % p;
        e >>= 1;
    }
    r
}

/// `rank.witness`: Some(Ok(w)) when the reduced fraction v is not a square, with its witness (its sign, or the first
/// odd prime p with u·v a non-residue mod p); Some(Err(())) when it is a square; None when no witness is found. The
/// primes are tried before the square root is taken: a square is a residue mod every p, so the answer is Python's.
fn witness(v: &Rational, primes: &[u32]) -> Option<Result<Witness, ()>> {
    if v.signum() < 0 {
        return Some(Ok(Witness::Sign));
    }
    let m = v.num().mul(v.den());
    for &p in primes {
        let a = m.rem_u32(p) as u64;
        if a != 0 && pow_mod(a, (p as u64 - 1) / 2, p as u64) == p as u64 - 1 {
            return Some(Ok(Witness::Prime(p)));
        }
    }
    let r = m.isqrt();
    if r.mul(&r) == m {
        Some(Err(()))
    } else {
        None
    }
}

/// `rank.combinations`: the non-empty choices of k points, by number of points then in order: P1, P2, P1+P2, …
fn combinations(k: usize) -> Vec<Vec<bool>> {
    let mut out: Vec<Vec<bool>> = (1..1usize << k)
        .map(|m| (0..k).map(|i| (m >> i) & 1 == 1).collect())
        .collect();
    out.sort_by_key(|e| {
        (
            e.iter().filter(|&&b| b).count(),
            e.iter().map(|&b| !b).collect::<Vec<bool>>(),
        )
    });
    out
}

fn label(eps: &[bool]) -> String {
    let parts: Vec<String> = eps
        .iter()
        .enumerate()
        .filter(|(_, &b)| b)
        .map(|(i, _)| format!("P{}", i + 1))
        .collect();
    parts.join("+")
}

/// `rank.check`: every curve (see the module); per curve, n, its number of points and the table of witnesses.
fn check(curves: &[Curve], p: &Params) -> Result<Vec<(BigInt, usize, Vec<Row>)>, String> {
    if p.int("curves") != 0 && curves.len() as i64 != p.int("curves") {
        return Err(format!(
            "{} curves in the file, the recipe states {}",
            curves.len(),
            p.int("curves")
        ));
    }
    let max_prime = p.int("max_prime");
    let primes = odd_primes(max_prime as usize);
    let mut seen: BTreeMap<BigInt, usize> = BTreeMap::new();
    let mut spent = 0u64;
    let mut tables = Vec::new();
    for (c, (n, pts)) in curves.iter().enumerate() {
        let c = c + 1;
        let at = format!("curve {c} (n = {n})");
        if !n.is_integer() || *n < q(1) {
            return Err(format!("{at}: n must be a positive integer"));
        }
        let ni = n.floor();
        let n = Rational::int(ni.clone());
        if p.bool("squarefree") {
            check_squarefree(&ni, &at, &mut spent)?;
        }
        if let Some(first) = seen.get(&ni) {
            return Err(format!("{at}: n = {ni} already appears as curve {first}"));
        }
        seen.insert(ni.clone(), c);
        if p.int("rank") != 0 && pts.len() as i64 != p.int("rank") {
            return Err(format!(
                "{at}: {} points, the recipe states rank ≥ {} (one point per unit)",
                pts.len(),
                p.int("rank")
            ));
        }
        for (i, (x, y)) in pts.iter().enumerate() {
            if !on_curve(x, y, &n) {
                let rest = y.mul(y).sub(&x.mul(x).mul(x).sub(&n.mul(&n).mul(x)));
                return Err(format!(
                    "{at}: P{} is not on y² = x³ − n²x: y² − (x³ − n²x) = {rest}",
                    i + 1
                ));
            }
            if y.signum() == 0 {
                return Err(format!(
                    "{at}: P{} has y = 0, a torsion point: it proves nothing about the rank",
                    i + 1
                ));
            }
        }
        let pts: Vec<Point> = pts
            .iter()
            .map(|(x, y)| Some((x.normalized(), y.normalized())))
            .collect();
        let z = q(0);
        let torsion: [Point; 4] = [
            None,
            Some((z.clone(), z.clone())),
            Some((n.clone(), z.clone())),
            Some((n.mul(&q(-1)), z)),
        ];
        let mut rows = Vec::new();
        for eps in combinations(pts.len()) {
            let mut base: Point = None;
            for (&b, pt) in eps.iter().zip(&pts) {
                if b {
                    base = add(&base, pt, &n);
                }
            }
            let mut cells = Vec::new();
            for (t, tname) in torsion.iter().zip(TORSION_NAMES) {
                let r = add(&base, t, &n);
                let here = format!("{at}: {}{}", label(&eps), tname.replace('N', &ni.to_string()));
                let Some((rx, _)) = r.filter(|(_, ry)| ry.signum() != 0) else {
                    return Err(format!("{here} is a torsion point: the points are not independent"));
                };
                let mut found = None;
                let mut squares = 0;
                for (k, e) in [q(0), n.clone(), n.mul(&q(-1))].iter().enumerate() {
                    match witness(&rx.sub(e).normalized(), &primes) {
                        Some(Err(())) => squares += 1,
                        Some(Ok(w)) => {
                            found = Some((k, w));
                            break;
                        }
                        None => {}
                    }
                }
                let Some(cell) = found else {
                    if squares == 3 {
                        return Err(format!(
                            "{here} has x, x − n and x + n all squares (x = {rx}): it may be twice a point, and the \
                             points do not prove rank ≥ {}",
                            pts.len()
                        ));
                    }
                    return Err(format!(
                        "{here}: no witness up to max_prime = {max_prime} that x, x − n or x + n is not a square \
                         (x = {rx}); give a larger max_prime"
                    ));
                };
                cells.push(cell);
            }
            rows.push((label(&eps), cells));
        }
        if p.bool("exact") {
            let bound = selmer_bound(&ni).map_err(|e| format!("{at}: {e}"))?;
            if bound != pts.len() {
                return Err(format!(
                    "{at}: the points prove rank ≥ {} and the 2-descent rank ≤ {bound}: they do not settle the exact rank",
                    pts.len()
                ));
            }
        }
        tables.push((ni, pts.len(), rows));
    }
    Ok(tables)
}

fn cell_text((name, w): &Cell) -> String {
    match w {
        Witness::Sign => format!("{}<0", NAMES[*name]),
        Witness::Prime(p) => format!("{}:{p}", NAMES[*name]),
    }
}

/// `rank.layout` for one table: its title, column widths, label width, width and height.
struct Block {
    title: String,
    colw: [i64; 4],
    labw: i64,
    width: i64,
    height: i64,
}

/// Generator data.rank: check, then one table per curve, stacked, and the legend underneath.
pub fn rank(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Curves(curves) = data else {
        return Err("data.rank needs curves".into());
    };
    let tables = check(curves, p)?;
    let s = p.int("text_size");
    let pad = s + 1;
    let tw = |t: &str| text_width(t, s);
    let ch = 5 * s + 2 * pad;
    let blocks: Vec<Block> = tables
        .iter()
        .map(|(n, k, rows)| {
            let title = format!("N = {n}   RANK {} {k}", if p.bool("exact") { "=" } else { ">=" });
            let colw: [i64; 4] = std::array::from_fn(|j| {
                rows.iter()
                    .map(|(_, cells)| tw(&cell_text(&cells[j])))
                    .fold(tw(TORSION_NAMES[j]), i64::max)
                    + 2 * pad
            });
            let labw = rows.iter().map(|(lab, _)| tw(lab)).max().expect("a combination") + 2 * pad;
            let width = (labw + colw.iter().map(|c| c + 1).sum::<i64>()).max(tw(&title));
            let height = (ch + 1) * (rows.len() as i64 + 2) - 1;
            Block {
                title,
                colw,
                labw,
                width,
                height,
            }
        })
        .collect();
    let gap = 3 * ch / 2;
    let lw = blocks.iter().map(|b| b.width).max().expect("a curve");
    let lh = blocks.iter().map(|b| b.height).sum::<i64>() + gap * (blocks.len() as i64 - 1);
    let legend = p.bool("legend");
    let legw = if legend {
        NAMES.iter().map(|t| 5 * s + 2 * s + tw(t)).sum::<i64>() + 8 * s
    } else {
        0
    };
    let width = lw.max(legw);
    let height = lh + if legend { ch + 1 } else { 0 };
    let (wi, hi) = (w as i64, h as i64);
    if width > wi || height > hi {
        return Err(format!(
            "the tables need {width} × {height} pixels at text_size {s}; give a larger size or a smaller text_size"
        ));
    }
    let r = ramp(pal, p.str("ramp"))?;
    let colour: Vec<i64> = (0..3).map(|i| r[i * r.len() / 3] as i64).collect();
    let ink = ramp(pal, p.str("text_ramp"))?[0] as i64;
    let lab = ramp(pal, p.str("label_ramp"))?[0] as i64;
    let mut cv = new_canvas(w, h, pal)?;
    let rect = |cv: &mut Canvas, x0: i64, y0: i64, x1: i64, y1: i64, c: i64| {
        cv.rect(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(c))
            .map(|_| ())
            .map_err(|e| e.0)
    };
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        rect(&mut cv, 0, 0, wi - 1, hi - 1, bg)?;
    }
    let ox = (wi - width) / 2;
    let mut y = (hi - height) / 2;
    for ((_, _, rows), b) in tables.iter().zip(&blocks) {
        text(&mut cv, ox + pad, y + pad, &b.title, s, lab)?;
        y += ch + 1;
        let mut xs = [0i64; 4];
        let mut x = ox + b.labw + 1;
        for (j, cw) in b.colw.iter().enumerate() {
            xs[j] = x;
            x += cw + 1;
        }
        for j in 0..4 {
            let t = TORSION_NAMES[j];
            text(&mut cv, xs[j] + (b.colw[j] - tw(t)) / 2, y + pad, t, s, lab)?;
        }
        for (name, cells) in rows {
            y += ch + 1;
            text(&mut cv, ox + pad, y + pad, name, s, lab)?;
            for (j, cell) in cells.iter().enumerate() {
                let cw = b.colw[j];
                rect(&mut cv, xs[j], y, xs[j] + cw - 1, y + ch - 1, colour[cell.0])?;
                let t = cell_text(cell);
                text(&mut cv, xs[j] + (cw - tw(&t)) / 2, y + pad, &t, s, ink)?;
            }
        }
        y += ch + 1 + gap;
    }
    if legend {
        let y = (hi - height) / 2 + lh + 1 + pad;
        let mut x = ox;
        for (i, t) in NAMES.iter().enumerate() {
            rect(&mut cv, x, y, x + 5 * s - 1, y + 5 * s - 1, colour[i])?;
            x += 5 * s + 2 * s;
            text(&mut cv, x, y, t, s, lab)?;
            x += tw(t) + 4 * s;
        }
    }
    Ok(cv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combinations_in_python_order() {
        let got: Vec<String> = combinations(3).iter().map(|e| label(e)).collect();
        assert_eq!(got, ["P1", "P2", "P3", "P1+P2", "P1+P3", "P2+P3", "P1+P2+P3"]);
        assert_eq!(&odd_primes(30), &[3, 5, 7, 11, 13, 17, 19, 23, 29]);
        assert_eq!(BigInt::from_i64(99).isqrt(), BigInt::from_i64(9));
        assert_eq!(BigInt::from_i64(100).isqrt(), BigInt::from_i64(10));
    }
}
