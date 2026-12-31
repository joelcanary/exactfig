//! What every reader shares: size limits, the types of a grid and of scattered points, tables of numbers, JSON.
//! Port of `exactfig/data/readers/common.py`.

use super::exact::MAX_DIGITS;
use crate::json;
use crate::json::Json;
use crate::json::ParseError;
use crate::pystr::{is_space, py_ascii, py_float, split_ws, splitlines, strip};

pub const MAX_BYTES: u64 = 64 * 1024 * 1024;

pub const MAX_CELLS: u64 = 4096 * 4096;

pub const MAX_POINTS: usize = 200_000;

pub const MAX_JSON_DEPTH: usize = 64;

pub(super) const MISSING: [&str; 8] = ["", "nan", "NaN", "NAN", "NA", "na", "null", "None"];

/// `values[y * width + x]`, y = 0 at the top; missing values are NaN.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f64>,
}

impl Grid {
    pub fn at(&self, x: usize, y: usize) -> f64 {
        self.values[y * self.width + x]
    }

    pub fn finite(&self) -> Vec<f64> {
        self.values.iter().copied().filter(|v| !v.is_nan()).collect()
    }
}

/// Scattered samples (x, y, value).
#[derive(Debug, Clone, PartialEq)]
pub struct Points {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub vs: Vec<f64>,
}

/// The file's bytes, within the size limit (`io._read`).
pub fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?.len();
    if size > MAX_BYTES {
        return Err(format!("{path}: {size} bytes is more than the {MAX_BYTES}-byte limit"));
    }
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

pub(super) fn text(raw: &[u8], path: &str) -> Result<String, String> {
    json::decode_text(raw, path).map_err(|e| e.0)
}

/// Whether `t` is ASCII digits, at least one.
pub(super) fn digits(t: &str) -> bool {
    !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit())
}

pub(super) fn float_ascii(t: &str) -> Option<f64> {
    if t.is_ascii() {
        py_float(t)
    } else {
        None
    }
}

pub(super) fn digit_sep_digit(t: &str, sep: u8) -> bool {
    t.as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_digit() && w[1] == sep && w[2].is_ascii_digit())
}

/// `io._num`: a token as a double; NaN for the missing-value spellings; Python's message otherwise.
pub(super) fn num(tok: &str, at: &str) -> Result<f64, String> {
    let t = strip(tok);
    if MISSING.contains(&t) {
        return Ok(f64::NAN);
    }
    let Some(v) = float_ascii(t) else {
        let hint = if digit_sep_digit(t, b',') || digit_sep_digit(t, b';') {
            " (decimal commas are not read: write 1.5, not 1,5, and separate columns with ';' or tabs only if the \
             decimals use a point)"
        } else {
            ""
        };
        return Err(format!("{at}: {} is not a number{hint}", py_ascii(tok)));
    };
    if v.is_infinite() {
        return Err(format!("{at}: infinite value"));
    }
    Ok(v)
}

pub(super) fn is_number(tok: &str) -> bool {
    let t = strip(tok);
    MISSING.contains(&t) || float_ascii(t).is_some()
}

/// `io._table`: (line number, tokens) of the lines that are not empty after removing `#` comments; the separator is
/// the first of `,` `;` tab found in the first such line, else runs of whitespace.
pub(super) fn table(text: &str) -> Vec<(usize, Vec<String>)> {
    let lines: Vec<(usize, &str)> = splitlines(text)
        .into_iter()
        .enumerate()
        .map(|(i, ln)| (i + 1, strip(ln.split('#').next().unwrap())))
        .filter(|(_, ln)| !ln.is_empty())
        .collect();
    let Some(&(_, first)) = lines.first() else {
        return vec![];
    };
    let sep = [',', ';', '\t'].into_iter().find(|s| first.contains(*s));
    lines
        .into_iter()
        .map(|(n, ln)| {
            let toks = match sep {
                Some(s) => ln.split(s).map(|t| strip(t).to_string()).collect(),
                None => split_ws(ln).into_iter().map(String::from).collect(),
            };
            (n, toks)
        })
        .collect()
}

/// `io._check_grid`.
pub(super) fn check_grid(rows: Vec<Vec<f64>>, path: &str) -> Result<Grid, String> {
    if rows.is_empty() || rows[0].is_empty() {
        return Err(format!("{path}: no data"));
    }
    let w = rows[0].len();
    for (i, r) in rows.iter().enumerate() {
        if r.len() != w {
            return Err(format!(
                "{path}: row {} has {} values, the first row has {w}",
                i + 1,
                r.len()
            ));
        }
    }
    if (w as u64) * (rows.len() as u64) > MAX_CELLS {
        return Err(format!(
            "{path}: {w}×{} cells is more than the limit of {MAX_CELLS}",
            rows.len()
        ));
    }
    if rows.iter().all(|r| r.iter().all(|v| v.is_nan())) {
        return Err(format!("{path}: every value is missing"));
    }
    let height = rows.len();
    Ok(Grid {
        width: w,
        height,
        values: rows.into_iter().flatten().collect(),
    })
}

