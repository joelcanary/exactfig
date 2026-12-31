//! data.table: a chart of a table of records (`forge/table.py`): filter, group in time, compare, check the claims, draw.

use super::annotate::{in_font, text, text_width};
use super::{line, new_canvas, ramp, rect};
use crate::canvas::Canvas;
use crate::dataio::records::Table;
use crate::dataio::values::{check_claims, conditions, date, matches, moment, number, Fact};
use crate::dataio::Data;
use crate::fmath::{self as fm, py_repr};
use crate::palette::Palette;
use crate::pystr::{py_ascii, strip};
use crate::registry::Params;
use std::collections::BTreeMap;
use std::sync::Arc;

const MAX_SERIES: usize = 8;
const MAX_BINS: i64 = 100_000;
const MAX_VALUE: f64 = 1e300;
const MISSING: [&str; 8] = ["", "nan", "NaN", "NAN", "NA", "na", "null", "None"];
/// Seconds between the marks of a time axis: 1 s to 30 s, minutes, hours, then days (`table.TIME_STEPS`).
const TIME_STEPS: [i64; 17] = [
    1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200,
];
const DAY_STEPS: [i64; 19] = [
    1, 2, 7, 14, 28, 91, 182, 364, 728, 1820, 3640, 7280, 18200, 36400, 91000, 182000, 364000, 910000, 3640000,
];

type Pts = Vec<(f64, f64)>;

/// What the chart draws (`table.series`).
pub struct Series {
    pub rows: usize,
    pub time: bool,
    pub series: Vec<(String, Pts)>,
    pub claims: Vec<String>,
}

fn column(table: &Table, name: &str, what: &str) -> Result<usize, String> {
    table.columns.iter().position(|c| c == name).ok_or_else(|| {
        let known: Vec<String> = table.columns.iter().take(12).map(|c| py_ascii(c)).collect();
        format!(
            "{what}: no column {} (the table has [{}])",
            py_ascii(name),
            known.join(", ")
        )
    })
}

fn head40(s: &str) -> String {
    py_ascii(&s.chars().take(40).collect::<String>())
}

type Kept<'a> = [(usize, &'a Vec<String>)];

fn x_values(table: &Table, kept: &Kept, name: &str) -> Result<(Vec<f64>, bool), String> {
    if name.is_empty() {
        return Ok((kept.iter().map(|(k, _)| (k + 1) as f64).collect(), false));
    }
    let c = column(table, name, "x")?;
    let numbers = number(&kept[0].1[c]).is_some();
    let read = if numbers { number } else { moment };
    let mut out = Vec::with_capacity(kept.len());
    for (k, row) in kept {
        let Some(v) = read(&row[c]).filter(|v| v.abs() <= MAX_VALUE) else {
            return Err(format!(
                "x: record {}, column {}: {} is not {}",
                k + 1,
                py_ascii(name),
                head40(&row[c]),
                if numbers {
                    "a number"
                } else {
                    "a number or an ISO 8601 time"
                }
            ));
        };
        out.push(v);
    }
    Ok((out, !numbers))
}

fn y_value(cell: &str, k: usize, name: &str) -> Result<Option<f64>, String> {
    if MISSING.contains(&cell) {
        return Ok(None);
    }
    match number(cell).filter(|v| v.abs() <= MAX_VALUE) {
        Some(v) => Ok(Some(v)),
        None => Err(format!(
            "y: record {}, column {}: {} is not a number",
            k + 1,
            py_ascii(name),
            head40(cell)
        )),
    }
}

fn aggregate(vals: &[f64], agg: &str) -> f64 {
    let pick = |better: fn(f64, f64) -> bool| vals[1..].iter().fold(vals[0], |m, &v| if better(v, m) { v } else { m });
    match agg {
        "count" => vals.len() as f64,
        "min" => pick(|v, m| v < m),
        "max" => pick(|v, m| v > m),
        _ => {
            let total = vals.iter().fold(0.0, |t, v| t + v);
            if agg == "mean" {
                total / vals.len() as f64
            } else {
                total
            }
        }
    }
}

