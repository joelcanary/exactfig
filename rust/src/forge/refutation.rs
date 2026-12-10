//! `data.refutation`: an LRAT proof that 1..n cannot be coloured, checked against a formula exactfig writes from the
//! claim before it is drawn (`forge/refutation.py`).
//!
//! The formula is the documented one (one-hot colours, then the forbidden progressions or Schur triples, in that
//! order), counted before it is written; the proof is checked by reverse unit propagation along its hints, RAT steps
//! refused, within a budget of literals looked at; the refusals are Python's, word for word. The picture: one row per
//! number, one column per slice of the added clauses, coloured by the colour its clauses mention most.

use super::coloring::parse_lengths;
use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::dataio::{Data, Step};
use crate::palette::Palette;
use crate::registry::Params;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Clauses: the formula is built in memory before the proof is read against it.
pub const MAX_FORMULA: u64 = 4_000_000;
/// Literals the check looks at: every added clause and every hint clause, in full.
pub const MAX_CHECK_WORK: u64 = 500_000_000;

/// `refutation.formula_size`: the number of clauses `formula` writes, counted without writing them.
pub fn formula_size(check: &str, ks: &[i64], r: usize, n: usize, distinct: bool) -> u64 {
    let n = n as i64;
    let mut count = n as u64;
    if check == "ap" {
        for c in 0..r {
            let k = if ks.len() > 1 { ks[c] } else { ks[0] };
            for d in 1..n {
                let m = n - (k - 1) * d;
                if m < 1 {
                    break;
                }
                count += m as u64;
            }
        }
    } else if check == "schur" {
        for x in 1..=n {
            count += r as u64 * (n - 2 * x + 1 - distinct as i64).max(0) as u64;
        }
    }
    count
}

/// `refutation.formula`: the clauses, in the documented order, of "1..n can be coloured with r colours under `check`".
pub fn formula(check: &str, ks: &[i64], r: usize, n: usize, distinct: bool) -> Result<Vec<Vec<i64>>, String> {
    let size = formula_size(check, ks, r, n, distinct);
    if size > MAX_FORMULA {
        return Err(format!(
            "the formula of the claim on 1..{n} with {r} colours would have {size} clauses (more than {MAX_FORMULA})"
        ));
    }
    let (ri, ni) = (r as i64, n as i64);
    let x = |i: i64, c: i64| (i - 1) * ri + c + 1;
    let mut out: Vec<Vec<i64>> = Vec::with_capacity(size as usize);
    for i in 1..=ni {
        out.push((0..ri).map(|c| x(i, c)).collect());
    }
    match check {
        "ap" => {
            for c in 0..ri {
                let k = if ks.len() > 1 { ks[c as usize] } else { ks[0] };
                for d in 1..ni {
                    for a in 1..=ni - (k - 1) * d {
                        out.push((0..k).map(|j| -x(a + j * d, c)).collect());
                    }
                }
            }
        }
        "schur" => {
            for a in 1..=ni {
                for y in a + distinct as i64..=ni - a {
                    let mut members = vec![a, y, a + y];
                    members.sort_unstable();
                    members.dedup();
                    for c in 0..ri {
                        out.push(members.iter().map(|&i| -x(i, c)).collect());
                    }
                }
            }
        }
        _ => {
            return Err(format!(
                "check {}: a refutation needs \"ap\" or \"schur\"",
                crate::pystr::py_ascii(check)
            ))
        }
    }
    Ok(out)
}

