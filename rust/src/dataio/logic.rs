//! Boolean circuits and LRAT proofs.
//! Port of `exactfig/data/readers/logic.py`.

use super::common::{digits, text};
use crate::pystr::{py_ascii, split_ws, splitlines, strip};
use std::collections::HashMap;

/// Gates of a `circuit` file.
pub const MAX_GATES: usize = 100_000;

/// Inputs of a circuit: the check evaluates all 2^n inputs, bit-parallel.
pub const MAX_CIRCUIT_INPUTS: usize = 20;

/// The named two-input operations and their truth tables op(0,0), op(0,1), op(1,0), op(1,1) (`io.GATE_OPS`).
pub const GATE_OPS: [(&str, &str); 10] = [
    ("and", "0001"),
    ("or", "0111"),
    ("xor", "0110"),
    ("nand", "1110"),
    ("nor", "1000"),
    ("xnor", "1001"),
    ("andnot", "0010"),
    ("notand", "0100"),
    ("ornot", "1011"),
    ("notor", "1101"),
];

/// A circuit in file order (`io.Circuit`): `inputs` = n, the names x1..xn, the gates (name, table, a, b) with table
/// op(0,0), op(0,1), op(1,0), op(1,1) and a, b names of inputs or earlier gates, and the output's name.
#[derive(Debug, Clone, PartialEq)]
pub struct Circuit {
    pub inputs: usize,
    pub input_names: Vec<String>,
    pub gates: Vec<(String, [bool; 4], String, String)>,
    pub output: String,
}

/// `io._NAME`: a letter or _, then up to 63 letters, digits or _ (ASCII).
fn circuit_name(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && (b[0].is_ascii_alphabetic() || b[0] == b'_')
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

fn gate_table(t: &str) -> [bool; 4] {
    let b = t.as_bytes();
    [b[0] == b'1', b[1] == b'1', b[2] == b'1', b[3] == b'1']
}

/// `io.read_circuit`: `inputs n`, then `name = op a b` per gate, then `output name`; names are checked to be defined
/// before use.
pub fn read_circuit(path: &str, raw: &[u8]) -> Result<Circuit, String> {
    let text = text(raw, path)?;
    let mut n: Option<usize> = None;
    let mut gates = Vec::new();
    let mut output: Option<String> = None;
    let mut known: HashMap<String, usize> = HashMap::new(); // name → the line that defines it
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let k = k + 1;
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let at = format!("{path}, line {k}");
        let toks = split_ws(line);
        if output.is_some() {
            return Err(format!("{at}: nothing may follow the `output` line"));
        }
        if n.is_none() {
            if toks.len() != 2 || toks[0] != "inputs" || !digits(toks[1]) {
                return Err(format!("{at}: the first line is `inputs n`"));
            }
            let d = toks[1].trim_start_matches('0'); // int() refuses more than 4300 digits with its own error
            let v = if d.len() <= 6 {
                d.parse().unwrap_or(0)
            } else {
                MAX_CIRCUIT_INPUTS + 1
            };
            if !(1..=MAX_CIRCUIT_INPUTS).contains(&v) {
                return Err(format!("{at}: between 1 and {MAX_CIRCUIT_INPUTS} inputs"));
            }
            n = Some(v);
            for i in 1..=v {
                known.insert(format!("x{i}"), k);
            }
            continue;
        }
        if toks[0] == "output" {
            if toks.len() != 2 || !known.contains_key(toks[1]) {
                return Err(format!("{at}: `output name`, with a gate or input defined above"));
            }
            output = Some(toks[1].to_string());
            continue;
        }
        if toks.len() != 5 || toks[1] != "=" {
            return Err(format!("{at}: a gate is `name = op a b`"));
        }
        let (name, op, a, b) = (toks[0], toks[2], toks[3], toks[4]);
        if !circuit_name(name) {
            let head: String = name.chars().take(40).collect();
            return Err(format!(
                "{at}: {} is not a name (a letter, then letters, digits or _)",
                py_ascii(&head)
            ));
        }
        if let Some(line_of) = known.get(name) {
            return Err(format!("{at}: {name} is already defined (line {line_of})"));
        }
        let table = if let Some((_, t)) = GATE_OPS.iter().find(|(o, _)| *o == op) {
            gate_table(t)
        } else if op.chars().count() == 5 && op.starts_with('t') && op[1..].bytes().all(|c| c == b'0' || c == b'1') {
            gate_table(&op[1..])
        } else {
            let head: String = op.chars().take(20).collect();
            let names: Vec<&str> = GATE_OPS.iter().map(|g| g.0).collect();
            return Err(format!(
                "{at}: unknown gate {} (use {} or a table such as t0110)",
                py_ascii(&head),
                names.join(", ")
            ));
        };
        for arg in [a, b] {
            if !known.contains_key(arg) {
                let head: String = arg.chars().take(40).collect();
                return Err(format!(
                    "{at}: {} is used before it is defined (a circuit has no cycles)",
                    py_ascii(&head)
                ));
            }
        }
        known.insert(name.to_string(), k);
        gates.push((name.to_string(), table, a.to_string(), b.to_string()));
        if gates.len() > MAX_GATES {
            return Err(format!("{path}: more than {MAX_GATES} gates"));
        }
    }
    let Some(n) = n else {
        return Err(format!("{path}: no `inputs` line"));
    };
    let Some(output) = output else {
        return Err(format!("{path}: no `output` line"));
    };
    Ok(Circuit {
        inputs: n,
        input_names: (1..=n).map(|i| format!("x{i}")).collect(),
        gates,
        output,
    })
}

