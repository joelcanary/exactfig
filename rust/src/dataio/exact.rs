//! Exact numbers as text: integers, decimals and bounds, read without rounding.
//! Port of `exactfig/data/exact.py`.

use crate::bigint::BigInt;
use crate::fmath as fm;
use crate::json::py_int_big;
use crate::pystr::{py_ascii, strip};
use crate::rational::Rational;

/// The most digits of a number, and the largest exponent (`exact.MAX_DIGITS`, `MAX_EXPONENT`).
pub const MAX_DIGITS: usize = 4000;

pub const MAX_EXPONENT: i64 = 1000;

/// 10^k for k ≥ 0.
pub(crate) fn pow10(k: u64) -> BigInt {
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

/// `exact.p10`: 10^e as an exact fraction, for any integer e.
pub fn p10(e: i64) -> Rational {
    if e >= 0 {
        Rational::int(pow10(e as u64))
    } else {
        Rational::new(BigInt::from_i64(1), pow10(e.unsigned_abs()))
    }
}

/// `enclosures._shown`: `s` as ascii() writes it, without the quotes.
pub(crate) fn shown(s: &str) -> String {
    let q = py_ascii(s);
    q[1..q.len() - 1].to_string()
}

/// ascii() of the first 40 characters of `s`.
pub(crate) fn ascii40(s: &str) -> String {
    py_ascii(&s.chars().take(40).collect::<String>())
}

/// The end of a run of ASCII digits starting at b[i] (i itself when there is none).
pub(crate) fn digits_end(b: &[u8], i: usize) -> usize {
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

/// The kinds of cell in their order along the ramp, then the unknown ones (`bounds.KINDS` + "unknown").
const KINDS: [&str; 5] = ["lower", "exact", "range", "upper", "unknown"];

/// One cell: the text drawn, and the integers lo ≤ x ≤ hi it allows (None for an open end).
#[derive(Debug, Clone, PartialEq)]
pub struct Cell {
    pub text: String,
    pub lo: Option<BigInt>,
    pub hi: Option<BigInt>,
}

impl Cell {
    /// `bounds.kind`, as an index into KINDS.
    pub fn kind(&self) -> usize {
        match (&self.lo, &self.hi) {
            (None, None) => 4,
            (None, _) => 3,
            (_, None) => 0,
            (Some(a), Some(b)) if a == b => 1,
            _ => 2,
        }
    }

    /// The name of the kind ("exact", "lower", …).
    pub fn kind_name(&self) -> &'static str {
        KINDS[self.kind()]
    }

    /// The same integers allowed.
    pub(crate) fn same(&self, o: &Cell) -> bool {
        self.lo == o.lo && self.hi == o.hi
    }
}

/// The end of `-?[0-9]+` at the start of b[i..], if it is there.
pub(crate) fn int_end(b: &[u8], i: usize) -> Option<usize> {
    let j = i + (b.get(i) == Some(&b'-')) as usize;
    let k = j + b[j..].iter().take_while(|c| c.is_ascii_digit()).count();
    (k > j).then_some(k)
}

pub(crate) fn int_of(t: &str) -> BigInt {
    match t.strip_prefix('-') {
        Some(d) => BigInt::from_decimal(true, d),
        None => BigInt::from_decimal(false, t),
    }
}

/// `bounds.parse_cell`: None (empty or `-`), or the cell. `9` is exact; `>170` allows 171 and up, `>=171` too; `<46`
/// and `<=45` allow up to 45; `43..46` is a range; `?` is unknown. `≥`, `≤` are read as `>=`, `<=`; one space may
/// follow the sign or surround `..`, no other. Digits are ASCII.
pub fn parse_cell(tok: &str) -> Result<Option<Cell>, String> {
    let t = strip(tok).replace('\u{2265}', ">=").replace('\u{2264}', "<=");
    if t.is_empty() || t == "-" {
        return Ok(None);
    }
    if t.chars().count() > MAX_DIGITS + 4 {
        return Err(format!("a cell of more than {MAX_DIGITS} digits"));
    }
    let b = t.as_bytes();
    let shown = t.replace(' ', ""); // the text drawn: `> 170` is shown as `>170`
    let cell = |lo, hi| {
        Ok(Some(Cell {
            text: shown.clone(),
            lo,
            hi,
        }))
    };
    if t == "?" {
        return cell(None, None);
    }
    if int_end(b, 0) == Some(b.len()) {
        let v = int_of(&t);
        return cell(Some(v.clone()), Some(v));
    }
    if let Some(op) = [">=", "<=", ">", "<"].into_iter().find(|o| t.starts_with(o)) {
        let i = op.len() + (b.get(op.len()) == Some(&b' ')) as usize;
        if int_end(b, i) == Some(b.len()) {
            let (v, one) = (int_of(&t[i..]), BigInt::from_i64(1));
            return match op {
                ">" => cell(Some(v.add(&one)), None),
                ">=" => cell(Some(v), None),
                "<" => cell(None, Some(v.sub(&one))),
                _ => cell(None, Some(v)),
            };
        }
    } else if let Some(i) = int_end(b, 0) {
        let j = i + (b.get(i) == Some(&b' ')) as usize;
        if b[j..].starts_with(b"..") {
            let k = j + 2 + (b.get(j + 2) == Some(&b' ')) as usize;
            if int_end(b, k) == Some(b.len()) {
                let (lo, hi) = (int_of(&t[..i]), int_of(&t[k..]));
                if lo > hi {
                    return Err(format!("the range {shown} is empty"));
                }
                return cell(Some(lo), Some(hi));
            }
        }
    }
    Err(format!(
        "cell {} is not an integer, a bound (>n, >=n, <n, <=n), a range a..b, ? or -",
        py_ascii(tok)
    ))
}

/// Python's literal 0.30102999566398120 is this very double (0x1.34413509f79ffp-2).
pub(crate) const LOG10_2: f64 = std::f64::consts::LOG10_2;

pub(crate) fn ln(x: f64) -> f64 {
    fm::log(x).expect("a positive number")
}

/// `exact.log10_int`: log10(v) for an integer v ≥ 1 of any size, from its bit length and leading 53 bits.
pub fn log10_int(v: &BigInt) -> f64 {
    let bl = v.bit_length();
    if bl <= 1000 {
        return ln(v.to_f64().expect("at most 1000 bits")) / ln(10.0);
    }
    let lead = v.shr(bl - 53);
    ln(lead.to_f64().expect("53 bits")) / ln(10.0) + (bl - 53) as f64 * LOG10_2
}

/// `exact.ascii_int`: Python's `int(t)` for ASCII text, None otherwise (int() also reads the digits of every
/// script, and which characters are digits depends on the Unicode version).
pub fn ascii_int(t: &str) -> Option<BigInt> {
    if !t.is_ascii() {
        return None;
    }
    py_int_big(t).ok()
}
