//! `record` against Python: fixtures/record.txt (written by make_verify_fixture.py) holds a sequence of record calls
//! (every recipe; then one recipe changed, unchanged, changed back and changed 22 more times, so its history fills to
//! its limit; then a recipe that fails) and the manifest, log and error Python gave after each. The same calls here
//! must leave the same manifest, as the same text, and log the same lines. A PNG's compressed bytes are the one
//! exception (the system's zlib against the crate's deflate): for a PNG the output's `file_sha256` and `bytes`, the
//! byte count of its log line, and so the manifest's digest, are left out of the comparison. This test changes the
//! current folder, so it runs in its own binary.

use exactfig::json::{self, Json};
use exactfig::provenance;

fn b64(t: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64"),
    };
    let t: Vec<u8> = t.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::new();
    for ch in t.chunks(4) {
        let n = ch
            .iter()
            .enumerate()
            .fold(0u32, |a, (i, &x)| a | (val(x) as u32) << (18 - 6 * i));
        for k in 0..ch.len() - 1 {
            out.push((n >> (16 - 8 * k)) as u8);
        }
    }
    out
}

fn is_png(name: &str) -> bool {
    name.ends_with(".png")
}

/// The manifest's text with the compressor's traces blanked: PNG file hashes and sizes, and the digest.
fn masked(text: &str) -> String {
    let mut m = json::parse(text).unwrap();
    if let Json::Obj(kv) = &mut m {
        for (k, v) in kv.iter_mut() {
            if k == "manifest_sha256" {
                *v = Json::Null;
            }
            if k == "assets" {
                if let Json::Obj(assets) = v {
                    for (name, e) in assets.iter_mut().filter(|(n, _)| is_png(n)) {
                        let _ = name;
                        if let Json::Obj(ekv) = e {
                            for (ek, ev) in ekv.iter_mut() {
                                if let (true, Json::Obj(o)) = (ek == "output", &mut *ev) {
                                    for (ok, ov) in o.iter_mut() {
                                        if ok == "file_sha256" || ok == "bytes" {
                                            *ov = Json::Null;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    json::dumps_indent(&m, 1)
}

fn log_masked(line: &str) -> String {
    let name = line.split_whitespace().nth(1).unwrap_or("");
    match (is_png(name), line.rfind("  (")) {
        (true, Some(i)) => line[..i].to_string(),
        _ => line.to_string(),
    }
}

#[test]
fn record_matches_python() {
    let fx = json::parse(include_str!("fixtures/record.txt")).unwrap();
    let root = std::env::temp_dir().join(format!("exactfig-record-{}", std::process::id()));
    let folder = root.join("case");
    std::fs::create_dir_all(&folder).unwrap();
    if let Some(Json::Obj(inputs)) = fx.get("inputs") {
        for (p, b) in inputs {
            std::fs::write(folder.join(p), b64(b.as_str().unwrap())).unwrap();
        }
    }
    std::env::set_current_dir(&root).unwrap();
    let arr = |k: &str| match fx.get(k) {
        Some(Json::Arr(v)) => v.clone(),
        _ => panic!("{k}"),
    };
    let (steps, manifests, logs, errors) = (arr("steps"), arr("manifests"), arr("logs"), arr("errors"));
    assert_eq!(steps.len(), 27);
    let mut svg_whole = 0;
    for (k, step) in steps.iter().enumerate() {
        let Json::Arr(recipes) = step else { panic!("step") };
        let mut files = Vec::new();
        for (i, r) in recipes.iter().enumerate() {
            let p = format!("r{i}.json");
            std::fs::write(root.join(&p), json::dumps(r, false)).unwrap();
            files.push(p);
        }
        let mut log = Vec::new();
        let got = provenance::record(&files, "case/manifest.json", &mut |l| log.push(l.to_string()));
        match (&got, errors[k].as_str()) {
            (Ok(_), None) => {}
            (Err(e), Some(want)) => assert_eq!(e, want, "step {k}"),
            _ => panic!("step {k}: rust {:?}, python {:?}", got.err(), errors[k]),
        }
        let Json::Arr(want_log) = &logs[k] else { panic!("log") };
        let want_log: Vec<String> = want_log.iter().map(|l| log_masked(l.as_str().unwrap())).collect();
        let log: Vec<String> = log.iter().map(|l| log_masked(l)).collect();
        assert_eq!(log, want_log, "step {k}: log");
        let text = std::fs::read_to_string(folder.join("manifest.json")).unwrap();
        let want = manifests[k].as_str().unwrap();
        assert_eq!(masked(&text), masked(want), "step {k}: manifest");
        // the text itself is Python's wherever no PNG bytes enter: every line of the SVG's entry, for one
        let svg = |t: &str| {
            t.split("\"img/one.svg\"")
                .nth(1)
                .map(|s| s.split("\n  \"").next().unwrap().to_string())
        };
        if svg(&text).is_some() {
            assert_eq!(svg(&text), svg(want), "step {k}: the SVG's entry");
            svg_whole += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(svg_whole >= 26);
}
