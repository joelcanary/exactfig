//! data.rank against Python: every recipe in fixtures/render_rank.txt (written by make_render_fixture.py) must give the
//! hash of the pixels Python drew, or Python's message: the points on the curve, every combination with the torsion and
//! its witness (a sign or a prime) included. It runs in its own binary because the recipes read fixtures/data from the
//! repository root.

use exactfig::{json, render};
use std::path::Path;

#[test]
fn rank_recipes_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let text = include_str!("fixtures/render_rank.txt");
    let (mut n, mut ok, mut two) = (0, 0, 0);
    let mut bad = Vec::new();
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, "rust/tests/fixtures/data") {
            Ok(r) => {
                ok += 1;
                two += (rec.contains("e-two") || rec.contains("e-gal")) as usize;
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
        ok >= 50 && two >= 20,
        "only {ok} recipes rendered, {two} of them with two points or more"
    );
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}
