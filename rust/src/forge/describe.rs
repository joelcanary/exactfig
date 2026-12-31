//! `forge/describe.py`: the alternative text of a drawn figure, exact.
//!
//! A figure needs a text description for readers who cannot see it (screen readers, the `alt` attribute of a web page,
//! a journal's figure description). A data generator draws only after its data have passed the checks its recipe
//! states, so the description states those checks as facts. `text` is called after the generator has drawn; it never
//! draws or checks anything itself (the helpers it calls repeat checks that have already passed, to get the numbers
//! the picture shows). The same recipe and data give the same text as Python, character for character.

use crate::bigint::BigInt;
use crate::dataio::values::{check_claims, unshown, Fact};
use crate::dataio::{Data, Step};
use crate::fmath::py_repr;
use crate::forge::{bits, bounds, circuit, coloring, enclosures, instances, rawbytes, table};
use crate::pystr::{split_ws, strip};
use crate::registry::{Generator, Params};
use std::collections::BTreeSet;

/// The longest text, in characters; a longer one is cut and ends in "…".
pub const MAX_ALT: usize = 1000;

/// `describe._num`: an integer in full, or its digit count when it is very long (the text is ASCII).
fn num(s: String) -> String {
    let n = s.len();
    if n <= 40 {
        s
    } else {
        format!("a {n}-digit number ({}…{})", &s[..12], &s[n - 12..])
    }
}

fn plural(n: usize) -> &'static str {
    if n != 1 {
        "s"
    } else {
        ""
    }
}

/// Python's `"%.4f" % x` for a finite x ≥ 0: the exact binary value rounded to 4 decimals, ties to even.
fn fixed4(x: f64) -> String {
    let bits = x.to_bits();
    let (exp, frac) = (((bits >> 52) & 0x7ff) as i64, bits & ((1u64 << 52) - 1));
    // x = m · 2^e exactly
    let (m, e) = if exp == 0 {
        (frac, -1074)
    } else {
        (frac | (1u64 << 52), exp - 1075)
    };
    let scaled = m as u128 * 10_000; // < 2^67
    let n: u128 = if e >= 0 {
        scaled << e // x < 2 here (a ratio of counts), so e ≤ 0 in practice; kept exact anyway
    } else {
        let k = (-e) as u32;
        if k >= 100 {
            0
        } else {
            let (q, r) = (scaled >> k, scaled & ((1u128 << k) - 1));
            let half = 1u128 << (k - 1);
            q + (r > half || (r == half && q & 1 == 1)) as u128
        }
    };
    format!("{}.{:04}", n / 10_000, n % 10_000)
}

/// `describe.function_words`: what a circuit spec computes, in words.
pub fn function_words(spec: &str, n: i64) -> String {
    let toks = split_ws(spec);
    let xs = if n <= 4 {
        (1..=n).map(|i| format!("x{i}")).collect::<Vec<_>>().join(" + ")
    } else {
        format!("x1 + … + x{n}")
    };
    match toks[0] {
        "mod" => format!(
            "outputs 1 exactly when {xs} leaves remainder {} on division by {}",
            toks[2], toks[1]
        ),
        "threshold" => format!("outputs 1 exactly when at least {} of its {n} inputs are 1", toks[1]),
        "parity" => format!("outputs the parity of its {n} inputs"),
        _ => format!(
            "computes the function with truth table {} (bit m is its value on input m)",
            toks[1]
        ),
    }
}

fn pratt(data: &Data) -> String {
    let Data::Primes(nodes) = data else {
        unreachable!("data.pratt reads a certificate")
    };
    format!(
        "The Pratt certificate that {} is prime, drawn as a tree: {} lines, each checked (p − 1 is the product of the \
         stated factors and the witness has order exactly p − 1), every factor above 2 with a line of its own, down to \
         the leaves 2. A node's disc grows with the bits of its prime.",
        num(nodes[0].0.to_string()),
        nodes.len()
    )
}

