//! Data files of the data generators: the Rust port of `exactfig/data/io.py` and its readers.
//!
//! grid    .csv/.tsv/.txt/.dat (delimited numbers, `#` comments, empty/nan/NA missing), .pgm (P2/P5, 8 or 16 bits), .npy
//!         (format 1–3, 2-D, C or Fortran order, float16/32/64, signed and unsigned integers, bool), .json, .asc (Esri
//!         ASCII), .mtx (Matrix Market), .fits (the first 2-D image)
//! points  .csv/.tsv/.txt/.dat/.xyz (three columns, optional header), .json
//! table   .csv/.tsv/.txt/.dat with a header row, .jsonl/.ndjson (one flat object per line)
//! bytes   any file
//!
//! Every reader gives the doubles Python gives and refuses a bad file with Python's message, word for word. A file is
//! data, never code: the .npy header is read by a small grammar, nothing is evaluated, and sizes are capped.

mod boards;
mod common;
pub mod exact;
mod grids;
mod images;
mod instances;
mod logic;
mod numbers;
pub mod records;
mod science;
mod tables;
pub mod values;

use crate::bigint::BigInt;
use crate::json::Json;
use crate::rational::Rational;
pub use boards::*;
pub use common::*;
pub use grids::*;
pub use images::*;
pub use instances::*;
pub use logic::*;
pub use numbers::*;
pub use records::{read_raw, read_table_csv, read_table_jsonl, Table};
pub use science::{read_asc, read_fits, read_mtx};
pub use tables::*;

/// The shapes of data (the keys of `io.READERS`).
pub const SHAPES: [&str; 19] = [
    "grid",
    "points",
    "table",
    "bytes",
    "frames",
    "image",
    "patterns",
    "boards",
    "boxes",
    "colorings",
    "instances",
    "triangles",
    "curves",
    "sequence",
    "primes",
    "proof",
    "circuit",
    "bounds",
    "enclosures",
];

pub const GRID_FORMATS: [&str; 7] = ["csv", "pgm", "npy", "json", "asc", "mtx", "fits"];

pub const POINT_FORMATS: [&str; 2] = ["csv", "json"];

/// The extensions `format_of` knows, sorted as Python's sorted(_EXT) lists them.
const EXT: [(&str, &str); 17] = [
    (".asc", "asc"),
    (".csv", "csv"),
    (".dat", "csv"),
    (".fit", "fits"),
    (".fits", "fits"),
    (".fts", "fits"),
    (".json", "json"),
    (".jsonl", "jsonl"),
    (".mtx", "mtx"),
    (".ndjson", "jsonl"),
    (".npy", "npy"),
    (".pgm", "pgm"),
    (".png", "png"),
    (".ppm", "ppm"),
    (".tsv", "csv"),
    (".txt", "csv"),
    (".xyz", "csv"),
];

#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    Grid(Grid),
    Points(Points),
    /// Named columns of text cells (`io.Table`).
    Table(Table),
    /// The bytes of a file (`io.Raw`).
    Raw(Vec<u8>),
    /// A sequence of grids of one shape (`io.Frames`; the file's other keys are metadata, not read here).
    Frames(Vec<Grid>),
    /// Boards of cells in file order (`io.Boards`).
    Boards(Vec<Board>),
    /// Boxes of cubes in file order (`io.Boxes`).
    Boxes(Vec<Box3>),
    /// The terms (n, a(n)) of an integer sequence, n consecutive (`io.Sequence`).
    Sequence(Vec<(i64, BigInt)>),
    /// Right triangles (n, a, b, c) in file order, exact fractions (`io.Triangles`).
    Triangles(Vec<[Rational; 4]>),
    /// Colourings of 1..n in file order, the colour of 1, of 2, … (`io.Colorings`).
    Colorings(Vec<Vec<u8>>),
    /// Congruent-number curves in file order: (n, [(x, y), …]) in exact fractions (`io.Curves`).
    Curves(Vec<Curve>),
    /// A Pratt certificate in file order (`io.Pratt`).
    Primes(Vec<PrattLine>),
    /// Cell patterns in file order, each its live cells (x, y), sorted, its box moved to start at (0, 0)
    /// (`io.Catalog`).
    Patterns(Vec<Vec<(usize, usize)>>),
    /// A decoded picture (`io.Image`).
    Image(Image),
    /// Instance masks of one image (`io.Instances`).
    Instances(Instances),
    /// A Boolean circuit of two-input gates in file order (`io.Circuit`).
    Circuit(Circuit),
    /// An LRAT proof in file order (`io.Proof`).
    Proof(Proof),
    /// A table of exact values and bounds (`io.Bounds`).
    Bounds(Bounds),
    /// Certified balls in file order: (label, re, im, radius) in exact fractions (`io.Enclosures`).
    Enclosures(Vec<Ball>),
}

