//! data.sequence and data.bits against Python: every recipe in fixtures/render_seq.txt (written by
//! make_render_fixture.py) must give the hash of the pixels Python drew, or Python's message, the checks of the terms,
//! combs and counts included. It runs in its own binary because the recipes read fixtures/data from the repository root.

use exactfig::{json, render};
use std::path::Path;

#[test]
fn sequence_recipes_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let text = include_str!("fixtures/render_seq.txt");
    let (mut n, mut ok, mut bits) = (0, 0, 0);
    let mut bad = Vec::new();
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, "rust/tests/fixtures/data") {
            Ok(r) => {
                ok += 1;
                bits += rec.contains("\"data.bits\"") as usize;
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
    assert!(
        ok >= 70 && bits >= 15,
        "only {ok} recipes rendered, {bits} of them data.bits"
    );
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}
