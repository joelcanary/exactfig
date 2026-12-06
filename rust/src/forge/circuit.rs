//! `data.circuit`: a Boolean circuit of two-input gates, checked on every input before it is drawn
//! (`forge/circuit.py`).
//!
//! The circuit must compute the recipe's function (mod M R, threshold K, parity or a truth table in hexadecimal) on all
//! 2^n inputs, the input m setting x_i to bit i − 1 of m. Every truth table is kept as 64-bit words, one bit per input,
//! and the refusals are Python's, word for word; then the circuit is drawn by depth, inputs on top, its value on each
//! input along the bottom.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::dataio::{Circuit, Data};
use crate::fmath as fm;
use crate::palette::Palette;
use crate::pystr::{py_ascii, split_ws};
use crate::registry::Params;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Hex digits of a `table` function (2^20 inputs need 2^18).
pub const MAX_TABLE_HEX: usize = 1 << 18;
/// (inputs + gates) × 2^n: the check keeps the truth table of every input and gate.
pub const MAX_CIRCUIT_BITS: u64 = 1 << 31;

/// A truth table: bit m (word m / 64, bit m % 64) is the value on input m.
pub type Table = Vec<u64>;

fn words(n: usize) -> usize {
    (1usize << n).div_ceil(64)
}

/// The word mask of the 2^n inputs (all ones but in a single short word).
fn full(n: usize) -> u64 {
    if n >= 6 {
        u64::MAX
    } else {
        (1u64 << (1u32 << n)) - 1
    }
}

fn bit(t: &Table, m: usize) -> u64 {
    t[m / 64] >> (m % 64) & 1
}

fn head(s: &str, k: usize) -> String {
    s.chars().take(k).collect()
}

/// Python's `max(a, b)`: a unless b is greater (the sign of a zero is kept as Python keeps it).
fn pmax(a: f64, b: f64) -> f64 {
    if b > a {
        b
    } else {
        a
    }
}

