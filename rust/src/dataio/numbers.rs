//! Number theory: b-files, right triangles, points of curves, Pratt certificates.
//! Port of `exactfig/data/readers/numbers.py`.

use super::common::{digits, text};
use super::exact::MAX_DIGITS;
use crate::bigint::BigInt;
use crate::pystr::{py_ascii, split_ws, splitlines, strip};
use crate::rational::Rational;
use std::collections::BTreeMap;

/// The most terms of a b-file.
pub const MAX_TERMS: usize = 100_000;

/// The longest index of a b-file, in digits: it fits in 64 bits.
pub const MAX_INDEX_DIGITS: usize = 18;

pub const MAX_CURVE_POINTS: usize = 8;

pub const MAX_CURVES: usize = 64;

/// A line of a `pratt` file: the prime p, its witness g (0 on the line of 2) and the factors (q, e) of p − 1.
pub type PrattLine = (BigInt, BigInt, Vec<(BigInt, BigInt)>);

/// A curve of an `ecpoints` file: n and its points (x, y).
pub type Curve = (Rational, Vec<(Rational, Rational)>);

/// An integer of a b-file: an optional '-' and ASCII digits (`io._BFILE_INT`).
fn bfile_int(t: &str) -> bool {
    let d = t.strip_prefix('-').unwrap_or(t);
    !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit())
}

