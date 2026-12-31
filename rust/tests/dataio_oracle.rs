//! The data readers against Python's: every file in fixtures/dataio.txt (written by make_dataio_fixture.py from
//! exactfig.data.io.load) must read to the same values, or be refused with the same message.

mod common;

use common::{none_differ, unhex};
use exactfig::dataio::{self, Data};
use exactfig::json::Json;
use exactfig::pystr::py_ascii;
use exactfig::sha256::{hex, sha256};

/// The text make_dataio_fixture.canonical hashes.
fn canonical(d: &Data) -> String {
    let bits = |v: &f64| {
        if v.is_nan() {
            "nan".to_string()
        } else {
            format!("{:016x}", v.to_bits())
        }
    };
    let mut parts: Vec<String>;
    match d {
        Data::Grid(g) => {
            parts = vec!["grid".into(), g.width.to_string(), g.height.to_string()];
            parts.extend(g.values.iter().map(bits));
        }
        Data::Points(p) => {
            parts = vec!["points".into(), p.xs.len().to_string()];
            parts.extend(p.xs.iter().chain(&p.ys).chain(&p.vs).map(bits));
        }
        Data::Boards(boards) => {
            parts = vec!["boards".into(), boards.len().to_string()];
            for b in boards {
                parts.extend([b.w.to_string(), b.h.to_string(), b.cells.len().to_string()]);
                parts.extend(b.cells.iter().map(|(x, y)| format!("{x},{y}")));
            }
        }
        Data::Sequence(terms) => {
            parts = vec!["sequence".into(), terms.len().to_string()];
            parts.extend(terms.iter().map(|(n, v)| format!("{n}:{v}")));
        }
        Data::Triangles(tris) => {
            parts = vec!["triangles".into(), tris.len().to_string()];
            parts.extend(
                tris.iter()
                    .map(|t| t.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")),
            );
        }
        Data::Curves(curves) => {
            parts = vec!["curves".into(), curves.len().to_string()];
            parts.extend(curves.iter().map(|(n, pts)| {
                let p: Vec<String> = pts.iter().map(|(x, y)| format!("{x};{y}")).collect();
                format!("{n}:{}", p.join(","))
            }));
        }
        Data::Primes(lines) => {
            parts = vec!["primes".into(), lines.len().to_string()];
            parts.extend(lines.iter().map(|(p, g, fac)| {
                let f: Vec<String> = fac.iter().map(|(q, e)| format!("{q}^{e}")).collect();
                format!("{p}:{g}:{}", f.join(","))
            }));
        }
        Data::Image(img) => {
            parts = vec![
                "image".into(),
                img.width.to_string(),
                img.height.to_string(),
                hex(&sha256(&img.rgba)),
            ];
        }
        Data::Patterns(pats) => {
            parts = vec!["patterns".into(), pats.len().to_string()];
            parts.extend(
                pats.iter()
                    .map(|c| c.iter().map(|(x, y)| format!("{x},{y}")).collect::<Vec<_>>().join(";")),
            );
        }
        Data::Colorings(cols) => {
            parts = vec!["colorings".into(), cols.len().to_string()];
            parts.extend(
                cols.iter()
                    .map(|c| c.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(".")),
            );
        }
        Data::Boxes(boxes) => {
            parts = vec!["boxes".into(), boxes.len().to_string()];
            for b in boxes {
                let (w, h, d) = b.dims;
                parts.extend([format!("{w}x{h}x{d}"), b.cells.len().to_string()]);
                parts.extend(b.cells.iter().map(|(x, y, z)| format!("{x},{y},{z}")));
            }
        }
        Data::Enclosures(b) => {
            parts = vec!["enclosures".into(), b.len().to_string()];
            // hexadecimal, as the fixture writes it (str() in Python refuses integers of more than 4300 digits)
            let hx = |q: &exactfig::rational::Rational| {
                let (n, d) = q.reduced();
                let digits = |v: &exactfig::bigint::BigInt| {
                    let (mut v, mut out) = (v.abs(), Vec::new());
                    while !v.is_zero() {
                        out.push(char::from_digit(v.rem_u32(16), 16).unwrap());
                        v = v.shr(4);
                    }
                    if out.is_empty() {
                        out.push('0');
                    }
                    out.iter().rev().collect::<String>()
                };
                format!(
                    "{}{}/{}",
                    if n.is_negative() { "-" } else { "" },
                    digits(&n),
                    digits(&d)
                )
            };
            parts.extend(
                b.iter()
                    .map(|(lab, re, im, r)| format!("{lab}:{}|{}|{}", hx(re), hx(im), hx(r))),
            );
        }
        Data::Bounds(b) => {
            let cell = |c: &Option<exactfig::dataio::exact::Cell>| match c {
                None => ".".to_string(),
                Some(c) => {
                    let end =
                        |v: &Option<exactfig::bigint::BigInt>| v.as_ref().map_or(String::new(), |v| v.to_string());
                    format!("{}|{}|{}", c.text, end(&c.lo), end(&c.hi))
                }
            };
            parts = vec!["bounds".into(), b.corner.clone(), b.cols.len().to_string()];
            parts.extend(b.cols.iter().cloned());
            parts.extend(
                b.rows
                    .iter()
                    .map(|(lab, cells)| format!("{lab}:{}", cells.iter().map(cell).collect::<Vec<_>>().join(";"))),
            );
        }
        Data::Proof(p) => {
            parts = vec!["proof".into(), p.steps.len().to_string()];
            parts.extend(p.steps.iter().map(|s| {
                let j = |v: &[i64]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
                match s {
                    exactfig::dataio::Step::Add(id, lits, hints) => format!("a{id}:{}:{}", j(lits), j(hints)),
                    exactfig::dataio::Step::Delete(ids) => format!("d:{}", j(ids)),
                }
            }));
        }
        Data::Circuit(c) => {
            parts = vec!["circuit".into(), c.inputs.to_string(), c.output.clone()];
            parts.extend(c.gates.iter().map(|(nm, t, a, b)| {
                let t: String = t.iter().map(|&v| if v { '1' } else { '0' }).collect();
                format!("{nm}={t}:{a},{b}")
            }));
        }
        Data::Instances(d) => {
            let meta = |k: &String, v: &Json| match v {
                Json::Str(s) => format!("{}=s:{}", py_ascii(k), py_ascii(s)),
                Json::Int(t) => format!("{}=i:{t}", py_ascii(k)),
                Json::Float(x) => format!("{}=f:{}", py_ascii(k), bits(x)),
                _ => unreachable!("meta holds strings and numbers"),
            };
            let masks = |ms: Option<&Vec<Vec<usize>>>| -> Vec<String> {
                match ms {
                    None => vec!["none".into()],
                    Some(ms) => std::iter::once(ms.len().to_string())
                        .chain(
                            ms.iter()
                                .map(|m| m.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",")),
                        )
                        .collect(),
                }
            };
            parts = vec!["instances".into(), d.width.to_string(), d.height.to_string()];
            parts.extend(masks(Some(&d.truth)));
            parts.extend(masks(d.prediction.as_ref()));
            parts.extend(d.meta.iter().map(|(k, v)| meta(k, v)));
        }
        Data::Table(t) => {
            parts = vec!["table".into(), t.rows.len().to_string()];
            parts.extend(t.columns.iter().chain(t.rows.iter().flatten()).map(|c| py_ascii(c)));
        }
        Data::Raw(raw) => {
            let digits: String = raw.iter().map(|b| format!("{b:02x}")).collect();
            parts = vec!["raw".into(), digits];
        }
        Data::Frames(grids) => {
            parts = vec!["frames".into(), grids.len().to_string()];
            for g in grids {
                parts.extend([g.width.to_string(), g.height.to_string()]);
                parts.extend(g.values.iter().map(bits));
            }
        }
    }
    hex(&sha256(parts.join(" ").as_bytes()))
}