/// Steps of a `proof` file.
pub const MAX_PROOF_STEPS: usize = 2_000_000;

/// One step of an LRAT proof (`io.Proof`): an added clause (id, literals, hints), or the ids a deletion removes.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Add(i64, Vec<i64>, Vec<i64>),
    Delete(Vec<i64>),
}

/// An LRAT proof in file order (`io.Proof`).
#[derive(Debug, Clone, PartialEq)]
pub struct Proof {
    pub steps: Vec<Step>,
}

/// `io._lrat_int`: ASCII digits after an optional minus, leading zeros skipped, at most 18 digits; None if `t` is not
/// one.
fn lrat_int(t: &str, at: &str) -> Result<Option<i64>, String> {
    let (neg, d) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    if d.is_empty() || !d.bytes().all(|c| c.is_ascii_digit()) {
        return Ok(None);
    }
    let d = d.trim_start_matches('0');
    if d.len() > 18 {
        return Err(format!("{at}: a number of more than 18 digits"));
    }
    let v: i64 = if d.is_empty() {
        0
    } else {
        d.parse().expect("at most 18 ASCII digits")
    };
    Ok(Some(if neg { -v } else { v }))
}

/// `io.read_lrat`: textual LRAT, `id lit … 0 hint … 0` adds a clause, `id d id … 0` deletes clauses; `c …` is a
/// comment. Binary LRAT is refused with a hint.
pub fn read_lrat(path: &str, raw: &[u8]) -> Result<Proof, String> {
    if raw[..raw.len().min(4096)].contains(&0) || matches!(raw.first(), Some(b'a' | b'd')) {
        return Err(format!(
            "{path}: binary LRAT; write the proof as text (e.g. CaDiCaL --lrat --binary=false)"
        ));
    }
    let text = text(raw, path)?;
    let mut steps = Vec::new();
    for (k, line) in splitlines(&text).into_iter().enumerate() {
        let toks = split_ws(line);
        if toks.is_empty() || toks[0] == "c" {
            continue;
        }
        let at = format!("{path}, line {}", k + 1);
        let deletion = toks.len() >= 2 && toks[1] == "d";
        let mut nums = Vec::with_capacity(toks.len());
        for (i, t) in toks.iter().enumerate() {
            if !(deletion && i == 1) {
                nums.push(lrat_int(t, &at)?);
            }
        }
        if deletion {
            let bad = nums.iter().any(|v| v.is_none())
                || nums.len() < 2
                || nums[nums.len() - 1] != Some(0)
                || nums[..nums.len() - 1].iter().any(|v| v.is_some_and(|v| v < 1));
            if bad {
                return Err(format!("{at}: a deletion is 'id d id … 0'"));
            }
            steps.push(Step::Delete(
                nums[1..nums.len() - 1].iter().flatten().copied().collect(),
            ));
        } else {
            if nums.iter().any(|v| v.is_none()) {
                return Err(format!("{at}: an LRAT line is integers, 'id lit … 0 hint … 0'"));
            }
            let nums: Vec<i64> = nums.into_iter().flatten().collect();
            let zeros = nums.iter().filter(|&&v| v == 0).count();
            if nums.len() < 3 || nums[0] < 1 || nums[nums.len() - 1] != 0 || zeros != 2 {
                return Err(format!("{at}: an added clause is 'id lit … 0 hint … 0' (two zeros)"));
            }
            let z = nums.iter().position(|&v| v == 0).expect("two zeros");
            steps.push(Step::Add(
                nums[0],
                nums[1..z].to_vec(),
                nums[z + 1..nums.len() - 1].to_vec(),
            ));
        }
        if steps.len() > MAX_PROOF_STEPS {
            return Err(format!("{path}: more than {MAX_PROOF_STEPS} proof steps"));
        }
    }
    if steps.is_empty() {
        return Err(format!("{path}: no proof step"));
    }
    Ok(Proof { steps })
}
