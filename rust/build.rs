//! Build script: the Python package's sources and version, for `pysrc`. While the Python package is the reference, a
//! generator's `code_sha256` in a manifest is the hash of its Python source (registry.Generator.code_sha256), so the
//! Rust port computes that same hash, from the .py files as they are when the crate is built.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn collect(dir: &Path, prefix: &str, out: &mut Vec<(String, PathBuf)>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .expect("the Python package")
        .map(|e| e.unwrap().path())
        .collect();
    entries.sort();
    for path in entries {
        let name = path
            .file_name()
            .unwrap()
            .to_str()
            .expect("an ASCII file name")
            .to_string();
        if path.is_dir() {
            if name != "__pycache__" {
                collect(&path, &format!("{prefix}{name}/"), out);
            }
        } else if name.ends_with(".py") {
            out.push((format!("{prefix}{name}"), path));
        }
    }
}

fn main() {
    let root = Path::new(&env::var("CARGO_MANIFEST_DIR").unwrap())
        .join("..")
        .join("exactfig");
    println!("cargo:rerun-if-changed={}", root.display());
    let mut files = Vec::new();
    collect(&root, "", &mut files);
    files.sort();
    let mut out = String::from(
        "/// Every .py file of the Python package: its path under the package ('/' only) and its bytes.\n\
         pub static PY_SOURCES: &[(&str, &[u8])] = &[\n",
    );
    for (rel, path) in &files {
        out += &format!("    ({rel:?}, include_bytes!({:?})),\n", path.to_str().unwrap());
    }
    out += "];\n";
    let init = fs::read_to_string(root.join("__init__.py")).expect("exactfig/__init__.py");
    let version = init
        .lines()
        .find_map(|l| l.strip_prefix("__version__ = \"").and_then(|r| r.strip_suffix('"')))
        .expect("__version__ in exactfig/__init__.py");
    out += &format!("/// `exactfig.__version__`.\npub const VERSION: &str = {version:?};\n");
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("py_sources.rs"), out).unwrap();
}
