//! What a manifest is made of, against Python (fixtures written by make_normal_fixture.py):
//! - normal.txt: for every recipe that draws in the render fixtures, the normal form render.normalize gives, with its
//!   keys in the same order, its recipe_sha256 and render.identity in canonical JSON (the generators' source hashes);
//! - json_dumps.txt: render.canonical of 3,003 JSON values, odd strings and floats of every size among them.
//!
//! The data files are read from fixtures/data, the relative path Python used from the repository root, so this test
//! runs in its own binary: it changes the current folder.

use exactfig::{json, render};
use std::path::Path;

#[test]
fn normal_forms_and_identities_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let text = include_str!("fixtures/normal.txt");
    let (mut n, mut bad) = (0, Vec::new());
    for line in text.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        let (file, rec, ordered, sha, ident) = (cols[0], cols[1], cols[2], cols[3], cols[4]);
        let normal = match render::normalize(&json::parse(rec).unwrap(), Some("rust/tests/fixtures/data")) {
            Ok(normal) => normal,
            Err(e) => {
                bad.push(format!("{file}: {rec}\n  rust refused: {e}"));
                continue;
            }
        };
        let got = json::dumps(&render::normal_json(&normal).unwrap(), false);
        let got_sha = render::recipe_sha256(&normal).unwrap();
        let got_ident = String::from_utf8(json::canonical(&render::identity(&normal).unwrap())).unwrap();
        if got != ordered || got_sha != sha || got_ident != ident {
            bad.push(format!(
                "{file}: {rec}\n  python: {ordered} {sha} {ident}\n  rust:   {got} {got_sha} {got_ident}"
            ));
        }
        n += 1;
    }
    assert!(n >= 2233, "{n}");
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(4)].join("\n")
    );
}

#[test]
fn canonical_json_matches_python() {
    let text = include_str!("fixtures/json_dumps.txt");
    let (mut n, mut bad) = (0, Vec::new());
    for line in text.lines() {
        let (src, want) = line.split_once('\t').unwrap();
        let got = String::from_utf8(json::canonical(&json::parse(src).unwrap())).unwrap();
        if got != want {
            bad.push(format!("{src}\n  python: {want}\n  rust:   {got}"));
        }
        n += 1;
    }
    assert_eq!(n, 3003);
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(6)].join("\n")
    );
}
