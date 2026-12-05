//! data.pratt against Python: every recipe in fixtures/render_pratt.txt (written by make_render_fixture.py) must give
//! the hash of the pixels Python drew, or Python's message; and every line of fixtures/pratt_parts.txt the same result
//! as pratt.check with that budget for the modular powers (it runs out at each power in turn) or as pratt.tree (its
//! order and slots, and MAX_TREE). It runs in its own binary because the recipes read fixtures/data from the
//! repository root.

use exactfig::dataio;
use exactfig::forge::pratt;
use exactfig::sha256::{hex, sha256};
use exactfig::{json, render};
use std::path::Path;

fn root() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
}

#[test]
fn pratt_recipes_match_python() {
    root();
    let text = include_str!("fixtures/render_pratt.txt");
    let (mut n, mut ok, mut big) = (0, 0, 0);
    let mut bad = Vec::new();
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, "rust/tests/fixtures/data") {
            Ok(r) => {
                ok += 1;
                big += ["p-big", "p-wide", "p-deep", "p-gal"].iter().any(|f| rec.contains(f)) as usize;
                format!("ok:{}", r.content_sha256)
            }
            Err(e) => format!("err:{e}"),
        };
        if got != want {
            bad.push(format!("{rec}\n  python: {want}\n  rust:   {got}"));
        }
        n += 1;
    }
    assert_eq!(n, 300);
    assert!(
        ok >= 60 && big >= 20,
        "only {ok} recipes rendered, {big} of them large trees"
    );
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}

#[test]
fn pratt_check_budget_and_tree_match_python() {
    root();
    let (mut n, mut spent, mut trees) = (0, 0, 0);
    let mut bad = Vec::new();
    for line in include_str!("fixtures/pratt_parts.txt").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        let (name, want) = if f[0] == "check" { (f[2], f[3]) } else { (f[1], f[2]) };
        let path = format!("rust/tests/fixtures/data/{name}");
        let nodes = dataio::read_pratt(&path, &std::fs::read(&path).unwrap()).unwrap();
        let got = if f[0] == "check" {
            let budget: i128 = f[1].parse().unwrap();
            match pratt::check(&nodes, "", 0, budget) {
                Ok(()) => "ok".to_string(),
                Err(e) => {
                    spent += e.contains("steps of modular arithmetic") as usize;
                    format!("err:{e}")
                }
            }
        } else {
            trees += 1;
            match pratt::tree(&nodes) {
                Ok((out, edges, leaves)) => {
                    let o: Vec<String> = out.iter().map(|(q, d, x2)| format!("{q},{d},{x2}")).collect();
                    let e: Vec<String> = edges.iter().map(|(a, b)| format!("{a},{b}")).collect();
                    let text = format!("{}|{}|{leaves}", o.join(";"), e.join(";"));
                    format!("ok:{}", hex(&sha256(text.as_bytes())))
                }
                Err(e) => format!("err:{e}"),
            }
        };
        if got != want {
            bad.push(format!("{line}\n  rust: {got}"));
        }
        n += 1;
    }
    assert_eq!(n, 240);
    assert!(
        spent >= 60 && trees >= 50,
        "only {spent} budgets ran out, {trees} trees"
    );
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}
