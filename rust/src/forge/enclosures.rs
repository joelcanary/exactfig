//! `data.enclosures`: certified balls |z − c| ≤ r that exclude zero, checked before they are drawn
//! (`forge/enclosures.py`).
//!
//! Each row is `label, re, im, radius` in exact decimals, read as fractions and never rounded. The checks are Python's,
//! in Python's order and with its messages: every ball excludes 0, the stated number of rows, the decimal digits by
//! which each ball misses 0, the bounds on |z| a caption quotes and the published values each ball must lie near. The
//! figure puts one row per ball on a log10 axis: a bar from the radius to the distance of the centre from 0.

use super::annotate::{in_font, text, text_width};
use super::sequence::log10_int;
use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::dataio::Data;
use crate::palette::Palette;
use crate::pxmath::py_round;
use crate::pystr::{py_ascii, strip};
use crate::rational::Rational;
use crate::registry::Params;
use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

/// The most digits of a number, and the largest exponent (`enclosures.MAX_DIGITS`, `MAX_EXPONENT`).
pub const MAX_DIGITS: usize = 4000;
pub const MAX_EXPONENT: i64 = 1000;

/// One ball: its label, the centre re + im·i and the radius.
pub type Ball = (String, Rational, Rational, Rational);

/// 10^k for k ≥ 0.
fn pow10(k: u64) -> BigInt {
    let (mut out, mut base, mut k) = (BigInt::from_i64(1), BigInt::from_i64(10), k);
    while k > 0 {
        if k & 1 == 1 {
            out = out.mul(&base);
        }
        k >>= 1;
        if k > 0 {
            base = base.mul(&base);
        }
    }
    out
}

/// `enclosures.p10`: 10^e as an exact fraction, for any integer e.
pub fn p10(e: i64) -> Rational {
    if e >= 0 {
        Rational::int(pow10(e as u64))
    } else {
        Rational::new(BigInt::from_i64(1), pow10(e.unsigned_abs()))
    }
}

/// `enclosures._shown`: `s` as ascii() writes it, without the quotes.
fn shown(s: &str) -> String {
    let q = py_ascii(s);
    q[1..q.len() - 1].to_string()
}

/// ascii() of the first 40 characters of `s`.
fn ascii40(s: &str) -> String {
    py_ascii(&s.chars().take(40).collect::<String>())
}

/// The end of a run of ASCII digits starting at b[i] (i itself when there is none).
fn digits_end(b: &[u8], i: usize) -> usize {
    i + b[i..].iter().take_while(|c| c.is_ascii_digit()).count()
}

/// `enclosures.parse_decimal`: an exact decimal (`12`, `-0.5`, `3.88e-46`), read as a fraction, never rounded.
pub fn parse_decimal(tok: &str) -> Result<Rational, String> {
    let t = strip(tok);
    let bad = || format!("{} is not a decimal number (write e.g. -6.7688, 3.88e-46)", ascii40(t));
    // the regular expression [-+]?[0-9]+(\.[0-9]+)?([eE][-+]?[0-9]+)?, matched in full
    let b = t.as_bytes();
    let s0 = matches!(b.first(), Some(b'-' | b'+')) as usize;
    let i1 = digits_end(b, s0);
    if i1 == s0 {
        return Err(bad());
    }
    let (mut j, mut f) = (i1, "");
    if b.get(j) == Some(&b'.') {
        let k = digits_end(b, j + 1);
        if k == j + 1 {
            return Err(bad());
        }
        f = &t[j + 1..k];
        j = k;
    }
    let mut es = "0";
    if matches!(b.get(j), Some(b'e' | b'E')) {
        let sj = j + 1 + matches!(b.get(j + 1), Some(b'-' | b'+')) as usize;
        let k = digits_end(b, sj);
        if k == sj {
            return Err(bad());
        }
        es = &t[j + 1..k];
        j = k;
    }
    if j != b.len() {
        return Err(bad());
    }
    let digits = format!("{}{f}", &t[s0..i1]);
    if digits.len() > MAX_DIGITS {
        return Err(format!("a number of more than {MAX_DIGITS} digits"));
    }
    // the length first, as Python does (at most 6 characters, the sign counted)
    let e: Option<i64> = (es.len() <= 6).then(|| es.parse().expect("ASCII digits"));
    let e = match e {
        Some(e) if e.abs() <= MAX_EXPONENT => e - f.len() as i64,
        _ => return Err(format!("the exponent of {} is beyond \u{b1}{MAX_EXPONENT}", ascii40(t))),
    };
    let v = p10(e).mul(&Rational::int(BigInt::from_decimal(false, &digits)));
    Ok(if b[0] == b'-' { Rational::from_i64(0).sub(&v) } else { v })
}