/// The formats a shape of data can be read from (`io.FORMATS`), for the shapes ported so far.
pub fn formats(shape: &str) -> &'static [&'static str] {
    match shape {
        "grid" => &GRID_FORMATS,
        "points" => &POINT_FORMATS,
        "table" => &["csv", "jsonl"],
        "bytes" => &["raw"],
        "frames" => &["json"],
        "boards" => &["boards"],
        "boxes" => &["boards3d"],
        "sequence" => &["bfile"],
        "triangles" => &["triangles"],
        "colorings" => &["coloring"],
        "curves" => &["ecpoints"],
        "primes" => &["pratt"],
        "circuit" => &["circuit"],
        "proof" => &["lrat"],
        "bounds" => &["bounds"],
        "enclosures" => &["enclosures"],
        "patterns" => &["catalog"],
        "image" => &["png", "ppm"],
        "instances" => &["instances"],
        _ => &[],
    }
}

/// os.path.splitext(path)[1].lower(): the extension of the last component, a leading dot not counting.
fn extension(path: &str) -> String {
    let name = &path[path.rfind('/').map_or(0, |i| i + 1)..];
    let stem_start = name.len() - name.trim_start_matches('.').len();
    match name[stem_start..].rfind('.') {
        Some(i) => name[stem_start + i..].to_lowercase(),
        None => String::new(),
    }
}

/// The reader to use when the recipe gives no format: the one for the file's extension.
pub fn format_of(path: &str) -> Result<&'static str, String> {
    let ext = extension(path);
    match EXT.iter().find(|(e, _)| *e == ext) {
        Some((_, f)) => Ok(f),
        None => {
            let known: Vec<&str> = EXT.iter().map(|(e, _)| *e).collect();
            Err(format!(
                "{path}: unknown data format (give 'format', or use one of {})",
                known.join(", ")
            ))
        }
    }
}

/// Read `raw`, the bytes of `path`, as `shape` data in format `fmt` (`io.load` after the file is read).
pub fn load_bytes(path: &str, raw: &[u8], shape: &str, fmt: &str) -> Result<Data, String> {
    match (shape, fmt) {
        ("grid", "csv") => read_grid_csv(path, raw).map(Data::Grid),
        ("grid", "pgm") => read_pgm(path, raw).map(Data::Grid),
        ("grid", "npy") => read_npy(path, raw).map(Data::Grid),
        ("grid", "json") => read_grid_json(path, raw).map(Data::Grid),
        ("grid", "asc") => read_asc(path, raw).map(Data::Grid),
        ("grid", "mtx") => read_mtx(path, raw).map(Data::Grid),
        ("grid", "fits") => read_fits(path, raw).map(Data::Grid),
        ("table", "csv") => read_table_csv(path, raw).map(Data::Table),
        ("table", "jsonl") => read_table_jsonl(path, raw).map(Data::Table),
        ("bytes", "raw") => read_raw(path, raw).map(Data::Raw),
        ("points", "csv") => read_points_csv(path, raw).map(Data::Points),
        ("points", "json") => read_points_json(path, raw).map(Data::Points),
        ("frames", "json") => read_frames_json(path, raw).map(Data::Frames),
        ("boards", "boards") => read_boards(path, raw).map(Data::Boards),
        ("boxes", "boards3d") => read_boards3d(path, raw).map(Data::Boxes),
        ("sequence", "bfile") => read_bfile(path, raw).map(Data::Sequence),
        ("triangles", "triangles") => read_triangles(path, raw).map(Data::Triangles),
        ("colorings", "coloring") => read_coloring(path, raw).map(Data::Colorings),
        ("curves", "ecpoints") => read_ecpoints(path, raw).map(Data::Curves),
        ("primes", "pratt") => read_pratt(path, raw).map(Data::Primes),
        ("patterns", "catalog") => read_catalog(path, raw).map(Data::Patterns),
        ("image", "png") => read_png(path, raw).map(Data::Image),
        ("image", "ppm") => read_ppm(path, raw).map(Data::Image),
        ("instances", "instances") => read_instances(path, raw).map(Data::Instances),
        ("circuit", "circuit") => read_circuit(path, raw).map(Data::Circuit),
        ("proof", "lrat") => read_lrat(path, raw).map(Data::Proof),
        ("bounds", "bounds") => read_bounds(path, raw).map(Data::Bounds),
        ("enclosures", "enclosures") => read_enclosures(path, raw).map(Data::Enclosures),
        _ => Err(format!(
            "{path}: {} cannot hold {shape} data (use one of {})",
            crate::pystr::py_ascii(fmt),
            formats(shape).join(", ")
        )),
    }
}

