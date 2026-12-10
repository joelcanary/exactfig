//! `data.circuit_refutation`: an LRAT proof that no circuit of s two-input gates computes a function, checked against
//! a formula exactfig writes from the claim before it is drawn (`forge/circuit_refutation.py`).
//!
//! The formula is the documented one: for each gate, the pair of earlier nodes it reads, its operation and its value on
//! every input row; then the last gate equals the function on every row. The proof is checked as in `data.refutation`
//! (same checker, same budget), and drawn with one row per gate, each column coloured by the kind of variable (pair,
//! operation, value) its slice of the proof mentions most.

use super::circuit::target;
use super::ramp;
use super::refutation::{added, check_lrat, column_bests, draw_proof, MAX_FORMULA};
use crate::canvas::Canvas;
use crate::dataio::Data;
use crate::palette::Palette;
use crate::registry::Params;
use std::sync::Arc;

/// One gate's block of variables: its pairs (j, k) with their variable, in lexicographic order, its operation
/// variables op00..op11, and its value on each input row.
struct Block {
    sel: Vec<((usize, usize), i64)>,
    ops: [i64; 4],
    vals: Vec<i64>,
}

/// `circuit_refutation.layout`: the blocks of gates 1..s and the number of variables.
fn layout(n: usize, s: usize) -> (Vec<Block>, i64) {
    let (mut out, mut v) = (Vec::with_capacity(s), 1i64);
    for a in 1..=s {
        let mut sel = Vec::new();
        for j in 1..n + a {
            for k in j + 1..n + a {
                sel.push(((j, k), v));
                v += 1;
            }
        }
        let ops = [v, v + 1, v + 2, v + 3];
        v += 4;
        let vals: Vec<i64> = (v..v + (1i64 << n)).collect();
        v += 1i64 << n;
        out.push(Block { sel, ops, vals });
    }
    (out, v - 1)
}

/// The formula, its number of variables, and the gate (1..s) and kind (0 pair, 1 operation, 2 value) of each variable.
pub type Formula = (Vec<Vec<i64>>, i64, Vec<usize>, Vec<usize>);

/// `circuit_refutation.formula`: the clauses in the documented order for "some circuit of s gates on n inputs has its
/// last gate equal to f" (`f` the truth table, bit t on input row t).
pub fn formula(n: usize, s: usize, f: &[u64]) -> Result<Formula, String> {
    if n < 2 || s < 1 {
        return Err("a circuit claim needs at least 2 inputs (a gate reads two distinct nodes) and 1 gate".into());
    }
    let (blocks, nvars) = layout(n, s);
    let rows = 1usize << n;
    let count: u64 = blocks.iter().map(|b| (b.sel.len() * rows * 8) as u64).sum();
    if count > MAX_FORMULA {
        return Err(format!(
            "the formula for {n} inputs and {s} gates would have about {count} clauses (more than {MAX_FORMULA})"
        ));
    }
    // (constant, variable) of node v on row t: a constant for an input, the value variable for a gate
    let node = |v: usize, t: usize| -> (Option<u8>, Option<i64>) {
        if v <= n {
            (Some((t >> (v - 1) & 1) as u8), None)
        } else {
            (None, Some(blocks[v - n - 1].vals[t]))
        }
    };
    let mut out: Vec<Vec<i64>> = blocks.iter().map(|b| b.sel.iter().map(|e| e.1).collect()).collect();
    for b in &blocks {
        for &((j, k), sv) in &b.sel {
            for t in 0..rows {
                let (cj, vj) = node(j, t);
                let (ck, vk) = node(k, t);
                for pq in 0..4u8 {
                    let (p, q) = (pq >> 1, pq & 1);
                    if cj.is_some_and(|c| c != p) || ck.is_some_and(|c| c != q) {
                        continue; // [j ≠ p] or [k ≠ q] is true: no clause
                    }
                    let mut body = vec![-sv];
                    if let Some(vj) = vj {
                        body.push(if p == 0 { vj } else { -vj }); // [j ≠ p]
                    }
                    if let Some(vk) = vk {
                        body.push(if q == 0 { vk } else { -vk });
                    }
                    let op = b.ops[pq as usize];
                    let mut one = body.clone();
                    one.extend([-b.vals[t], op]);
                    body.extend([b.vals[t], -op]);
                    out.push(one);
                    out.push(body);
                }
            }
        }
    }
    let last = &blocks[s - 1].vals;
    for (t, &v) in last.iter().enumerate() {
        out.push(vec![if f[t / 64] >> (t % 64) & 1 == 1 { v } else { -v }]);
    }
    let (mut gate, mut kind) = (vec![0usize; nvars as usize + 1], vec![0usize; nvars as usize + 1]);
    for (a, b) in blocks.iter().enumerate() {
        for &(_, v) in &b.sel {
            (gate[v as usize], kind[v as usize]) = (a + 1, 0);
        }
        for &v in &b.ops {
            (gate[v as usize], kind[v as usize]) = (a + 1, 1);
        }
        for &v in &b.vals {
            (gate[v as usize], kind[v as usize]) = (a + 1, 2);
        }
    }
    Ok((out, nvars, gate, kind))
}

/// Generator `data.circuit_refutation`: check (see the module), then the proof as gates × proof order.
pub fn circuit_refutation(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Proof(proof) = data else {
        return Err("data.circuit_refutation needs a proof".into());
    };
    let (n, s) = (p.int("inputs"), p.int("gates"));
    if n < 1 || s < 1 {
        return Err("data.circuit_refutation: give `inputs` and `gates`, the n and s of the claim".into());
    }
    let (n, s) = (n as usize, s as usize);
    let f = target(p.str("function"), n)?;
    let (clauses, nvars, gate, kind) = formula(n, s, &f)?;
    let last = check_lrat(&clauses, &proof.steps, nvars)?;
    let added = added(&proof.steps, last);
    let want = p.int("steps");
    if want != 0 && added.len() as i64 != want {
        return Err(format!(
            "the proof adds {} clauses up to the empty one, the recipe states {want}",
            added.len()
        ));
    }
    let cell_h = h / s;
    if cell_h < 1 || w < 4 {
        return Err(format!(
            "data.circuit_refutation: {s} gates do not fit in {w}x{h}; give a larger size"
        ));
    }
    let rp = ramp(pal, p.str("ramp"))?;
    let tone: Vec<i64> = (0..3).map(|c| rp[c * rp.len() / 3] as i64).collect();
    let mk = ramp(pal, p.str("mark_ramp"))?;
    let mark = mk[mk.len() / 2] as i64;
    let mark_w = (w / 128).max(1);
    let cols = w - 2 * mark_w;
    let bests = column_bests(&added, cols, s, 3, |l| {
        let v = l.unsigned_abs() as usize;
        (gate[v] - 1, kind[v])
    });
    draw_proof(pal, w, h, s, cell_h, &bests, &tone, mark, mark_w, p.str("background"))
}
