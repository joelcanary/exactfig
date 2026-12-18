//! The alternative text against Python: every recipe that draws in the other render fixtures, listed in
//! fixtures/render_alt.txt (written by make_alt_fixture.py) with the text exactfig.render gave it, must give the same
//! text here, character for character. The data files are read from fixtures/data, the relative path Python used
//! from the repository root, so this test runs in its own binary: it changes the current folder.

use exactfig::{json, registry, render};
use std::collections::BTreeSet;
use std::path::Path;

#[test]
fn alternative_texts_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let text = include_str!("fixtures/render_alt.txt");
    let (mut n, mut bad) = (0, Vec::new());
    let (mut files, mut gens) = (BTreeSet::new(), BTreeSet::new());
    for line in text.lines() {
        let mut cols = line.splitn(3, '\t');
        let (file, rec, want) = (cols.next().unwrap(), cols.next().unwrap(), cols.next().unwrap());
        let recipe = json::parse(rec).unwrap();
        let want = json::parse(want).unwrap();
        let want = want.as_str().expect("the text as a JSON string");
        gens.insert(recipe.get("generator").unwrap().as_str().unwrap().to_string());
        if let Some(json::Json::Arr(layers)) = recipe.get("layers") {
            for layer in layers {
                gens.insert(layer.get("generator").unwrap().as_str().unwrap().to_string());
            }
        }
        files.insert(file);
        match render::render(&recipe, "rust/tests/fixtures/data") {
            Ok(r) if r.alt == want => {}
            Ok(r) => bad.push(format!("{file}: {rec}\n  python: {want}\n  rust:   {}", r.alt)),
            Err(e) => bad.push(format!("{file}: {rec}\n  python: {want}\n  rust refused: {e}")),
        }
        n += 1;
    }
    assert_eq!(n, 2236);
    assert_eq!(files.len(), 20, "{files:?}"); // the 19 render fixtures and the extra recipes
    let missing: Vec<&str> = registry::all()
        .iter()
        .map(|g| g.name)
        .filter(|g| !gens.contains(*g))
        .collect();
    assert!(missing.is_empty(), "no recipe for {missing:?}");
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(6)].join("\n")
    );
}
