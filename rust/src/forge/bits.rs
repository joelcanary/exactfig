//! data.bits: the binary expansions of exact integers from an OEIS b-file, one per row, each bit at its place value,
//! with the positions of their ones checked before they are drawn (`forge/bits.py`).
//!
//! `combs` (`n:start,step,count; …`) states that the ones of a(n) are exactly at start, start + step, …, count of
//! them, and `ones` (`n:k; …`) that there are k; everything is computed on exact integers, nothing passes through a
//! float.

use super::annotate::{text, text_width};
use super::sequence::head40;
use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::dataio::exact::ascii_int;
use crate::dataio::Data;
use crate::palette::Palette;
use crate::pystr::{py_ascii, strip};
use crate::registry::Params;
use std::collections::HashMap;
use std::sync::Arc;

type Comb = (BigInt, BigInt, BigInt, BigInt);

/// `bits.parse_combs`: `n:start,step,count; …` as (n, start, step, count).
pub(crate) fn parse_combs(text: &str) -> Result<Vec<Comb>, String> {
    let mut out: Vec<Comb> = Vec::new();
    for item in text.split(';').map(strip) {
        if item.is_empty() {
            continue;
        }
        let bad = || {
            format!(
                "comb {}: write n:start,step,count, e.g. 5:8,19,3",
                py_ascii(&head40(item))
            )
        };
        let parts: Vec<&str> = item.split(':').collect();
        if parts.len() != 2 {
            return Err(bad());
        }
        let nums: Option<Vec<BigInt>> = parts[1].split(',').map(ascii_int).collect();
        let (Some(nums), Some(n)) = (nums, ascii_int(parts[0])) else {
            return Err(bad());
        };
        let [start, step, count]: [BigInt; 3] = nums.try_into().map_err(|_| bad())?;
        let (zero, one) = (BigInt::zero(), BigInt::from_i64(1));
        if start < zero || step < one || count < one {
            return Err(format!(
                "comb {}: start is at least 0, step and count at least 1",
                py_ascii(&head40(item))
            ));
        }
        if out.iter().any(|c| c.0 == n) {
            return Err(format!("combs: two combs for n = {n}"));
        }
        out.push((n, start, step, count));
    }
    Ok(out)
}

/// `bits.parse_ones`: `n:k; …` as (n, k).
pub(crate) fn parse_ones(text: &str) -> Result<Vec<(BigInt, BigInt)>, String> {
    let mut out: Vec<(BigInt, BigInt)> = Vec::new();
    for item in text.split(';').map(strip) {
        if item.is_empty() {
            continue;
        }
        let nums: Option<Vec<BigInt>> = item.split(':').map(ascii_int).collect();
        let Some([n, k]) = nums.and_then(|v| <[BigInt; 2]>::try_from(v).ok()) else {
            return Err(format!("ones {}: write n:k, e.g. 5:3", py_ascii(&head40(item))));
        };
        if out.iter().any(|o| o.0 == n) {
            return Err(format!("ones: n = {n} is stated twice"));
        }
        out.push((n, k));
    }
    Ok(out)
}

/// `bits._short`: an integer in full up to 20 characters, else its ends and its number of digits.
fn short(v: &BigInt) -> String {
    let s = v.to_string();
    if s.len() <= 20 {
        s
    } else {
        format!("{}…{} ({} digits)", &s[..6], &s[s.len() - 4..], s.len())
    }
}

/// A term index stated in the recipe, if it is one an i64 holds.
fn index(n: &BigInt) -> Option<i64> {
    n.to_string().parse().ok()
}

type Row<'a> = (i64, &'a BigInt, Vec<usize>);

/// `bits.check`: the checks of the module; (n, value, positions of its ones) for each drawn term.
pub(crate) fn check<'a>(terms: &'a [(i64, BigInt)], p: &Params) -> Result<Vec<Row<'a>>, String> {
    let (first, last) = (p.int("first"), p.int("last"));
    let terms: Vec<&(i64, BigInt)> = terms
        .iter()
        .filter(|(n, _)| (first < 0 || *n >= first) && (last < 0 || *n <= last))
        .collect();
    if terms.is_empty() {
        return Err(format!("the b-file has no term from n = {first} to n = {last}"));
    }
    if first >= 0 && terms[0].0 != first {
        return Err(format!(
            "the b-file starts at n = {}, the recipe asks for n = {first}",
            terms[0].0
        ));
    }
    let end = terms[terms.len() - 1].0;
    if last >= 0 && end != last {
        return Err(format!("the b-file ends at n = {end}, the recipe asks for n = {last}"));
    }
    if p.int("count") != 0 && terms.len() as i64 != p.int("count") {
        return Err(format!("{} terms, the recipe states {}", terms.len(), p.int("count")));
    }
    for (n, v) in &terms {
        if v.signum() <= 0 {
            return Err(format!(
                "a({n}) = {} is not positive, so it has no binary expansion to draw (give first and last)",
                short(v)
            ));
        }
    }
    let rows: Vec<Row> = terms.iter().map(|(n, v)| (*n, v, v.ones())).collect();
    let by: HashMap<i64, usize> = rows.iter().enumerate().map(|(i, r)| (r.0, i)).collect();
    let combs = parse_combs(p.str("combs"))?;
    for (n, start, step, count) in &combs {
        let Some(&i) = index(n).and_then(|k| by.get(&k)) else {
            return Err(format!("comb for n = {n}: that term is not drawn"));
        };
        let (_, v, got) = &rows[i];
        // compared without listing a stated comb that may be far longer than the term
        if BigInt::from_i64(got.len() as i64) != *count {
            return Err(format!(
                "a({n}) = {} has {} ones, its comb states {count}",
                short(v),
                got.len()
            ));
        }
        let at = |j: usize| start.add(&BigInt::from_i64(j as i64).mul(step));
        if let Some(k) = (0..got.len()).find(|&j| BigInt::from_i64(got[j] as i64) != at(j)) {
            return Err(format!(
                "a({n}) = {}: one number {} is at position {}, its comb says {}",
                short(v),
                k + 1,
                got[k],
                at(k)
            ));
        }
    }
    if !combs.is_empty() && p.bool("complete") {
        let miss: Vec<String> = rows
            .iter()
            .filter(|r| !combs.iter().any(|c| c.0 == BigInt::from_i64(r.0)))
            .map(|r| r.0.to_string())
            .collect();
        if !miss.is_empty() {
            return Err(format!(
                "no comb is stated for n = {} (give it, or complete: false)",
                miss[..miss.len().min(8)].join(", ")
            ));
        }
    }
    for (n, k) in parse_ones(p.str("ones"))? {
        let Some(&i) = index(&n).and_then(|j| by.get(&j)) else {
            return Err(format!("ones for n = {n}: that term is not drawn"));
        };
        let (_, v, got) = &rows[i];
        if BigInt::from_i64(got.len() as i64) != k {
            return Err(format!(
                "a({n}) = {} has {} ones, the recipe states {k}",
                short(v),
                got.len()
            ));
        }
    }
    Ok(rows)
}

