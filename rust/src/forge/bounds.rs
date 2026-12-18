//! `data.bounds`: a table of exact values and bounds (Ramsey, van der Waerden numbers…), checked before it is drawn
//! (`forge/bounds.py`).
//!
//! Each cell is the set of integers it allows, lo ≤ x ≤ hi with an open end where nothing is known, on integers of any
//! size. The checks are Python's, in Python's order and with its messages: the stated shape and counts, labels the
//! 3×5 font draws, values that never decrease along rows or columns, symmetry, and the cells a caption states. Cells
//! are coloured by kind and carry their value in the font; a legend names the kinds present.

use super::annotate::{in_font, text, text_width};
use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::dataio::{Bounds, Data};
use crate::palette::Palette;
use crate::pystr::{py_ascii, strip};
use crate::registry::Params;
use std::collections::BTreeSet;
use std::sync::Arc;

/// The longest cell, in digits (a few characters more for the sign and the range).
pub const MAX_DIGITS: usize = 4000;
/// The kinds of cell in their order along the ramp, then the unknown ones (`bounds.KINDS` + "unknown").
const KINDS: [&str; 5] = ["lower", "exact", "range", "upper", "unknown"];
/// `bounds.NAMES`, in the order of KINDS.
pub(crate) const NAMES: [&str; 5] = ["LOWER BOUND", "EXACT", "RANGE", "UPPER BOUND", "UNKNOWN"];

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
    fn same(&self, o: &Cell) -> bool {
        self.lo == o.lo && self.hi == o.hi
    }
}

/// The end of `-?[0-9]+` at the start of b[i..], if it is there.
fn int_end(b: &[u8], i: usize) -> Option<usize> {
    let j = i + (b.get(i) == Some(&b'-')) as usize;
    let k = j + b[j..].iter().take_while(|c| c.is_ascii_digit()).count();
    (k > j).then_some(k)
}

