//! data.sequence: the terms of an integer sequence from an OEIS b-file (`n a(n)` per line), drawn as bars on a linear or
//! a logarithmic scale, the terms from `new_from` on in their own colour and checked exactly first (`forge/sequence.py`).
//!
//! Terms may have thousands of digits: the logarithmic scale is computed from the integer itself (its bit length and
//! leading 53 bits) and the linear one by Python's true division of integers, correctly rounded; no term passes through
//! a float that would overflow.

use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::dataio::Data;
use crate::fmath as fm;
use crate::json::py_int_big;
use crate::palette::Palette;
use crate::pystr::py_ascii;
use crate::registry::Params;
use std::collections::HashMap;
use std::sync::Arc;

/// Python's literal 0.30102999566398120 is this very double (0x1.34413509f79ffp-2).
const LOG10_2: f64 = std::f64::consts::LOG10_2;

fn ln(x: f64) -> f64 {
    fm::log(x).expect("a positive number")
}

/// `sequence.log10_int`: log10(v) for an integer v ≥ 1 of any size, from its bit length and leading 53 bits.
pub fn log10_int(v: &BigInt) -> f64 {
    let bl = v.bit_length();
    if bl <= 1000 {
        return ln(v.to_f64().expect("at most 1000 bits")) / ln(10.0);
    }
    let lead = v.shr(bl - 53);
    ln(lead.to_f64().expect("53 bits")) / ln(10.0) + (bl - 53) as f64 * LOG10_2
}

/// `sequence.ascii_int`: Python's `int(t)` for ASCII text, None otherwise (int() also reads the digits of every
/// script, and which characters are digits depends on the Unicode version).
pub fn ascii_int(t: &str) -> Option<BigInt> {
    if !t.is_ascii() {
        return None;
    }
    py_int_big(t).ok()
}

/// The first 40 characters of `s`, as Python's `s[:40]`.
pub fn head40(s: &str) -> String {
    s.chars().take(40).collect()
}

/// `sequence.parse_terms`: the comma-separated integers of `terms` (spaces ignored).
pub fn parse_terms(text: &str) -> Result<Vec<BigInt>, String> {
    let mut out = Vec::new();
    for t in text.replace(' ', "").split(',') {
        if t.is_empty() {
            continue;
        }
        match ascii_int(t) {
            Some(v) => out.push(v),
            None => {
                return Err(format!(
                    "terms {}: write integers separated by commas, e.g. 6,10,18",
                    py_ascii(&head40(text))
                ))
            }
        }
    }
    Ok(out)
}

/// `sequence.check`: the stated first and last index, count, signs and the new terms, before anything is drawn.
fn check(terms: &[(i64, BigInt)], p: &Params) -> Result<(), String> {
    let (first, last) = (terms[0].0, terms[terms.len() - 1].0);
    if p.int("first") >= 0 && first != p.int("first") {
        return Err(format!(
            "the b-file starts at n = {first}, the recipe states {}",
            p.int("first")
        ));
    }
    if p.int("last") >= 0 && last != p.int("last") {
        return Err(format!(
            "the b-file ends at n = {last}, the recipe states {}",
            p.int("last")
        ));
    }
    if p.int("count") != 0 && terms.len() as i64 != p.int("count") {
        return Err(format!("{} terms, the recipe states {}", terms.len(), p.int("count")));
    }
    if p.bool("nonneg") {
        if let Some((n, v)) = terms.iter().find(|(_, v)| v.is_negative()) {
            return Err(format!(
                "a({n}) = {v} is negative (set nonneg: false, and use the linear scale)"
            ));
        }
    }
    if !p.str("terms").is_empty() {
        let from = p.int("new_from");
        if from < 0 {
            return Err("terms are checked from new_from on: give new_from".into());
        }
        let want = parse_terms(p.str("terms"))?;
        let got: Vec<&BigInt> = terms.iter().filter(|(n, _)| *n >= from).map(|(_, v)| v).collect();
        if got.len() != want.len() || got.iter().zip(&want).any(|(g, w)| *g != w) {
            let k = got
                .iter()
                .zip(&want)
                .position(|(g, w)| *g != w)
                .unwrap_or(got.len().min(want.len()));
            let none = || "none".to_string();
            return Err(format!(
                "from n = {from} the b-file has {} terms and the recipe {}; first difference at n = {}: {} in the \
                 file, {} stated",
                got.len(),
                want.len(),
                from + k as i64,
                got.get(k).map_or_else(none, |v| v.to_string()),
                want.get(k).map_or_else(none, |v| v.to_string())
            ));
        }
    }
    Ok(())
}

