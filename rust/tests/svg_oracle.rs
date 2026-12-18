//! The SVG writer and reader against Python (fixtures written by make_svg_fixture.py):
//! - svg_render.txt: every image recipe of the render fixtures, written as SVG, byte for byte as Python writes it
//!   (the alternative text and the provenance inside); each file is then read back, and must give the same pixels,
//!   alternative text and provenance;
//! - svg_decode.txt: what svg.decode makes of small SVGs and of altered copies of them, refusals word for word.
//!
//! The data files are read from fixtures/data, the relative path Python used from the repository root, so this test
//! runs in its own binary: it changes the current folder.

use exactfig::json::{self, Json};
use exactfig::{png, render, sha256, svg};
use std::path::Path;

fn hex_bytes(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn svg_files_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let base = "rust/tests/fixtures/data";
    let (mut n, mut bad) = (0, Vec::new());
    for line in include_str!("fixtures/svg_render.txt").lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        let (file, rec, sha, size) = (cols[0], cols[1], cols[2], cols[3]);
        n += 1;
        let out = match render::render_as(&json::parse(rec).unwrap(), base, Some("svg")) {
            Ok(out) => out,
            Err(e) => {
                bad.push(format!("{file}: {rec}\n  rust refused: {e}"));
                continue;
            }
        };
        let got = sha256::hex(&sha256::sha256(&out.data));
        if got != sha || out.data.len().to_string() != size {
            bad.push(format!(
                "{file}: {rec}\n  python: {sha} {size}\n  rust:   {got} {}",
                out.data.len()
            ));
            continue;
        }
        let back = svg::decode(&out.data).unwrap();
        let pixels = png::pixels_sha256(back.width as u32, back.height as u32, &back.rgba);
        let normal = render::normalize(&json::parse(rec).unwrap(), Some(base)).unwrap();
        let recipe_sha = Json::Str(render::recipe_sha256(&normal).unwrap());
        let content = Json::Str(out.content_sha256.clone());
        if pixels != out.content_sha256
            || back.alt != out.alt
            || back.meta.get("recipe_sha256") != Some(&recipe_sha)
            || back.meta.get("content_sha256") != Some(&content)
        {
            bad.push(format!("{file}: {rec}\n  does not read back as it was written"));
        }
    }
    assert!(n >= 1500, "{n}");
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(4)].join("\n")
    );
}

#[test]
fn svg_decode_matches_python() {
    let (mut n, mut ok, mut bad) = (0, 0, Vec::new());
    for line in include_str!("fixtures/svg_decode.txt").lines() {
        let (hex, want) = line.split_once('\t').unwrap();
        n += 1;
        let got = match svg::decode(&hex_bytes(hex)) {
            Ok(d) => {
                ok += 1;
                format!(
                    "ok {} {} {} {} {}",
                    d.width,
                    d.height,
                    sha256::hex(&sha256::sha256(&d.rgba)),
                    json::dumps(&d.meta, true),
                    json::dumps(&Json::Str(d.alt.clone()), false)
                )
            }
            Err(e) => format!("err {e}"),
        };
        if got != want {
            bad.push(format!("{hex:.120}\n  python: {want:.300}\n  rust:   {got:.300}"));
        }
    }
    assert!(n >= 1000 && ok >= 100, "{n} cases, {ok} decoded");
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(5)].join("\n")
    );
}
