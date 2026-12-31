//! What the oracle tests share.
#![allow(dead_code)] // each test binary uses a part

use exactfig::{json, render};
use std::path::Path;

/// The bytes of base64 text.
pub fn b64(t: &str) -> Vec<u8> {
    let val = |c: u8| match c {
        b'A'..=b'Z' => c - b'A',
        b'a'..=b'z' => c - b'a' + 26,
        b'0'..=b'9' => c - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => panic!("not base64"),
    };
    let s: Vec<u8> = t.bytes().filter(|&c| c != b'=').collect();
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    for chunk in s.chunks(4) {
        let n = (0..chunk.len()).fold(0u32, |acc, i| acc | (val(chunk[i]) as u32) << (18 - 6 * i));
        out.extend((0..chunk.len() - 1).map(|k| (n >> (16 - 8 * k)) as u8));
    }
    out
}

/// The bytes of hexadecimal text.
pub fn unhex(s: &str) -> Vec<u8> {
    let byte = |i| u8::from_str_radix(&s[i..i + 2], 16).unwrap();
    (0..s.len()).step_by(2).map(byte).collect()
}

/// Stop with the first differences, if there are any.
pub fn none_differ(bad: &[String], n: usize) {
    let shown = bad[..bad.len().min(8)].join("\n");
    assert!(bad.is_empty(), "{} of {n} differ:\n{shown}", bad.len());
}

/// Every line `recipe TAB outcome` of a render fixture, `count` of them, must give the content hash Python gave, or its
/// message; the recipes that drew. The base folder is the relative path Python used, from the repository root (the
/// messages quote it), so this changes the current folder of the test binary.
pub fn recipes_match(text: &str, count: usize) -> Vec<&str> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    std::env::set_current_dir(root).unwrap();
    let (mut n, mut drew, mut bad) = (0, Vec::new(), Vec::new());
    for line in text.lines() {
        let (rec, want) = line.split_once('\t').expect("recipe TAB outcome");
        let got = match render::render(&json::parse(rec).unwrap(), "rust/tests/fixtures/data") {
            Ok(r) => {
                drew.push(rec);
                format!("ok:{}", r.content_sha256)
            }
            Err(e) => format!("err:{e}"),
        };
        if got != want {
            bad.push(format!("{rec}\n  python: {want}\n  rust:   {got}"));
        }
        n += 1;
    }
    assert_eq!(n, count);
    none_differ(&bad, n);
    drew
}
