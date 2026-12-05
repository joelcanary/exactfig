//! data.catalog against Python: every recipe in fixtures/render_catalog.txt (written by make_render_fixture.py) must
//! give the hash of the pixels Python drew, or Python's message; and every line of fixtures/catalog_parts.txt the same
//! result as catalog.check of that file with that statement and that budget for the simulation (it runs out at each
//! generation in turn). It runs in its own binary because the recipes read fixtures/data from the repository root.

use exactfig::forge::catalog::{self, Statement};
use exactfig::{dataio, json, render};
use std::path::Path;

fn root() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
}

#[test]
fn catalog_recipes_match_python() {
    root();
    let text = include_str!("fixtures/render_catalog.txt");
    let (mut n, mut ok) = (0, 0);
    let mut bad = Vec::new();
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, "rust/tests/fixtures/data") {
            Ok(r) => {
                ok += 1;
                format!("ok:{}", r.content_sha256)
            }
            Err(e) => format!("err:{e}"),
        };
        if got != want {
            bad.push(format!("{rec}\n  python: {want}\n  rust:   {got}"));
        }
        n += 1;
    }
    assert_eq!(n, 400);
    assert!(ok >= 50, "only {ok} recipes rendered");
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}

#[test]
fn catalog_check_and_budget_match_python() {
    root();
    let (mut n, mut spent, mut passed) = (0, 0, 0);
    let mut bad = Vec::new();
    for line in include_str!("fixtures/catalog_parts.txt").lines() {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "const" {
            assert_eq!(f[1], catalog::MAX_SIM_WORK.to_string(), "MAX_SIM_WORK");
            assert_eq!(f[2], catalog::MAX_ISLANDS.to_string(), "MAX_ISLANDS");
            continue;
        }
        assert_eq!(f.len(), 12, "{line}");
        let path = format!("rust/tests/fixtures/data/{}", f[2]);
        let pats = dataio::read_catalog(&path, &std::fs::read(&path).unwrap()).unwrap();
        let st = Statement {
            rule: f[3],
            check: f[4],
            period: f[5].parse().unwrap(),
            shift: f[6],
            strict: f[7] == "1",
            population: f[8].parse().unwrap(),
            count: f[9].parse().unwrap(),
            distinct: f[10] == "1",
        };
        let got = match catalog::check(&pats, &st, f[1].parse().unwrap()) {
            Ok(()) => {
                passed += 1;
                "ok".to_string()
            }
            Err(e) => {
                spent += e.contains("cell-generations") as usize;
                format!("err:{e}")
            }
        };
        if got != f[11] {
            bad.push(format!("{line}\n  rust: {got}"));
        }
        n += 1;
    }
    assert_eq!(n, 240);
    assert!(
        spent >= 60 && passed >= 20,
        "only {spent} budgets ran out, {passed} checks passed"
    );
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}