fn binned(pts: &Pts, width: f64, agg: &str) -> Result<Pts, String> {
    let mut groups: BTreeMap<i64, Vec<f64>> = BTreeMap::new();
    for (x, v) in pts {
        let k = x / width;
        if k.abs() > 1e15 {
            return Err(format!("bin {} is too narrow for x = {}", py_repr(width), py_repr(*x)));
        }
        groups.entry(fm::floor(k) as i64).or_default().push(*v);
    }
    let ends = groups.first_key_value().zip(groups.last_key_value());
    if let (Some(((&a, _), (&b, _))), "count") = (ends, agg) {
        if b - a >= MAX_BINS {
            return Err(format!(
                "more than {MAX_BINS} intervals of width {}: give a larger bin",
                py_repr(width)
            ));
        }
        for k in a..=b {
            groups.entry(k).or_default();
        }
    }
    Ok(groups
        .iter()
        .map(|(k, vals)| (*k as f64 * width, aggregate(vals, agg)))
        .collect())
}

/// `table.series`: the checks and the numbers of the chart.
pub fn series(table: &Table, p: &Params) -> Result<Series, String> {
    let mut tests = Vec::new();
    for (item, left, op, right) in conditions(p.str("where"), "where")? {
        tests.push((column(table, left, &format!("where {}", py_ascii(item)))?, op, right));
    }
    let kept: Vec<(usize, &Vec<String>)> = table
        .rows
        .iter()
        .enumerate()
        .filter(|(_, row)| tests.iter().all(|(c, op, want)| matches(&row[*c], op, want)))
        .collect();
    if kept.is_empty() {
        return Err("no record satisfies `where`: there is nothing to draw".into());
    }
    let names: Vec<&str> = p.str("y").split(',').map(strip).filter(|t| !t.is_empty()).collect();
    let (agg, bin, by) = (p.str("agg"), p.float("bin"), p.str("by"));
    if names.is_empty() && !(agg == "count" && bin > 0.0) {
        return Err("y names no column: give one, or count records with agg \"count\" and a bin".into());
    }
    if !by.is_empty() && names.len() > 1 {
        return Err("by splits one column of y into series: give a single y".into());
    }
    let (xs, time) = x_values(table, &kept, p.str("x"))?;
    let mut groups: Vec<(String, Pts)> = Vec::new();
    if !by.is_empty() || names.is_empty() {
        let b = if by.is_empty() {
            None
        } else {
            Some(column(table, by, "by")?)
        };
        let c = match names.first() {
            Some(name) => Some((column(table, name, "y")?, *name)),
            None => None,
        };
        let mut index: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for ((k, row), x) in kept.iter().zip(&xs) {
            let v = match c {
                None => Some(1.0),
                Some((c, name)) => y_value(&row[c], *k, name)?,
            };
            let label = b.map_or("records", |b| row[b].as_str());
            let g = *index.entry(label).or_insert_with(|| {
                groups.push((label.to_string(), vec![]));
                groups.len() - 1
            });
            if let Some(v) = v {
                groups[g].1.push((*x, v));
            }
        }
    } else {
        for name in names {
            let c = column(table, name, "y")?;
            if groups.iter().any(|(n, _)| n == name) {
                return Err(format!("y names the column {} twice", py_ascii(name)));
            }
            let mut pts = Vec::new();
            for ((k, row), x) in kept.iter().zip(&xs) {
                if let Some(v) = y_value(&row[c], *k, name)? {
                    pts.push((*x, v));
                }
            }
            groups.push((name.to_string(), pts));
        }
    }
    if groups.len() > MAX_SERIES {
        return Err(format!(
            "{} series is more than {MAX_SERIES}: filter with where, or choose another by",
            groups.len()
        ));
    }
    let mut facts = vec![("rows".to_string(), Fact::Int(kept.len() as i64))];
    let mut out = Vec::new();
    for (label, mut pts) in groups {
        if bin > 0.0 {
            pts = binned(&pts, bin, agg)?;
        } else {
            pts.sort_by(|a, b| a.0.partial_cmp(&b.0).expect("finite"));
        }
        if pts.is_empty() {
            return Err(format!("the series {} has no value", py_ascii(&label)));
        }
        let vals: Vec<f64> = pts.iter().map(|q| q.1).collect();
        if vals.iter().any(|v| v.abs() > MAX_VALUE) {
            return Err(format!(
                "the series {} has a value beyond {}",
                py_ascii(&label),
                py_repr(MAX_VALUE)
            ));
        }
        facts.push((format!("count({label})"), Fact::Int(vals.len() as i64)));
        for f in ["sum", "mean", "min", "max"] {
            facts.push((format!("{f}({label})"), Fact::Float(aggregate(&vals, f))));
        }
        facts.push((format!("first({label})"), Fact::Float(vals[0])));
        facts.push((format!("last({label})"), Fact::Float(vals[vals.len() - 1])));
        out.push((label, pts));
    }
    Ok(Series {
        rows: kept.len(),
        time,
        series: out,
        claims: check_claims(p.str("claims"), &facts)?,
    })
}

