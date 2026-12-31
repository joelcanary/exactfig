//! data.coloring: colourings of 1..n (SAT witnesses), checked against what the recipe states before they are drawn
//! (`forge/coloring.py`): no colour holds an arithmetic progression of its length (van der Waerden), or no colour holds
//! x, y and x + y (Schur). Each colouring is drawn as rows of squares, 1 at the top left.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::dataio::exact::ascii_int;
use crate::dataio::Data;
use crate::palette::Palette;
use crate::pystr::py_ascii;
use crate::registry::Params;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Steps of the progression and sum checks, for the whole file (`coloring.MAX_CHECK_WORK`).
pub const MAX_CHECK_WORK: i64 = 100_000_000;

/// `coloring._Budget`: the steps left to the checks of one file.
struct Budget {
    left: i64,
    max: i64,
}

impl Budget {
    fn spend(&mut self, k: i64) -> Result<(), String> {
        self.left -= k;
        if self.left < 0 {
            return Err(format!(
                "checking the colourings takes more than {} steps; split the file",
                self.max
            ));
        }
        Ok(())
    }
}

/// `coloring.parse_lengths`: '3' or '2,3,3,3' → [3] or [2, 3, 3, 3]; each length 1..1000.
pub fn parse_lengths(text: &str) -> Result<Vec<i64>, String> {
    let mut ks = Vec::new();
    for t in text.replace(' ', "").split(',') {
        match ascii_int(t) {
            Some(k) => ks.push(k),
            None => {
                return Err(format!(
                    "lengths {}: give one number or one per colour, e.g. 3 or 2,3,3,3",
                    py_ascii(text)
                ))
            }
        }
    }
    let ok = |k: &crate::bigint::BigInt| k.to_string().parse::<i64>().is_ok_and(|v| (1..=1000).contains(&v));
    if !ks.iter().all(ok) {
        return Err(format!("lengths {}: each length must be 1..1000", py_ascii(text)));
    }
    Ok(ks.iter().map(|k| k.to_string().parse().expect("1..1000")).collect())
}

/// The members of a sorted class, as a table up to its largest number.
fn members(cells: &[i64]) -> Vec<bool> {
    let mut s = vec![false; *cells.last().expect("a class is not empty") as usize + 1];
    for &c in cells {
        s[c as usize] = true;
    }
    s
}

/// `coloring.progression`: a k-term arithmetic progression inside the sorted `cells`, or None; every pair tried and
/// every later term looked up is a step of the budget.
fn progression(cells: &[i64], k: i64, budget: &mut Budget) -> Result<Option<Vec<i64>>, String> {
    if k <= 1 {
        return Ok(Some(vec![cells[0]]));
    }
    let s = members(cells);
    let last = cells[cells.len() - 1];
    for (i, &a) in cells.iter().enumerate() {
        for &b in &cells[i + 1..] {
            let d = b - a;
            if a + (k - 1) * d > last {
                break;
            }
            let mut j = 2;
            while j < k && s[(a + j * d) as usize] {
                j += 1;
            }
            budget.spend(j - 1)?;
            if j == k {
                return Ok(Some((0..k).map(|j| a + j * d).collect()));
            }
        }
    }
    Ok(None)
}

/// `coloring.sum_in_class`: x, y, x + y all in `cells` (x ≤ y, or x < y if distinct), or None; every pair tried is a
/// step of the budget.
fn sum_in_class(cells: &[i64], distinct: bool, budget: &mut Budget) -> Result<Option<(i64, i64)>, String> {
    let s = members(cells);
    let last = cells[cells.len() - 1];
    for (i, &x) in cells.iter().enumerate() {
        for &y in &cells[i + distinct as usize..] {
            if x + y > last {
                break;
            }
            budget.spend(1)?;
            if s[(x + y) as usize] {
                return Ok(Some((x, y)));
            }
        }
    }
    Ok(None)
}