fn rect(cv: &mut Canvas, x0: i64, y0: i64, x1: i64, y1: i64, c: i64) -> Result<(), String> {
    cv.rect(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(c))
        .map(|_| ())
        .map_err(|e| e.0)
}

fn line(cv: &mut Canvas, x0: i64, y0: i64, x1: i64, y1: i64, c: i64) -> Result<(), String> {
    cv.line(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(c))
        .map(|_| ())
        .map_err(|e| e.0)
}

/// Generator data.sequence: check, then one bar per term (several terms per pixel column show their maximum), old
/// terms in `ramp_old`, terms from `new_from` on in `ramp_new`, a dashed line where the new terms start.
pub fn sequence(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Sequence(terms) = data else {
        return Err("data.sequence needs a sequence".into());
    };
    check(terms, p)?;
    let hv: Vec<f64> = if p.str("scale") == "log" {
        if terms.iter().any(|(_, v)| v.is_negative()) {
            return Err("the logarithmic scale needs non-negative terms".into());
        }
        let one = BigInt::from_i64(1);
        terms.iter().map(|(_, v)| log10_int(&v.add(&one))).collect() // log10(a + 1): 0 stays 0
    } else {
        let top = terms.iter().map(|(_, v)| v.abs()).max().expect("a term");
        let top = if top.is_zero() { BigInt::from_i64(1) } else { top };
        terms
            .iter()
            .map(|(_, v)| v.true_div(&top).expect("|a| <= top"))
            .collect()
    };
    let peak = hv.iter().copied().fold(f64::NEG_INFINITY, f64::max).max(1e-300);
    let (wi, hi, n) = (w as i64, h as i64, terms.len() as i64);
    let base = hi - 2;
    let bar = (wi / n).max(1);
    let gap = (bar >= 4) as i64;
    let fits = bar * n <= wi;
    let left = if fits { (wi - bar * n) / 2 } else { 0 };
    let x_of = |i: i64| if fits { left + i * bar } else { i * wi / n };
    let old = ramp(pal, p.str("ramp_old"))?;
    let new = ramp(pal, p.str("ramp_new"))?;
    let (c_old, c_new) = (old[old.len() / 2] as i64, new[(new.len() * 3) / 4] as i64);
    let axis = ramp(pal, p.str("axis_ramp"))?[0] as i64;
    let bg = match p.str("background") {
        "" => None,
        b => Some(ramp(pal, b)?[0] as i64),
    };
    let mut cv = new_canvas(w, h, pal)?;
    if let Some(bg) = bg {
        rect(&mut cv, 0, 0, wi - 1, hi - 1, bg)?;
    }
    let from = p.int("new_from");
    let mut cols: Vec<(i64, i64, bool)> = Vec::new(); // in first-seen order, as Python's dict
    let mut at: HashMap<i64, usize> = HashMap::new();
    for (i, ((idx, _), v)) in terms.iter().zip(&hv).enumerate() {
        let x = x_of(i as i64);
        let hpx = fm::floor(v.max(0.0) / peak * (base - 1) as f64 + 0.5) as i64;
        let is_new = from >= 0 && *idx >= from;
        match at.get(&x) {
            Some(&j) => {
                cols[j].1 = cols[j].1.max(hpx); // several terms per column: the tallest, new if any is
                cols[j].2 |= is_new;
            }
            None => {
                at.insert(x, cols.len());
                cols.push((x, hpx, is_new));
            }
        }
    }
    for &(x, hpx, is_new) in &cols {
        let x1 = x + if fits { bar - 1 - gap } else { 0 };
        if hpx > 0 {
            rect(&mut cv, x, base - hpx, x1, base - 1, if is_new { c_new } else { c_old })?;
        }
    }
    line(&mut cv, 0, base, wi - 1, base, axis)?;
    if from >= 0 {
        if let Some(k) = terms.iter().position(|(idx, _)| *idx >= from) {
            let x = x_of(k as i64) - gap;
            for y in (0..base.max(0)).step_by(6) {
                line(&mut cv, x, y, x, (base - 1).min(y + 2), axis)?;
            }
        }
    }
    Ok(cv)
}