/// |q| in lowest terms, for a fraction whose denominator has no prime factor but 2 and 5 (every number of this module:
/// decimals, and sums and products of decimals), so only factors 2 and 5 can be common: dividing them out is linear
/// in the size, where Euclid's algorithm on numbers of 20,000 digits would take a second.
fn reduced25(q: &Rational) -> (BigInt, BigInt) {
    let (mut n, mut d) = (q.num().abs(), q.den().clone());
    for (big, small) in [(1_220_703_125u32, 5u32), (1 << 30, 2)] {
        // 5^13 and 2^30 at a time, then one at a time
        for k in [big, small] {
            let kb = BigInt::from_i64(k as i64);
            while !n.is_zero() && n.rem_u32(k) == 0 && d.rem_u32(k) == 0 {
                n = n.div_floor(&kb);
                d = d.div_floor(&kb);
            }
        }
    }
    (n, d)
}

/// `enclosures._log10`: log10 of a positive fraction, from the numerator and denominator in lowest terms (the floats
/// must be Python's, which reduces every fraction).
fn log10(q: &Rational) -> f64 {
    let (n, d) = reduced25(q);
    log10_int(&n) - log10_int(&d)
}

/// `enclosures.sci`: q to n significant digits, as `format(x, ".ng")` writes a float, computed exactly (half to even).
pub fn sci(q: &Rational, n: i64) -> String {
    if q.signum() == 0 {
        return "0".into();
    }
    let (num, den) = (q.num().abs(), q.den().clone());
    let a = Rational::new(num.clone(), den.clone());
    let mut e = (log10(&a)).floor() as i64;
    while a < p10(e) {
        e -= 1;
    }
    while a >= p10(e + 1) {
        e += 1;
    }
    // m = round(a / 10^(e − n + 1)), ties to even
    let k = n - 1 - e;
    let (top, bot) = if k >= 0 {
        (num.mul(&pow10(k as u64)), den)
    } else {
        (num, den.mul(&pow10(k.unsigned_abs())))
    };
    let (mut m, r) = top.divmod_floor(&bot);
    let twice = r.add(&r);
    if twice > bot || (twice == bot && m.rem_u32(2) == 1) {
        m = m.add(&BigInt::from_i64(1));
    }
    if m == pow10(n as u64) {
        m = m.div_floor(&BigInt::from_i64(10));
        e += 1;
    }
    let ds = m.to_string();
    let body = if (-4..n).contains(&e) {
        let (whole, frac) = if e >= 0 {
            let e = e as usize;
            (ds[..e + 1].to_string(), ds[e + 1..].trim_end_matches('0').to_string())
        } else {
            let frac = "0".repeat((-e - 1) as usize) + &ds;
            ("0".to_string(), frac.trim_end_matches('0').to_string())
        };
        if frac.is_empty() {
            whole
        } else {
            format!("{whole}.{frac}")
        }
    } else {
        let frac = ds[1..].trim_end_matches('0');
        let dot = if frac.is_empty() {
            String::new()
        } else {
            format!(".{frac}")
        };
        let sign = if e < 0 { "e-" } else { "e+" };
        format!("{}{dot}{sign}{:02}", &ds[..1], e.abs())
    };
    if q.signum() < 0 {
        format!("-{body}")
    } else {
        body
    }
}