// ------------------------------------------------------------------------------------------------ axes

/// `table.decimal`: n · 10^k written out, exactly.
fn decimal(mut n: i64, mut k: i64) -> String {
    if n == 0 {
        return "0".into();
    }
    while n % 10 == 0 {
        n /= 10;
        k += 1;
    }
    let sign = if n < 0 { "-" } else { "" };
    let ds = n.unsigned_abs().to_string();
    if k > 6 || ds.len() as i64 + k < -5 {
        return format!("{sign}{ds}E{k}");
    }
    if k >= 0 {
        return format!("{sign}{ds}{}", "0".repeat(k as usize));
    }
    let ds = format!("{ds:0>width$}", width = (1 - k) as usize);
    let cut = ds.len() - (-k) as usize;
    format!("{sign}{}.{}", &ds[..cut], &ds[cut..])
}

/// `table.nice_step`: (m, k, m·10^k), the smallest step ≥ raw with m = 1, 2 or 5.
fn nice_step(raw: f64) -> (i64, i64, f64) {
    for k in -323..309 {
        for m in [1, 2, 5] {
            let v: f64 = format!("{m}e{k}").parse().expect("a number");
            if v >= raw && v > 0.0 {
                return (m, k, v);
            }
        }
    }
    unreachable!("a step above {raw}")
}

type Ticks = Vec<(f64, String)>;

fn number_ticks(lo: f64, hi: f64, n: i64) -> Ticks {
    let (m, k, step) = nice_step((hi - lo) / n as f64);
    let (a, b) = (lo / step, hi / step);
    if a.abs().max(b.abs()) > 1e15 {
        return vec![];
    }
    (-(fm::floor(-a) as i64)..=fm::floor(b) as i64)
        .map(|i| (i as f64 * step, decimal(i * m, k)))
        .collect()
}

fn time_ticks(lo: f64, hi: f64, n: i64) -> Ticks {
    let step = TIME_STEPS
        .into_iter()
        .chain(DAY_STEPS.map(|d| 86400 * d))
        .find(|s| (s * n) as f64 >= hi - lo)
        .unwrap_or(86400 * DAY_STEPS[DAY_STEPS.len() - 1]);
    let several = fm::floor(lo / 86400.0) != fm::floor(hi / 86400.0);
    let (a, b) = (
        -(fm::floor(-lo / step as f64) as i64),
        fm::floor(hi / step as f64) as i64,
    );
    (a..=b)
        .map(|i| {
            let (day, s) = ((i * step).div_euclid(86400), (i * step).rem_euclid(86400));
            let (y, m, d) = date(day);
            let mut clock = format!("{:02}:{:02}", s / 3600, s / 60 % 60);
            if step < 60 {
                clock += &format!(":{:02}", s % 60);
            }
            let label = if step >= 86400 {
                format!("{y:04}-{m:02}-{d:02}")
            } else if several {
                format!("{m:02}-{d:02} {clock}")
            } else {
                clock
            };
            ((i * step) as f64, label)
        })
        .collect()
}

/// `table.fitting_ticks`: the most marks (10 at most) whose labels fit side by side in `room` pixels.
fn fitting_ticks(make: fn(f64, f64, i64) -> Ticks, lo: f64, hi: f64, room: i64, s: i64) -> Ticks {
    (1..=10)
        .rev()
        .map(|n| make(lo, hi, n))
        .find(|t| !t.is_empty() && t.iter().map(|(_, l)| text_width(l, s) + 4 * s).sum::<i64>() <= room)
        .unwrap_or_default()
}

fn widened(lo: f64, hi: f64) -> (f64, f64) {
    if lo < hi {
        return (lo, hi);
    }
    let d = lo.abs().max(1.0) * 0.5;
    (lo - d, hi + d)
}

/// `table._shown`: a label in the characters of the font, at most 24 of them; `?` for one it lacks.
fn shown(label: &str) -> String {
    label
        .chars()
        .take(24)
        .map(|c| if c.is_ascii() && in_font(c) { c } else { '?' })
        .collect()
}

