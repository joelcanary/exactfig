//! The manifest entry against Python: every recipe of fixtures/render_alt.txt, drawn here, must give the entry
//! fixtures/entry.txt holds (written by make_entry_fixture.py from exactfig.provenance.entry_for), key for key and in
//! the same order: the normal-form recipe, its hash, the generator's identity, the output's hashes and size, the
//! palette, the budget, each input file with what it holds, and the alternative text. The data files are read from
//! fixtures/data, the relative path Python used, so this test runs in its own binary: it changes the current folder.
//!
//! One thing may differ, by design: a PNG's compressed bytes. Python compresses with the system's zlib (two zlib builds
//! may already disagree) and the crate with its own deflate, so for a PNG file the `file_sha256` and `bytes` of the
//! output are left out of the comparison; its pixels are not (`content_sha256`), nor anything else. GIF and MIDI files
//! must be Python's byte for byte.

use exactfig::{json, provenance, render};
use std::path::Path;

#[test]
fn entries_match_python() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let text = include_str!("fixtures/entry.txt");
    let (mut n, mut with_inputs, mut pngs, mut bad) = (0, 0, 0, Vec::new());
    for line in text.lines() {
        let mut cols = line.splitn(3, '\t');
        let (file, rec, want) = (cols.next().unwrap(), cols.next().unwrap(), cols.next().unwrap());
        let recipe = json::parse(rec).unwrap();
        let base = "rust/tests/fixtures/data";
        let got = render::render(&recipe, base).and_then(|out| {
            Ok((
                provenance::entry_for(&recipe, &out, Some(base))?,
                out.data.starts_with(b"\x89PNG"),
            ))
        });
        match got {
            Ok((mut e, png)) => {
                let mut want_json = json::parse(want).unwrap();
                if png {
                    mask_file(&mut e);
                    mask_file(&mut want_json);
                    pngs += 1;
                }
                let want = json::dumps(&want_json, false);
                let want = want.as_str();
                let e = json::dumps(&e, false);
                if e != want {
                    let at = e.bytes().zip(want.bytes()).position(|(a, b)| a != b).unwrap_or(0);
                    let lo = at.saturating_sub(60);
                    bad.push(format!(
                        "{file}: {rec}\n  python: …{}\n  rust:   …{}",
                        &want[lo..(at + 80).min(want.len())],
                        &e[lo..(at + 80).min(e.len())]
                    ));
                }
                if e.contains("\"inputs\":") {
                    with_inputs += 1;
                }
            }
            Err(ex) => bad.push(format!("{file}: {rec}\n  rust refused: {ex}")),
        }
        n += 1;
    }
    assert_eq!(n, 2236);
    assert!(
        pngs < 2000,
        "{pngs} PNG files: the GIF and MIDI ones must be compared whole"
    );
    assert!(with_inputs > 500, "only {with_inputs} entries read a file");
    assert!(
        bad.is_empty(),
        "{} of {n} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(5)].join("\n")
    );
}

/// Blank the output's file hash and size, which follow the compressor.
fn mask_file(e: &mut json::Json) {
    if let json::Json::Obj(kv) = e {
        for (k, v) in kv.iter_mut() {
            if k == "output" {
                if let json::Json::Obj(o) = v {
                    for (key, x) in o.iter_mut() {
                        if key == "file_sha256" || key == "bytes" {
                            *x = json::Json::Null;
                        }
                    }
                }
            }
        }
    }
}