/// `enclosures._complex`: re + im·i to n significant digits each.
fn complex(re: &Rational, im: &Rational, n: i64) -> String {
    let (sign, mag) = if im.signum() < 0 {
        ("-", Rational::from_i64(0).sub(im))
    } else {
        ("+", im.clone())
    };
    format!("{}{sign}{}i", sci(re, n), sci(&mag, n))
}

/// `enclosures.norm2`.
fn norm2(re: &Rational, im: &Rational) -> Rational {
    re.mul(re).add(&im.mul(im))
}

/// `enclosures.digits_missed`: the largest integer d with |c| ≥ 10^d · r, i.e. c2 ≥ 10^(2d) · r², exactly.
pub fn digits_missed(c2: &Rational, r: &Rational) -> i64 {
    let rr = r.mul(r);
    let mut d = (log10(c2) / 2.0 - log10(r)) as i64 + 1;
    while d > -MAX_EXPONENT * 4 && *c2 < p10(2 * d).mul(&rr) {
        d -= 1;
    }
    while *c2 >= p10(2 * (d + 1)).mul(&rr) {
        d += 1;
    }
    d
}

/// `enclosures._ge_dist`: |c| ≥ v.
fn ge_dist(c2: &Rational, v: &Rational) -> bool {
    v.signum() <= 0 || *c2 >= v.mul(v)
}

/// `enclosures._le_dist`: |c| ≤ v.
fn le_dist(c2: &Rational, v: &Rational) -> bool {
    v.signum() >= 0 && *c2 <= v.mul(v)
}

/// `enclosures._items`: (label, rest, item) per `;`-separated item, the label before the first `:`.
fn items<'a>(text: &'a str, what: &str) -> Result<Vec<(&'a str, &'a str, &'a str)>, String> {
    let mut out = Vec::new();
    for item in text.split(';') {
        let item = strip(item);
        if item.is_empty() {
            continue;
        }
        let ok = item.split_once(':').map(|(l, r)| (strip(l), strip(r)));
        match ok {
            Some((lab, rest)) if !lab.is_empty() && !rest.is_empty() => out.push((lab, rest, item)),
            _ => {
                let eg = if what == "claim" { ">=30.35" } else { "re,im,tol" };
                return Err(format!("{what} {}: write label:{eg}", py_ascii(item)));
            }
        }
    }
    Ok(out)
}

/// A claim: (label, ">=" or "<=", v, v as written).
type Claim<'a> = (&'a str, &'static str, Rational, &'a str);

/// `enclosures.parse_claims`.
pub(crate) fn parse_claims(text: &str) -> Result<Vec<Claim<'_>>, String> {
    let mut out = Vec::new();
    for (lab, rest, item) in items(text, "claim")? {
        // the regular expression (>=|<=|≥|≤) ?(.+), matched in full ('.' is any character but a newline)
        let op = [(">=", ">="), ("<=", "<="), ("\u{2265}", ">="), ("\u{2264}", "<=")]
            .into_iter()
            .find(|(w, _)| rest.starts_with(w));
        let value = op.map(|(w, _)| {
            let v = &rest[w.len()..];
            if v.len() > 1 && v.starts_with(' ') {
                &v[1..]
            } else {
                v
            }
        });
        let (Some((_, op)), Some(v)) = (op, value) else {
            return Err(format!("claim {}: a bound on |z| is >=v or <=v", py_ascii(item)));
        };
        if v.is_empty() || v.contains('\n') {
            return Err(format!("claim {}: a bound on |z| is >=v or <=v", py_ascii(item)));
        }
        out.push((lab, op, parse_decimal(v)?, strip(v)));
    }
    Ok(out)
}