fn ends(v: impl Iterator<Item = f64>) -> (f64, f64) {
    v.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| (a.min(x), b.max(x)))
}

pub fn table(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Table(tab) = data else {
        return Err("data.table needs a table".into());
    };
    let got = series(tab, p)?;
    let (rows, s, log) = (&got.series, p.int("text_size"), p.str("scale") == "log");
    let mut limits = Vec::new();
    for t in p.str("limits").split(',').map(strip).filter(|t| !t.is_empty()) {
        match number(t).filter(|v| v.abs() <= MAX_VALUE) {
            Some(v) => limits.push(v),
            None => return Err(format!("limits: {} is not a number", py_ascii(t))),
        }
    }
    let values = || {
        limits
            .iter()
            .copied()
            .chain(rows.iter().flat_map(|(_, q)| q.iter().map(|v| v.1)))
    };
    if log && values().any(|v| v <= 0.0) {
        return Err("a logarithmic scale needs values above 0".into());
    }
    let ln = |v: f64| fm::log(v).expect("a positive number");
    let up = |v: f64| if log { ln(v) / ln(10.0) } else { v };
    let (mark, bin) = (p.str("mark"), p.float("bin"));
    let zero = (mark == "bars" && !log).then_some(0.0);
    let (lo, hi) = ends(values().map(up).chain(zero));
    let (y_lo, y_hi) = widened(lo, hi);
    let (lo, hi) = ends(rows.iter().flat_map(|(_, q)| q.iter().map(|v| v.0)));
    let wide = bin > 0.0 && (mark == "bars" || mark == "steps");
    let (x_lo, x_hi) = widened(lo, if wide { hi + bin } else { hi });

    let (wi, hi_px) = (w as i64, h as i64);
    let line_h = 7 * s;
    let names: Vec<String> = rows.iter().map(|(label, _)| shown(label)).collect();
    let mut legend = Vec::new();
    let mut top = 0;
    if p.bool("legend") {
        let mut x = 0;
        for t in &names {
            let need = 7 * s + text_width(t, s) + 4 * s;
            if x > 0 && x + need > wi {
                x = 0;
                top += line_h;
            }
            legend.push((x, top));
            x += need;
        }
        top += line_h;
    }
    let room = hi_px - top - line_h - 2 * s;
    let n = room.div_euclid(3 * line_h).clamp(2, 10);
    let y_ticks: Ticks = if log {
        let (a, b) = (-(fm::floor(-y_lo) as i64), fm::floor(y_hi) as i64);
        let count = (b - a + 1).max(0);
        let every = ((count + n - 1) / n).max(1);
        (a..=b)
            .filter(|k| k.rem_euclid(every) == 0)
            .map(|k| (k as f64, decimal(1, k)))
            .collect()
    } else {
        number_ticks(y_lo, y_hi, n)
    };
    let left = y_ticks.iter().map(|(_, t)| text_width(t, s)).max().unwrap_or(0) + 3 * s;
    let (x0, x1, y0, y1) = (left, wi - 1 - s, top + 2 * s, hi_px - 1 - line_h - 2 * s);
    if x1 - x0 < 15 || y1 - y0 < 15 {
        return Err(format!(
            "no room for the chart in {w} × {h} pixels at text_size {s}: give a larger size"
        ));
    }
    let px = |v: f64| x0 + fm::floor((v - x_lo) / (x_hi - x_lo) * (x1 - x0) as f64 + 0.5) as i64;
    let row = |v: f64| y1 - fm::floor((v - y_lo) / (y_hi - y_lo) * (y1 - y0) as f64 + 0.5) as i64;
    let py = |v: f64| row(up(v));

    let mut cv = new_canvas(w, h, pal)?;
    let background = p.str("background");
    if !background.is_empty() {
        rect(&mut cv, 0, 0, wi - 1, hi_px - 1, ramp(pal, background)?[0] as i64)?;
    }
    let axis_ramp = ramp(pal, p.str("axis_ramp"))?;
    let ink = ramp(pal, p.str("text_ramp"))?[0] as i64;
    let light = if background == "ink" {
        1.min(axis_ramp.len() - 1)
    } else {
        axis_ramp.len().saturating_sub(2)
    };
    let (grid, axis) = (axis_ramp[light] as i64, axis_ramp[axis_ramp.len() / 2] as i64);
    for (v, t) in &y_ticks {
        let y = row(*v);
        if p.bool("grid") {
            rect(&mut cv, x0, y, x1, y, grid)?;
        }
        let ty = (y - 2 * s).max(0).min(hi_px - 5 * s);
        text(&mut cv, x0 - 2 * s - text_width(t, s), ty, t, s, ink)?;
    }
    let make = if got.time { time_ticks } else { number_ticks };
    for (v, t) in fitting_ticks(make, x_lo, x_hi, x1 - x0 + 1, s) {
        let x = px(v);
        if p.bool("grid") {
            rect(&mut cv, x, y0, x, y1, grid)?;
        }
        rect(&mut cv, x, y1, x, y1 + s, axis)?;
        let tw = text_width(&t, s);
        text(&mut cv, (x - tw / 2).max(0).min(wi - tw), y1 + 2 * s + 1, &t, s, ink)?;
    }
    let r = ramp(pal, p.str("ramp"))?;
    let colours: Vec<i64> = (0..rows.len()).map(|i| r[i * r.len() / rows.len()] as i64).collect();
    let base = if log { y1 } else { py(0.0).max(y0).min(y1) };
    for (i, (_, pts)) in rows.iter().enumerate() {
        let pts: Vec<(i64, i64, i64)> = pts.iter().map(|&(x, v)| (px(x), py(v), px(x + bin))).collect();
        let turn = (i as i64, rows.len() as i64);
        draw(&mut cv, mark, &pts, colours[i], turn, base, p.int("marker"), bin > 0.0)?;
    }
    rect(&mut cv, x0, y0, x0, y1, axis)?;
    rect(&mut cv, x0, y1, x1, y1, axis)?;
    let limit = ramp(pal, p.str("limit_ramp"))?[0] as i64;
    for v in limits {
        let y = py(v);
        for x in (x0 + 1..=x1).step_by(6) {
            rect(&mut cv, x, y, (x + 3).min(x1), y, limit)?;
        }
    }
    for (((x, y), t), c) in legend.into_iter().zip(&names).zip(colours) {
        rect(&mut cv, x, y, x + 5 * s - 1, y + 5 * s - 1, c)?;
        text(&mut cv, x + 7 * s, y, t, s, ink)?;
    }
    Ok(cv)
}