fn int_of(t: &str) -> BigInt {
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

/// `bounds._shown`: `s` as ascii() writes it, without the quotes.
fn shown(s: &str) -> String {
    let q = py_ascii(s);
    q[1..q.len() - 1].to_string()
}

/// `bounds._can_precede`: some value allowed by a is ≤ some value allowed by b.
fn can_precede(a: &Cell, b: &Cell) -> bool {
    match (&a.lo, &b.hi) {
        (Some(lo), Some(hi)) => lo <= hi,
        _ => true,
    }
}

type Claim = (String, String, Cell);

/// A row or column the monotone check walks: its name, and (label, cell) along it.
type Line<'a> = (String, Vec<(&'a String, &'a Option<Cell>)>);

/// `bounds.parse_claims`: `row,col:cell; …`.
pub fn parse_claims(text: &str) -> Result<Vec<Claim>, String> {
    let mut out = Vec::new();
    for item in text.split(';').map(strip) {
        if item.is_empty() {
            continue;
        }
        let (rc, cell) = match item.split_once(':') {
            Some((a, b)) => (a, Some(b)),
            None => (item, None),
        };
        let parts: Vec<&str> = rc.split(',').map(strip).collect();
        let Some(cell) = cell.filter(|_| parts.len() == 2 && parts.iter().all(|x| !x.is_empty())) else {
            return Err(format!(
                "claim {}: write row,column:cell, e.g. 5,3:>2173",
                py_ascii(item)
            ));
        };
        let Some(c) = parse_cell(cell)? else {
            return Err(format!("claim {}: the cell is empty", py_ascii(item)));
        };
        out.push((parts[0].to_string(), parts[1].to_string(), c));
    }
    Ok(out)
}

fn label_of(c: &Option<Cell>, empty: &'static str) -> String {
    c.as_ref().map_or(empty.to_string(), |c| c.text.clone())
}

/// `bounds.check`: the checks of the module; the counts by kind, in the order of KINDS.
fn check(tab: &Bounds, p: &Params) -> Result<[usize; 5], String> {
    let (rows, cols) = (&tab.rows, &tab.cols);
    let want = p.int("rows");
    if want != 0 && rows.len() as i64 != want {
        return Err(format!("the table has {} rows, the recipe states {want}", rows.len()));
    }
    let want = p.int("columns");
    if want != 0 && cols.len() as i64 != want {
        return Err(format!(
            "the table has {} columns, the recipe states {want}",
            cols.len()
        ));
    }
    for lab in std::iter::once(&tab.corner)
        .chain(cols)
        .chain(rows.iter().map(|r| &r.0))
    {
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
    let mut counts = [0usize; 5];
    for c in rows.iter().flat_map(|r| r.1.iter().flatten()) {
        counts[c.kind()] += 1;
    }
    let bounded = counts[0] + counts[2] + counts[3];
    let want = p.int("exact");
    if want >= 0 && counts[1] as i64 != want {
        return Err(format!("{} exact cells, the recipe states {want}", counts[1]));
    }
    let want = p.int("bounded");
    if want >= 0 && bounded as i64 != want {
        return Err(format!(
            "{bounded} cells are bounds or ranges, the recipe states {want}"
        ));
    }
    let mono = p.str("monotone");
    let mut lines: Vec<Line> = Vec::new();
    if mono == "rows" || mono == "both" {
        for (lab, cells) in rows {
            lines.push((format!("row {lab}"), cols.iter().zip(cells).collect()));
        }
    }
    if mono == "columns" || mono == "both" {
        for (j, col) in cols.iter().enumerate() {
            lines.push((
                format!("column {col}"),
                rows.iter().map(|(lab, cells)| (lab, &cells[j])).collect(),
            ));
        }
    }
    for (name, line) in &lines {
        let line: Vec<(&String, &Cell)> = line
            .iter()
            .filter_map(|(lab, c)| c.as_ref().map(|c| (*lab, c)))
            .collect();
        for i in 0..line.len() {
            for j in i + 1..line.len() {
                if !can_precede(line[i].1, line[j].1) {
                    return Err(format!(
                        "{name}: {} at {} cannot come before {} at {} if the values do not decrease",
                        line[i].1.text, line[i].0, line[j].1.text, line[j].0
                    ));
                }
            }
        }
    }
    if p.bool("symmetric") {
        if rows.iter().map(|r| &r.0).ne(cols.iter()) {
            return Err("a symmetric table has its column labels as row labels, in the same order".into());
        }
        for i in 0..rows.len() {
            for j in i + 1..rows.len() {
                let (a, b) = (&rows[i].1[j], &rows[j].1[i]);
                let differ = match (a, b) {
                    (Some(a), Some(b)) => !a.same(b),
                    (None, None) => false,
                    _ => true,
                };
                if differ {
                    let (li, lj) = (&rows[i].0, &rows[j].0);
                    return Err(format!(
                        "cell ({li}, {lj}) is {} but ({lj}, {li}) is {}",
                        label_of(a, "empty"),
                        label_of(b, "empty")
                    ));
                }
            }
        }
    }
    for (r, c, want) in parse_claims(p.str("claims"))? {
        let ri = rows.iter().position(|(lab, _)| *lab == r);
        let cj = cols.iter().position(|lab| *lab == c);
        let (Some(ri), Some(cj)) = (ri, cj) else {
            let (what, which) = if ri.is_none() { ("row", &r) } else { ("column", &c) };
            return Err(format!(
                "claim {},{}: the table has no {what} {}",
                shown(&r),
                shown(&c),
                py_ascii(which)
            ));
        };
        let got = &rows[ri].1[cj];
        if !got.as_ref().is_some_and(|g| g.same(&want)) {
            return Err(format!(
                "claim {r},{c}:{}: the table says {} there",
                want.text,
                label_of(got, "nothing")
            ));
        }
    }
    Ok(counts)
}

fn rect(cv: &mut Canvas, x0: i64, y0: i64, x1: i64, y1: i64, c: i64) -> Result<(), String> {
    cv.rect(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(c))
        .map(|_| ())
        .map_err(|e| e.0)
}

/// Generator data.bounds: check, then the table: column labels on top, row labels on the left, one coloured cell per
/// entry with its value written in it, and the legend of the kinds present underneath.
pub fn bounds(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Bounds(tab) = data else {
        return Err("data.bounds needs a bounds table".into());
    };
    let counts = check(tab, p)?;
    // `bounds.layout`: one width per column, the row-label column, a cell height
    let s = p.int("text_size");
    let pad = s + 1;
    let tw = |t: &str| text_width(t, s);
    let colw: Vec<i64> = (tab.cols.iter().enumerate())
        .map(|(j, c)| {
            let cells = tab.rows.iter().filter_map(|r| r.1[j].as_ref());
            cells.map(|x| tw(&x.text)).fold(tw(c), i64::max) + 2 * pad
        })
        .collect();
    let labw = tab.rows.iter().map(|r| tw(&r.0)).fold(tw(&tab.corner), i64::max) + 2 * pad;
    let ch = 5 * s + 2 * pad;
    let table_w = labw + colw.iter().map(|cw| cw + 1).sum::<i64>();
    let table_h = (tab.rows.len() as i64 + 1) * (ch + 1) - 1;
    // `bounds._legend`
    let (present, legw): (Vec<usize>, i64) = if p.bool("legend") {
        let present: Vec<usize> = (0..5).filter(|&k| counts[k] > 0).collect();
        let w: i64 = present.iter().map(|&k| 5 * s + 2 * s + tw(NAMES[k])).sum();
        let n = present.len() as i64;
        (present, w + 4 * s * (n - 1))
    } else {
        (vec![], 0)
    };
    let width = table_w.max(legw);
    let height = table_h + if present.is_empty() { 0 } else { ch + 1 };
    let (wi, hi) = (w as i64, h as i64);
    if width > wi || height > hi {
        return Err(format!(
            "the table needs {width} × {height} pixels at text_size {s}; give a larger size or a smaller text_size"
        ));
    }
    let r = ramp(pal, p.str("ramp"))?;
    let mut colour = [0i64; 5];
    for (i, c) in colour.iter_mut().take(4).enumerate() {
        *c = r[i * r.len() / 4] as i64;
    }
    let grid = ramp(pal, p.str("grid_ramp"))?;
    colour[4] = grid[grid.len() / 2] as i64;
    let ink = ramp(pal, p.str("text_ramp"))?[0] as i64;
    let label = ramp(pal, p.str("label_ramp"))?[0] as i64;
    let mut cv = new_canvas(w, h, pal)?;
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        rect(&mut cv, 0, 0, wi - 1, hi - 1, bg)?;
    }
    let (ox, oy) = ((wi - width).div_euclid(2), (hi - height).div_euclid(2));
    text(&mut cv, ox + pad, oy + pad, &tab.corner, s, label)?;
    let mut xs = Vec::with_capacity(colw.len());
    let mut x = ox + labw + 1;
    for cw in &colw {
        xs.push(x);
        x += cw + 1;
    }
    for (j, c) in tab.cols.iter().enumerate() {
        text(&mut cv, xs[j] + (colw[j] - tw(c)).div_euclid(2), oy + pad, c, s, label)?;
    }
    for (i, (lab, cells)) in tab.rows.iter().enumerate() {
        let y = oy + (i as i64 + 1) * (ch + 1);
        text(&mut cv, ox + pad, y + pad, lab, s, label)?;
        for (j, c) in cells.iter().enumerate() {
            let Some(c) = c else { continue };
            let cw = colw[j];
            rect(&mut cv, xs[j], y, xs[j] + cw - 1, y + ch - 1, colour[c.kind()])?;
            text(
                &mut cv,
                xs[j] + (cw - tw(&c.text)).div_euclid(2),
                y + pad,
                &c.text,
                s,
                ink,
            )?;
        }
    }
    if !present.is_empty() {
        let y = oy + table_h + 1 + pad;
        let mut x = ox;
        for &k in &present {
            rect(&mut cv, x, y, x + 5 * s - 1, y + 5 * s - 1, colour[k])?;
            x += 5 * s + 2 * s;
            text(&mut cv, x, y, NAMES[k], s, label)?;
            x += tw(NAMES[k]) + 4 * s;
        }
    }
    Ok(cv)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn allows(c: &Cell, x: i64) -> bool {
        let x = BigInt::from_i64(x);
        c.lo.as_ref().is_none_or(|lo| *lo <= x) && c.hi.as_ref().is_none_or(|hi| x <= *hi)
    }

    #[test]
    fn cell_grammar_by_membership() {
        type Case = (&'static str, fn(i64) -> bool);
        let want: [Case; 11] = [
            ("9", |x| x == 9),
            (">170", |x| x > 170),
            (">=171", |x| x >= 171),
            ("\u{2265}171", |x| x >= 171),
            ("< 46", |x| x < 46),
            ("<=45", |x| x <= 45),
            ("\u{2264} 45", |x| x <= 45),
            ("43 .. 46", |x| (43..=46).contains(&x)),
            ("-5..-3", |x| (-5..=-3).contains(&x)),
            ("?", |_| true),
            ("-3", |x| x == -3),
        ];
        for (t, f) in want {
            let c = parse_cell(t).unwrap().unwrap();
            assert!((-10..300).all(|x| allows(&c, x) == f(x)), "{t}");
        }
        assert_eq!(parse_cell(" > 170 ").unwrap().unwrap().text, ">170");
        assert_eq!(parse_cell("-0").unwrap().unwrap().lo, Some(BigInt::zero()));
        assert!(parse_cell("").unwrap().is_none() && parse_cell(" - ").unwrap().is_none());
        let kinds: Vec<&str> = ["9", ">9", "<9", "8..9", "?"]
            .iter()
            .map(|t| parse_cell(t).unwrap().unwrap().kind_name())
            .collect();
        assert_eq!(kinds, ["exact", "lower", "upper", "range", "unknown"]);
        for bad in [
            "9.5", "> =3", ">  3", "3..2", "abc", ">", "1,048", "1e3", "=9", "1 2", "--1", "1..2..3", "\u{663}",
        ] {
            assert!(parse_cell(bad).is_err(), "{bad}");
        }
        assert_eq!(parse_cell("3..2").unwrap_err(), "the range 3..2 is empty");
    }
}
