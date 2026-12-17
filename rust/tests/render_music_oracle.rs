//! music.piece against Python: every recipe in fixtures/render_music.txt (written by make_render_fixture.py) must give
//! the SHA-256 of the MIDI bytes Python gave, or Python's message (a source argument it does not take, out of range,
//! a night asked of an ensemble without one, a parameter of the wrong kind, a MIDI generator as a layer).

use exactfig::{json, render};

#[test]
fn music_recipes_match_python() {
    let text = include_str!("fixtures/render_music.txt");
    let (mut n, mut ok) = (0, 0);
    let mut bad = Vec::new();
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, ".") {
            Ok(r) => format!("ok:{}", r.content_sha256),
            Err(e) => format!("err:{e}"),
        };
        if got != want {
            bad.push(format!("{rec}\n  python: {want}\n  rust:   {got}"));
        }
        ok += want.starts_with("ok:") as usize;
        n += 1;
    }
    assert_eq!(n, 401);
    assert!(ok >= 200, "only {ok} recipes composed");
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(8)].join("\n")
    );
}
