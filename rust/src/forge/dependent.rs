//! Sets of cells in which every point has at most k neighbours, checked before they are drawn: the Rust port of
//! `data.dependent` in `exactfig/forge/dependent.py`.
//!
//! The cells of a board are the vertices of the kings graph (two cells are neighbours when they differ by at most 1 in
//! each coordinate). Before a pixel is drawn every board is checked against the recipe (k, the topology, the
//! populations, the count, distinct up to the symmetries of the board) and the first one that fails is named, with
//! Python's message. Each board is then drawn whole, framed, at its declared size.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::dataio::{Board, Data};
use crate::fmath as fm;
use crate::json::{py_int, py_int_big, py_str_repr};
use crate::palette::Palette;
use crate::pystr;
use crate::registry::Params;
use std::collections::HashMap;
use std::sync::Arc;

/// Steps that telling the boards apart may take (`dependent.MAX_CANONICAL_WORK`).
pub const MAX_CANONICAL_WORK: u64 = 100_000_000;

/// A board up to its symmetries: its sides and its smallest image.
type Key = (usize, usize, Vec<(usize, usize)>);

const OFFSETS: [(i64, i64); 8] = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)];

/// Membership of the cells of a w × h board.
struct Occupied {
    w: usize,
    bits: Vec<bool>,
}

impl Occupied {
    fn new(b: &Board) -> Occupied {
        let mut bits = vec![false; b.w * b.h];
        for &(x, y) in &b.cells {
            bits[y * b.w + x] = true;
        }
        Occupied { w: b.w, bits }
    }
    fn has(&self, x: usize, y: usize) -> bool {
        self.bits[y * self.w + x]
    }
}

/// Points of the board among the 8 neighbours of (x, y), with multiplicity on a small torus (`dependent.neighbours`).
fn neighbours(b: &Board, occ: &Occupied, x: usize, y: usize, torus: bool) -> usize {
    let (w, h) = (b.w as i64, b.h as i64);
    let mut s = 0;
    for (dx, dy) in OFFSETS {
        let (u, v) = (x as i64 + dx, y as i64 + dy);
        if torus {
            s += occ.has(u.rem_euclid(w) as usize, v.rem_euclid(h) as usize) as usize;
        } else if (0..w).contains(&u) && (0..h).contains(&v) {
            s += occ.has(u as usize, v as usize) as usize;
        }
    }
    s
}

/// (largest number of neighbours of a point, the first point in (x, y) order that has it); None for no point.
fn worst(b: &Board, torus: bool) -> Option<(usize, (usize, usize))> {
    let occ = Occupied::new(b);
    let mut best: Option<(usize, (usize, usize))> = None;
    for &(x, y) in &b.cells {
        let c = neighbours(b, &occ, x, y, torus);
        if best.is_none_or(|(m, _)| c > m) {
            best = Some((c, (x, y)));
        }
    }
    best
}

/// The rotations and reflections that keep a w × h board (`dependent._maps`), in Python's order.
fn maps(w: usize, h: usize) -> usize {
    if w == h {
        8
    } else {
        4
    }
}

fn map(i: usize, w: usize, h: usize, x: usize, y: usize) -> (usize, usize) {
    match i {
        0 => (x, y),
        1 => (w - 1 - x, y),
        2 => (x, h - 1 - y),
        3 => (w - 1 - x, h - 1 - y),
        4 => (y, x),
        5 => (w - 1 - y, x),
        6 => (y, h - 1 - x),
        _ => (w - 1 - y, h - 1 - x),
    }
}

/// The smallest image of the set under the symmetries of its board; on the torus only the translations that bring a
/// point to (0, 0) can give it (`dependent.canonical`).
fn canonical(b: &Board, torus: bool) -> Key {
    let (w, h) = (b.w, b.h);
    let mut best: Option<Vec<(usize, usize)>> = None;
    let mut t = Vec::with_capacity(b.cells.len());
    for f in 0..maps(w, h) {
        let img: Vec<(usize, usize)> = b.cells.iter().map(|&(x, y)| map(f, w, h, x, y)).collect();
        let mut shifts: Vec<(usize, usize)> = if torus && !img.is_empty() {
            img.iter().map(|&(x, y)| ((w - x) % w, (h - y) % h)).collect()
        } else {
            vec![(0, 0)]
        };
        shifts.sort_unstable();
        shifts.dedup();
        for (a, c) in shifts {
            t.clear();
            t.extend(img.iter().map(|&(x, y)| ((x + a) % w, (y + c) % h)));
            t.sort_unstable();
            if best.as_ref().is_none_or(|bst| t < *bst) {
                best = Some(t.clone());
            }
        }
    }
    (w, h, best.unwrap_or_default())
}

/// `dependent.canonical_work`.
fn canonical_work(boards: &[Board], torus: bool) -> u64 {
    boards
        .iter()
        .map(|b| {
            let n = b.cells.len() as u64;
            maps(b.w, b.h) as u64 * n * if torus { n } else { 1 }
        })
        .sum()
}

/// A number of points the recipe states: its value if it fits, and how Python prints it.
struct Stated {
    value: Option<u64>,
    text: String,
}

/// `dependent.parse_populations`.
fn parse_populations(text: &str) -> Result<Vec<Stated>, String> {
    if pystr::strip(text).is_empty() {
        return Ok(Vec::new());
    }
    let bad = || format!("populations {}: a comma-separated list of integers", py_str_repr(text));
    let joined = text.replace(' ', "");
    let mut out = Vec::new();
    for t in joined.split(',') {
        let st = match py_int(t).map_err(|_| bad())? {
            Some(v) => Stated {
                value: u64::try_from(v).ok(),
                text: v.to_string(),
            },
            None => {
                let big = py_int_big(t).map_err(|_| bad())?;
                Stated {
                    value: None,
                    text: if big.is_negative() { "-".into() } else { big.to_string() },
                }
            }
        };
        out.push(st);
    }
    if out.iter().any(|s| s.value.is_none() && s.text.starts_with('-')) {
        return Err(format!(
            "populations {}: a number of points is not negative",
            py_str_repr(text)
        ));
    }
    Ok(out)
}