fn circuit_text(p: &Params, data: &Data) -> Result<String, String> {
    let Data::Circuit(c) = data else {
        unreachable!("data.circuit reads a circuit")
    };
    let n = c.inputs;
    let depth = circuit::depths(c)[c.output.as_str()];
    let ones: u32 = circuit::target(p.str("function"), n)?
        .iter()
        .map(|w| w.count_ones())
        .sum();
    let strict = if p.bool("strict") {
        "; every gate leads to the output"
    } else {
        ""
    };
    Ok(format!(
        "A Boolean circuit of {} two-input gates on {n} inputs that {}, checked on all {} inputs{strict}. Inputs on the \
         top row, each gate on the row of its depth ({depth} levels), coloured by its operation, the output ringed; \
         along the bottom, its value on each input in order, 1 on {ones} of the {}.",
        c.gates.len(),
        function_words(p.str("function"), n as i64),
        1u64 << n,
        1u64 << n
    ))
}

/// `describe._added`: the added clauses up to the first empty one (all of them if there is none).
fn added(data: &Data) -> usize {
    let Data::Proof(proof) = data else {
        unreachable!("a refutation reads a proof")
    };
    let mut count = 0;
    for st in &proof.steps {
        if let Step::Add(_, lits, _) = st {
            count += 1;
            if lits.is_empty() {
                return count;
            }
        }
    }
    count
}

fn circuit_refutation(p: &Params, data: &Data) -> String {
    let (n, s) = (p.int("inputs"), p.int("gates"));
    format!(
        "An LRAT proof, checked step by step against a formula written from the claim, that no circuit of {s} two-input \
         gates on {n} inputs {}; so such a circuit needs at least {} gates. {} added clauses up to the empty one, in \
         proof order from left to right, one row per gate, coloured by the kind of variable (choice of inputs, \
         operation, value) most mentioned.",
        function_words(p.str("function"), n),
        s + 1,
        added(data)
    )
}

/// `describe._claim`: what the colours were checked to avoid.
fn claim(check: &str, ks: &[i64], distinct: bool) -> String {
    match check {
        "ap" => {
            if ks.iter().collect::<BTreeSet<_>>().len() == 1 {
                format!("no colour holds a {}-term arithmetic progression", ks[0])
            } else {
                let list: Vec<String> = ks.iter().map(|k| k.to_string()).collect();
                format!(
                    "colours 0 to {} hold no arithmetic progression of length {} respectively",
                    ks.len() as i64 - 1,
                    list.join(", ")
                )
            }
        }
        "schur" => format!(
            "no colour holds x, y and x + y{}",
            if distinct { " with x < y" } else { "" }
        ),
        _ => "nothing is checked about the colours".to_string(),
    }
}

fn lengths(p: &Params) -> Result<Vec<i64>, String> {
    if p.str("check") == "ap" {
        coloring::parse_lengths(p.str("lengths"))
    } else {
        Ok(Vec::new())
    }
}

fn refutation(p: &Params, data: &Data) -> Result<String, String> {
    let ks = lengths(p)?;
    let r = if p.int("colors") != 0 {
        p.int("colors")
    } else {
        ks.len() as i64
    };
    Ok(format!(
        "An LRAT proof, checked step by step against a formula written from the claim, that 1..{} cannot be coloured \
         with {r} colours so that {}. {} added clauses up to the empty one; one row per number, in proof order from \
         left to right, coloured by the colour its clauses mention most.",
        p.int("length"),
        claim(p.str("check"), &ks, p.bool("distinct")),
        added(data)
    ))
}

fn coloring_text(p: &Params, data: &Data) -> Result<String, String> {
    let Data::Colorings(cols) = data else {
        unreachable!("data.coloring reads colourings")
    };
    let ks = lengths(p)?;
    let r = if p.int("colors") != 0 {
        p.int("colors")
    } else {
        cols.iter()
            .map(|c| 1 + *c.iter().max().expect("a colouring is not empty") as i64)
            .max()
            .unwrap_or(0)
    };
    let n = cols.iter().map(Vec::len).max().unwrap_or(0);
    Ok(format!(
        "{} {} of 1..{n} with {r} colours, checked: {}. Each number is a square coloured by its colour, 1 at the top \
         left.",
        cols.len(),
        if cols.len() == 1 { "colouring" } else { "colourings" },
        claim(p.str("check"), &ks, p.bool("distinct"))
    ))
}

/// "5 cells" or "3 to 8 cells" from the sizes of a collection.
fn span(sizes: impl Iterator<Item = usize>, what: &str) -> String {
    let set: BTreeSet<usize> = sizes.collect();
    let (lo, hi) = (set.first().expect("not empty"), set.last().expect("not empty"));
    if set.len() == 1 {
        format!("{lo} {what}")
    } else {
        format!("{lo} to {hi} {what}")
    }
}