fn outcome(shape: &str, fmt: &str, name: &str, raw: &[u8]) -> String {
    let fmt = if fmt.is_empty() {
        match dataio::format_of(name) {
            Ok(f) => f,
            Err(e) => return format!("err:{e}"),
        }
    } else {
        fmt
    };
    match dataio::load_bytes(name, raw, shape, fmt) {
        Ok(d) => format!("ok:{}", canonical(&d)),
        Err(e) => format!("err:{e}"),
    }
}

/// Every line of a fixture, `count` of them: shape, format, name, bytes, outcome.
fn files_match(text: &str, count: usize) {
    let (mut n, mut bad) = (0, Vec::new());
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        assert_eq!(f.len(), 5, "{line}");
        let got = outcome(f[0], f[1], f[2], &unhex(f[3]));
        if got != f[4] {
            bad.push(format!(
                "{} {} {}\n  python: {}\n  rust:   {got}",
                f[0], f[1], f[2], f[4]
            ));
        }
        n += 1;
    }
    assert_eq!(n, count);
    none_differ(&bad, n);
}

#[test]
fn data_files_read_as_python_reads_them() {
    files_match(include_str!("fixtures/dataio.txt"), 2490);
}

#[test]
fn files_of_other_programs_read_as_python_reads_them() {
    files_match(include_str!("fixtures/dataio_open.txt"), 870);
}
