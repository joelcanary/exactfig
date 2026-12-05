//! `data.pratt`: a Pratt certificate of primality, checked before it is drawn (`forge/pratt.py`).
//!
//! Lucas's converse of Fermat: p is prime when some g has order exactly p − 1 modulo p. Every line of the certificate
//! is checked in exact integer arithmetic (p − 1 is the product of the stated q^e, 1 ≤ g < p, g^(p−1) ≡ 1 and
//! g^((p−1)/q) ≢ 1 for each q, every q > 2 has its own line, every line is used), with the same budget for the modular
//! powers as Python and the same refusals; then the tree is drawn, root on top, discs growing with the bits.

use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::dataio::{Data, PrattLine};
use crate::fmath as fm;
use crate::palette::Palette;
use crate::pystr::{py_ascii, strip};
use crate::registry::Params;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// Nodes of the drawn tree (a prime under several parents is drawn under each).
pub const MAX_TREE: usize = 8192;
/// Steps of the modular powers for the whole file: one step is one product of two 64-bit words, a power with an
/// e-bit exponent modulo a w-word number counts e·w² (Python's `MAX_CHECK_WORK`).
pub const MAX_CHECK_WORK: i128 = 5_000_000_000;

/// g^e mod n, after taking its cost (e·w², w = 64-bit words of n) from what is left of `budget` (`pratt._power`).
fn power(g: &BigInt, e: &BigInt, n: &BigInt, left: &mut i128, budget: i128) -> Result<BigInt, String> {
    let w = n.bit_length().div_ceil(64) as i128;
    *left -= e.bit_length() as i128 * w * w;
    if *left < 0 {
        return Err(format!(
            "checking the certificate takes more than {budget} steps of modular arithmetic; draw a smaller certificate"
        ));
    }
    Ok(g.pow_mod(e, n))
}

fn shown(root: &BigInt) -> String {
    let s = root.to_string();
    if s.len() <= 60 {
        s
    } else {
        format!("{}…{}", &s[..28], &s[s.len() - 28..])
    }
}

/// The index of each prime's line (a later line of the same prime wins, as in a Python dict; the reader refuses
/// repeated primes anyway).
fn index(nodes: &[PrattLine]) -> BTreeMap<&BigInt, usize> {
    nodes.iter().enumerate().map(|(i, (q, _, _))| (q, i)).collect()
}

/// `pratt.check` with `budget` steps for the modular powers (MAX_CHECK_WORK in a recipe): the refusal Python raises,
/// if any. `prime` and `primes` are the recipe's parameters ("" and 0 = any).
pub fn check(nodes: &[PrattLine], prime: &str, primes: i64, budget: i128) -> Result<(), String> {
    let lines = index(nodes);
    let root = &nodes[0].0;
    let mut left = budget;
    if !prime.is_empty() {
        let want = strip(prime);
        let digits = !want.is_empty() && want.bytes().all(|b| b.is_ascii_digit());
        if !digits || &BigInt::from_decimal(false, want) != root {
            let head: String = want.chars().take(60).collect();
            return Err(format!(
                "the certificate is for {}, the recipe states {}",
                shown(root),
                py_ascii(&head)
            ));
        }
    }
    if primes != 0 && nodes.len() as i64 != primes {
        return Err(format!(
            "{} lines in the certificate, the recipe states {primes}",
            nodes.len()
        ));
    }
    let one = BigInt::from_i64(1);
    let two = BigInt::from_i64(2);
    for (k, (n, g, fac)) in nodes.iter().enumerate() {
        let at = format!("line {} (p = {n})", k + 1);
        if *n == two {
            continue;
        }
        if *n < two {
            return Err(format!("{at}: a prime is at least 2"));
        }
        let n1 = n.sub(&one);
        let mut prod = one.clone();
        let mut qs: BTreeSet<&BigInt> = BTreeSet::new();
        for (q, e) in fac {
            if *q < two || *e < one {
                return Err(format!("{at}: factor {q}^{e}: factors are ≥ 2, exponents ≥ 1"));
            }
            if !qs.insert(q) {
                return Err(format!(
                    "{at}: the factor {q} is listed twice (write it once, with its exponent)"
                ));
            }
            // at most bit_length(p) rounds: each one at least doubles prod, which stops above p − 1
            let mut done = BigInt::zero();
            while done < *e {
                prod = prod.mul(q);
                if prod > n1 {
                    return Err(format!("{at}: the factors multiply to more than p − 1"));
                }
                done = done.add(&one);
            }
        }
        if prod != n1 {
            return Err(format!("{at}: the factors multiply to {prod}, not p − 1 = {n1}"));
        }
        if !(*g >= one && g < n) {
            return Err(format!("{at}: the witness g = {g} is not between 1 and p − 1"));
        }
        let fermat = power(g, &n1, n, &mut left, budget)?;
        if fermat != one {
            return Err(format!(
                "{at}: g^(p−1) mod p = {fermat}, not 1 (Fermat fails: p is not prime, or g is wrong)"
            ));
        }
        for q in &qs {
            if power(g, &n1.div_floor(q), n, &mut left, budget)? == one {
                return Err(format!(
                    "{at}: g^((p−1)/{q}) mod p = 1: the order of g = {g} is not p − 1"
                ));
            }
            if **q != two && !lines.contains_key(*q) {
                return Err(format!(
                    "{at}: the factor {q} has no line of its own (each factor > 2 needs its proof)"
                ));
            }
        }
    }
    // every line is reached from the first one (Python: a stack, `used` grows as lines are met)
    let mut used: BTreeSet<&BigInt> = BTreeSet::from([root]);
    let mut todo = vec![root];
    while let Some(n) = todo.pop() {
        for (q, _) in &nodes[lines[n]].2 {
            if let Some((key, _)) = lines.get_key_value(q) {
                if used.insert(key) {
                    todo.push(key);
                }
            }
        }
    }
    if let Some((k, (n, _, _))) = nodes.iter().enumerate().find(|(_, (n, _, _))| !used.contains(n)) {
        return Err(format!(
            "line {} (p = {n}) is not used by the certificate of the first line",
            k + 1
        ));
    }
    Ok(())
}

