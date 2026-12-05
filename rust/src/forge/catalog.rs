//! `data.catalog`: a catalogue of cell patterns, checked before it is drawn as a mosaic (`forge/catalog.py`).
//!
//! Every pattern is simulated on the infinite plane under a Life-like rule without B0 and must be what the recipe
//! states: a still life (strict, if asked: its islands do not split into groups that are still on their own), an
//! oscillator of exactly `period`, or a ship moving by `shift` every `period` generations; with the stated population,
//! the stated number of patterns, and no two equal up to rotation and reflection. The simulation is paid from the same
//! budget as in Python, with the same refusals in the same order; then the patterns are drawn in file order.

use super::motion::parse_rule;
use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::dataio::Data;
use crate::fmath as fm;
use crate::palette::Palette;
use crate::pystr::py_ascii;
use crate::registry::Params;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Islands of a strict still life: their set partitions are all checked (21147 for 9, a Bell number).
pub const MAX_ISLANDS: usize = 9;
/// Cell-generations of simulation for the whole catalogue: a generation of n live cells counts n + 1, taken before it
/// is simulated (Python's `MAX_SIM_WORK`).
pub const MAX_SIM_WORK: i64 = 20_000_000;

type Cell = (i64, i64);
type Rule = ([bool; 9], [bool; 9]);

/// What a recipe states about its catalogue (the parameters `catalog.check` reads).
pub struct Statement<'a> {
    pub rule: &'a str,
    pub check: &'a str,
    pub period: i64,
    pub shift: &'a str,
    pub strict: bool,
    pub population: i64,
    pub count: i64,
    pub distinct: bool,
}

impl<'a> Statement<'a> {
    pub fn of(p: &'a Params) -> Self {
        Statement {
            rule: p.str("rule"),
            check: p.str("check"),
            period: p.int("period"),
            shift: p.str("shift"),
            strict: p.bool("strict"),
            population: p.int("population"),
            count: p.int("count"),
            distinct: p.bool("distinct"),
        }
    }
}

/// What is left of the simulation budget, and the budget (for the message).
pub struct Budget {
    left: i64,
    total: i64,
}

impl Budget {
    pub fn new(total: i64) -> Self {
        Budget { left: total, total }
    }

    /// `catalog._spend`: take one generation of `cells` live cells.
    fn spend(&mut self, cells: usize) -> Result<(), String> {
        self.left -= cells as i64 + 1;
        if self.left < 0 {
            return Err(format!(
                "checking the catalogue takes more than {} cell-generations of simulation; check fewer or smaller \
                 patterns, or a shorter period",
                self.total
            ));
        }
        Ok(())
    }
}

/// One generation on the infinite plane: sorted distinct live cells in, sorted live cells out. Each live cell adds
/// itself (as a mark) and its 8 neighbours (as counts) to a list that is sorted and read run by run, so that a live
/// cell without live neighbours is still looked at (S0).
pub fn step(cells: &[Cell], rule: &Rule) -> Vec<Cell> {
    let mut near: Vec<(Cell, bool)> = Vec::with_capacity(cells.len() * 9);
    for &(x, y) in cells {
        near.push(((x, y), true));
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx != 0 || dy != 0 {
                    near.push(((x + dx, y + dy), false));
                }
            }
        }
    }
    near.sort_unstable();
    let mut out = Vec::new();
    let mut i = 0;
    while i < near.len() {
        let c = near[i].0;
        let (mut n, mut alive) = (0usize, false);
        while i < near.len() && near[i].0 == c {
            if near[i].1 {
                alive = true;
            } else {
                n += 1;
            }
            i += 1;
        }
        if if alive { rule.1[n] } else { rule.0[n] } {
            out.push(c);
        }
    }
    out
}

fn sorted(cells: &[Cell]) -> Vec<Cell> {
    let mut v = cells.to_vec();
    v.sort_unstable();
    v.dedup();
    v
}