/// `io.read_bfile`: an OEIS b-file, `n a(n)` per line, consecutive n; `#` lines and blank lines are skipped.
pub fn read_bfile(path: &str, raw: &[u8]) -> Result<Vec<(i64, BigInt)>, String> {
    let text = text(raw, path)?;
    let mut out: Vec<(i64, BigInt)> = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let toks = split_ws(line);
        let at = format!("{path}, line {}", k + 1);
        if toks.len() != 2 || !toks.iter().all(|t| bfile_int(t)) {
            return Err(format!("{at}: a b-file line is 'n a(n)', two integers"));
        }
        if toks[1].len() > MAX_DIGITS {
            return Err(format!("{at}: a term of more than {MAX_DIGITS} digits"));
        }
        if toks[0].trim_start_matches('-').len() > MAX_INDEX_DIGITS {
            return Err(format!("{at}: an index of more than {MAX_INDEX_DIGITS} digits"));
        }
        let n: i64 = toks[0].parse().expect("at most 18 digits");
        let v = match toks[1].strip_prefix('-') {
            Some(d) => BigInt::from_decimal(true, d),
            None => BigInt::from_decimal(false, toks[1]),
        };
        if let Some(last) = out.last().map(|t| t.0) {
            if n != last + 1 {
                return Err(format!(
                    "{at}: index {n} after {last}; a b-file lists consecutive indices"
                ));
            }
        }
        out.push((n, v));
        if out.len() > MAX_TERMS {
            return Err(format!("{path}: more than {MAX_TERMS} terms"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no terms"));
    }
    Ok(out)
}

/// `io._rational`: an exact fraction from '12', '-3' or 'p/q' in ASCII digits (`io._RATIONAL`).
fn rational(tok: &str, at: &str) -> Result<Rational, String> {
    let t = strip(tok);
    let (num, den) = match t.split_once('/') {
        Some((n, d)) => (n, Some(d)),
        None => (t, None),
    };
    if !digits(num.strip_prefix('-').unwrap_or(num)) || !den.is_none_or(digits) || t.len() > MAX_DIGITS {
        return Err(format!("{at}: {} is not an integer or a fraction p/q", py_ascii(tok)));
    }
    let int = |s: &str| match s.strip_prefix('-') {
        Some(d) => BigInt::from_decimal(true, d),
        None => BigInt::from_decimal(false, s),
    };
    let d = den.map_or(BigInt::from_i64(1), int);
    if d.is_zero() {
        return Err(format!("{at}: {} has a zero denominator", py_ascii(tok)));
    }
    Ok(Rational::new(int(num), d))
}

/// `io.read_triangles`: one triangle per line, `n a b c` (integers or fractions p/q).
pub fn read_triangles(path: &str, raw: &[u8]) -> Result<Vec<[Rational; 4]>, String> {
    let text = text(raw, path)?;
    let mut out = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let toks = split_ws(line);
        let at = format!("{path}, line {}", k + 1);
        if toks.len() != 4 {
            return Err(format!(
                "{at}: a triangle is 'n a b c' (4 numbers), found {}",
                toks.len()
            ));
        }
        let v = [
            rational(toks[0], &at)?,
            rational(toks[1], &at)?,
            rational(toks[2], &at)?,
            rational(toks[3], &at)?,
        ];
        out.push(v);
        if out.len() > MAX_TERMS {
            return Err(format!("{path}: more than {MAX_TERMS} triangles"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no triangle"));
    }
    Ok(out)
}

/// `io.read_ecpoints`: one curve per line, `n x1 y1 x2 y2 …` (integers or fractions p/q), 1 to MAX_CURVE_POINTS points.
pub fn read_ecpoints(path: &str, raw: &[u8]) -> Result<Vec<Curve>, String> {
    let text = text(raw, path)?;
    let mut out = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let toks = split_ws(line);
        let at = format!("{path}, line {}", k + 1);
        if toks.len() < 3 || toks.len() % 2 == 0 {
            return Err(format!(
                "{at}: a curve is 'n x1 y1 x2 y2 …' (n and then pairs), found {} numbers",
                toks.len()
            ));
        }
        if (toks.len() - 1) / 2 > MAX_CURVE_POINTS {
            return Err(format!("{at}: more than {MAX_CURVE_POINTS} points on one curve"));
        }
        let v = toks.iter().map(|t| rational(t, &at)).collect::<Result<Vec<_>, _>>()?;
        let pts = v[1..].chunks(2).map(|c| (c[0].clone(), c[1].clone())).collect();
        out.push((v[0].clone(), pts));
        if out.len() > MAX_CURVES {
            return Err(format!("{path}: more than {MAX_CURVES} curves"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no curve"));
    }
    Ok(out)
}

/// `io._natural`: ASCII digits, at most MAX_DIGITS of them.
fn natural(tok: &str, at: &str, what: &str) -> Result<BigInt, String> {
    if !digits(tok) || tok.len() > MAX_DIGITS {
        let head: String = tok.chars().take(40).collect();
        return Err(format!(
            "{at}: {what} {} is not a natural number of at most {MAX_DIGITS} digits",
            py_ascii(&head)
        ));
    }
    Ok(BigInt::from_decimal(false, tok))
}

/// `io.read_pratt`: one prime per line, `p g q1^e1 q2^e2 …` (the factors of p − 1), `2` alone; the first line is the
/// root.
pub fn read_pratt(path: &str, raw: &[u8]) -> Result<Vec<PrattLine>, String> {
    let text = text(raw, path)?;
    let mut out: Vec<PrattLine> = Vec::new();
    let mut seen: BTreeMap<BigInt, usize> = BTreeMap::new();
    let two = BigInt::from_i64(2);
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let at = format!("{path}, line {}", k + 1);
        let toks = split_ws(line);
        let p = natural(toks[0], &at, "the prime")?;
        if let Some(first) = seen.get(&p) {
            return Err(format!("{at}: {p} already has a line (line {first})"));
        }
        seen.insert(p.clone(), k + 1);
        if p == two {
            if toks.len() != 1 {
                return Err(format!("{at}: the line of 2 is just '2' (2 needs no witness)"));
            }
            out.push((p, BigInt::zero(), Vec::new()));
            continue;
        }
        if toks.len() < 3 {
            return Err(format!(
                "{at}: a line is 'p g q1^e1 …': the prime, a witness and the factors of p − 1"
            ));
        }
        let g = natural(toks[1], &at, "the witness")?;
        let mut fac = Vec::new();
        for t in &toks[2..] {
            let (q, e) = match t.split_once('^') {
                Some((q, e)) => (q, Some(e)),
                None => (*t, None),
            };
            let q = natural(q, &at, "the factor")?;
            let e = match e {
                Some(e) => natural(e, &at, "the exponent")?,
                None => BigInt::from_i64(1),
            };
            fac.push((q, e));
        }
        if fac.len() > 4096 {
            return Err(format!("{at}: more than 4096 factors"));
        }
        out.push((p, g, fac));
        if out.len() > MAX_TERMS {
            return Err(format!("{path}: more than {MAX_TERMS} lines"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no prime"));
    }
    Ok(out)
}