/// The tree of a certificate: the nodes in drawing order (prime, depth, twice the horizontal slot), the edges
/// (parent index, child index) and the number of leaves.
pub type Tree<'a> = (Vec<(&'a BigInt, usize, i64)>, Vec<(usize, usize)>, i64);

/// A frame of the walk: the node's index, its children, the next child to walk, and the slots of its first and last
/// child.
type Frame<'a> = (usize, Vec<&'a BigInt>, usize, Option<i64>, i64);

/// `pratt.tree`. Python walks recursively; this walks with a stack, in the same order: the children of a prime are
/// the factors of its line by increasing value (none for a prime without a line), leaves take the even slots from
/// left to right and a parent sits midway between its first and last child.
pub fn tree(nodes: &[PrattLine]) -> Result<Tree<'_>, String> {
    let lines = index(nodes);
    let kids = |n: &BigInt| {
        let mut v: Vec<&BigInt> = lines
            .get(n)
            .map_or(Vec::new(), |&i| nodes[i].2.iter().map(|(q, _)| q).collect());
        v.sort();
        v
    };
    let mut out: Vec<(&BigInt, usize, i64)> = Vec::new();
    let mut edges = Vec::new();
    let mut leaf = 0i64;
    let mut stack: Vec<Frame> = Vec::new();
    let mut node = Some((&nodes[0].0, 0usize));
    loop {
        if let Some((n, depth)) = node.take() {
            if out.len() >= MAX_TREE {
                return Err(format!(
                    "the tree has more than {MAX_TREE} nodes; draw a smaller certificate"
                ));
            }
            let i = out.len();
            out.push((n, depth, 0));
            if let Some(top) = stack.last() {
                edges.push((top.0, i));
            }
            stack.push((i, kids(n), 0, None, 0));
        }
        let Some(top) = stack.last_mut() else { break };
        let i = top.0;
        if top.2 < top.1.len() {
            node = Some((top.1[top.2], out[i].1 + 1));
            top.2 += 1;
            continue;
        }
        out[i].2 = match top.3 {
            None => {
                leaf += 1;
                2 * (leaf - 1)
            }
            Some(first) => (first + top.4).div_euclid(2),
        };
        stack.pop();
        if let Some(parent) = stack.last_mut() {
            parent.3.get_or_insert(out[i].2);
            parent.4 = out[i].2;
        }
    }
    Ok((out, edges, leaf))
}

/// Generator `data.pratt`: check (see the module), then the certificate as a tree, root on top, discs by bits.
pub fn pratt(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Primes(nodes) = data else {
        return Err("data.pratt needs primes".into());
    };
    check(nodes, p.str("prime"), p.int("primes"), MAX_CHECK_WORK)?;
    let (pts, edges, leaves) = tree(nodes)?;
    let (wi, hi) = (w as i64, h as i64);
    let (wf, hf) = (w as f64, h as f64);
    let depth = pts.iter().map(|t| t.1).max().expect("a root") as f64;
    let pad = 2i64.max(wi.min(hi) / 24) as f64;
    let rmax = 1.0f64.max(((hf - 2.0 * pad) / (3.0 * depth.max(1.0) + 2.0)).min((wf - 2.0 * pad) / 12.0));
    let gap_y = (hf - 2.0 * pad - 2.0 * rmax) / depth.max(1.0); // the root's disc stays inside the picture
    let gap_x = (wf - 2.0 * pad) / (leaves - 1).max(1) as f64;
    let top_bits = pts.iter().map(|t| t.0.bit_length()).max().expect("a root") as f64;
    let ramp_c = ramp(pal, p.str("ramp"))?;
    let er = ramp(pal, p.str("edge_ramp"))?;
    let edge = er[er.len() / 2] as i64; // a middle step: the first is the darkest
    let mut cv = new_canvas(w, h, pal)?;
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        cv.rect(0.0, 0.0, (wi - 1) as f64, (hi - 1) as f64, Some(bg))
            .map_err(|e| e.0)?;
    }
    let xy = |i: usize| -> (f64, f64) {
        let (_, d, x2) = pts[i];
        let x = if leaves == 1 {
            wf / 2.0
        } else {
            pad + gap_x * x2 as f64 / 2.0
        };
        let y = if depth > 0.0 {
            pad + rmax + gap_y * d as f64
        } else {
            hf / 2.0
        };
        (fm::floor(x + 0.5), fm::floor(y + 0.5))
    };
    for &(a, b) in &edges {
        let ((x0, y0), (x1, y1)) = (xy(a), xy(b));
        cv.line(x0, y0, x1, y1, Some(edge)).map_err(|e| e.0)?;
    }
    for (i, (q, _, _)) in pts.iter().enumerate() {
        let t = fm::sqrt(q.bit_length() as f64 / top_bits); // the area grows with the share of the root's bits
        let r = fm::floor(rmax * t + 0.5);
        let col = ramp_c[fm::floor((0.3 + 0.7 * t) * (ramp_c.len() - 1) as f64 + 0.5) as usize] as i64;
        let (x, y) = xy(i);
        if r < 1.0 {
            cv.set(x as i64, y as i64, Some(col)).map_err(|e| e.0)?;
        } else {
            cv.disc(x, y, r, Some(col)).map_err(|e| e.0)?;
        }
    }
    Ok(cv)
}
