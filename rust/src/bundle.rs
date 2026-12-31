//! One file that redraws a figure with Python alone. Port of `exactfig/provenance/bundle.py`: the same bundle, byte for
//! byte, from the Python sources built in (`pysrc`).

use crate::json::{canonical, Json};
use crate::png::crc32;
use crate::pysrc::{PY_SOURCES, VERSION};
use crate::render::{self, Normal};
use crate::{provenance, registry};
use std::collections::{BTreeMap, BTreeSet};

/// The text of a constant of bundle.py, so that the two ports cannot differ in it.
const BUNDLE_PY: &str = "provenance/bundle.py";

/// What no recipe needs, and the generator modules that are read whatever the recipe is (`bundle.UNUSED`, `SHARED`).
const UNUSED: [&str; 7] = [
    "__main__.py",
    "cli.py",
    "selftest.py",
    "stream.py",
    "provenance/__init__.py",
    "provenance/bundle.py",
    "provenance/crate.py",
];
const SHARED: [&str; 8] = [
    "forge/__init__.py",
    "forge/annotate.py",
    "forge/circuit.py",
    "forge/coloring.py",
    "forge/describe.py",
    "music/__init__.py",
    "music/sources.py",
    "music/theory.py",
];
const LEFT_OUT: &str =
    "\"\"\"Left out of this bundle: its recipe does not use it.\"\"\"\n\n\ndef __getattr__(name):\n    return ()\n";

fn lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'\r' || bytes.get(i + 1) != Some(&b'\n') {
            out.push(b);
        }
    }
    out
}

/// `bundle.MAIN`, taken from the Python source: the text between its triple quotes.
fn main_py() -> Vec<u8> {
    let (_, src) = PY_SOURCES.iter().find(|(rel, _)| *rel == BUNDLE_PY).expect("bundle.py");
    let text = String::from_utf8(lf(src)).expect("UTF-8");
    let (_, rest) = text.split_once("MAIN = '''").expect("MAIN");
    rest.split_once("'''").expect("the end of MAIN").0.as_bytes().to_vec()
}

/// `bundle._sources`: the package's modules, whole when the recipe's generators need them, a stub otherwise.
fn sources(n: &Normal) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut keep: BTreeSet<&str> = SHARED.into_iter().collect();
    for name in std::iter::once(&n.generator).chain(n.layers.iter().map(|l| &l.generator)) {
        keep.extend(registry::get(name)?.modules);
    }
    let mut out = BTreeMap::new();
    for (rel, bytes) in PY_SOURCES.iter().filter(|(rel, _)| !UNUSED.contains(rel)) {
        let top = rel.split('/').next().expect("a part");
        let stub = matches!(top, "forge" | "music") && !keep.contains(rel) && !keep.contains(top);
        let body = if stub { LEFT_OUT.as_bytes().to_vec() } else { lf(bytes) };
        out.insert(format!("exactfig/{rel}"), body);
    }
    Ok(out)
}

/// `bundle._zip`: a zip archive, its files sorted by name, stored, dated 1980-01-01.
fn zip(files: &BTreeMap<String, Vec<u8>>) -> Vec<u8> {
    let (mut body, mut index) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let mut common = Vec::new();
        for v in [20u16, 0x800, 0, 0, 0x21] {
            common.extend(v.to_le_bytes());
        }
        for v in [crc32(data), data.len() as u32, data.len() as u32] {
            common.extend(v.to_le_bytes());
        }
        for v in [name.len() as u16, 0] {
            common.extend(v.to_le_bytes());
        }
        index.extend(b"PK\x01\x02");
        index.extend(20u16.to_le_bytes());
        index.extend(&common);
        index.extend([0u8; 10]);
        index.extend((body.len() as u32).to_le_bytes());
        index.extend(name.as_bytes());
        body.extend(b"PK\x03\x04");
        body.extend(&common);
        body.extend(name.as_bytes());
        body.extend(data);
    }
    let (at, size, n) = (body.len() as u32, index.len() as u32, files.len() as u16);
    body.append(&mut index);
    body.extend(b"PK\x05\x06\0\0\0\0");
    body.extend(n.to_le_bytes());
    body.extend(n.to_le_bytes());
    body.extend(size.to_le_bytes());
    body.extend(at.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    body
}

/// `bundle.build`: the bundle of a recipe whose data files are under `base`.
pub fn build(recipe: &Json, base: &str, stem: &str) -> Result<Vec<u8>, String> {
    let out = render::render(recipe, base)?;
    let normal = render::normalize(recipe, Some(base))?;
    let output = recipe.get("output");
    let file = match output {
        Some(o) => {
            let name = provenance::output_name(o, out.kind)?;
            name.rsplit('/').next().expect("a name").to_string()
        }
        None => {
            stem.to_string()
                + match out.kind {
                    "image" => ".png",
                    "animation" => ".gif",
                    _ => ".mid",
                }
        }
    };
    let s = |t: &str| Json::Str(t.to_string());
    let container = match out.kind {
        "image" => s(render::image_container(output)?),
        "animation" => s(render::container_of(output)?),
        _ => Json::Null,
    };
    let figure = Json::Obj(vec![
        ("file".into(), s(&file)),
        ("container".into(), container),
        ("content_sha256".into(), s(&out.content_sha256)),
        ("exactfig".into(), s(VERSION)),
        ("alt".into(), s(&out.alt)),
        ("recipe".into(), render::normal_json(&normal)?),
    ]);
    let mut files = sources(&normal)?;
    files.insert("__main__.py".into(), main_py());
    let mut text = canonical(&figure);
    text.push(b'\n');
    files.insert("figure.json".into(), text);
    for input in normal
        .input
        .iter()
        .chain(normal.layers.iter().filter_map(|l| l.input.as_ref()))
    {
        let path = render::join(base, &input.path);
        let bytes = std::fs::read(&path).map_err(|e| provenance::io_msg(&path, &e))?;
        files.insert(format!("data/{}", input.path), bytes);
    }
    Ok(zip(&files))
}