/// `catalog.returns_after`: is generation g the pattern itself, for g = 1..generations.
pub fn returns_after(cells: &[Cell], rule: &Rule, generations: i64, budget: &mut Budget) -> Result<Vec<bool>, String> {
    let start = sorted(cells);
    let mut now = start.clone();
    let mut out = Vec::new();
    for _ in 0..generations {
        budget.spend(now.len())?;
        now = step(&now, rule);
        out.push(now == start);
    }
    Ok(out)
}

/// `catalog.translations`: the move (dx, dy) if generation g is the pattern moved, for g = 1..generations.
pub fn translations(
    cells: &[Cell],
    rule: &Rule,
    generations: i64,
    budget: &mut Budget,
) -> Result<Vec<Option<Cell>>, String> {
    let start = sorted(cells);
    let corner = |v: &[Cell]| {
        (
            v.iter().map(|c| c.0).min().expect("cells"),
            v.iter().map(|c| c.1).min().expect("cells"),
        )
    };
    let (x0, y0) = corner(&start);
    let norm: Vec<Cell> = start.iter().map(|&(x, y)| (x - x0, y - y0)).collect();
    let mut now = start;
    let mut out = Vec::new();
    for _ in 0..generations {
        budget.spend(now.len())?;
        now = step(&now, rule);
        if now.len() != norm.len() || now.is_empty() {
            out.push(None);
            continue;
        }
        let (nx, ny) = corner(&now);
        let same = now.iter().map(|&(x, y)| (x - nx, y - ny)).eq(norm.iter().copied());
        out.push(same.then_some((nx - x0, ny - y0)));
    }
    Ok(out)
}

/// `catalog.islands`: the 8-connected components, each sorted, in order of their first cell.
pub fn islands(cells: &[Cell]) -> Vec<Vec<Cell>> {
    let all = sorted(cells);
    let mut left: HashSet<Cell> = all.iter().copied().collect();
    let mut comps = Vec::new();
    for &c in &all {
        if !left.remove(&c) {
            continue;
        }
        let (mut comp, mut stack) = (vec![c], vec![c]);
        while let Some((x, y)) = stack.pop() {
            for dx in -1..=1 {
                for dy in -1..=1 {
                    let n = (x + dx, y + dy);
                    if left.remove(&n) {
                        comp.push(n);
                        stack.push(n);
                    }
                }
            }
        }
        comp.sort_unstable();
        comps.push(comp);
    }
    comps
}

/// `catalog._partitions` of 0..n, in Python's order: each partition of the rest, with the first item joined to each
/// group in turn, then alone in front.
fn partitions(first: usize, n: usize) -> Vec<Vec<Vec<usize>>> {
    if first == n {
        return vec![vec![]];
    }
    let mut out = Vec::new();
    for part in partitions(first + 1, n) {
        for k in 0..part.len() {
            let mut p = part.clone();
            p[k].insert(0, first);
            out.push(p);
        }
        let mut p = vec![vec![first]];
        p.extend(part);
        out.push(p);
    }
    out
}

/// `catalog.is_pseudo`: do the islands of a still life split into two or more groups that are each still?
pub fn is_pseudo(cells: &[Cell], rule: &Rule, budget: &mut Budget) -> Result<bool, String> {
    let comps = islands(cells);
    if comps.len() < 2 {
        return Ok(false);
    }
    if comps.len() > MAX_ISLANDS {
        return Err(format!(
            "strict check: {} islands, more than {MAX_ISLANDS}",
            comps.len()
        ));
    }
    for part in partitions(0, comps.len()) {
        if part.len() < 2 {
            continue;
        }
        let mut all = true;
        for group in &part {
            let cells: Vec<Cell> = group.iter().flat_map(|&i| comps[i].iter().copied()).collect();
            if !returns_after(&cells, rule, 1, budget)?[0] {
                all = false;
                break;
            }
        }
        if all {
            return Ok(true);
        }
    }
    Ok(false)
}