fn catalog(p: &Params, data: &Data) -> String {
    let Data::Patterns(pats) = data else {
        unreachable!("data.catalog reads patterns")
    };
    let pop = span(pats.iter().map(Vec::len), "cells");
    let what = match p.str("check") {
        "still" => (if p.bool("strict") {
            "strict still life"
        } else {
            "still life"
        })
        .to_string(),
        "oscillator" => format!("oscillator of period exactly {}", p.int("period")),
        "ship" => format!(
            "spaceship that moves by ({}) every {} generations",
            p.str("shift"),
            p.int("period")
        ),
        _ => "pattern".to_string(),
    };
    let checked = if p.str("check") != "none" {
        "checked by simulation"
    } else {
        "not checked"
    };
    let distinct = if p.bool("distinct") {
        ", no two equal up to rotation and reflection"
    } else {
        ""
    };
    format!(
        "A catalogue of {} patterns of {pop} under the Life-like rule {}, each a {what} ({checked}{distinct}), drawn \
         in a grid, live cells as squares.",
        pats.len(),
        p.str("rule")
    )
}

fn dependent(p: &Params, data: &Data) -> String {
    let Data::Boards(boards) = data else {
        unreachable!("data.dependent reads boards")
    };
    let pop = span(boards.iter().map(|b| b.cells.len()), "points");
    let sizes: BTreeSet<(usize, usize)> = boards.iter().map(|b| (b.w, b.h)).collect();
    let (a, z) = (sizes.first().expect("not empty"), sizes.last().expect("not empty"));
    let size = if sizes.len() == 1 {
        format!("{} by {}", a.0, a.1)
    } else {
        format!("sizes from {} by {} to {} by {}", a.0, a.1, z.0, z.1)
    };
    let place = if p.str("topology") == "torus" {
        "on the torus (rows and columns wrap around)"
    } else {
        "on the board"
    };
    let stated = if strip(p.str("populations")).is_empty() {
        ""
    } else {
        ", with the stated numbers of points"
    };
    let distinct = if p.bool("distinct") {
        ", no two the same up to the symmetries of the board"
    } else {
        ""
    };
    format!(
        "{} {} of {size} cells with {pop}, each checked: every point has at most {} of its 8 neighbours \
         {place}{stated}{distinct}. Each board is drawn whole and framed, its points as squares.",
        boards.len(),
        if boards.len() == 1 { "board" } else { "boards" },
        p.int("k")
    )
}

fn sides(d: (usize, usize, usize)) -> String {
    format!("{}x{}x{}", d.0, d.1, d.2)
}

fn dependent3d(p: &Params, data: &Data) -> String {
    let Data::Boxes(boxes) = data else {
        unreachable!("data.dependent3d reads boxes")
    };
    let pop = span(boxes.iter().map(|b| b.cells.len()), "points");
    let dims: BTreeSet<(usize, usize, usize)> = boxes.iter().map(|b| b.dims).collect();
    let (a, z) = (*dims.first().expect("not empty"), *dims.last().expect("not empty"));
    let size = if dims.len() == 1 {
        sides(a)
    } else {
        format!("sides from {} to {}", sides(a), sides(z))
    };
    let place = if p.str("topology") == "torus" {
        "on the 3D torus (all three coordinates wrap around)"
    } else {
        "in the box"
    };
    let distinct = if p.bool("distinct") {
        ", no two the same up to the symmetries of the box"
    } else {
        ""
    };
    let rep = if p.int("repeat") > 1 {
        format!(", {} periods along each axis", p.int("repeat"))
    } else {
        String::new()
    };
    format!(
        "{} {} of {size} cells with {pop}, each checked: every point has at most {} of its 26 neighbours \
         {place}{distinct}. Drawn in isometric view as unit cubes{rep}, coloured by {}.",
        boxes.len(),
        if boxes.len() == 1 { "box" } else { "boxes" },
        p.int("k"),
        if p.str("color_by") == "height" {
            "height"
        } else {
            "one tone"
        }
    )
}