/// `coloring.check` with a budget of `max_work` steps: the first colouring, colour and numbers that break the recipe's
/// statement.
fn check_within(colorings: &[Vec<u8>], p: &Params, max_work: i64) -> Result<(), String> {
    if p.int("count") != 0 && colorings.len() as i64 != p.int("count") {
        return Err(format!(
            "{} colourings in the file, the recipe states {}",
            colorings.len(),
            p.int("count")
        ));
    }
    let ks = if p.str("check") == "ap" {
        parse_lengths(p.str("lengths"))?
    } else {
        Vec::new()
    };
    let colors = match p.int("colors") {
        0 if ks.len() > 1 => ks.len() as i64,
        c => c,
    };
    if colors != 0 && ks.len() > 1 && ks.len() as i64 != colors {
        return Err(format!(
            "lengths gives {} colours, the recipe states colors = {colors}",
            ks.len()
        ));
    }
    let proof = p.str("proof_sha256");
    if !proof.is_empty() && !(proof.len() == 64 && proof.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))) {
        return Err("proof_sha256 must be 64 lowercase hex digits (or empty)".into());
    }
    let mut budget = Budget {
        left: max_work,
        max: max_work,
    };
    for (m, col) in colorings.iter().enumerate() {
        let at = format!("colouring {}", m + 1);
        if p.int("length") != 0 && col.len() as i64 != p.int("length") {
            return Err(format!(
                "{at}: colours 1..{}, the recipe states 1..{}",
                col.len(),
                p.int("length")
            ));
        }
        let top = *col.iter().max().expect("a colouring is not empty");
        if colors != 0 && top as i64 >= colors {
            let first = col.iter().position(|&c| c == top).expect("the largest") + 1;
            return Err(format!("{at}: colour {top} at {first}, but there are {colors} colours"));
        }
        let mut classes: BTreeMap<u8, Vec<i64>> = BTreeMap::new();
        for (i, &c) in col.iter().enumerate() {
            classes.entry(c).or_default().push(i as i64 + 1);
        }
        for (c, cells) in &classes {
            match p.str("check") {
                "ap" => {
                    let k = if ks.len() > 1 { ks[*c as usize] } else { ks[0] };
                    if let Some(ap) = progression(cells, k, &mut budget)? {
                        let text: Vec<String> = ap.iter().map(|v| v.to_string()).collect();
                        return Err(format!(
                            "{at}: colour {c} holds the {k}-term progression {}",
                            text.join(", ")
                        ));
                    }
                }
                "schur" => {
                    if let Some((x, y)) = sum_in_class(cells, p.bool("distinct"), &mut budget)? {
                        return Err(format!("{at}: colour {c} holds {x} + {y} = {}", x + y));
                    }
                }
                _ => {}
            }
        }
    }
    Ok(())
}

/// Generator data.coloring: check, then each colouring as rows of squares, 1 at the top left, `columns` numbers per
/// row (0 = all on one row), the colourings one under the other.
pub fn coloring(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Colorings(cols) = data else {
        return Err("data.coloring needs colourings".into());
    };
    check_within(cols, p, MAX_CHECK_WORK)?;
    let (wi, hi) = (w as i64, h as i64);
    let n = cols.iter().map(|c| c.len()).max().expect("a colouring") as i64;
    let ncol = cols
        .iter()
        .map(|c| 1 + *c.iter().max().expect("a number") as usize)
        .max()
        .expect("a colouring");
    let per_row = match p.int("columns") {
        0 => n,
        c => c,
    };
    let rows_each = (n + per_row - 1) / per_row;
    let sep = p.bool("separate") as i64;
    let count = cols.len() as i64;
    let total_rows = rows_each * count + (count - 1) * sep;
    let cell = (wi / per_row).min(hi / total_rows);
    if cell < 1 {
        return Err(format!(
            "data.coloring: {count} colouring(s) of up to {n} numbers in rows of {per_row} do not fit in {w}x{h}; \
             give a larger size or set `columns`"
        ));
    }
    let gap = p.int("cell_gap").min(cell / 3);
    let tones = ramp(pal, p.str("ramp"))?;
    if ncol > tones.len() {
        return Err(format!(
            "{ncol} colours, the ramp {} has {}",
            crate::json::py_str_repr(p.str("ramp")),
            tones.len()
        ));
    }
    // evenly round the ramp: on `cyc`, evenly spaced hues
    let tone: Vec<i64> = (0..ncol).map(|c| tones[c * tones.len() / ncol] as i64).collect();
    let mut cv = new_canvas(w, h, pal)?;
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        cv.rect(0.0, 0.0, (wi - 1) as f64, (hi - 1) as f64, Some(bg))
            .map_err(|e| e.0)?;
    }
    let (ox, oy) = ((wi - per_row * cell) / 2, (hi - total_rows * cell) / 2);
    let mut row0 = 0;
    for col in cols {
        for (i, &c) in col.iter().enumerate() {
            let i = i as i64;
            let x = ox + (i % per_row) * cell;
            let y = oy + (row0 + i / per_row) * cell;
            let (x1, y1) = (x + cell - 1 - gap, y + cell - 1 - gap);
            cv.rect(x as f64, y as f64, x1 as f64, y1 as f64, Some(tone[c as usize]))
                .map_err(|e| e.0)?;
        }
        row0 += rows_each + sep;
    }
    Ok(cv)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_has_a_budget() {
        // tests/test_tricol_inputs.py: 2 pairs are tried in 00110011 (no 3-term progression in a colour)
        let mut b = Budget { left: 1, max: 1 };
        assert_eq!(progression(&[1, 2, 5, 6], 3, &mut b), Ok(None));
        assert_eq!(
            progression(&[3, 4, 7, 8], 3, &mut b).unwrap_err(),
            "checking the colourings takes more than 1 steps; split the file"
        );
        let mut b = Budget { left: 2, max: 2 };
        for cells in [[1, 2, 5, 6], [3, 4, 7, 8]] {
            assert_eq!(progression(&cells, 3, &mut b), Ok(None));
        }
    }
}