/// `io._check_points`.
pub(super) fn check_points(xs: Vec<f64>, ys: Vec<f64>, vs: Vec<f64>, path: &str) -> Result<Points, String> {
    if xs.len() < 3 {
        return Err(format!("{path}: at least 3 points are needed, found {}", xs.len()));
    }
    if xs.len() > MAX_POINTS {
        return Err(format!(
            "{path}: {} points is more than the limit of {MAX_POINTS}",
            xs.len()
        ));
    }
    // a set of (x, y) as Python's: -0.0 == 0.0 (no NaN gets here)
    let key = |v: f64| if v == 0.0 { 0u64 } else { v.to_bits() };
    let mut seen = std::collections::HashSet::with_capacity(xs.len());
    for (&x, &y) in xs.iter().zip(&ys) {
        if !seen.insert((key(x), key(y))) {
            return Err(format!(
                "{path}: duplicate point ({}, {})",
                crate::fmath::py_repr(x),
                crate::fmath::py_repr(y)
            ));
        }
    }
    Ok(Points { xs, ys, vs })
}

pub(super) fn is_space_byte(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// A decimal integer read from ASCII digits: its value saturated at u64::MAX, and its exact text (leading zeros gone).
pub(super) fn digits_value(d: &[u8]) -> (u64, String) {
    let t = std::str::from_utf8(d).unwrap().trim_start_matches('0');
    let text = if t.is_empty() { "0".to_string() } else { t.to_string() };
    let v = text.parse::<u64>().unwrap_or(u64::MAX);
    (v, text)
}

/// `io._json`: the JSON value of a data file, deep nesting and over-long integers refused as Python refuses them.
pub(super) fn read_json(path: &str, raw: &[u8]) -> Result<Json, String> {
    parse_json(&text(raw, path)?, path)
}

/// `jsontext.parse_json`: `json.loads` of a text, the same on every Python: nesting deeper than MAX_JSON_DEPTH, an
/// integer of more than MAX_DIGITS digits and a lone surrogate are refused, with messages that name `path`.
pub fn parse_json(text: &str, path: &str) -> Result<Json, String> {
    if json::depth(text) > MAX_JSON_DEPTH {
        return Err(format!("{path}: JSON nested more than {MAX_JSON_DEPTH} deep"));
    }
    if text.starts_with('\u{feff}') {
        // a second BOM (the first was taken off by `text`): json.loads refuses it before parsing
        return Err(format!(
            "{path}: not valid JSON (Unexpected UTF-8 BOM (decode using utf-8-sig), line 1, column 1)"
        ));
    }
    json::parse_limited(text, Some(MAX_DIGITS)).map_err(|e| match e {
        ParseError::Syntax { msg, line, col, .. } => {
            format!("{path}: not valid JSON ({msg}, line {line}, column {col})")
        }
        ParseError::LongInt(n) => format!("{path}: an integer of {n} digits (at most {MAX_DIGITS})"),
        ParseError::LoneSurrogate => format!("{path}: not valid JSON ({})", json::LONE_SURROGATE),
    })
}

/// `io._json_num`.
pub(super) fn json_num(v: &Json, at: &str) -> Result<f64, String> {
    let x = match v {
        Json::Null => return Ok(f64::NAN),
        Json::Float(x) => *x,
        Json::Int(t) => match t.parse::<f64>() {
            Ok(x) if x.is_finite() => x,
            _ => return Err(format!("{at}: an integer too large for a double")),
        },
        other => return Err(format!("{at}: {} is not a number", other.py_ascii())),
    };
    if x.is_infinite() {
        return Err(format!("{at}: infinite value"));
    }
    Ok(x)
}

pub(super) type HeadRow = (usize, Option<Vec<String>>, usize);

/// `io._table_head`: the first `rows` rows of `table(text)` as (line number, tokens, number of tokens), read one line
/// at a time; the tokens are None when there are more than `cells` of them.
pub(super) fn table_head(text: &str, rows: usize, cells: usize) -> Vec<HeadRow> {
    let mut out: Vec<HeadRow> = Vec::new();
    let mut sep = None;
    for (i, ln) in crate::pystr::lines(text).enumerate() {
        let ln = strip(ln.split('#').next().unwrap());
        if ln.is_empty() {
            continue;
        }
        if out.is_empty() {
            sep = [',', ';', '\t'].into_iter().find(|s| ln.contains(*s));
        }
        let (k, toks) = match sep {
            Some(s) => {
                let k = ln.matches(s).count() + 1;
                (
                    k,
                    (k <= cells).then(|| ln.split(s).map(|t| strip(t).to_string()).collect()),
                )
            }
            None => {
                let k = ln.split(is_space).filter(|t| !t.is_empty()).count();
                (
                    k,
                    (k <= cells).then(|| split_ws(ln).into_iter().map(String::from).collect()),
                )
            }
        };
        out.push((i + 1, toks, k));
        if out.len() == rows {
            break;
        }
    }
    out
}

/// Python's `min()` of a non-empty run of floats: the first value no later value is below (NaN as Python orders it).
pub(super) fn py_min(v: &[f64]) -> f64 {
    v[1..].iter().fold(v[0], |m, &x| if x < m { x } else { m })
}

/// Python's `max()` of a non-empty run of floats.
pub(super) fn py_max(v: &[f64]) -> f64 {
    v[1..].iter().fold(v[0], |m, &x| if x > m { x } else { m })
}