/// `refutation.check_lrat`: the index (from 1) of the step that adds the empty clause, or the message naming the first
/// step that does not check.
pub fn check_lrat(clauses: &[Vec<i64>], steps: &[Step], nvars: i64) -> Result<usize, String> {
    let mut db: HashMap<i64, &[i64]> = HashMap::with_capacity(clauses.len());
    for (i, c) in clauses.iter().enumerate() {
        db.insert(i as i64 + 1, c.as_slice());
    }
    let mut top = clauses.len() as i64;
    let mut work: u64 = 0;
    let over =
        format!("looks at more than {MAX_CHECK_WORK} literals to get this far; check it with a verified checker");
    for (k, st) in steps.iter().enumerate() {
        let k = k + 1;
        let (cid, lits, hints) = match st {
            Step::Delete(ids) => {
                for i in ids {
                    db.remove(i); // deleting can only weaken what follows: nothing to check
                }
                continue;
            }
            Step::Add(cid, lits, hints) => (*cid, lits, hints),
        };
        let at = format!("proof step {k} (clause {cid})");
        if cid <= top || db.contains_key(&cid) {
            return Err(format!(
                "{at}: clause ids must be new and above {top} (the formula has {} clauses)",
                clauses.len()
            ));
        }
        if hints.iter().any(|&h| h < 0) {
            return Err(format!(
                "{at}: a RAT step (negative hint); only reverse unit propagation is accepted"
            ));
        }
        if lits.iter().any(|&l| l == 0 || l.abs() > nvars) {
            return Err(format!("{at}: a literal outside the formula's {nvars} variables"));
        }
        work += lits.len() as u64;
        if work > MAX_CHECK_WORK {
            return Err(format!("{at}: the proof {over}"));
        }
        let mut truth: HashSet<i64> = lits.iter().map(|&l| -l).collect(); // the clause assumed false
        let mut conflict = truth.iter().any(|&l| truth.contains(&-l)); // a tautology needs no hints
        if !conflict {
            for &h in hints {
                let Some(d) = db.get(&h) else {
                    return Err(format!("{at}: hint {h} is not a clause at this point"));
                };
                work += d.len() as u64;
                if work > MAX_CHECK_WORK {
                    return Err(format!("{at}: the proof {over}"));
                }
                let (mut free, mut nfree) = (0i64, 0usize);
                for &l in d.iter() {
                    if truth.contains(&l) {
                        return Err(format!("{at}: hint {h} is already satisfied, it cannot propagate"));
                    }
                    if !truth.contains(&-l) {
                        nfree += 1;
                        free = l;
                        if nfree > 1 {
                            break;
                        }
                    }
                }
                if nfree == 0 {
                    conflict = true;
                    break;
                }
                if nfree > 1 {
                    return Err(format!("{at}: hint {h} is not unit (two or more free literals)"));
                }
                truth.insert(free);
            }
        }
        if !conflict {
            return Err(format!("{at}: its hints never reach a conflict"));
        }
        db.insert(cid, lits.as_slice());
        top = cid;
        if lits.is_empty() {
            return Ok(k);
        }
    }
    Err("the proof never adds the empty clause".into())
}

/// The added clauses of `steps` up to step `last` (from 1), in order.
pub fn added(steps: &[Step], last: usize) -> Vec<&[i64]> {
    steps[..last]
        .iter()
        .filter_map(|s| match s {
            Step::Add(_, lits, _) => Some(lits.as_slice()),
            Step::Delete(_) => None,
        })
        .collect()
}

/// For each of `cols` columns, the best kind (0..kinds) of each of `rows` rows over its slice of `added`, or None where
/// the slice does not mention the row; `cell` maps a literal to (row, kind). A slice is counted once, so a short proof
/// stretched over many columns does not recount a long clause per column (`refutation.refutation`).
pub fn column_bests(
    added: &[&[i64]],
    cols: usize,
    rows: usize,
    kinds: usize,
    cell: impl Fn(i64) -> (usize, usize),
) -> Vec<Arc<Vec<Option<usize>>>> {
    let total = added.len();
    let mut out: Vec<Arc<Vec<Option<usize>>>> = Vec::with_capacity(cols);
    let mut last = None;
    let mut cnt = vec![0u64; rows * kinds];
    for b in 0..cols {
        let j0 = b * total / cols;
        let j1 = (j0 + 1).max((b + 1) * total / cols);
        if last == Some((j0, j1)) {
            let prev = Arc::clone(out.last().expect("a column before"));
            out.push(prev);
            continue;
        }
        last = Some((j0, j1));
        cnt.iter_mut().for_each(|v| *v = 0);
        for lits in &added[j0..j1.min(total)] {
            for &l in lits.iter() {
                let (row, kind) = cell(l);
                cnt[row * kinds + kind] += 1;
            }
        }
        // Python's max(range(kinds), key=lambda c: (cnt[c], -c)): the largest count, the smallest kind on a tie
        let best = (0..rows)
            .map(|i| {
                let row = &cnt[i * kinds..(i + 1) * kinds];
                let mut b = 0;
                for c in 1..kinds {
                    if row[c] > row[b] {
                        b = c;
                    }
                }
                (row[b] > 0).then_some(b)
            })
            .collect();
        out.push(Arc::new(best));
    }
    out
}

