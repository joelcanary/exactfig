//! The gallery as oracle: every recipe in examples/recipes whose generator is ported is rendered in Rust and its
//! content hash (SHA-256 of the canonical pixels, or of the bytes of a MIDI file) must equal the one Python recorded in
//! gallery/manifest.json.

use exactfig::json::{self, Json};
use exactfig::sha256::{hex, sha256};
use exactfig::{anim, png, registry, render};
use std::fs;
use std::path::Path;

fn load(path: &Path) -> Json {
    let raw = fs::read(path).unwrap();
    let text = json::decode_text(&raw, &path.display().to_string()).unwrap();
    json::parse(&text).unwrap()
}

#[test]
fn ported_gallery_recipes_match_the_manifest() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let manifest = load(&root.join("gallery/manifest.json"));
    let assets = manifest.get("assets").expect("assets");
    let ported: Vec<&str> = registry::all().iter().map(|g| g.name).collect();
    let mut names: Vec<_> = fs::read_dir(root.join("examples/recipes"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    names.sort();
    let mut checked = 0;
    let mut seen = std::collections::BTreeSet::new();
    for path in names {
        let recipe = load(&path);
        let Some(Json::Str(gen)) = recipe.get("generator") else {
            continue;
        };
        if !ported.contains(&gen.as_str()) {
            continue;
        }
        let out = recipe.get("output").and_then(Json::as_str).expect("output");
        let rec = assets.get(out).unwrap_or_else(|| panic!("{out} not in the manifest"));
        let want = rec.get("output").unwrap();
        let base = root.join("gallery");
        let got = render::render(&recipe, base.to_str().unwrap()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert_eq!(
            got.content_sha256,
            want.get("content_sha256").unwrap().as_str().unwrap(),
            "{}",
            path.display()
        );
        if got.kind == "midi" {
            // no pixels: the file is the content, Python's byte for byte
            assert_eq!(
                hex(&sha256(&got.data)),
                want.get("file_sha256").unwrap().as_str().unwrap(),
                "{}",
                path.display()
            );
            assert_eq!(
                got.data.len() as i64,
                want.get("bytes").unwrap().as_i64().unwrap(),
                "{}",
                path.display()
            );
            seen.insert(gen.clone());
            checked += 1;
            continue;
        }
        assert_eq!(
            got.width as i64,
            want.get("width").unwrap().as_i64().unwrap(),
            "{}",
            path.display()
        );
        assert_eq!(
            got.height as i64,
            want.get("height").unwrap().as_i64().unwrap(),
            "{}",
            path.display()
        );
        if got.kind == "animation" {
            // a GIF has no zlib in it: the file is Python's byte for byte, and it decodes to its frames
            assert_eq!(
                hex(&sha256(&got.data)),
                want.get("file_sha256").unwrap().as_str().unwrap(),
                "{}",
                path.display()
            );
            let (w, h, frames) = anim::decode(&got.data, None).unwrap();
            assert_eq!(
                anim::frames_sha256(w, h, &frames),
                got.content_sha256,
                "{}",
                path.display()
            );
        } else if got.data.starts_with(b"<?xml") {
            // an SVG holds no compressed data: the file is Python's byte for byte (provenance and alternative text
            // included), and it reads back to the same pixels
            assert_eq!(
                hex(&sha256(&got.data)),
                want.get("file_sha256").unwrap().as_str().unwrap(),
                "{}",
                path.display()
            );
            let back = exactfig::svg::decode(&got.data).unwrap();
            assert_eq!(
                png::pixels_sha256(back.width as u32, back.height as u32, &back.rgba),
                got.content_sha256,
                "{}",
                path.display()
            );
        } else {
            // the bytes are not Python's (Python compresses with the system zlib, Rust with its own deflate; verify
            // compares pixels for that reason), but they must decode back to the very same pixels
            let (w, h, rgba) = png::decode(&got.data, None).unwrap();
            assert_eq!(
                png::pixels_sha256(w, h, &rgba),
                got.content_sha256,
                "{}",
                path.display()
            );
        }
        seen.insert(gen.clone());
        // the generators of a figure's layers are exercised too (draw.annotate only appears as a layer)
        if let Some(Json::Arr(layers)) = recipe.get("layers") {
            for layer in layers {
                if let Some(Json::Str(g)) = layer.get("generator") {
                    seen.insert(g.clone());
                }
            }
        }
        checked += 1;
    }
    // every ported generator is exercised by the gallery
    assert_eq!(seen.len(), ported.len(), "generators with a gallery recipe: {seen:?}");
    assert!(checked >= 68, "only {checked} recipes checked");
}

#[test]
fn errors_say_what_python_says() {
    let bad = |text: &str| render::normalize(&json::parse(text).unwrap(), None).unwrap_err();
    assert_eq!(
        bad(r#"{"generator": "forge.tile.stone", "seed": 1, "colour": 2}"#),
        "unknown recipe keys ['colour']"
    );
    assert_eq!(
        bad(r#"{"generator": "forge.tile.stone", "seed": true}"#),
        "seed must be a string or integer (at most 64 characters)"
    );
    assert_eq!(
        bad(r#"{"generator": "forge.tile.stone", "seed": 1, "params": {"cells": 0}}"#),
        "param 'cells': 0 is not a valid int in [1, 32]"
    );
    assert_eq!(
        bad(r#"{"generator": "forge.tile.stone", "seed": 1, "params": {"jiter": 0}}"#),
        "forge.tile.stone: unknown params ['jiter'] (known: ['cells', 'cracks', 'jitter', 'joint_ramp', 'mortar', 'ramp'])"
    );
    assert_eq!(
        bad(r#"{"generator": "forge.tile.stone", "seed": 1, "size": [0, 8]}"#),
        "size must be [w, h] with 1..512"
    );
    assert_eq!(
        bad(r#"{"generator": "forge.tile.stone", "seed": 1, "scale": 1.0}"#),
        "scale must be an integer 1..16 (nearest neighbour)"
    );
    assert_eq!(
        bad(r#"{"generator": "music.piece", "seed": 1, "size": [8, 8]}"#),
        "music.piece does not take 'size'"
    );
    assert_eq!(
        bad(r#"{"generator": "data.field", "seed": 1}"#),
        "data.field needs \"input\": {\"path\": …, \"format\": …, \"sha256\": …}"
    );
    assert_eq!(
        bad(r#"{"generator": "data.field", "seed": 1, "input": {"path": "a/../b.csv"}}"#),
        "input path 'a/../b.csv' must be relative, with '/', and stay inside its folder"
    );
    assert_eq!(
        bad(r#"{"generator": "data.field", "seed": 1, "input": {"path": "b.png"}}"#),
        "data.field: format 'png' cannot hold grid data (use one of csv, pgm, npy, json, asc, mtx, fits)"
    );
    assert_eq!(
        bad(r#"{"generator": "data.scatter", "seed": 1, "input": {"path": "b.csv"}}"#),
        "input 'b.csv': give its sha256, or render it from the folder that holds it"
    );
    assert_eq!(
        bad(r#"{"generator": "data.scatter", "seed": 1, "input": {"path": "b.csv", "sha256": "ab"}}"#),
        "input sha256 must be 64 lowercase hex digits"
    );
    assert_eq!(
        bad(r#"{"generator": "forge.tile.stone", "seed": 1, "input": {"path": "b.csv"}}"#),
        "forge.tile.stone does not take an input file"
    );
    let star = render::render(
        &json::parse(r#"{"generator": "forge.sky.gradient", "seed": 1, "params": {"star_gap": 0.5}}"#).unwrap(),
        ".",
    );
    assert_eq!(
        star.unwrap_err(),
        "param 'star_gap': 0.5 is below 1 px (use 0 for no stars, or at least 1)"
    );
}

#[test]
fn schema_edges_render() {
    // the edges that crashed in Python before 0.18: no star band, no leaves, a one-colour ramp with error diffusion
    for text in [
        r#"{"generator": "forge.sky.gradient", "seed": 1, "params": {"star_band": 0}}"#,
        r#"{"generator": "forge.flora.tree", "seed": 1, "params": {"leaf_size": 0}}"#,
        // a canvas narrower than the crown: the scale was about -3e9 (lines of billions of points) before 0.18
        r#"{"generator": "forge.flora.tree", "seed": "s-208776", "size": [7, 17],
            "params": {"preset": "bush", "iterations": 1, "sway": 0.0}}"#,
        r#"{"generator": "forge.tile.cave", "seed": 1, "params": {"ramp": "bone", "floor_ramp": "ink"}}"#,
        r##"{"generator": "forge.sky.gradient", "seed": 1, "palette": {"colors": ["#102030", "#ffffff"],
            "ramps": {"dusk": [0], "ember": [0], "bone": [1]}}, "params": {"dither": "atkinson"}}"##,
    ] {
        render::render(&json::parse(text).unwrap(), ".").unwrap_or_else(|e| panic!("{text}: {e}"));
    }
}

#[test]
fn quoted_names_match_python() {
    // fixtures/render_names.txt: names that repr() quotes differently on different Pythons, or that need an escape, in
    // every message that quotes a key, path, format, palette or colour: ascii() in Python, py_ascii in Rust
    let text = include_str!("fixtures/render_names.txt");
    let mut n = 0;
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, ".") {
            Ok(r) => format!("ok:{}", r.content_sha256),
            Err(e) => format!("err:{e}"),
        };
        assert_eq!(got, want, "{rec}");
        n += 1;
    }
    assert_eq!(n, 110);
}

#[test]
fn random_recipes_match_python() {
    // fixtures/render.txt: random recipes (some invalid on purpose) and what Python gave: ok:<content sha> or err:<message>
    let text = include_str!("fixtures/render.txt");
    let mut n = 0;
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let recipe = json::parse(rec).unwrap();
        let got = match render::render(&recipe, ".") {
            Ok(r) => format!("ok:{}", r.content_sha256),
            Err(e) => format!("err:{e}"),
        };
        assert_eq!(got, want, "{rec}");
        n += 1;
    }
    assert_eq!(n, 680);
}