/// `catalog.canonical`: the smallest of the 8 rotations and reflections, each moved to start at (0, 0).
pub fn canonical(cells: &[Cell]) -> Vec<Cell> {
    let mut best: Option<Vec<Cell>> = None;
    for sx in [1, -1] {
        for sy in [1, -1] {
            for swap in [false, true] {
                let t: Vec<Cell> = cells
                    .iter()
                    .map(|&(x, y)| (if swap { y } else { x } * sx, if swap { x } else { y } * sy))
                    .collect();
                let x0 = t.iter().map(|c| c.0).min().expect("cells");
                let y0 = t.iter().map(|c| c.1).min().expect("cells");
                let mut f: Vec<Cell> = t.iter().map(|&(a, b)| (a - x0, b - y0)).collect();
                f.sort_unstable();
                if best.as_ref().is_none_or(|b| f < *b) {
                    best = Some(f);
                }
            }
        }
    }
    best.expect("8 forms")
}

/// `catalog.parse_shift`: dx,dy in ASCII digits, an optional sign each, spaces anywhere (removed first).
pub fn parse_shift(text: &str) -> Result<(i128, i128), String> {
    let t: String = text.chars().filter(|&c| c != ' ').collect();
    let num = |s: &str| {
        let d = s.strip_prefix(['+', '-']).unwrap_or(s);
        if d.is_empty() || !d.bytes().all(|b| b.is_ascii_digit()) {
            None
        } else {
            s.parse::<i128>().ok()
        }
    };
    let parsed = t.split_once(',').and_then(|(a, b)| Some((num(a)?, num(b)?)));
    let Some((dx, dy)) = parsed else {
        return Err(format!(
            "shift {}: write dx,dy, e.g. 1,1 (y grows downwards)",
            py_ascii(text)
        ));
    };
    if (dx, dy) == (0, 0) {
        return Err("shift 0,0 is an oscillator, not a ship: use check oscillator".into());
    }
    Ok((dx, dy))
}

/// `catalog.check` with `budget` cell-generations of simulation (MAX_SIM_WORK in a recipe): the refusal Python raises
/// for the first pattern that fails, if any.
pub fn check(patterns: &[Vec<(usize, usize)>], p: &Statement, budget: i64) -> Result<(), String> {
    if p.count != 0 && patterns.len() as i64 != p.count {
        return Err(format!(
            "catalogue: {} patterns, the recipe states {}",
            patterns.len(),
            p.count
        ));
    }
    let rule = parse_rule(p.rule)?;
    if p.check != "none" && rule.0[0] {
        return Err(format!(
            "rule {}: B0 rules are refused (the empty background is not still)",
            p.rule
        ));
    }
    let mut left = Budget::new(budget);
    let mut seen: HashMap<Vec<Cell>, usize> = HashMap::new();
    for (k, pat) in patterns.iter().enumerate() {
        let cells: Vec<Cell> = pat.iter().map(|&(x, y)| (x as i64, y as i64)).collect();
        let at = format!("pattern {}", k + 1);
        if p.population != 0 && cells.len() as i64 != p.population {
            return Err(format!(
                "{at}: {} live cells, the recipe states {}",
                cells.len(),
                p.population
            ));
        }
        match p.check {
            "still" => {
                if !returns_after(&cells, &rule, 1, &mut left)?[0] {
                    return Err(format!(
                        "{at}: changes after one generation of {}, not a still life",
                        p.rule
                    ));
                }
                if p.strict && is_pseudo(&cells, &rule, &mut left)? {
                    return Err(format!(
                        "{at}: a pseudo still life (its islands split into still groups), not strict"
                    ));
                }
            }
            "oscillator" => {
                let back = returns_after(&cells, &rule, p.period, &mut left)?;
                let (last, before) = back.split_last().expect("period >= 1");
                if !last || before.iter().any(|&b| b) {
                    let tail = match back.iter().position(|&b| b) {
                        Some(g) => format!(" (it returns after {})", g + 1),
                        None => " (it does not return)".to_string(),
                    };
                    return Err(format!("{at}: not of period {} under {}{tail}", p.period, p.rule));
                }
            }
            "ship" => {
                let (dx, dy) = parse_shift(p.shift)?;
                let moves = translations(&cells, &rule, p.period, &mut left)?;
                let (last, before) = moves.split_last().expect("period >= 1");
                let early = before.iter().position(|m| m.is_some()).map(|g| g + 1);
                let hit = last.is_some_and(|(x, y)| (x as i128, y as i128) == (dx, dy));
                if !hit || early.is_some() {
                    let why = match (early, last) {
                        (Some(g), _) => format!("it is already a translate after {g}"),
                        (None, Some((x, y))) => format!("after {} it is moved by ({x}, {y})", p.period),
                        (None, None) => format!("after {} it is not a translate of itself", p.period),
                    };
                    return Err(format!(
                        "{at}: not a ship of period {} moving by ({dx}, {dy}) under {}: {why}",
                        p.period, p.rule
                    ));
                }
            }
            _ => {}
        }
        if p.distinct {
            let c = canonical(&cells);
            if let Some(j) = seen.get(&c) {
                return Err(format!(
                    "{at}: the same as pattern {} up to rotation and reflection",
                    j + 1
                ));
            }
            seen.insert(c, k);
        }
    }
    Ok(())
}