fn spin3d(p: &Params, data: &Data) -> String {
    let Data::Boxes(boxes) = data else {
        unreachable!("anim.dependent3d reads boxes")
    };
    let b = &boxes[(p.int("box") - 1) as usize];
    format!(
        "Box {} of {} ({}, {} points; every box checked: every point has at most {} of its 26 neighbours {}) turning \
         by {} quarter turns about the vertical axis{}, in isometric view.",
        p.int("box"),
        boxes.len(),
        sides(b.dims),
        b.cells.len(),
        p.int("k"),
        if p.str("topology") == "torus" {
            "on the 3D torus"
        } else {
            "in the box"
        },
        p.int("turns"),
        if p.bool("build") {
            ", built layer by layer from the bottom"
        } else {
            ""
        }
    )
}

fn instances_text(p: &Params, data: &Data) -> String {
    let Data::Instances(d) = data else {
        unreachable!("data.instances reads masks")
    };
    if p.str("mode") == "instances" {
        // the set the generator draws: the truth when the data has no prediction, whatever `show` says
        let (shown, masks) = match &d.prediction {
            Some(pred) if p.str("show") != "truth" => ("prediction", pred),
            _ => ("truth", &d.truth),
        };
        let sep = if p.bool("partition") {
            ", no two sharing a pixel"
        } else {
            ""
        };
        return format!(
            "{} instance masks ({shown}) of a {} × {} image, none empty{sep}, each in its own hue.",
            masks.len(),
            d.width,
            d.height
        );
    }
    let pred = d
        .prediction
        .as_ref()
        .expect("compare mode was checked to have a prediction");
    let pairs = instances::match_pairs(&d.truth, pred, d.width * d.height);
    let q = instances::panoptic_quality(&pairs, d.truth.len(), pred.len());
    let pq = match &q.pq {
        Some(v) => {
            let (n, den) = v.reduced();
            let x = n.true_div(&den).expect("a quality between 0 and 1");
            format!("{} (exactly {n}/{den})", fixed4(x))
        }
        None => "undefined".to_string(),
    };
    format!(
        "{} ground-truth instances against {} predictions in a {} × {} image, matched one to one by IoU above 1/2: {} \
         true positives, {} false positives, {} false negatives, panoptic quality {pq}. Agreed pixels in colour, \
         pixels only one side has in grey, false positives warm, false negatives cool.",
        d.truth.len(),
        pred.len(),
        d.width,
        d.height,
        q.tp,
        q.fp,
        q.fn_
    )
}

fn sequence(p: &Params, data: &Data) -> String {
    let Data::Sequence(terms) = data else {
        unreachable!("data.sequence reads a b-file")
    };
    let (first, last) = (terms[0].0, terms[terms.len() - 1].0);
    let new_from = p.int("new_from");
    let new = if new_from >= 0 {
        let k = terms.iter().filter(|(n, _)| *n >= new_from).count();
        format!("; the {k} terms from n = {new_from} on are highlighted and checked against the stated values")
    } else {
        String::new()
    };
    let top = terms.iter().map(|(_, a)| a).max().expect("not empty");
    format!(
        "The terms a({first}) to a({last}) of an integer sequence as bars on a {} scale, the largest {}{new}.",
        if p.str("scale") == "log" {
            "logarithmic"
        } else {
            "linear"
        },
        num(top.to_string())
    )
}

fn triangles(p: &Params, data: &Data) -> String {
    let Data::Triangles(tris) = data else {
        unreachable!("data.triangle reads triangles")
    };
    let ns: Vec<String> = tris.iter().map(|t| t[0].to_string()).collect();
    let areas = if ns.len() <= 12 {
        ns.join(", ")
    } else {
        format!("{} and {} more", ns[..12].join(", "), ns.len() - 12)
    };
    format!(
        "{} right triangles with rational sides, of areas {areas}{}; for each, a² + b² = c² and a·b/2 = n were checked \
         in exact fractions.",
        ns.len(),
        if p.bool("squarefree") { " (each squarefree, a congruent number)" } else { "" }
    )
}

fn rank(p: &Params, data: &Data) -> String {
    let Data::Curves(curves) = data else {
        unreachable!("data.rank reads curves")
    };
    let exact = p.bool("exact");
    let parts: Vec<String> = curves
        .iter()
        .map(|(n, pts)| {
            format!(
                "n = {n} (rank {} {})",
                if exact { "exactly" } else { "at least" },
                pts.len()
            )
        })
        .collect();
    let one = BigInt::from_i64(1);
    let combos = curves.iter().fold(BigInt::zero(), |acc, (_, pts)| {
        acc.add(&one.shl(pts.len()).sub(&one).mul(&BigInt::from_i64(4)))
    });
    format!(
        "{} of the curves y² = x³ − n²x: {}. For each curve, a table of the sums of its points \
         plus each of the four torsion points ({combos} in all), each cell naming which of x, x − n or x + n is not a \
         square and the witness, its sign or a prime; all checked in exact fractions before drawing.{}",
        if exact {
            "Exact ranks"
        } else {
            "Lower bounds for the rank"
        },
        parts.join("; "),
        if exact {
            " A complete 2-descent gives the same number as an upper bound."
        } else {
            ""
        }
    )
}