/// `enclosures.parse_agrees`: (label, re, im, tol) per agreement.
pub(crate) fn parse_agrees(text: &str) -> Result<Vec<(&str, Rational, Rational, Rational)>, String> {
    let mut out = Vec::new();
    for (lab, rest, item) in items(text, "agreement")? {
        let parts: Vec<&str> = rest.split(',').map(strip).collect();
        if parts.len() != 3 {
            return Err(format!("agreement {}: write label:re,im,tol", py_ascii(item)));
        }
        let (re, im, tol) = (
            parse_decimal(parts[0])?,
            parse_decimal(parts[1])?,
            parse_decimal(parts[2])?,
        );
        if tol.signum() <= 0 {
            return Err(format!("agreement {}: the tolerance must be positive", py_ascii(item)));
        }
        out.push((lab, re, im, tol));
    }
    Ok(out)
}

/// `enclosures.check`: the checks of the module; per row, (label, |c|², r, digits missed).
pub(crate) fn check<'a>(rows: &'a [Ball], p: &Params) -> Result<Vec<(&'a str, Rational, &'a Rational, i64)>, String> {
    let want = p.int("rows");
    if want != 0 && rows.len() as i64 != want {
        return Err(format!("{} enclosures, the recipe states {want}", rows.len()));
    }
    for (lab, ..) in rows {
        let bad: BTreeSet<char> = lab.chars().filter(|&c| !in_font(c)).collect();
        if !bad.is_empty() {
            let bad: Vec<String> = bad.iter().map(|c| shown(&c.to_string())).collect();
            return Err(format!(
                "label {}: the 3×5 font has no {} (letters, digits and . , : - + / ( ) = % ' ! ? < > _ * # only)",
                py_ascii(lab),
                bad.join(" ")
            ));
        }
    }
    let mut out = Vec::with_capacity(rows.len());
    let mut by: HashMap<&str, (&Rational, &Rational, &Rational, Rational)> = HashMap::new();
    for (lab, re, im, r) in rows {
        let c2 = norm2(re, im);
        if c2 <= r.mul(r) {
            return Err(format!(
                "{lab}: the ball of radius {} around {} contains 0, so it proves nothing about the sign or size of \
                 the value",
                sci(r, 3),
                complex(re, im, 6)
            ));
        }
        let d = digits_missed(&c2, r);
        let least = p.int("min_digits");
        if d < least {
            return Err(format!(
                "{lab}: the ball misses 0 by {d} digits, the recipe asks for at least {least}"
            ));
        }
        out.push((lab.as_str(), c2.clone(), r, d));
        by.insert(lab.as_str(), (re, im, r, c2));
    }
    for (lab, op, v, vt) in parse_claims(p.str("claims"))? {
        let Some((_, _, r, c2)) = by.get(lab) else {
            return Err(format!(
                "claim {}:{op}{vt}: no enclosure is labelled {}",
                py_ascii(lab),
                py_ascii(lab)
            ));
        };
        let ok = if op == ">=" {
            ge_dist(c2, &v.add(r))
        } else {
            le_dist(c2, &v.sub(r))
        };
        if !ok {
            return Err(format!(
                "claim {lab}:{op}{vt}: not every value in the ball satisfies |z| {op} {vt}"
            ));
        }
    }
    for (lab, re, im, tol) in parse_agrees(p.str("agrees"))? {
        let Some((cr, ci, r, _)) = by.get(lab) else {
            return Err(format!(
                "agreement {}: no enclosure is labelled {}",
                py_ascii(lab),
                py_ascii(lab)
            ));
        };
        if !le_dist(&norm2(&cr.sub(&re), &ci.sub(&im)), &tol.sub(r)) {
            return Err(format!(
                "agreement {lab}: the ball is not within {} of {}",
                sci(&tol, 3),
                complex(&re, &im, 10)
            ));
        }
    }
    Ok(out)
}

/// `enclosures._step`: the step between labelled powers of ten, so that the labels fit.
fn step(lo: i64, hi: i64, room: i64, labw: i64) -> i64 {
    for st in [1, 2, 5, 10, 20, 25, 50, 100, 200, 250, 500, 1000, 2000, 5000] {
        if ((hi - lo).div_euclid(st) + 1) * (labw + 4) <= room {
            return st;
        }
    }
    if hi - lo != 0 {
        hi - lo
    } else {
        1
    }
}

