//! The Python package's sources, built in (see build.rs), and the hash `registry.Generator.code_sha256` takes of them.
//!
//! A manifest records, for each asset, the hash of the source code its generator depends on, so that `verify` can say
//! when that code has changed. While the Python package is the reference implementation that hash is taken over its
//! Python modules, and the Rust port gives the same one, so the manifests of both are the same file. When the Python
//! package is retired, the hash will be taken over the Rust sources instead.

include!(concat!(env!("OUT_DIR"), "/py_sources.rs"));

/// `Generator.code_sha256`: SHA-256 over the files of `modules` (a .py file, or every .py file directly in a folder)
/// and the three every generator uses, sorted by path, each as path, NUL, its bytes with CRLF turned to LF, NUL.
pub fn code_sha256(modules: &[&str]) -> String {
    let mut want: Vec<&str> = Vec::new();
    for m in modules.iter().copied().chain(["rng.py", "fmath.py", "registry.py"]) {
        for (rel, _) in PY_SOURCES {
            let hit = if m.ends_with(".py") {
                *rel == m
            } else {
                rel.strip_prefix(m)
                    .and_then(|r| r.strip_prefix('/'))
                    .is_some_and(|r| !r.contains('/'))
            };
            if hit && !want.contains(rel) {
                want.push(rel);
            }
        }
    }
    want.sort_unstable();
    let mut buf = Vec::new();
    for rel in want {
        let bytes = PY_SOURCES.iter().find(|(r, _)| *r == rel).expect("listed").1;
        buf.extend_from_slice(rel.as_bytes());
        buf.push(0);
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1; // the \n is pushed next
                continue;
            }
            buf.push(bytes[i]);
            i += 1;
        }
        buf.push(0);
    }
    crate::sha256::hex(&crate::sha256::sha256(&buf))
}