/// `describe._claimed`: the claims that were checked, as written.
fn claimed(held: &[String]) -> String {
    if held.is_empty() {
        String::new()
    } else {
        format!(" Checked before drawing: {}.", held.join("; "))
    }
}

fn table_text(p: &Params, data: &Data) -> Result<String, String> {
    let Data::Table(tab) = data else {
        unreachable!("data.table reads tables")
    };
    let got = table::series(tab, p)?;
    let kind = match p.str("mark") {
        "line" => "Line chart",
        "steps" => "Step chart",
        "bars" => "Bar chart",
        _ => "Dot plot",
    };
    let each: Vec<String> = got
        .series
        .iter()
        .map(|(label, pts)| {
            let label: String = label.chars().map(|c| if unshown(c) { '?' } else { c }).collect();
            let vals = || pts[1..].iter().map(|q| q.1);
            let lo = vals().fold(pts[0].1, |m, v| if v < m { v } else { m });
            let hi = vals().fold(pts[0].1, |m, v| if v > m { v } else { m });
            let n = pts.len();
            format!(
                "{label}: {n} value{}, from {} to {}",
                plural(n),
                py_repr(lo),
                py_repr(hi)
            )
        })
        .collect();
    let cond = strip(p.str("where"));
    let only = if cond.is_empty() {
        String::new()
    } else {
        format!(" (those with {cond})")
    };
    let group = if p.float("bin") > 0.0 {
        format!(
            ", the {} in each interval of {}{}",
            p.str("agg"),
            py_repr(p.float("bin")),
            if got.time { " seconds" } else { "" }
        )
    } else {
        String::new()
    };
    Ok(format!(
        "{kind} of {} series against {}, from {} of {} records{only}{group}{}. {}.{}",
        got.series.len(),
        if p.str("x").is_empty() {
            "the number of the record"
        } else {
            p.str("x")
        },
        got.rows,
        tab.rows.len(),
        if p.str("scale") == "log" {
            ", on a logarithmic scale"
        } else {
            ""
        },
        each.join("; "),
        claimed(&got.claims)
    ))
}

fn bytes_text(p: &Params, data: &Data) -> Result<String, String> {
    let Data::Raw(raw) = data else {
        unreachable!("data.bytes reads bytes")
    };
    let block = p.int("block");
    let st = rawbytes::statistics(rawbytes::selected(raw, p)?, block as usize);
    let fact = |k: &str| st.iter().find(|(n, _)| n == k).expect("a statistic").1;
    let Fact::Float(entropy) = fact("entropy") else {
        unreachable!("entropy is a float")
    };
    let colour = match p.str("color_by") {
        "value" => "its value".to_string(),
        "class" => "its class (zero, control, printable, high, 0xff)".to_string(),
        _ => format!("the repeated blocks of {block} bytes"),
    };
    Ok(format!(
        "{} bytes of a file, one cell each {}, coloured by {colour}: {} different values, entropy {} bits per byte, {} of {} \
         blocks of {block} bytes equal to an earlier one.{}",
        fact("size"),
        if p.str("order") == "hilbert" { "along a Hilbert curve" } else { "in rows" },
        fact("distinct"),
        fixed4(entropy),
        fact("repeats"),
        fact("blocks"),
        claimed(&check_claims(p.str("claims"), &st)?)
    ))
}

fn sandpile(p: &Params) -> String {
    let n = p.int("n");
    let order = p.str("order");
    let order = if order.is_empty() {
        String::new()
    } else {
        format!(" Its group order {order} was checked against the number of spanning trees.")
    };
    format!(
        "The identity of the sandpile group of a {n} × {n} grid, computed with Creutz's formula and checked to be \
         stable and to satisfy e ⊕ e = e; 0, 1, 2 and 3 grains as four steps of colour.{order}"
    )
}

