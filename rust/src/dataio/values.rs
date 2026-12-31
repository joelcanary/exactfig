//! The values and conditions of a table: numbers, times, `column op value`. Port of `exactfig/data/values.py`.

use crate::fmath::py_repr;
use crate::pystr::{py_ascii, py_float, strip};

pub const OPS: [&str; 7] = [">=", "<=", "!=", "=", ">", "<", "~"];
const DAYS: [i64; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

/// `values.UNSHOWN`: control characters, line and paragraph separators and bidirectional formatting, which show nothing or
/// something else than what is written. A fixed list, not a Unicode property, so every version agrees.
pub fn unshown(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// `values.number`: the finite number that `t` writes in ASCII, or None.
pub fn number(t: &str) -> Option<f64> {
    py_float(t).filter(|v| v.is_finite())
}

/// `values.days`: days from 1970-01-01 to a date of the Gregorian calendar.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = y - (m <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// `values.date`: the inverse of [`days`], (year, month, day).
pub fn date(day: i64) -> (i64, i64, i64) {
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

/// Reads fixed digits and marks from the front of a byte string.
struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn digits(&mut self, n: usize) -> Option<i64> {
        let head = self.0.get(..n)?;
        if !head.iter().all(u8::is_ascii_digit) {
            return None;
        }
        self.0 = &self.0[n..];
        Some(head.iter().fold(0, |v, b| v * 10 + (b - b'0') as i64))
    }
    fn mark(&mut self, any: &[u8]) -> Option<u8> {
        let b = *self.0.first().filter(|b| any.contains(b))?;
        self.0 = &self.0[1..];
        Some(b)
    }
}

/// `values.moment`: seconds since 1970-01-01T00:00:00Z of an ISO 8601 date or date and time, or None.
pub fn moment(t: &str) -> Option<f64> {
    let mut c = Cursor(t.as_bytes());
    let y = c.digits(4)?;
    c.mark(b"-")?;
    let mo = c.digits(2)?;
    c.mark(b"-")?;
    let d = c.digits(2)?;
    let (mut h, mut mi, mut s, mut zone, mut frac) = (0, 0, 0, 0, None);
    if !c.0.is_empty() {
        c.mark(b"T ")?;
        h = c.digits(2)?;
        c.mark(b":")?;
        mi = c.digits(2)?;
        if c.mark(b":").is_some() {
            s = c.digits(2)?;
            if c.mark(b".").is_some() {
                let n = c.0.iter().take_while(|b| b.is_ascii_digit()).count();
                if !(1..=9).contains(&n) {
                    return None;
                }
                frac = Some(c.digits(n)? as f64 / 10f64.powi(n as i32));
            }
        }
        if c.mark(b"Z").is_none() && !c.0.is_empty() {
            let sign = if c.mark(b"+-")? == b'-' { -1 } else { 1 };
            let zh = c.digits(2)?;
            c.mark(b":")?;
            let zm = c.digits(2)?;
            if zh > 23 || zm > 59 {
                return None;
            }
            zone = sign * (zh * 3600 + zm * 60);
        }
        if !c.0.is_empty() {
            return None;
        }
    }
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    if !(1..=12).contains(&mo)
        || d < 1
        || d > DAYS[mo as usize - 1] + (leap && mo == 2) as i64
        || h > 23
        || mi > 59
        || s > 59
    {
        return None;
    }
    let whole = (days(y, mo, d) * 86400 + h * 3600 + mi * 60 + s - zone) as f64;
    Some(frac.map_or(whole, |f| whole + f))
}

/// One condition: the item as written, its left side, the operator, its right side.
pub type Condition<'a> = (&'a str, &'a str, &'static str, &'a str);

/// `values.conditions`: the items of a `;`-separated list, the operator being the first of OPS in the item.
pub fn conditions<'a>(text: &'a str, what: &str) -> Result<Vec<Condition<'a>>, String> {
    let mut out = Vec::new();
    for item in text.split(';') {
        let item = strip(item);
        if item.is_empty() {
            continue;
        }
        let at = item
            .char_indices()
            .skip(1)
            .find_map(|(i, _)| OPS.iter().find(|op| item[i..].starts_with(**op)).map(|op| (i, *op)));
        let Some((i, op)) = at else {
            return Err(format!(
                "{what} {}: write name op value, with one of {}",
                py_ascii(item),
                OPS.join(" ")
            ));
        };
        out.push((item, strip(&item[..i]), op, strip(&item[i + op.len()..])));
    }
    Ok(out)
}

fn holds(a: f64, op: &str, b: f64) -> bool {
    match op {
        ">=" => a >= b,
        "<=" => a <= b,
        "!=" => a != b,
        "=" => a == b,
        ">" => a > b,
        _ => a < b,
    }
}

/// `values.matches`: whether a cell satisfies `op want`, as numbers, as times or as text.
pub fn matches(cell: &str, op: &str, want: &str) -> bool {
    if op == "~" {
        return cell.contains(want);
    }
    for read in [number, moment] {
        if let (Some(a), Some(b)) = (read(cell), read(want)) {
            return holds(a, op, b);
        }
    }
    match op {
        "=" => cell == want,
        "!=" => cell != want,
        _ => false,
    }
}

/// A fact about what is drawn, printed as Python prints an int or a float.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fact {
    Int(i64),
    Float(f64),
}

impl Fact {
    fn value(self) -> f64 {
        match self {
            Fact::Int(v) => v as f64,
            Fact::Float(v) => v,
        }
    }
}

impl std::fmt::Display for Fact {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Fact::Int(v) => write!(f, "{v}"),
            Fact::Float(v) => f.write_str(&py_repr(*v)),
        }
    }
}

/// `values.check_claims`: every claim `name op number` held against the facts (in the order of Python's dict); the
/// claims as written, or the message that names the one that is false.
pub fn check_claims(text: &str, facts: &[(String, Fact)]) -> Result<Vec<String>, String> {
    let mut done = Vec::new();
    for (item, name, op, right) in conditions(text, "claim")? {
        let Some(want) = number(right).filter(|_| op != "~") else {
            return Err(format!(
                "claim {}: compare with a number, using one of {}",
                py_ascii(item),
                OPS[..6].join(" ")
            ));
        };
        let Some((_, fact)) = facts.iter().find(|(n, _)| n == name) else {
            let known: Vec<String> = facts.iter().take(12).map(|(n, _)| py_ascii(n)).collect();
            return Err(format!(
                "claim {}: {} is not known here (known: [{}])",
                py_ascii(item),
                py_ascii(name),
                known.join(", ")
            ));
        };
        if !holds(fact.value(), op, want) {
            return Err(format!("claim {} is false: the value is {fact}", py_ascii(item)));
        }
        done.push(item.to_string());
    }
    Ok(done)
}