/// `table._draw`: one series, its points (x, y, x of the end of the interval) in pixels; series i of n (`turn`), bars from
/// the row `base`.
#[allow(clippy::too_many_arguments)]
fn draw(
    cv: &mut Canvas,
    mark: &str,
    pts: &[(i64, i64, i64)],
    c: i64,
    turn: (i64, i64),
    base: i64,
    r: i64,
    binned: bool,
) -> Result<(), String> {
    let (i, n) = turn;
    if mark == "bars" {
        for &(x, y, end) in pts {
            let span = if binned { (end - x).max(1) } else { 1 };
            let a = x + span * i / n;
            let gap = (span >= 4 * n && i == n - 1) as i64;
            let b = x + span * (i + 1) / n - 1 - gap;
            rect(cv, a, y.min(base), a.max(b), y.max(base), c)?;
        }
        return Ok(());
    }
    if mark == "points" {
        for &(x, y, _) in pts {
            rect(cv, x - r, y - r, x + r, y + r, c)?;
        }
        return Ok(());
    }
    let wide = mark == "steps" && binned;
    let mut before: Option<(i64, i64)> = None;
    for &(x, y, end) in pts {
        match before {
            None => rect(cv, x, y, x, y, c)?,
            Some((bx, by)) if mark == "line" => line(cv, bx, by, x, y, c)?,
            Some((bx, by)) => {
                line(cv, bx, by, x, by, c)?;
                line(cv, x, by, x, y, c)?;
            }
        }
        if wide {
            line(cv, x, y, end, y, c)?;
        }
        before = Some((if wide { end } else { x }, y));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_are_written_out_exactly() {
        let known = [
            (0, 5, "0"),
            (15, 2, "1500"),
            (25, -2, "0.25"),
            (-5, -1, "-0.5"),
            (100, -2, "1"),
            (3, 12, "3E12"),
            (3, -9, "3E-9"),
            (123, -5, "0.00123"),
        ];
        for (n, k, t) in known {
            assert_eq!(decimal(n, k), t);
        }
    }
}