fn bounds_text(p: &Params, data: &Data) -> Result<String, String> {
    let Data::Bounds(tab) = data else {
        unreachable!("data.bounds reads a table")
    };
    let mut counts = [0usize; 5];
    for (_, cells) in &tab.rows {
        for c in cells.iter().flatten() {
            counts[c.kind()] += 1;
        }
    }
    // Python counts in the order of bounds.NAMES (exact, lower, upper, range, unknown); KINDS indexes them
    let mut parts = Vec::new();
    if counts[1] > 0 {
        parts.push(format!("{} exact value{}", counts[1], plural(counts[1])));
    }
    for k in [0, 3, 2, 4] {
        if counts[k] > 0 {
            parts.push(format!(
                "{} {}{}",
                counts[k],
                bounds::NAMES[k].to_lowercase(),
                plural(counts[k])
            ));
        }
    }
    let mut checks = vec!["every range non-empty".to_string()];
    match p.str("monotone") {
        "rows" => checks.push("the values not decreasing along the rows".into()),
        "columns" => checks.push("the values not decreasing down the columns".into()),
        "both" => checks.push("the values not decreasing along rows and columns".into()),
        _ => {}
    }
    if p.bool("symmetric") {
        checks.push("the table symmetric".into());
    }
    let claims = bounds::parse_claims(p.str("claims"))?;
    if !claims.is_empty() {
        let shown: Vec<String> = claims
            .iter()
            .take(6)
            .map(|(r, c, cell)| format!("{r}, {c}: {}", cell.text))
            .collect();
        checks.push(format!(
            "the stated cells ({}{})",
            shown.join("; "),
            if claims.len() > 6 { " …" } else { "" }
        ));
    }
    Ok(format!(
        "A table of {} rows by {} columns ({}): {}. Each cell shows its value and is coloured by its kind. Checked \
         before drawing: {}.",
        tab.rows.len(),
        tab.cols.len(),
        tab.corner,
        parts.join(", "),
        checks.join(", ")
    ))
}

fn enclosures_text(p: &Params, data: &Data) -> Result<String, String> {
    let Data::Enclosures(balls) = data else {
        unreachable!("data.enclosures reads balls")
    };
    let rows = enclosures::check(balls, p)?;
    // min() keeps the first of equal values, as Python's does
    let lo = rows.iter().fold(&rows[0], |m, r| if r.3 < m.3 { r } else { m });
    let hi = rows.iter().map(|r| r.3).max().expect("not empty");
    let mut checks = vec!["every ball excludes 0".to_string()];
    if p.int("min_digits") != 0 {
        checks.push(format!("by at least {} digits", p.int("min_digits")));
    }
    let claims = enclosures::parse_claims(p.str("claims"))?.len();
    if claims > 0 {
        checks.push(format!(
            "{claims} stated bound{} on |z|, for every value in the ball",
            plural(claims)
        ));
    }
    let agrees = enclosures::parse_agrees(p.str("agrees"))?.len();
    if agrees > 0 {
        checks.push(format!(
            "agreement with {agrees} published value{} within the stated tolerance",
            plural(agrees)
        ));
    }
    Ok(format!(
        "{} certified enclosures |z − c| ≤ r on a logarithmic axis: for each, a bar from the radius r to the distance \
         |c| of the centre from 0, and the number of decimal digits by which the ball misses 0 (from {} for {} to \
         {hi}). Checked exactly before drawing: {}.",
        rows.len(),
        lo.3,
        lo.0,
        checks.join(", ")
    ))
}