/// `enclosures.x_legend_width`.
fn x_legend_width(s: i64) -> i64 {
    3 * s + text_width("RADIUS", s) + 4 * s + 5 * s + text_width("DISTANCE OF THE CENTRE FROM 0", s)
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

/// Generator data.enclosures: check, then one row per ball: its label, a bar on a log10 axis from the radius to the
/// distance of the centre from 0, and the number of digits by which it misses 0; powers of ten along the bottom.
pub fn enclosures(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Enclosures(balls) = data else {
        return Err("data.enclosures needs certified enclosures".into());
    };
    let rows = check(balls, p)?;
    let (wi, hi_px) = (w as i64, h as i64);
    let s = p.int("text_size");
    let pad = s + 1;
    let rowh = 5 * s + 2 * pad;
    let labw = rows
        .iter()
        .map(|r| text_width(r.0, s))
        .max()
        .expect("at least one ball")
        + 2 * pad;
    let tags: Vec<String> = rows
        .iter()
        .map(|r| {
            if r.3 != 1 {
                format!("{} DIGITS", r.3)
            } else {
                "1 DIGIT".into()
            }
        })
        .collect();
    let tagw = tags.iter().map(|t| text_width(t, s)).max().expect("a tag per ball") + 2 * pad;
    let lr: Vec<f64> = rows.iter().map(|r| log10(r.2)).collect();
    let lc: Vec<f64> = rows.iter().map(|r| log10(&r.1) / 2.0).collect();
    let lo = lr.iter().cloned().fold(f64::INFINITY, f64::min).floor() as i64;
    let hi = lc.iter().cloned().fold(f64::NEG_INFINITY, f64::max).ceil() as i64;
    let hi = hi.max(lo + 1);
    let room = wi - labw - tagw - 2 * pad;
    if room < 24 {
        return Err(format!(
            "the figure needs more than {} pixels of width at text_size {s}",
            labw + tagw + 2 * pad + 24
        ));
    }
    let tickw = [lo, hi]
        .iter()
        .map(|k| text_width(&format!("1E{k}"), s))
        .max()
        .expect("two ticks");
    let st = step(lo, hi, room, tickw);
    let legend = p.bool("legend");
    if legend && x_legend_width(s) + labw + pad > wi {
        return Err(format!(
            "the legend needs {} pixels of width at text_size {s}; give a larger size or legend false",
            x_legend_width(s) + labw + pad
        ));
    }
    let n = rows.len() as i64;
    let height = n * (rowh + 1) + (2 * s + 5 * s + 2 * pad) + if legend { rowh + 1 } else { 0 };
    if height > hi_px {
        return Err(format!(
            "the figure needs {height} pixels of height at text_size {s}; give a larger size"
        ));
    }
    let r = ramp(pal, p.str("ramp"))?;
    let (bar, dot) = (r[r.len() / 2] as i64, r[r.len() - 1] as i64);
    let grid = ramp(pal, p.str("grid_ramp"))?;
    let gridc = grid[grid.len() / 2] as i64;
    let label = ramp(pal, p.str("label_ramp"))?[0] as i64;
    let mut cv = new_canvas(w, h, pal)?;
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        rect(&mut cv, 0, 0, wi - 1, hi_px - 1, bg)?;
    }
    let oy = (hi_px - height).div_euclid(2);
    let x0 = labw + pad;
    let x1 = x0 + room - 1;
    let xof = |v: f64| x0 + py_round((v - lo as f64) / (hi - lo) as f64 * (x1 - x0) as f64);
    let ybot = oy + n * (rowh + 1);
    let first = -(-lo).div_euclid(st) * st;
    let mut k = first;
    while k <= hi {
        let x = xof(k as f64);
        line(&mut cv, x, oy, x, ybot + s, gridc)?;
        let t = format!("1E{k}");
        let tw = text_width(&t, s);
        text(
            &mut cv,
            0.max((wi - tw).min(x - tw.div_euclid(2))),
            ybot + 2 * s,
            &t,
            s,
            label,
        )?;
        k += st;
    }
    for (i, ((lab, ..), (a, (b, tag)))) in rows.iter().zip(lr.iter().zip(lc.iter().zip(&tags))).enumerate() {
        let y = oy + i as i64 * (rowh + 1);
        let ym = y + rowh.div_euclid(2);
        text(&mut cv, pad, y + pad, lab, s, label)?;
        let (xa, xb) = (xof(*a), xof(*b));
        rect(&mut cv, xa, ym - s.div_euclid(2), xb, ym + s.div_euclid(2), bar)?;
        rect(&mut cv, xa, y + pad, xa + 0.max(s - 1), y + rowh - pad - 1, label)?; // the radius: a bar across
        rect(&mut cv, xb - s, ym - s, xb + s, ym + s, dot)?; // the centre's distance to 0
        text(&mut cv, x1 + 2 * pad, y + pad, tag, s, label)?;
    }
    if legend {
        let y = ybot + 2 * s + 5 * s + 2 * pad + 1 + pad;
        let mut x = x0;
        rect(&mut cv, x, y, x + 0.max(s - 1), y + 5 * s - 1, label)?;
        x += s + 2 * s;
        text(&mut cv, x, y, "RADIUS", s, label)?;
        x += text_width("RADIUS", s) + 4 * s;
        rect(&mut cv, x, y + s, x + 2 * s, y + 3 * s, dot)?;
        x += 3 * s + 2 * s;
        text(&mut cv, x, y, "DISTANCE OF THE CENTRE FROM 0", s, label)?;
    }
    Ok(cv)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: i64, d: i64) -> Rational {
        Rational::new(BigInt::from_i64(n), BigInt::from_i64(d))
    }

    #[test]
    fn decimals_are_exact() {
        assert!(parse_decimal("3.88e-46").unwrap() == p10(-48).mul(&Rational::from_i64(388)));
        let cases = [
            ("-0.5", "-1/2"),
            ("12", "12"),
            ("1.9215e+1", "3843/200"),
            ("+7E2", "700"),
            ("0.1", "1/10"),
            ("1e000005", "100000"),
        ];
        for (t, want) in cases {
            assert_eq!(parse_decimal(t).unwrap().to_string(), want, "{t}");
        }
        for bad in [
            "",
            "abc",
            "1.",
            ".5",
            "1e",
            "1e2000",
            "1,5",
            "0x10",
            "nan",
            "inf",
            "\u{663}",
            "1e-0000000",
        ] {
            assert!(parse_decimal(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn digits_by_definition() {
        // the largest d with c2 ≥ 10^(2d) r², by brute force over d
        for (a, b, r) in [
            (3, 4, q(1, 10)),
            (3, 4, q(1, 2)),
            (3, 4, q(49, 10)),
            (1000000, 0, q(1, 1)),
            (7, 24, q(25, 1000000000)),
        ] {
            let c2 = Rational::from_i64(a * a + b * b);
            let want = (-5..80).filter(|&d| c2 >= p10(2 * d).mul(&r).mul(&r)).max().unwrap();
            assert_eq!(digits_missed(&c2, &r), want, "{a} {b} {r}");
        }
    }

    #[test]
    fn sci_writes_like_format_g() {
        for (v, n, want) in [
            (q(125, 1000), 2, "0.12"),
            (q(135, 1000), 2, "0.14"),
            (q(99999, 100000), 3, "1"),
            (q(1, 10000), 3, "0.0001"),
            (q(1, 100000), 3, "1e-05"),
            (q(-3, 2), 6, "-1.5"),
            (q(123456789, 1), 3, "1.23e+08"),
            (q(0, 1), 3, "0"),
            (q(100, 1), 3, "100"),
            (q(1000, 1), 3, "1e+03"),
        ] {
            assert_eq!(sci(&v, n), want, "{v} {n}");
        }
        let big = p10(400).mul(&Rational::from_i64(2));
        assert_eq!(sci(&big, 3), "2e+400");
    }
}
