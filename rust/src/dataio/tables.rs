//! Tables of bounds and certified balls.
//! Port of `exactfig/data/readers/tables.py`.

use super::common::{table_head, text};
use super::exact::{parse_cell, parse_decimal, Cell};
use crate::pystr::py_ascii;
use crate::rational::Rational;

/// One ball: its label, the centre re + im·i and the radius.
pub type Ball = (String, Rational, Rational, Rational);

/// Rows and columns of a bounds table, and the longest label.
pub const MAX_TABLE_SIDE: usize = 64;

pub const MAX_LABEL: usize = 16;

/// A table of exact values and bounds (`io.Bounds`): the corner label, the column labels, and the rows (label, cells),
/// a cell None where the table has no entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Bounds {
    pub corner: String,
    pub cols: Vec<String>,
    pub rows: Vec<(String, Vec<Option<Cell>>)>,
}

/// `io.read_bounds`: the first row is the corner and the column labels, then one row per label, every row with as
/// many cells as there are columns.
pub fn read_bounds(path: &str, raw: &[u8]) -> Result<Bounds, String> {
    let text = text(raw, path)?;
    let rows = table_head(&text, MAX_TABLE_SIDE + 2, MAX_TABLE_SIDE + 1); // enough to see a table too large
    if rows.len() < 2 {
        return Err(format!(
            "{path}: a bounds table needs a row of column labels and at least one row"
        ));
    }
    let (n0, head, k0) = &rows[0];
    if *k0 < 2 {
        return Err(format!(
            "{path}, line {n0}: the first row is the corner label and at least one column label"
        ));
    }
    if k0 - 1 > MAX_TABLE_SIDE || rows.len() - 1 > MAX_TABLE_SIDE {
        return Err(format!("{path}: more than {MAX_TABLE_SIDE} rows or columns"));
    }
    let head = head.as_ref().expect("at most MAX_TABLE_SIDE + 1 tokens");
    let (corner, cols) = (head[0].clone(), head[1..].to_vec());
    let mut out = Vec::with_capacity(rows.len() - 1);
    for (n, toks, k) in &rows[1..] {
        let at = format!("{path}, line {n}");
        if *k != cols.len() + 1 {
            return Err(format!(
                "{at}: {} cells, the first row has {} column labels",
                k - 1,
                cols.len()
            ));
        }
        let toks = toks.as_ref().expect("as many tokens as the head");
        let mut cells = Vec::with_capacity(cols.len());
        for (j, t) in toks[1..].iter().enumerate() {
            cells.push(parse_cell(t).map_err(|e| format!("{at}, column {}: {e}", j + 1))?);
        }
        out.push((toks[0].clone(), cells));
    }
    let labels = std::iter::once(&corner).chain(&cols).chain(out.iter().map(|r| &r.0));
    for lab in labels {
        if lab.chars().count() > MAX_LABEL {
            let head: String = lab.chars().take(20).collect();
            return Err(format!(
                "{path}: label {} is longer than {MAX_LABEL} characters",
                py_ascii(&head)
            ));
        }
    }
    let rows_seen: std::collections::HashSet<&String> = out.iter().map(|r| &r.0).collect();
    let cols_seen: std::collections::HashSet<&String> = cols.iter().collect();
    if rows_seen.len() != out.len() || cols_seen.len() != cols.len() {
        return Err(format!("{path}: two rows or two columns have the same label"));
    }
    Ok(Bounds {
        corner,
        cols,
        rows: out,
    })
}

/// The most balls in an enclosures file (`io.MAX_ENCLOSURES`).
pub const MAX_ENCLOSURES: usize = 256;

/// `io.read_enclosures`: one ball per line, `label, re, im, radius` in exact decimals, a positive radius.
pub fn read_enclosures(path: &str, raw: &[u8]) -> Result<Vec<Ball>, String> {
    let text = text(raw, path)?;
    let rows = table_head(&text, MAX_ENCLOSURES + 1, 4); // enough to see a file too long
    if rows.is_empty() {
        return Err(format!("{path}: no enclosures"));
    }
    if rows.len() > MAX_ENCLOSURES {
        return Err(format!("{path}: more than {MAX_ENCLOSURES} enclosures"));
    }
    let mut out: Vec<Ball> = Vec::with_capacity(rows.len());
    for (n, toks, k) in &rows {
        let at = format!("{path}, line {n}");
        if *k != 4 {
            return Err(format!("{at}: {k} fields; write label, re, im, radius"));
        }
        let toks = toks.as_ref().expect("four tokens");
        let lab = &toks[0];
        if lab.is_empty() || lab.chars().count() > MAX_LABEL || lab.contains(':') {
            return Err(format!(
                "{at}: the label must have 1 to {MAX_LABEL} characters and no ':'"
            ));
        }
        let mut v = Vec::with_capacity(3);
        for t in &toks[1..] {
            v.push(parse_decimal(t).map_err(|e| format!("{at}: {e}"))?);
        }
        let (r, im, re) = (v.pop().unwrap(), v.pop().unwrap(), v.pop().unwrap());
        if r.signum() <= 0 {
            return Err(format!(
                "{at}: the radius must be positive (an exact value is a ball of positive radius too)"
            ));
        }
        out.push((lab.clone(), re, im, r));
    }
    let seen: std::collections::HashSet<&String> = out.iter().map(|b| &b.0).collect();
    if seen.len() != out.len() {
        return Err(format!("{path}: two enclosures have the same label"));
    }
    Ok(out)
}