/// Generator `data.catalog`: check the catalogue (see the module), then draw it as a mosaic in file order.
pub fn catalog(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Patterns(pats) = data else {
        return Err("data.catalog needs patterns".into());
    };
    check(pats, &Statement::of(p), MAX_SIM_WORK)?;
    let n = pats.len() as i64;
    let (wi, hi) = (w as i64, h as i64);
    let cols = match p.int("columns") {
        0 => 1.max(n.min(fm::floor(fm::sqrt((n * wi) as f64 / hi as f64) + 0.5) as i64)),
        c => c,
    };
    let rows = (n + cols - 1) / cols;
    let tile = (wi / cols).min(hi / rows);
    let corner = |c: &[(usize, usize)]| {
        (
            c.iter().map(|t| t.0).max().expect("cells") as i64 + 1,
            c.iter().map(|t| t.1).max().expect("cells") as i64 + 1,
        )
    };
    let side = pats
        .iter()
        .map(|c| {
            let (bw, bh) = corner(c);
            bw.max(bh)
        })
        .max()
        .expect("a pattern");
    let room = tile - 2 * p.int("padding");
    let cell = if room > 0 { room / side } else { 0 };
    if cell < 1 {
        return Err(format!(
            "data.catalog: {n} patterns of side up to {side} do not fit in {w}x{h} ({cols} columns, tiles of {tile} \
             px); give a larger size or fewer columns"
        ));
    }
    let gap = p.int("cell_gap").min(cell / 3);
    let r = ramp(pal, p.str("ramp"))?;
    let ink = r[(r.len() - 1).min((p.float("tone") * (r.len() - 1) as f64 + 0.5) as usize)] as i64;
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
    for (k, cells) in pats.iter().enumerate() {
        let k = k as i64;
        let (bw, bh) = corner(cells);
        let tx = ox + (k % cols) * tile + (tile - bw * cell).div_euclid(2);
        let ty = oy + (k / cols) * tile + (tile - bh * cell).div_euclid(2);
        for &(x, y) in cells {
            let (x0, y0) = (tx + x as i64 * cell, ty + y as i64 * cell);
            let (x1, y1) = (x0 + cell - 1 - gap, y0 + cell - 1 - gap);
            cv.rect(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(ink))
                .map_err(ce)?;
        }
    }
    Ok(cv)
}
