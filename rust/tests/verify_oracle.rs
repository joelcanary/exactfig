//! `verify` against Python: fixtures/verify.txt (written by make_verify_fixture.py) holds a small manifest of every
//! kind of file and altered copies of it, with the report exactfig.provenance.main_verify gave on each, as text and as
//! JSON, with and without --strict. Each case is written to a folder and verified here: the report must be the same,
//! character for character, with the same exit status, or the same refusal. This test changes the current folder, so
//! it runs in its own binary.

use exactfig::{json, provenance};
use std::path::PathBuf;

fn b64(t: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64: {c}"),
    };
    let t: Vec<u8> = t.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::new();
    for ch in t.chunks(4) {
        let v: Vec<u32> = ch.iter().map(|&c| val(c) as u32).collect();
        let n = v.iter().enumerate().fold(0u32, |a, (i, &x)| a | x << (18 - 6 * i));
        for k in 0..ch.len() - 1 {
            out.push((n >> (16 - 8 * k)) as u8);
        }
    }
    out
}

#[test]
fn verify_reports_match_python() {
    let text = include_str!("fixtures/verify.txt");
    let root: PathBuf = std::env::temp_dir().join(format!("exactfig-verify-{}", std::process::id()));
    let (mut runs, mut bad) = (0, Vec::new());
    for line in text.lines() {
        let case = json::parse(line).unwrap();
        let name = case.get("case").unwrap().as_str().unwrap();
        let dir = root.join(name);
        if let Some(json::Json::Obj(files)) = case.get("files") {
            for (rel, data) in files {
                let p = dir.join(rel);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(&p, b64(data.as_str().unwrap())).unwrap();
            }
        }
        std::fs::create_dir_all(dir.join("case")).unwrap();
        std::env::set_current_dir(&dir).unwrap();
        let base = provenance::base_of("case/manifest.json");
        let Some(json::Json::Arr(list)) = case.get("runs") else {
            panic!("runs")
        };
        for r in list {
            let flag = |k: &str| r.get(k) == Some(&json::Json::Bool(true));
            let only: Vec<String> = match r.get("only") {
                Some(json::Json::Arr(v)) => v.iter().map(|x| x.as_str().unwrap().to_string()).collect(),
                _ => Vec::new(),
            };
            let got = provenance::main_verify("case/manifest.json", flag("strict"), flag("json"), &only);
            // a message names the folder as ascii() writes it: on Windows each backslash doubled, and doubled again
            // when the report is JSON, so the longest spelling is replaced first
            let clean = |t: &str| {
                t.replace(&base.replace('\\', "\\\\\\\\"), "<BASE>")
                    .replace(&base.replace('\\', "\\\\"), "<BASE>")
                    .replace(&base, "<BASE>")
            };
            let ok = match (&got, r.get("err").and_then(json::Json::as_str)) {
                (Ok((out, code)), None) => {
                    Some(clean(out).as_str()) == r.get("out").and_then(json::Json::as_str)
                        && r.get("code").and_then(json::Json::as_i64) == Some(*code as i64)
                }
                (Err(e), Some(want)) => clean(e) == want,
                _ => false,
            };
            if !ok {
                bad.push(format!(
                    "{name} strict={} json={} only={only:?}\n  python: {}\n  rust:   {:?}",
                    flag("strict"),
                    flag("json"),
                    r.get("err")
                        .and_then(json::Json::as_str)
                        .or(r.get("out").and_then(json::Json::as_str))
                        .unwrap_or(""),
                    got.map(|(o, c)| (clean(&o), c)).map_err(|e| clean(&e))
                ));
            }
            runs += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert_eq!(runs, 130);
    assert!(
        bad.is_empty(),
        "{} of {runs} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(6)].join("\n")
    );
}