/// Check the boards against the recipe (`dependent.check`): the message of the first board that fails.
fn check(boards: &[Board], p: &Params) -> Result<(), String> {
    let torus = p.str("topology") == "torus";
    let count = p.int("count");
    if count != 0 && boards.len() as i64 != count {
        return Err(format!("boards: {} boards, the recipe states {count}", boards.len()));
    }
    let pops = parse_populations(p.str("populations"))?;
    if !pops.is_empty() && pops.len() != boards.len() {
        return Err(format!(
            "boards: the recipe states {} populations for {} boards",
            pops.len(),
            boards.len()
        ));
    }
    let distinct = p.bool("distinct");
    if distinct {
        let work = canonical_work(boards, torus);
        if work > MAX_CANONICAL_WORK {
            return Err(format!(
                "boards: telling {} boards apart up to symmetry takes {work} steps, more than {MAX_CANONICAL_WORK}: \
                 set distinct to false, or give fewer or smaller boards",
                boards.len()
            ));
        }
    }
    let (k, population) = (p.int("k") as usize, p.int("population") as usize);
    let mut seen: HashMap<Key, usize> = HashMap::new();
    for (i, b) in boards.iter().enumerate() {
        let at = format!("board {} ({}x{})", i + 1, b.w, b.h);
        let n = b.cells.len();
        if population != 0 && n != population {
            return Err(format!("{at}: {n} points, the recipe states {population}"));
        }
        if let Some(s) = pops.get(i) {
            if s.value != Some(n as u64) {
                return Err(format!("{at}: {n} points, the recipe states {}", s.text));
            }
        }
        if let Some((m, (x, y))) = worst(b, torus) {
            if m > k {
                let place = if torus { "on the torus" } else { "on the board" };
                return Err(format!(
                    "{at}: the point ({x}, {y}) has {m} neighbours ({place}), more than k = {k}"
                ));
            }
        }
        if distinct {
            let c = canonical(b, torus);
            if let Some(j) = seen.get(&c) {
                let what = if torus { "torus" } else { "board" };
                return Err(format!(
                    "{at}: the same as board {} up to the symmetries of the {what}",
                    j + 1
                ));
            }
            seen.insert(c, i);
        }
    }
    Ok(())
}

/// Generator data.dependent: check the boards, then draw each whole, framed, in file order.
pub fn dependent(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Boards(boards) = data else {
        return Err("data.dependent needs boards".into());
    };
    check(boards, p)?;
    let n = boards.len() as i64;
    let (wi, hi) = (w as i64, h as i64);
    let cols = match p.int("columns") {
        0 => 1.max(n.min(fm::floor(fm::sqrt((n * wi) as f64 / hi as f64) + 0.5) as i64)),
        c => c,
    };
    let rows = (n + cols - 1) / cols;
    let tile = (wi / cols).min(hi / rows);
    let side = boards.iter().map(|b| b.w.max(b.h)).max().unwrap_or(0) as i64;
    let frame = p.bool("frame") as i64;
    let room = tile - 2 * p.int("padding") - 2 * frame;
    let cell = if room > 0 { room / side } else { 0 };
    if cell < 1 {
        return Err(format!(
            "data.dependent: {n} boards of side up to {side} do not fit in {w}x{h} ({cols} columns, tiles of {tile} \
             px); give a larger size or fewer columns"
        ));
    }
    let gap = p.int("cell_gap").min(cell / 3);
    let r = ramp(pal, p.str("ramp"))?;
    let ink = r[(r.len() - 1).min((p.float("tone") * (r.len() - 1) as f64 + 0.5) as usize)] as i64;
    let fr = ramp(pal, p.str("frame_ramp"))?;
    let edge = fr[fr.len() / 2] as i64;
    let bg = match p.str("background") {
        "" => None,
        name => Some(ramp(pal, name)?[0] as i64),
    };
    let mut cv = new_canvas(w, h, pal)?;
    let ce = |e: crate::canvas::CanvasError| e.0;
    if let Some(bg) = bg {
        cv.rect(0.0, 0.0, (w - 1) as f64, (h - 1) as f64, Some(bg))
            .map_err(ce)?;
    }
    let (ox, oy) = ((wi - cols * tile).div_euclid(2), (hi - rows * tile).div_euclid(2));
    for (k, b) in boards.iter().enumerate() {
        let (k, bw, bh) = (k as i64, b.w as i64, b.h as i64);
        let tx = ox + (k % cols) * tile + (tile - bw * cell).div_euclid(2);
        let ty = oy + (k / cols) * tile + (tile - bh * cell).div_euclid(2);
        if frame == 1 {
            let (x0, y0, x1, y1) = (tx - 1, ty - 1, tx + bw * cell - gap, ty + bh * cell - gap);
            for (a, b_, c, d) in [(x0, y0, x1, y0), (x0, y1, x1, y1), (x0, y0, x0, y1), (x1, y0, x1, y1)] {
                cv.line(a as f64, b_ as f64, c as f64, d as f64, Some(edge))
                    .map_err(ce)?;
            }
        }
        for &(x, y) in &b.cells {
            let (x0, y0) = (tx + x as i64 * cell, ty + y as i64 * cell);
            let (x1, y1) = (x0 + cell - 1 - gap, y0 + cell - 1 - gap);
            cv.rect(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(ink))
                .map_err(ce)?;
        }
    }
    Ok(cv)
}