impl Data {
    /// `Data.describe()` of each io class: what a manifest records about an input file next to its hash, key by key in
    /// Python's order.
    pub fn describe(&self) -> Vec<(String, Json)> {
        let int = |n: usize| Json::Int(n.to_string());
        let ints = |v: &[usize]| Json::Arr(v.iter().map(|&n| int(n)).collect());
        let s = |t: String| Json::Str(t);
        let kv = |pairs: Vec<(&str, Json)>| pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        let pops = |p: Vec<usize>| ints(&[*p.iter().min().expect("one"), *p.iter().max().expect("one")]);
        match self {
            Data::Grid(g) => {
                let vals: Vec<f64> = g.values.iter().copied().filter(|v| !v.is_nan()).collect();
                let (lo, hi) = if vals.is_empty() {
                    (Json::Null, Json::Null)
                } else {
                    (Json::Float(py_min(&vals)), Json::Float(py_max(&vals)))
                };
                kv(vec![
                    ("shape", ints(&[g.height, g.width])),
                    ("missing", int(g.width * g.height - vals.len())),
                    ("min", lo),
                    ("max", hi),
                ])
            }
            Data::Points(p) => kv(vec![
                ("points", int(p.xs.len())),
                ("min", Json::Float(py_min(&p.vs))),
                ("max", Json::Float(py_max(&p.vs))),
                (
                    "x",
                    Json::Arr(vec![Json::Float(py_min(&p.xs)), Json::Float(py_max(&p.xs))]),
                ),
                (
                    "y",
                    Json::Arr(vec![Json::Float(py_min(&p.ys)), Json::Float(py_max(&p.ys))]),
                ),
            ]),
            Data::Table(t) => kv(vec![("rows", int(t.rows.len())), ("columns", int(t.columns.len()))]),
            Data::Raw(_) => vec![],
            Data::Frames(grids) => {
                let vals: Vec<f64> = grids
                    .iter()
                    .flat_map(|g| g.values.iter().copied())
                    .filter(|v| !v.is_nan())
                    .collect();
                kv(vec![
                    ("frames", int(grids.len())),
                    ("shape", ints(&[grids[0].height, grids[0].width])),
                    ("min", Json::Float(py_min(&vals))),
                    ("max", Json::Float(py_max(&vals))),
                ])
            }
            Data::Image(im) => kv(vec![
                ("shape", ints(&[im.height, im.width])),
                (
                    "opaque",
                    int(im.rgba.iter().skip(3).step_by(4).filter(|&&a| a >= 128).count()),
                ),
            ]),
            Data::Patterns(pats) => {
                let side = pats
                    .iter()
                    .map(|c| {
                        c.iter()
                            .map(|&(x, _)| x)
                            .max()
                            .expect("cells")
                            .max(c.iter().map(|&(_, y)| y).max().expect("cells"))
                            + 1
                    })
                    .max()
                    .expect("patterns");
                kv(vec![
                    ("patterns", int(pats.len())),
                    ("population", pops(pats.iter().map(|c| c.len()).collect())),
                    ("largest_side", int(side)),
                ])
            }
            Data::Boards(boards) => {
                let sizes: std::collections::BTreeSet<String> =
                    boards.iter().map(|b| format!("{}x{}", b.w, b.h)).collect();
                kv(vec![
                    ("boards", int(boards.len())),
                    ("population", pops(boards.iter().map(|b| b.cells.len()).collect())),
                    ("sizes", Json::Arr(sizes.into_iter().map(s).collect())),
                ])
            }
            Data::Boxes(boxes) => {
                let sizes: std::collections::BTreeSet<String> = boxes
                    .iter()
                    .map(|b| format!("{}x{}x{}", b.dims.0, b.dims.1, b.dims.2))
                    .collect();
                kv(vec![
                    ("boxes", int(boxes.len())),
                    ("population", pops(boxes.iter().map(|b| b.cells.len()).collect())),
                    ("sizes", Json::Arr(sizes.into_iter().map(s).collect())),
                ])
            }
            Data::Colorings(cs) => {
                let n: std::collections::BTreeSet<usize> = cs.iter().map(|c| c.len()).collect();
                let colors = cs
                    .iter()
                    .map(|c| *c.iter().max().expect("colours") as usize)
                    .max()
                    .expect("colourings")
                    + 1;
                kv(vec![
                    ("colorings", int(cs.len())),
                    ("n", Json::Arr(n.into_iter().map(int).collect())),
                    ("colors", int(colors)),
                ])
            }
            Data::Instances(inst) => {
                let mut out = kv(vec![
                    ("size", ints(&[inst.width, inst.height])),
                    ("truth", int(inst.truth.len())),
                ]);
                if let Some(p) = &inst.prediction {
                    out.push(("prediction".into(), int(p.len())));
                }
                out
            }
            Data::Triangles(ts) => kv(vec![
                ("triangles", int(ts.len())),
                ("n", Json::Arr(ts.iter().take(8).map(|t| s(t[0].to_string())).collect())),
            ]),
            Data::Curves(cs) => kv(vec![
                ("curves", int(cs.len())),
                ("n", Json::Arr(cs.iter().take(8).map(|c| s(c.0.to_string())).collect())),
                ("points", Json::Arr(cs.iter().take(8).map(|c| int(c.1.len())).collect())),
            ]),
            Data::Sequence(terms) => kv(vec![
                ("terms", int(terms.len())),
                (
                    "n",
                    Json::Arr(vec![
                        Json::Int(terms[0].0.to_string()),
                        Json::Int(terms[terms.len() - 1].0.to_string()),
                    ]),
                ),
            ]),
            Data::Primes(nodes) => {
                let root = nodes[0].0.to_string();
                let shown = if root.chars().count() <= 40 {
                    root.clone()
                } else {
                    let c: Vec<char> = root.chars().collect();
                    format!(
                        "{}…{}",
                        c[..18].iter().collect::<String>(),
                        c[c.len() - 18..].iter().collect::<String>()
                    )
                };
                kv(vec![
                    ("primes", int(nodes.len())),
                    ("root", s(shown)),
                    ("digits", int(root.chars().count())),
                ])
            }
            Data::Proof(p) => {
                let added = p.steps.iter().filter(|st| matches!(st, Step::Add(..))).count();
                kv(vec![
                    ("steps", int(p.steps.len())),
                    ("added", int(added)),
                    ("deletions", int(p.steps.len() - added)),
                ])
            }
            Data::Circuit(c) => kv(vec![
                ("inputs", int(c.inputs)),
                ("gates", int(c.gates.len())),
                ("output", s(c.output.clone())),
            ]),
            Data::Bounds(b) => kv(vec![
                ("rows", int(b.rows.len())),
                ("columns", int(b.cols.len())),
                (
                    "cells",
                    int(b
                        .rows
                        .iter()
                        .map(|(_, cells)| cells.iter().filter(|c| c.is_some()).count())
                        .sum()),
                ),
            ]),
            Data::Enclosures(rows) => kv(vec![("enclosures", int(rows.len()))]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extensions_as_splitext() {
        assert_eq!(extension("a/b.CSV"), ".csv");
        assert_eq!(extension("a/.csv"), "");
        assert_eq!(extension("..b"), "");
        assert_eq!(extension("a.b/c"), "");
        assert_eq!(extension("x..npy"), ".npy");
        assert_eq!(extension("..x.npy"), ".npy");
    }
}