fn bits_text(p: &Params, data: &Data) -> Result<String, String> {
    let Data::Sequence(terms) = data else {
        unreachable!("data.bits reads a b-file")
    };
    let rows = bits::check(terms, p)?;
    let nb: Vec<usize> = rows.iter().map(|(_, _, u)| u[u.len() - 1] + 1).collect();
    let combs = bits::parse_combs(p.str("combs"))?;
    let counts = bits::parse_ones(p.str("ones"))?;
    let (one, two, three) = (BigInt::from_i64(1), BigInt::from_i64(2), BigInt::from_i64(3));
    let mut done = Vec::new();
    if !combs.is_empty() {
        let items: Vec<String> = combs
            .iter()
            .take(12)
            .map(|(n, a, st, k)| {
                if *k == one {
                    format!("a({n}): {a}")
                } else {
                    let mut s = format!("a({n}): {a}, {}", a.add(st));
                    if *k > three {
                        s.push_str(", …");
                    }
                    if *k > two {
                        s.push_str(&format!(", {}", a.add(&k.sub(&one).mul(st))));
                    }
                    s
                }
            })
            .collect();
        let tail = if combs.len() > 12 {
            format!(" and {} more)", combs.len() - 12)
        } else {
            ")".to_string()
        };
        done.push(format!(
            "the positions of all the ones of {} term{}, at equal steps ({}{tail}",
            combs.len(),
            plural(combs.len()),
            items.join("; ")
        ));
    }
    if !counts.is_empty() {
        done.push(format!(
            "the number of ones of {} term{}",
            counts.len(),
            plural(counts.len())
        ));
    }
    let span = if rows.len() == 1 {
        format!("a({})", rows[0].0)
    } else {
        format!("The terms a({}) to a({})", rows[0].0, rows[rows.len() - 1].0)
    };
    let (lo, hi) = (*nb.iter().min().expect("rows"), *nb.iter().max().expect("rows"));
    let size = if lo == hi {
        format!("{lo} bits")
    } else {
        format!("{lo} to {hi} bits")
    };
    let checked = if done.is_empty() {
        String::new()
    } else {
        format!(" Checked exactly before drawing: {}.", done.join("; "))
    };
    Ok(format!(
        "{span} of an integer sequence in binary, one per row with the units on the right, {size} long{}.{checked}",
        if p.str("scale") == "each" {
            ", each row to its own width"
        } else {
            ", all on one scale"
        }
    ))
}

/// `describe.text`: the alternative text of one drawn layer (or of a MIDI piece: no data, w = h = 0).
pub fn text(gen: &Generator, p: &Params, data: Option<&Data>, w: usize, h: usize) -> Result<String, String> {
    let d = || data.expect("a data generator has its data");
    let out = match gen.name {
        "data.bits" => bits_text(p, d())?,
        "data.bounds" => bounds_text(p, d())?,
        "data.enclosures" => enclosures_text(p, d())?,
        "data.catalog" => catalog(p, d()),
        "data.dependent" => dependent(p, d()),
        "data.dependent3d" => dependent3d(p, d()),
        "anim.dependent3d" => spin3d(p, d()),
        "data.instances" => instances_text(p, d()),
        "data.sequence" => sequence(p, d()),
        "data.triangle" => triangles(p, d()),
        "data.rank" => rank(p, d()),
        "data.table" => table_text(p, d())?,
        "data.bytes" => bytes_text(p, d())?,
        "math.sandpile" => sandpile(p),
        "data.pratt" => pratt(d()),
        "data.circuit" => circuit_text(p, d())?,
        "data.circuit_refutation" => circuit_refutation(p, d()),
        "data.refutation" => refutation(p, d())?,
        "data.coloring" => coloring_text(p, d())?,
        _ => {
            let kind = match gen.kind {
                "image" => "image",
                "animation" => "animation",
                _ => "MIDI piece",
            };
            let size = if gen.kind != "midi" {
                format!("{w} × {h} pixels, ")
            } else {
                String::new()
            };
            let mut chars = gen.summary.chars();
            let head: String = chars.next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
            format!(
                "{head}{} ({kind}, {size}exactfig generator {}).",
                chars.as_str(),
                gen.name
            )
        }
    };
    if out.chars().count() <= MAX_ALT {
        Ok(out)
    } else {
        Ok(out.chars().take(MAX_ALT - 1).chain(['…']).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::fixed4;

    #[test]
    fn fixed4_rounds_the_binary_value_ties_to_even() {
        // Python: "%.4f" % x
        assert_eq!(fixed4(0.0), "0.0000");
        assert_eq!(fixed4(1.0), "1.0000");
        assert_eq!(fixed4(0.03125), "0.0312"); // an exact tie, to even
        assert_eq!(fixed4(0.09375), "0.0938"); // an exact tie, to even
        assert_eq!(fixed4(2.0 / 3.0), "0.6667");
        assert_eq!(fixed4(0.12345), "0.1235"); // 0.12345 is just above the tie in binary
        assert_eq!(fixed4(5e-324), "0.0000");
        assert_eq!(fixed4(0.99995), "1.0000"); // just above in binary
        assert_eq!(fixed4(0.99994), "0.9999");
    }
}