fn rect(cv: &mut Canvas, x0: i64, y0: i64, x1: i64, y1: i64, c: i64) -> Result<(), String> {
    cv.rect(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(c))
        .map(|_| ())
        .map_err(|e| e.0)
}

/// Generator data.bits: check, then one row per term: its index, its bits with the units on the right, and its length
/// in bits. A pixel column that holds several bits is a one when any of them is.
pub fn bits(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Sequence(terms) = data else {
        return Err("data.bits needs a sequence".into());
    };
    let rows = check(terms, p)?;
    let (wi, hi) = (w as i64, h as i64);
    let s = p.int("text_size");
    let pad = s + 1;
    let rowh = 5 * s + 2 * pad;
    let nbits = |u: &Vec<usize>| *u.last().expect("a positive term has a one") as i64 + 1;
    let labs: Vec<String> = rows.iter().map(|r| format!("A({})", r.0)).collect();
    let tags: Vec<String> = rows
        .iter()
        .map(|r| match nbits(&r.2) {
            1 => "1 BIT".to_string(),
            b => format!("{b} BITS"),
        })
        .collect();
    let labw = labs.iter().map(|t| text_width(t, s)).max().unwrap_or(0) + 2 * pad;
    let tagw = tags.iter().map(|t| text_width(t, s)).max().unwrap_or(0) + 2 * pad;
    let room = wi - labw - tagw;
    if room < 16 {
        return Err(format!(
            "the figure needs more than {} pixels of width at text_size {s}",
            labw + tagw + 16
        ));
    }
    let n = rows.len() as i64;
    if n * rowh > hi {
        return Err(format!(
            "the figure needs {} pixels of height at text_size {s}; give a larger size",
            n * rowh
        ));
    }
    let one = ramp(pal, p.str("ramp"))?;
    let c_one = one[(one.len() * 3) / 4] as i64;
    let zero = ramp(pal, p.str("zero_ramp"))?;
    let c_zero = zero[zero.len() / 2] as i64;
    let label = ramp(pal, p.str("label_ramp"))?[0] as i64;
    let mut cv = new_canvas(w, h, pal)?;
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        rect(&mut cv, 0, 0, wi - 1, hi - 1, bg)?;
    }
    let oy = (hi - n * rowh) / 2;
    let longest = rows.iter().map(|r| nbits(&r.2)).max().unwrap_or(1);
    let (x0, x1) = (labw, labw + room - 1);
    let tooth = 2 * rowh / 3; // the widest mark of a one
    for (i, ((_, _, u), (lab, tag))) in rows.iter().zip(labs.iter().zip(&tags)).enumerate() {
        let y = oy + i as i64 * rowh;
        let nb = nbits(u);
        let full = if p.str("scale") == "common" { longest } else { nb };
        let wide = room / full >= 4 * s; // room for a mark at every bit
                                         // first and last pixel column of bit k: the row is `full` bits wide, the units on the right
        let span = |k: i64| {
            let (mut a, mut b) = (x0 + (full - 1 - k) * room / full, x0 + (full - k) * room / full - 1);
            if b - a + 1 > tooth {
                a += (b - a + 1 - tooth) / 2;
                b = a + tooth - 1;
            }
            (a, a.max(b))
        };
        let base = y + rowh - pad - 1;
        text(&mut cv, pad, y + pad, lab, s, label)?;
        text(&mut cv, x1 + pad, y + pad, tag, s, label)?;
        rect(&mut cv, x0 + (full - nb) * room / full, base, x1, base, c_zero)?; // the zeros: as long as the number
        if wide {
            for k in 0..nb {
                let (a, b) = span(k);
                let m = (a + b) / 2;
                rect(&mut cv, m, base - s, m, base, c_zero)?;
            }
        }
        for &k in u {
            let (a, mut b) = span(k as i64);
            if wide && b - a + 1 < tooth {
                b -= 1; // neighbouring ones stay apart
            }
            rect(&mut cv, a, y + pad, a.max(b), base, c_one)?;
        }
    }
    Ok(cv)
}