/// Python's `min(a, b)`: a unless b is smaller.
fn pmin(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// `circuit.target`: the truth table of `spec` on n inputs.
pub fn target(spec: &str, n: usize) -> Result<Table, String> {
    let toks = split_ws(spec);
    if toks.is_empty() {
        return Err("the recipe names no function (mod M R, threshold K, parity or table HEX)".into());
    }
    let (kind, args) = (toks[0], &toks[1..]);
    let quoted = || py_ascii(&head(spec, 60));
    let nat = |t: &str, what: &str| -> Result<u64, String> {
        if !t.bytes().all(|b| b.is_ascii_digit()) || t.chars().count() > 6 {
            return Err(format!(
                "function {}: {what} {} is not a natural number",
                quoted(),
                py_ascii(&head(t, 20))
            ));
        }
        Ok(t.parse().expect("six ASCII digits"))
    };
    let nw = words(n);
    if kind == "table" {
        if args.len() != 1 {
            return Err("function `table HEX`: one hexadecimal number".into());
        }
        let bad = || {
            format!(
                "function `table`: {} is not a hexadecimal number",
                py_ascii(&head(args[0], 40))
            )
        };
        // str.lower() maps no other character onto 0-9 or a-f, so a table with any other character is refused
        if !args[0].is_ascii() {
            return Err(bad());
        }
        let low = args[0].to_ascii_lowercase();
        let h = low.strip_prefix("0x").unwrap_or(&low);
        if h.is_empty() || h.len() > MAX_TABLE_HEX || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let digits = h.trim_start_matches('0');
        let top = 1usize << n; // bits at or beyond input 2^n are refused
        if digits.len() * 4 > top {
            let lead = u32::from_str_radix(&digits[..1], 16).expect("a hex digit");
            let bits = (digits.len() - 1) * 4 + (32 - lead.leading_zeros()) as usize;
            if bits > top {
                return Err(format!(
                    "function `table`: the table has bits beyond input {} (n = {n})",
                    top - 1
                ));
            }
        }
        let mut t = vec![0u64; nw];
        for (k, c) in digits.bytes().rev().enumerate() {
            let v = (c as char).to_digit(16).expect("a hex digit") as u64;
            t[k * 4 / 64] |= v << (k * 4 % 64);
        }
        return Ok(t);
    }
    let test: Box<dyn Fn(u32) -> bool> = if kind == "parity" && args.is_empty() {
        Box::new(|s| s % 2 == 1)
    } else if kind == "mod" && args.len() == 2 {
        let m = nat(args[0], "the modulus")?;
        let r = nat(args[1], "the residue")?;
        if m < 2 || r >= m {
            return Err(format!("function `mod M R`: M ≥ 2 and 0 ≤ R < M (got {m}, {r})"));
        }
        Box::new(move |s| s as u64 % m == r)
    } else if kind == "threshold" && args.len() == 1 {
        let k = nat(args[0], "the threshold")?;
        Box::new(move |s| s as u64 >= k)
    } else {
        return Err(format!(
            "function {}: use mod M R, threshold K, parity or table HEX",
            quoted()
        ));
    };
    let mut t = vec![0u64; nw];
    for m in 0..1usize << n {
        if test(m.count_ones()) {
            t[m / 64] |= 1 << (m % 64);
        }
    }
    Ok(t)
}

/// `circuit.evaluate`: the truth table of every input and gate, by name.
pub fn evaluate(c: &Circuit) -> HashMap<&str, Table> {
    let n = c.inputs;
    let (nw, mask) = (words(n), full(n));
    let mut val: HashMap<&str, Table> = HashMap::new();
    for (i, name) in c.input_names.iter().enumerate() {
        let t = (0..nw)
            .map(|w| {
                (0..64)
                    .filter(|b| (w * 64 + b) >> i & 1 == 1)
                    .fold(0u64, |acc, b| acc | 1 << b)
                    & mask
            })
            .collect();
        val.insert(name, t);
    }
    for (name, table, a, b) in &c.gates {
        let (va, vb) = (&val[a.as_str()], &val[b.as_str()]);
        let r: Table = va
            .iter()
            .zip(vb)
            .map(|(&x, &y)| {
                let (nx, ny) = (mask & !x, mask & !y);
                let mut r = 0;
                if table[0] {
                    r |= nx & ny;
                }
                if table[1] {
                    r |= nx & y;
                }
                if table[2] {
                    r |= x & ny;
                }
                if table[3] {
                    r |= x & y;
                }
                r
            })
            .collect();
        val.insert(name, r);
    }
    val
}

/// `circuit.depths`: 0 for an input, 1 + the deeper argument for a gate.
pub fn depths(c: &Circuit) -> HashMap<&str, usize> {
    let mut d: HashMap<&str, usize> = c.input_names.iter().map(|x| (x.as_str(), 0)).collect();
    for (name, _, a, b) in &c.gates {
        let k = 1 + d[a.as_str()].max(d[b.as_str()]);
        d.insert(name, k);
    }
    d
}

/// `circuit.check`: Python's first refusal, or the truth table of the output (which the picture shows).
pub fn check(c: &Circuit, function: &str, inputs: i64, gates: i64, strict: bool) -> Result<Table, String> {
    let n = c.inputs;
    if inputs != 0 && n as i64 != inputs {
        return Err(format!("the circuit has {n} inputs, the recipe states {inputs}"));
    }
    if gates != 0 && c.gates.len() as i64 != gates {
        return Err(format!(
            "the circuit has {} gates, the recipe states {gates}",
            c.gates.len()
        ));
    }
    let tables = (n + c.gates.len()) as u64;
    if tables * (1u64 << n) > MAX_CIRCUIT_BITS {
        return Err(format!(
            "{tables} truth tables (inputs and gates) of {} bits each: more than {MAX_CIRCUIT_BITS} bits, which the \
             check would keep at once",
            1u64 << n
        ));
    }
    if strict {
        let args: HashMap<&str, (&str, &str)> = c
            .gates
            .iter()
            .map(|(name, _, a, b)| (name.as_str(), (a.as_str(), b.as_str())))
            .collect();
        let mut used = std::collections::HashSet::from([c.output.as_str()]);
        let mut todo = vec![c.output.as_str()];
        while let Some(x) = todo.pop() {
            if let Some(&(a, b)) = args.get(x) {
                for y in [a, b] {
                    if used.insert(y) {
                        todo.push(y);
                    }
                }
            }
        }
        let dead: Vec<&str> = c
            .gates
            .iter()
            .map(|g| g.0.as_str())
            .filter(|g| !used.contains(g))
            .collect();
        if let Some(first) = dead.first() {
            return Err(format!(
                "gate {first} does not lead to the output ({} unused; strict counts only gates that are used)",
                dead.len()
            ));
        }
    }
    let want = target(function, n)?;
    let got = evaluate(c).remove(c.output.as_str()).expect("the output is defined");
    if let Some(w) = (0..want.len()).find(|&w| want[w] != got[w]) {
        let m = w * 64 + (want[w] ^ got[w]).trailing_zeros() as usize;
        let xs: Vec<String> = (1..=n).map(|i| format!("x{i}={}", m >> (i - 1) & 1)).collect();
        return Err(format!(
            "on input m = {m} ({}) the circuit gives {}, the function {}",
            xs.join(" "),
            bit(&got, m),
            bit(&want, m)
        ));
    }
    Ok(got)
}

/// Generator `data.circuit`: check (see the module), then the circuit by depth, inputs on top, truth row below.
pub fn circuit(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Circuit(c) = data else {
        return Err("data.circuit needs a circuit".into());
    };
    let out = check(c, p.str("function"), p.int("inputs"), p.int("gates"), p.bool("strict"))?;
    let n = c.inputs;
    let d = depths(c);
    // rows in the order Python's dict meets them: depth 0, then each depth when a gate first reaches it (in increasing
    // order, since a gate of depth k follows one of depth k − 1); names in file order within a row
    let mut rows: BTreeMap<usize, Vec<&str>> = BTreeMap::new();
    for name in c
        .input_names
        .iter()
        .map(|s| s.as_str())
        .chain(c.gates.iter().map(|g| g.0.as_str()))
    {
        rows.entry(d[name]).or_default().push(name);
    }
    let depth = *rows.keys().next_back().expect("an input");
    let ops: HashMap<&str, &[bool; 4]> = c.gates.iter().map(|g| (g.0.as_str(), &g.1)).collect();
    let (wi, hi_) = (w as i64, h as i64);
    let mut cv = new_canvas(w, h, pal)?;
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        cv.rect(0.0, 0.0, (wi - 1) as f64, (hi_ - 1) as f64, Some(bg))
            .map_err(|e| e.0)?;
    }
    let pad = 2i64.max(wi.min(hi_) / 24);
    let strip = 3i64.max(hi_ / 10); // the truth row along the bottom
    let (top, bottom) = (pad, hi_ - pad - strip - pad);
    let widest = rows.values().map(|v| v.len()).max().expect("a row") as f64;
    let r = (fm::floor(
        pmin(
            (bottom - top) as f64 / (3.0 * (depth + 1) as f64),
            (wi - 2 * pad) as f64 / (3.0 * widest),
        ) + 0.5,
    ) as i64)
        .max(1);
    let gap_y = (bottom - top - 2 * r) as f64 / depth.max(1) as f64;
    let args: HashMap<&str, (&str, &str)> = c
        .gates
        .iter()
        .map(|(name, _, a, b)| (name.as_str(), (a.as_str(), b.as_str())))
        .collect();
    let (lo, hi) = (pad + r, wi - pad - r);
    let mut fx: HashMap<&str, f64> = HashMap::new();
    for k in 0..=depth {
        let names = rows.get(&k).map(|v| v.as_slice()).unwrap_or(&[]);
        if k == 0 {
            for (j, name) in names.iter().enumerate() {
                fx.insert(
                    name,
                    pad as f64 + (wi - 2 * pad) as f64 * (j as f64 + 0.5) / names.len() as f64,
                );
            }
            continue;
        }
        let mut want: Vec<(f64, usize, &str)> = names
            .iter()
            .enumerate()
            .map(|(j, nm)| {
                let (a, b) = args[nm];
                ((fx[a] + fx[b]) / 2.0, j, *nm)
            })
            .collect();
        want.sort_by(|x, y| x.0.partial_cmp(&y.0).expect("no NaN").then(x.1.cmp(&y.1)));
        // a gate sits midway between its arguments, pushed apart to `gap` within its row
        let gap = pmin(3.0 * r as f64, (hi - lo) as f64 / (want.len() as i64 - 1).max(1) as f64);
        let mut xs: Vec<f64> = want.iter().map(|t| t.0).collect();
        for i in 1..xs.len() {
            xs[i] = pmax(xs[i], xs[i - 1] + gap);
        }
        let shift = pmax(0.0, xs[xs.len() - 1] - hi as f64);
        for x in xs.iter_mut() {
            *x -= shift;
        }
        for i in (0..xs.len().saturating_sub(1)).rev() {
            xs[i] = pmin(xs[i], xs[i + 1] - gap);
        }
        let shift = pmax(0.0, lo as f64 - xs[0]);
        for (t, x) in want.iter().zip(&xs) {
            fx.insert(t.2, x + shift);
        }
    }
    let mut pos: Vec<(&str, (i64, i64))> = Vec::new();
    let mut at: HashMap<&str, (i64, i64)> = HashMap::new();
    for (&k, names) in &rows {
        let y = if depth > 0 {
            (top + r) as f64 + gap_y * k as f64
        } else {
            (top + bottom) as f64 / 2.0
        };
        for name in names {
            let xy = (fm::floor(fx[name] + 0.5) as i64, fm::floor(y + 0.5) as i64);
            pos.push((name, xy));
            at.insert(name, xy);
        }
    }
    let er = ramp(pal, p.str("edge_ramp"))?;
    let edge = er[er.len() * 3 / 8] as i64; // version 2: below the middle grey, which a deuteranope confuses with green
    for (name, _, a, b) in &c.gates {
        for arg in [a, b] {
            let ((x0, y0), (x1, y1)) = (at[arg.as_str()], at[name.as_str()]);
            cv.line(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(edge))
                .map_err(|e| e.0)?;
        }
    }
    let rc = ramp(pal, p.str("ramp"))?;
    let code = |t: &[bool; 4]| t.iter().fold(0u8, |acc, &b| acc * 2 + b as u8);
    let mut used: Vec<u8> = c.gates.iter().map(|g| code(&g.1)).collect();
    used.sort();
    used.dedup();
    if used.is_empty() {
        used.push(0); // version 2: only the operations used
    }
    let ir = ramp(pal, p.str("input_ramp"))?;
    let mark = ramp(pal, p.str("mark_ramp"))?;
    for (name, (x, y)) in &pos {
        let col = match ops.get(name) {
            Some(t) => {
                let slot = used.iter().position(|&u| u == code(t)).expect("a used operation");
                rc[slot * rc.len() / used.len()]
            }
            None => ir[ir.len() * 3 / 4], // version 2: a light grey, clear of every colour of `cat` for all visions
        } as i64;
        cv.disc(*x as f64, *y as f64, r as f64, Some(col)).map_err(|e| e.0)?;
    }
    let (ox, oy) = at[c.output.as_str()];
    cv.circle(
        ox as f64,
        oy as f64,
        (r + 1i64.max(r / 3)) as f64,
        Some(mark[mark.len() / 2] as i64),
    )
    .map_err(|e| e.0)?;
    let cells = 1i64 << n;
    let span = wi - 2 * pad;
    let (on, off) = (mark[mark.len() / 2] as i64, er[er.len() / 4] as i64); // version 2: the darkest step was nearly the background
    let mut last: BTreeMap<i64, usize> = BTreeMap::new(); // column → the last cell drawn over it
    for m in 0..cells {
        let x0 = pad + (span * m).div_euclid(cells);
        let mut x1 = pad + (span * (m + 1)).div_euclid(cells) - 1;
        if x1 - x0 >= 2 {
            x1 -= 1; // a one-pixel gap between cells that are wide
        }
        for x in x0..=x0.max(x1) {
            last.insert(x, m as usize);
        }
    }
    let colour = |m: usize| if bit(&out, m) == 1 { on } else { off };
    let cols: Vec<(i64, i64)> = last.into_iter().map(|(x, m)| (x, colour(m))).collect();
    let (y0, y1) = ((hi_ - pad - strip) as f64, (hi_ - pad - 1) as f64);
    let mut k = 0;
    while k < cols.len() {
        let mut j = k;
        while j + 1 < cols.len() && cols[j + 1].0 == cols[j].0 + 1 && cols[j + 1].1 == cols[k].1 {
            j += 1;
        }
        cv.rect(cols[k].0 as f64, y0, cols[j].0 as f64, y1, Some(cols[k].1))
            .map_err(|e| e.0)?;
        k = j + 1;
    }
    Ok(cv)
}
