//! data.circuit_refutation against Python: every recipe in fixtures/render_circuit_refutation.txt (written by make_render_fixture.py) reads
//! its proof from fixtures/data, pinned by SHA-256, and must give the content hash Python gave, or its message. The base
//! folder is the relative path Python used, from the repository root (the messages quote it), so this test runs in its
//! own binary: it changes the current folder.

use exactfig::{json, render};
use std::path::Path;

#[test]
fn circuit_refutation_recipes_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let text = include_str!("fixtures/render_circuit_refutation.txt");
    let (mut n, mut ok) = (0, 0);
    let mut bad = Vec::new();
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, "rust/tests/fixtures/data") {
            Ok(r) => format!("ok:{}", r.content_sha256),
            Err(e) => format!("err:{e}"),
        };
        if got != want {
            bad.push(format!("{rec}\n  python: {want}\n  rust:   {got}"));
        }
        ok += want.starts_with("ok:") as usize;
        n += 1;
    }
    assert_eq!(n, 300);
    assert!(ok >= 60, "only {ok} recipes drew");
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}
