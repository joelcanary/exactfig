//! data.dependent3d and anim.dependent3d against Python: every recipe in fixtures/render_boxes.txt (written by
//! make_render_fixture.py) must give what Python gave: for a picture the hash of its pixels, for an animation the hash
//! of its frames, its size, frame count, duration and, for a GIF, the very same file; or Python's message, the budgets
//! included. It runs in its own binary because the recipes read fixtures/data from the repository root.

use exactfig::sha256::{hex, sha256};
use exactfig::{json, render};
use std::path::Path;

#[test]
fn box_recipes_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let text = include_str!("fixtures/render_boxes.txt");
    let (mut n, mut ok, mut anims) = (0, 0, 0);
    let mut bad = Vec::new();
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, "rust/tests/fixtures/data") {
            Ok(r) if r.kind == "animation" => {
                let file = if r.data.starts_with(b"GIF") {
                    format!("gif:{}", hex(&sha256(&r.data)))
                } else {
                    String::from_utf8_lossy(&r.data[1..4]).into_owned()
                };
                ok += 1;
                anims += 1;
                format!(
                    "ok:{}:{}:{}x{}:{}:{}:{file}",
                    r.content_sha256, r.kind, r.width, r.height, r.frames, r.duration_ms
                )
            }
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
    assert_eq!(n, 300);
    assert!(
        ok >= 60 && anims >= 15,
        "only {ok} recipes rendered, {anims} of them animations"
    );
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}
