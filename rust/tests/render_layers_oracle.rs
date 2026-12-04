//! `draw.annotate` and `compose` against Python: every recipe in fixtures/render_layers.txt (written by
//! make_render_fixture.py) must give the content hash Python gave, or its message. Shapes on and off small canvases,
//! some far beyond them, text in the 3×5 font, and figures of one to four layers (annotations, tiles, mathematics and
//! data read from fixtures/data) stacked over, under or as a mask; a fifth of each have a defect. The base folder is the
//! relative path Python used, from the repository root, so this test runs in its own binary: it changes the folder.

use exactfig::{json, render};
use std::path::Path;

#[test]
fn layer_recipes_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let text = include_str!("fixtures/render_layers.txt");
    let mut n = 0;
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
        n += 1;
    }
    assert_eq!(n, 320);
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}