/// Draw the proof: one row per entry of `rows`, one column per slice of the proof, the mark column at the right
/// (shared with `data.circuit_refutation`).
#[allow(clippy::too_many_arguments)]
pub fn draw_proof(
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    rows: usize,
    cell_h: usize,
    bests: &[Arc<Vec<Option<usize>>>],
    tone: &[i64],
    mark: i64,
    mark_w: usize,
    background: &str,
) -> Result<Canvas, String> {
    let mut cv = new_canvas(w, h, pal)?;
    if !background.is_empty() {
        let bg = ramp(pal, background)?[0] as i64;
        cv.rect(0.0, 0.0, (w - 1) as f64, (h - 1) as f64, Some(bg))
            .map_err(|e| e.0)?;
    }
    let oy = (h - rows * cell_h) / 2;
    for (b, best) in bests.iter().enumerate() {
        for (i, k) in best.iter().enumerate() {
            if let Some(k) = *k {
                let y0 = oy + i * cell_h;
                let y1 = if cell_h > 2 { oy + (i + 1) * cell_h - 2 } else { y0 };
                cv.rect(b as f64, y0 as f64, b as f64, y1 as f64, Some(tone[k]))
                    .map_err(|e| e.0)?;
            }
        }
    }
    cv.rect(
        (w - mark_w) as f64,
        oy as f64,
        (w - 1) as f64,
        (oy + rows * cell_h - 1) as f64,
        Some(mark),
    )
    .map_err(|e| e.0)?;
    Ok(cv)
}

/// Generator `data.refutation`: check (see the module), then the proof as numbers × proof order.
pub fn refutation(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Proof(proof) = data else {
        return Err("data.refutation needs a proof".into());
    };
    let n = p.int("length");
    if n < 1 {
        return Err("data.refutation: give `length`, the n of the claim '1..n cannot be coloured'".into());
    }
    let check = p.str("check");
    let ks = if check == "ap" {
        parse_lengths(p.str("lengths"))?
    } else {
        Vec::new()
    };
    let r = match p.int("colors") {
        0 if ks.len() > 1 => ks.len() as i64,
        c => c,
    };
    if r < 1 {
        return Err("data.refutation: give `colors` (or one length per colour)".into());
    }
    if ks.len() > 1 && ks.len() as i64 != r {
        return Err(format!(
            "lengths gives {} colours, the recipe states colors = {r}",
            ks.len()
        ));
    }
    let (nu, ru) = (n as usize, r as usize);
    let clauses = formula(check, &ks, ru, nu, p.bool("distinct"))?;
    let last = check_lrat(&clauses, &proof.steps, n * r)?;
    let added = added(&proof.steps, last);
    let want = p.int("steps");
    if want != 0 && added.len() as i64 != want {
        return Err(format!(
            "the proof adds {} clauses up to the empty one, the recipe states {want}",
            added.len()
        ));
    }
    let cell_h = h / nu;
    if cell_h < 1 || w < 4 {
        return Err(format!(
            "data.refutation: {n} numbers do not fit in {w}x{h}; give a larger size"
        ));
    }
    let rp = ramp(pal, p.str("ramp"))?;
    if ru > rp.len() {
        return Err(format!("{r} colours, the ramp '{}' has {}", p.str("ramp"), rp.len()));
    }
    let tone: Vec<i64> = (0..ru).map(|c| rp[c * rp.len() / ru] as i64).collect(); // the colours of data.coloring
    let mk = ramp(pal, p.str("mark_ramp"))?;
    let mark = mk[mk.len() / 2] as i64;
    let mark_w = (w / 128).max(1);
    let cols = w - 2 * mark_w; // at the right: a gap and the empty clause
    let bests = column_bests(&added, cols, nu, ru, |l| {
        let v = (l.unsigned_abs() - 1) as usize;
        (v / ru, v % ru)
    });
    draw_proof(pal, w, h, nu, cell_h, &bests, &tone, mark, mark_w, p.str("background"))
}
