//! Data files of the data generators: the Rust port of the grid and points readers of `exactfig/data/io.py`.
//!
//! grid    .csv/.tsv/.txt (delimited numbers, `#` comments, empty/nan/NA missing), .pgm (P2/P5, 8 or 16 bits), .npy
//!         (format 1–3, 2-D, C or Fortran order, float16/32/64, signed and unsigned integers, bool), .json
//! points  .csv/.tsv/.txt (three columns, optional header), .json
//!
//! Every reader gives the doubles Python gives and refuses a bad file with Python's message, word for word. A file is
//! data, never code: the .npy header is read by a small grammar, nothing is evaluated, and sizes are capped.

use crate::bigint::BigInt;
use crate::forge::bounds::{parse_cell, Cell};
use crate::forge::enclosures::{parse_decimal, Ball};
use crate::json::{self, Json, ParseError};
use crate::pystr::{is_space, py_ascii, py_float, split_ws, splitlines, strip};
use crate::rational::Rational;
use std::collections::{BTreeMap, HashMap};

pub const MAX_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_CELLS: u64 = 4096 * 4096;
/// Pixels of an `image` (`io.MAX_IMAGE_PIXELS`).
pub const MAX_IMAGE_PIXELS: u64 = 4096 * 4096;
/// Frames of a `frames` file.
pub const MAX_FRAMES: usize = 1000;
/// Boards (patterns, boxes) in one file, and the longest side of a board.
pub const MAX_PATTERNS: usize = 100_000;
pub const MAX_PATTERN_SIDE: usize = 256;
/// The longest side of a box of a `boards3d` file.
pub const MAX_BOX_SIDE: usize = 64;
/// The most terms of a b-file.
pub const MAX_TERMS: usize = 100_000;
/// The longest index of a b-file, in digits: it fits in 64 bits.
pub const MAX_INDEX_DIGITS: usize = 18;
pub const MAX_POINTS: usize = 200_000;
pub const MAX_DIGITS: usize = 4000;
pub const MAX_COLORING: usize = 5000;
pub const MAX_COLORS: u8 = 64;
pub const MAX_CURVE_POINTS: usize = 8;
pub const MAX_CURVES: usize = 64;
pub const MAX_JSON_DEPTH: usize = 64;

pub const GRID_FORMATS: [&str; 4] = ["csv", "pgm", "npy", "json"];
pub const POINT_FORMATS: [&str; 2] = ["csv", "json"];
/// The extensions `format_of` knows, sorted as Python's sorted(_EXT) lists them.
const EXT: [(&str, &str); 8] = [
    (".csv", "csv"),
    (".json", "json"),
    (".npy", "npy"),
    (".pgm", "pgm"),
    (".png", "png"),
    (".ppm", "ppm"),
    (".tsv", "csv"),
    (".txt", "csv"),
];
const MISSING: [&str; 8] = ["", "nan", "NaN", "NAN", "NA", "na", "null", "None"];

/// `values[y * width + x]`, y = 0 at the top; missing values are NaN.
#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    pub values: Vec<f64>,
}

impl Grid {
    pub fn at(&self, x: usize, y: usize) -> f64 {
        self.values[y * self.width + x]
    }

    pub fn finite(&self) -> Vec<f64> {
        self.values.iter().copied().filter(|v| !v.is_nan()).collect()
    }
}

/// Scattered samples (x, y, value).
#[derive(Debug, Clone, PartialEq)]
pub struct Points {
    pub xs: Vec<f64>,
    pub ys: Vec<f64>,
    pub vs: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Data {
    Grid(Grid),
    Points(Points),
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

/// A decoded picture: width, height and RGBA8 bytes, row 0 at the top (`io.Image`).
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// A line of a `pratt` file: the prime p, its witness g (0 on the line of 2) and the factors (q, e) of p − 1.
pub type PrattLine = (BigInt, BigInt, Vec<(BigInt, BigInt)>);

/// A curve of an `ecpoints` file: n and its points (x, y).
pub type Curve = (Rational, Vec<(Rational, Rational)>);

/// A box of a `boards3d` file: its declared sides (W, H, D) and its points (x, y, z), sorted.
#[derive(Debug, Clone, PartialEq)]
pub struct Box3 {
    pub dims: (usize, usize, usize),
    pub cells: Vec<(usize, usize, usize)>,
}

/// A board of a `boards` file: its declared size and its points (x, y), sorted, 0 <= x < w, 0 <= y < h.
#[derive(Debug, Clone, PartialEq)]
pub struct Board {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<(usize, usize)>,
}

/// The formats a shape of data can be read from (`io.FORMATS`), for the shapes ported so far.
pub fn formats(shape: &str) -> &'static [&'static str] {
    match shape {
        "grid" => &GRID_FORMATS,
        "points" => &POINT_FORMATS,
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

/// The file's bytes, within the size limit (`io._read`).
pub fn read_file(path: &str) -> Result<Vec<u8>, String> {
    let size = std::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?.len();
    if size > MAX_BYTES {
        return Err(format!("{path}: {size} bytes is more than the {MAX_BYTES}-byte limit"));
    }
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

/// Read `raw`, the bytes of `path`, as `shape` data in format `fmt` (`io.load` after the file is read).
pub fn load_bytes(path: &str, raw: &[u8], shape: &str, fmt: &str) -> Result<Data, String> {
    match (shape, fmt) {
        ("grid", "csv") => read_grid_csv(path, raw).map(Data::Grid),
        ("grid", "pgm") => read_pgm(path, raw).map(Data::Grid),
        ("grid", "npy") => read_npy(path, raw).map(Data::Grid),
        ("grid", "json") => read_grid_json(path, raw).map(Data::Grid),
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

fn text(raw: &[u8], path: &str) -> Result<String, String> {
    json::decode_text(raw, path).map_err(|e| e.0)
}

// ------------------------------------------------------------------------------------------------ boards of cells

/// `io._side`: the number the digits make, or 10^6 for more than six digits (any such side is refused).
fn side(digits: &str) -> usize {
    let d = digits.trim_start_matches('0');
    if d.len() > 6 {
        1_000_000
    } else {
        d.parse().unwrap_or(0)
    }
}

/// `io._SIZE` and `io._SIZE3`: ASCII digits joined by `x`, `parts` numbers, nothing else.
fn sizes(head: &str, parts: usize) -> Option<Vec<usize>> {
    let groups: Vec<&str> = head.split('x').collect();
    if groups.len() != parts
        || groups
            .iter()
            .any(|g| g.is_empty() || !g.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some(groups.iter().map(|g| side(g)).collect())
}

/// `io.read_catalog`: one pattern per line, `[WxH:] row row …`, `O`/`*` alive, `.` dead; a declared WxH must match the
/// rows. `#` or `!` starts a comment.
pub fn read_catalog(path: &str, raw: &[u8]) -> Result<Vec<Vec<(usize, usize)>>, String> {
    let text = text(raw, path)?;
    let mut out = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let mut line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let at = format!("{path}, line {}", k + 1);
        let mut head = None;
        if let Some(colon) = line.find(':') {
            let h = strip(&line[..colon]);
            line = strip(&line[colon + 1..]);
            let Some(wh) = sizes(h, 2) else {
                return Err(format!("{at}: {} before ':' must be WxH", py_ascii(h)));
            };
            head = Some((wh[0], wh[1]));
        }
        let rows = split_ws(line);
        if rows.is_empty() || rows.iter().any(|r| r.chars().any(|c| !matches!(c, 'O' | '*' | '.'))) {
            return Err(format!("{at}: rows must be made of 'O', '*' and '.' only"));
        }
        if rows.len() > MAX_PATTERN_SIDE
            || rows.iter().any(|r| r.len() > MAX_PATTERN_SIDE)
            || head.is_some_and(|(w, h): (usize, usize)| w.max(h) > MAX_PATTERN_SIDE)
        {
            return Err(format!("{at}: a pattern side is longer than {MAX_PATTERN_SIDE}"));
        }
        if let Some((w, h)) = head {
            if rows.len() != h || rows.iter().any(|r| r.len() != w) {
                return Err(format!("{at}: the rows do not form the declared {w}x{h} box"));
            }
        }
        let cells: Vec<(usize, usize)> = rows
            .iter()
            .enumerate()
            .flat_map(|(y, r)| {
                r.bytes()
                    .enumerate()
                    .filter(|&(_, c)| c != b'.')
                    .map(move |(x, _)| (x, y))
            })
            .collect();
        if cells.is_empty() {
            return Err(format!("{at}: a pattern with no live cell"));
        }
        let x0 = cells.iter().map(|c| c.0).min().unwrap_or(0);
        let y0 = cells.iter().map(|c| c.1).min().unwrap_or(0);
        let mut cells: Vec<(usize, usize)> = cells.iter().map(|&(x, y)| (x - x0, y - y0)).collect();
        cells.sort_unstable();
        out.push(cells);
        if out.len() > MAX_PATTERNS {
            return Err(format!("{path}: more than {MAX_PATTERNS} patterns"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no pattern"));
    }
    Ok(out)
}

/// `io.read_boards`: one board per line, `WxH: row row …`, `O`/`*` a point, `.` empty; `#` or `!` starts a comment.
pub fn read_boards(path: &str, raw: &[u8]) -> Result<Vec<Board>, String> {
    let text = text(raw, path)?;
    let mut out = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let at = format!("{path}, line {}", k + 1);
        let Some(colon) = line.find(':') else {
            return Err(format!("{at}: a board starts with its size, WxH:"));
        };
        let (head, body) = (strip(&line[..colon]), strip(&line[colon + 1..]));
        let Some(wh) = sizes(head, 2) else {
            return Err(format!("{at}: {} before ':' must be WxH", py_ascii(head)));
        };
        let (w, h) = (wh[0], wh[1]);
        if !(1..=MAX_PATTERN_SIDE).contains(&w) || !(1..=MAX_PATTERN_SIDE).contains(&h) {
            return Err(format!("{at}: a board side must be between 1 and {MAX_PATTERN_SIDE}"));
        }
        let rows = split_ws(body);
        if rows.iter().any(|r| r.chars().any(|c| !matches!(c, 'O' | '*' | '.'))) {
            return Err(format!("{at}: rows must be made of 'O', '*' and '.' only"));
        }
        if rows.len() != h || rows.iter().any(|r| r.len() != w) {
            return Err(format!("{at}: the rows do not form the declared {w}x{h} board"));
        }
        let mut cells: Vec<(usize, usize)> = rows
            .iter()
            .enumerate()
            .flat_map(|(y, r)| {
                r.bytes()
                    .enumerate()
                    .filter(|&(_, c)| c != b'.')
                    .map(move |(x, _)| (x, y))
            })
            .collect();
        cells.sort_unstable();
        out.push(Board { w, h, cells });
        if out.len() > MAX_PATTERNS {
            return Err(format!("{path}: more than {MAX_PATTERNS} boards"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no board"));
    }
    Ok(out)
}

/// An integer of a b-file: an optional '-' and ASCII digits (`io._BFILE_INT`).
fn bfile_int(t: &str) -> bool {
    let d = t.strip_prefix('-').unwrap_or(t);
    !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit())
}

/// `io.read_bfile`: an OEIS b-file, `n a(n)` per line, consecutive n; `#` lines and blank lines are skipped.
pub fn read_bfile(path: &str, raw: &[u8]) -> Result<Vec<(i64, BigInt)>, String> {
    let text = text(raw, path)?;
    let mut out: Vec<(i64, BigInt)> = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let toks = split_ws(line);
        let at = format!("{path}, line {}", k + 1);
        if toks.len() != 2 || !toks.iter().all(|t| bfile_int(t)) {
            return Err(format!("{at}: a b-file line is 'n a(n)', two integers"));
        }
        if toks[1].len() > MAX_DIGITS {
            return Err(format!("{at}: a term of more than {MAX_DIGITS} digits"));
        }
        if toks[0].trim_start_matches('-').len() > MAX_INDEX_DIGITS {
            return Err(format!("{at}: an index of more than {MAX_INDEX_DIGITS} digits"));
        }
        let n: i64 = toks[0].parse().expect("at most 18 digits");
        let v = match toks[1].strip_prefix('-') {
            Some(d) => BigInt::from_decimal(true, d),
            None => BigInt::from_decimal(false, toks[1]),
        };
        if let Some(last) = out.last().map(|t| t.0) {
            if n != last + 1 {
                return Err(format!(
                    "{at}: index {n} after {last}; a b-file lists consecutive indices"
                ));
            }
        }
        out.push((n, v));
        if out.len() > MAX_TERMS {
            return Err(format!("{path}: more than {MAX_TERMS} terms"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no terms"));
    }
    Ok(out)
}

/// Whether `t` is ASCII digits, at least one.
fn digits(t: &str) -> bool {
    !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit())
}

/// `io._rational`: an exact fraction from '12', '-3' or 'p/q' in ASCII digits (`io._RATIONAL`).
fn rational(tok: &str, at: &str) -> Result<Rational, String> {
    let t = strip(tok);
    let (num, den) = match t.split_once('/') {
        Some((n, d)) => (n, Some(d)),
        None => (t, None),
    };
    if !digits(num.strip_prefix('-').unwrap_or(num)) || !den.is_none_or(digits) || t.len() > MAX_DIGITS {
        return Err(format!("{at}: {} is not an integer or a fraction p/q", py_ascii(tok)));
    }
    let int = |s: &str| match s.strip_prefix('-') {
        Some(d) => BigInt::from_decimal(true, d),
        None => BigInt::from_decimal(false, s),
    };
    let d = den.map_or(BigInt::from_i64(1), int);
    if d.is_zero() {
        return Err(format!("{at}: {} has a zero denominator", py_ascii(tok)));
    }
    Ok(Rational::new(int(num), d))
}

/// `io.read_triangles`: one triangle per line, `n a b c` (integers or fractions p/q).
pub fn read_triangles(path: &str, raw: &[u8]) -> Result<Vec<[Rational; 4]>, String> {
    let text = text(raw, path)?;
    let mut out = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let toks = split_ws(line);
        let at = format!("{path}, line {}", k + 1);
        if toks.len() != 4 {
            return Err(format!(
                "{at}: a triangle is 'n a b c' (4 numbers), found {}",
                toks.len()
            ));
        }
        let v = [
            rational(toks[0], &at)?,
            rational(toks[1], &at)?,
            rational(toks[2], &at)?,
            rational(toks[3], &at)?,
        ];
        out.push(v);
        if out.len() > MAX_TERMS {
            return Err(format!("{path}: more than {MAX_TERMS} triangles"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no triangle"));
    }
    Ok(out)
}

/// `io.read_ecpoints`: one curve per line, `n x1 y1 x2 y2 …` (integers or fractions p/q), 1 to MAX_CURVE_POINTS points.
pub fn read_ecpoints(path: &str, raw: &[u8]) -> Result<Vec<Curve>, String> {
    let text = text(raw, path)?;
    let mut out = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let toks = split_ws(line);
        let at = format!("{path}, line {}", k + 1);
        if toks.len() < 3 || toks.len() % 2 == 0 {
            return Err(format!(
                "{at}: a curve is 'n x1 y1 x2 y2 …' (n and then pairs), found {} numbers",
                toks.len()
            ));
        }
        if (toks.len() - 1) / 2 > MAX_CURVE_POINTS {
            return Err(format!("{at}: more than {MAX_CURVE_POINTS} points on one curve"));
        }
        let v = toks.iter().map(|t| rational(t, &at)).collect::<Result<Vec<_>, _>>()?;
        let pts = v[1..].chunks(2).map(|c| (c[0].clone(), c[1].clone())).collect();
        out.push((v[0].clone(), pts));
        if out.len() > MAX_CURVES {
            return Err(format!("{path}: more than {MAX_CURVES} curves"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no curve"));
    }
    Ok(out)
}

/// `io._natural`: ASCII digits, at most MAX_DIGITS of them.
fn natural(tok: &str, at: &str, what: &str) -> Result<BigInt, String> {
    if !digits(tok) || tok.len() > MAX_DIGITS {
        let head: String = tok.chars().take(40).collect();
        return Err(format!(
            "{at}: {what} {} is not a natural number of at most {MAX_DIGITS} digits",
            py_ascii(&head)
        ));
    }
    Ok(BigInt::from_decimal(false, tok))
}

/// `io.read_pratt`: one prime per line, `p g q1^e1 q2^e2 …` (the factors of p − 1), `2` alone; the first line is the
/// root.
pub fn read_pratt(path: &str, raw: &[u8]) -> Result<Vec<PrattLine>, String> {
    let text = text(raw, path)?;
    let mut out: Vec<PrattLine> = Vec::new();
    let mut seen: BTreeMap<BigInt, usize> = BTreeMap::new();
    let two = BigInt::from_i64(2);
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let at = format!("{path}, line {}", k + 1);
        let toks = split_ws(line);
        let p = natural(toks[0], &at, "the prime")?;
        if let Some(first) = seen.get(&p) {
            return Err(format!("{at}: {p} already has a line (line {first})"));
        }
        seen.insert(p.clone(), k + 1);
        if p == two {
            if toks.len() != 1 {
                return Err(format!("{at}: the line of 2 is just '2' (2 needs no witness)"));
            }
            out.push((p, BigInt::zero(), Vec::new()));
            continue;
        }
        if toks.len() < 3 {
            return Err(format!(
                "{at}: a line is 'p g q1^e1 …': the prime, a witness and the factors of p − 1"
            ));
        }
        let g = natural(toks[1], &at, "the witness")?;
        let mut fac = Vec::new();
        for t in &toks[2..] {
            let (q, e) = match t.split_once('^') {
                Some((q, e)) => (q, Some(e)),
                None => (*t, None),
            };
            let q = natural(q, &at, "the factor")?;
            let e = match e {
                Some(e) => natural(e, &at, "the exponent")?,
                None => BigInt::from_i64(1),
            };
            fac.push((q, e));
        }
        if fac.len() > 4096 {
            return Err(format!("{at}: more than 4096 factors"));
        }
        out.push((p, g, fac));
        if out.len() > MAX_TERMS {
            return Err(format!("{path}: more than {MAX_TERMS} lines"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no prime"));
    }
    Ok(out)
}

/// `io.read_coloring`: one colouring per line, digits (`0112…`) or numbers separated by spaces or commas.
pub fn read_coloring(path: &str, raw: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    let text = text(raw, path)?;
    let mut out = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let at = format!("{path}, line {}", k + 1);
        let spaced = line.replace(',', " ");
        let mut toks = split_ws(&spaced);
        if toks.len() == 1 {
            let one = toks[0]; // one digit per number
            toks = one.char_indices().map(|(i, c)| &one[i..i + c.len_utf8()]).collect();
        }
        if toks.len() > MAX_COLORING {
            return Err(format!("{at}: {} numbers, more than {MAX_COLORING}", toks.len()));
        }
        if toks.is_empty() || !toks.iter().all(|t| digits(t)) {
            return Err(format!(
                "{at}: a colouring is digits, or numbers separated by spaces or commas"
            ));
        }
        if toks.iter().any(|t| t.len() > MAX_DIGITS) {
            return Err(format!("{at}: a number of more than {MAX_DIGITS} digits"));
        }
        // the largest number, compared as decimal text without its leading zeros
        let value = |t: &str| -> String {
            let s = t.trim_start_matches('0');
            if s.is_empty() {
                "0".into()
            } else {
                s.into()
            }
        };
        let top = toks
            .iter()
            .map(|t| value(t))
            .max_by(|a, b| a.len().cmp(&b.len()).then(a.cmp(b)))
            .expect("a number");
        if top.len() > 2 || top.parse::<u8>().expect("two digits") >= MAX_COLORS {
            return Err(format!(
                "{at}: colour {top}; at most {MAX_COLORS} colours (0..{})",
                MAX_COLORS - 1
            ));
        }
        out.push(toks.iter().map(|t| value(t).parse::<u8>().expect("below 64")).collect());
        if out.len() > MAX_PATTERNS {
            return Err(format!("{path}: more than {MAX_PATTERNS} colourings"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no colouring"));
    }
    Ok(out)
}

/// `io.read_boards3d`: one box per line, `WxHxD: layer | layer | …`, D layers from the bottom up, each H rows of W cells.
pub fn read_boards3d(path: &str, raw: &[u8]) -> Result<Vec<Box3>, String> {
    let text = text(raw, path)?;
    let mut out = Vec::new();
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let at = format!("{path}, line {}", k + 1);
        let Some(colon) = line.find(':') else {
            return Err(format!("{at}: a box starts with its sides, WxHxD:"));
        };
        let (head, body) = (strip(&line[..colon]), strip(&line[colon + 1..]));
        let Some(s) = sizes(head, 3) else {
            return Err(format!("{at}: {} before ':' must be WxHxD", py_ascii(head)));
        };
        let (w, h, d) = (s[0], s[1], s[2]);
        if s.iter().any(|v| !(1..=MAX_BOX_SIDE).contains(v)) {
            return Err(format!("{at}: a box side must be between 1 and {MAX_BOX_SIDE}"));
        }
        let layers: Vec<Vec<&str>> = body.split('|').map(split_ws).collect();
        if layers.len() != d {
            return Err(format!("{at}: {} layers for a box of height {d}", layers.len()));
        }
        let mut cells = Vec::new();
        for (z, rows) in layers.iter().enumerate() {
            if rows.iter().any(|r| r.chars().any(|c| !matches!(c, 'O' | '*' | '.'))) {
                return Err(format!("{at}: rows must be made of 'O', '*' and '.' only"));
            }
            if rows.len() != h || rows.iter().any(|r| r.len() != w) {
                return Err(format!("{at}: layer {z} does not form the declared {w}x{h} rows"));
            }
            for (y, r) in rows.iter().enumerate() {
                cells.extend(
                    r.bytes()
                        .enumerate()
                        .filter(|&(_, c)| c != b'.')
                        .map(|(x, _)| (x, y, z)),
                );
            }
        }
        cells.sort_unstable();
        out.push(Box3 { dims: (w, h, d), cells });
        if out.len() > MAX_PATTERNS {
            return Err(format!("{path}: more than {MAX_PATTERNS} boxes"));
        }
    }
    if out.is_empty() {
        return Err(format!("{path}: no box"));
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------ numbers and tables

fn float_ascii(t: &str) -> Option<f64> {
    if t.is_ascii() {
        py_float(t)
    } else {
        None
    }
}

fn digit_sep_digit(t: &str, sep: u8) -> bool {
    t.as_bytes()
        .windows(3)
        .any(|w| w[0].is_ascii_digit() && w[1] == sep && w[2].is_ascii_digit())
}

/// `io._num`: a token as a double; NaN for the missing-value spellings; Python's message otherwise.
fn num(tok: &str, at: &str) -> Result<f64, String> {
    let t = strip(tok);
    if MISSING.contains(&t) {
        return Ok(f64::NAN);
    }
    let Some(v) = float_ascii(t) else {
        let hint = if digit_sep_digit(t, b',') || digit_sep_digit(t, b';') {
            " (decimal commas are not read: write 1.5, not 1,5, and separate columns with ';' or tabs only if the \
             decimals use a point)"
        } else {
            ""
        };
        return Err(format!("{at}: {} is not a number{hint}", py_ascii(tok)));
    };
    if v.is_infinite() {
        return Err(format!("{at}: infinite value"));
    }
    Ok(v)
}

fn is_number(tok: &str) -> bool {
    let t = strip(tok);
    MISSING.contains(&t) || float_ascii(t).is_some()
}

/// `io._table`: (line number, tokens) of the lines that are not empty after removing `#` comments; the separator is
/// the first of `,` `;` tab found in the first such line, else runs of whitespace.
fn table(text: &str) -> Vec<(usize, Vec<String>)> {
    let lines: Vec<(usize, &str)> = splitlines(text)
        .into_iter()
        .enumerate()
        .map(|(i, ln)| (i + 1, strip(ln.split('#').next().unwrap())))
        .filter(|(_, ln)| !ln.is_empty())
        .collect();
    let Some(&(_, first)) = lines.first() else {
        return vec![];
    };
    let sep = [',', ';', '\t'].into_iter().find(|s| first.contains(*s));
    lines
        .into_iter()
        .map(|(n, ln)| {
            let toks = match sep {
                Some(s) => ln.split(s).map(|t| strip(t).to_string()).collect(),
                None => split_ws(ln).into_iter().map(String::from).collect(),
            };
            (n, toks)
        })
        .collect()
}

/// `io._check_grid`.
fn check_grid(rows: Vec<Vec<f64>>, path: &str) -> Result<Grid, String> {
    if rows.is_empty() || rows[0].is_empty() {
        return Err(format!("{path}: no data"));
    }
    let w = rows[0].len();
    for (i, r) in rows.iter().enumerate() {
        if r.len() != w {
            return Err(format!(
                "{path}: row {} has {} values, the first row has {w}",
                i + 1,
                r.len()
            ));
        }
    }
    if (w as u64) * (rows.len() as u64) > MAX_CELLS {
        return Err(format!(
            "{path}: {w}×{} cells is more than the limit of {MAX_CELLS}",
            rows.len()
        ));
    }
    if rows.iter().all(|r| r.iter().all(|v| v.is_nan())) {
        return Err(format!("{path}: every value is missing"));
    }
    let height = rows.len();
    Ok(Grid {
        width: w,
        height,
        values: rows.into_iter().flatten().collect(),
    })
}

pub fn read_grid_csv(path: &str, raw: &[u8]) -> Result<Grid, String> {
    let text = text(raw, path)?;
    let mut rows = Vec::new();
    for (n, toks) in table(&text) {
        let at = format!("{path}:{n}");
        rows.push(toks.iter().map(|t| num(t, &at)).collect::<Result<Vec<_>, _>>()?);
    }
    check_grid(rows, path)
}

pub fn read_points_csv(path: &str, raw: &[u8]) -> Result<Points, String> {
    let text = text(raw, path)?;
    let mut tab = table(&text);
    if !tab.is_empty() && !is_number(&tab[0].1[0]) {
        tab.remove(0); // a header row of names
    }
    let (mut xs, mut ys, mut vs) = (vec![], vec![], vec![]);
    for (n, toks) in tab {
        if toks.len() != 3 {
            return Err(format!(
                "{path}:{n}: a point needs three columns (x, y, value), found {}",
                toks.len()
            ));
        }
        let at = format!("{path}:{n}");
        let (x, y, v) = (num(&toks[0], &at)?, num(&toks[1], &at)?, num(&toks[2], &at)?);
        if x.is_nan() || y.is_nan() || v.is_nan() {
            return Err(format!(
                "{path}:{n}: a scattered sample cannot have a missing coordinate or value"
            ));
        }
        xs.push(x);
        ys.push(y);
        vs.push(v);
    }
    check_points(xs, ys, vs, path)
}

/// `io._check_points`.
fn check_points(xs: Vec<f64>, ys: Vec<f64>, vs: Vec<f64>, path: &str) -> Result<Points, String> {
    if xs.len() < 3 {
        return Err(format!("{path}: at least 3 points are needed, found {}", xs.len()));
    }
    if xs.len() > MAX_POINTS {
        return Err(format!(
            "{path}: {} points is more than the limit of {MAX_POINTS}",
            xs.len()
        ));
    }
    // a set of (x, y) as Python's: -0.0 == 0.0 (no NaN gets here)
    let key = |v: f64| if v == 0.0 { 0u64 } else { v.to_bits() };
    let mut seen = std::collections::HashSet::with_capacity(xs.len());
    for (&x, &y) in xs.iter().zip(&ys) {
        if !seen.insert((key(x), key(y))) {
            return Err(format!(
                "{path}: duplicate point ({}, {})",
                crate::fmath::py_repr(x),
                crate::fmath::py_repr(y)
            ));
        }
    }
    Ok(Points { xs, ys, vs })
}

// ------------------------------------------------------------------------------------------------ Netpbm (PGM)

fn is_space_byte(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// A decimal integer read from ASCII digits: its value saturated at u64::MAX, and its exact text (leading zeros gone).
fn digits_value(d: &[u8]) -> (u64, String) {
    let t = std::str::from_utf8(d).unwrap().trim_start_matches('0');
    let text = if t.is_empty() { "0".to_string() } else { t.to_string() };
    let v = text.parse::<u64>().unwrap_or(u64::MAX);
    (v, text)
}

pub fn read_pgm(path: &str, data: &[u8]) -> Result<Grid, String> {
    let magic = &data[..data.len().min(2)];
    if magic != b"P2" && magic != b"P5" {
        return Err(format!("{path}: not a PGM file (P2 or P5)"));
    }
    let mut pos = 2;
    let mut head: Vec<(u64, String)> = Vec::new();
    while head.len() < 3 {
        while pos < data.len() && is_space_byte(data[pos]) {
            pos += 1;
        }
        if data.get(pos) == Some(&b'#') {
            while pos < data.len() && data[pos] != b'\n' && data[pos] != b'\r' {
                pos += 1;
            }
            continue;
        }
        let start = pos;
        while pos < data.len() && data[pos].is_ascii_digit() {
            pos += 1;
        }
        if start == pos {
            return Err(format!("{path}: bad PGM header"));
        }
        head.push(digits_value(&data[start..pos]));
    }
    let (w, h, maxval) = (head[0].0, head[1].0, head[2].0);
    if !(w > 0 && h > 0 && 0 < maxval && maxval < 65536) {
        return Err(format!("{path}: bad PGM size or maxval"));
    }
    if w.saturating_mul(h) > MAX_CELLS {
        return Err(format!(
            "{path}: {}×{} cells is more than the limit of {MAX_CELLS}",
            head[0].1, head[1].1
        ));
    }
    let n = (w * h) as usize;
    let vals: Vec<u64> = if magic == b"P5" {
        pos += 1; // exactly one whitespace byte before the raster
        let nb = if maxval < 256 { 1 } else { 2 };
        let raw = data
            .get(pos.min(data.len())..(pos + n * nb).min(data.len()))
            .unwrap_or(&[]);
        if raw.len() != n * nb {
            return Err(format!("{path}: the raster is truncated"));
        }
        if nb == 1 {
            raw.iter().map(|&b| b as u64).collect()
        } else {
            raw.chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]) as u64)
                .collect()
        }
    } else {
        let rest = if pos < data.len() { &data[pos..] } else { &[][..] };
        let toks: Vec<&[u8]> = rest.split(|&b| is_space_byte(b)).filter(|t| !t.is_empty()).collect();
        if toks.len() < n {
            return Err(format!("{path}: {} samples, expected {n}", toks.len()));
        }
        for t in &toks[..n] {
            if !t.iter().all(u8::is_ascii_digit) {
                let s: String = t.iter().map(|&b| b as char).collect(); // latin-1
                return Err(format!("{path}: sample {} is not a number", py_ascii(&s)));
            }
        }
        toks[..n].iter().map(|t| digits_value(t).0).collect()
    };
    if vals.iter().any(|&v| v > maxval) {
        return Err(format!("{path}: a sample is larger than maxval {maxval}"));
    }
    Ok(Grid {
        width: w as usize,
        height: h as usize,
        values: vals.into_iter().map(|v| v as f64).collect(),
    })
}

// ------------------------------------------------------------------------------------------------ images

/// `io.read_png`: an 8-bit, non-interlaced PNG of any colour type, decoded by exactfig's own reader.
pub fn read_png(path: &str, data: &[u8]) -> Result<Image, String> {
    let (w, h, rgba) = crate::png::decode(data, Some(MAX_IMAGE_PIXELS)).map_err(|e| format!("{path}: {e}"))?;
    if w as u64 * h as u64 > MAX_IMAGE_PIXELS {
        return Err(format!(
            "{path}: {w}×{h} pixels is more than the limit of {MAX_IMAGE_PIXELS}"
        ));
    }
    Ok(Image {
        width: w as usize,
        height: h as usize,
        rgba,
    })
}

/// `io.read_ppm`: a Netpbm pixmap, ASCII (P3) or binary (P6), with maxval up to 255 (scaled to 0..255).
pub fn read_ppm(path: &str, data: &[u8]) -> Result<Image, String> {
    let magic = &data[..data.len().min(2)];
    if magic != b"P3" && magic != b"P6" {
        return Err(format!("{path}: not a PPM file (P3 or P6)"));
    }
    let mut pos = 2;
    let mut head: Vec<(u64, String)> = Vec::new();
    while head.len() < 3 {
        while pos < data.len() && is_space_byte(data[pos]) {
            pos += 1;
        }
        if data.get(pos) == Some(&b'#') {
            while pos < data.len() && data[pos] != b'\n' && data[pos] != b'\r' {
                pos += 1;
            }
            continue;
        }
        let start = pos;
        while pos < data.len() && data[pos].is_ascii_digit() {
            pos += 1;
        }
        if start == pos {
            return Err(format!("{path}: bad PPM header"));
        }
        head.push(digits_value(&data[start..pos]));
    }
    let (w, h, maxval) = (head[0].0, head[1].0, head[2].0);
    if !(w > 0 && h > 0 && 0 < maxval && maxval < 256) {
        return Err(format!("{path}: only 8-bit PPM (maxval ≤ 255) is read"));
    }
    if w.saturating_mul(h) > MAX_IMAGE_PIXELS {
        return Err(format!(
            "{path}: {}×{} pixels is more than the limit of {MAX_IMAGE_PIXELS}",
            head[0].1, head[1].1
        ));
    }
    let n = (3 * w * h) as usize;
    let vals: Vec<u64> = if magic == b"P6" {
        let (a, b) = ((pos + 1).min(data.len()), (pos + 1 + n).min(data.len()));
        let raw = &data[a..b];
        if raw.len() != n {
            return Err(format!("{path}: the raster is truncated"));
        }
        raw.iter().map(|&b| b as u64).collect()
    } else {
        let rest = if pos < data.len() { &data[pos..] } else { &[][..] };
        let toks: Vec<&[u8]> = rest.split(|&b| is_space_byte(b)).filter(|t| !t.is_empty()).collect();
        if toks.len() < n {
            return Err(format!("{path}: {} samples, expected {n}", toks.len()));
        }
        for t in &toks[..n] {
            if !t.iter().all(u8::is_ascii_digit) {
                let s: String = t.iter().map(|&b| b as char).collect(); // latin-1
                return Err(format!("{path}: sample {} is not a number", py_ascii(&s)));
            }
        }
        toks[..n].iter().map(|t| digits_value(t).0).collect()
    };
    if vals.iter().any(|&v| v > maxval) {
        return Err(format!("{path}: a sample is larger than maxval {maxval}"));
    }
    let mut rgba = Vec::with_capacity(n / 3 * 4);
    for c in vals.chunks_exact(3) {
        rgba.extend(c.iter().map(|&v| (v * 255 / maxval) as u8));
        rgba.push(255);
    }
    Ok(Image {
        width: w as usize,
        height: h as usize,
        rgba,
    })
}

// ------------------------------------------------------------------------------------------------ NumPy .npy

/// A value of a .npy header: what the grammar of `io._npy_header` admits.
#[derive(Debug, Clone, PartialEq)]
enum Lit {
    Str(String),
    Bool(bool),
    /// sign and exact decimal digits (no leading zeros; "0" never negative)
    Int(bool, String),
    Tuple(Vec<Lit>),
    List(Vec<Lit>),
}

impl Lit {
    /// Python's ascii() of the value.
    fn ascii(&self) -> String {
        let join = |v: &[Lit]| v.iter().map(Lit::ascii).collect::<Vec<_>>().join(", ");
        match self {
            Lit::Str(s) => py_ascii(s),
            Lit::Bool(b) => (if *b { "True" } else { "False" }).into(),
            Lit::Int(neg, d) => format!("{}{d}", if *neg { "-" } else { "" }),
            Lit::Tuple(v) if v.len() == 1 => format!("({},)", v[0].ascii()),
            Lit::Tuple(v) => format!("({})", join(v)),
            Lit::List(v) => format!("[{}]", join(v)),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    P(char),
    V(Lit),
}

/// Python's \w for the \b after a word token: letters, digits and underscore (Unicode). Which non-ASCII characters
/// count cannot change the outcome: two values side by side are refused by the grammar either way.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn npy_tokens(text: &str) -> Option<Vec<Tok>> {
    let mut toks = Vec::new();
    let mut rest = text;
    loop {
        let t = rest.trim_start_matches([' ', '\t', '\r', '\n']);
        let boundary = |s: &str| !s.chars().next().is_some_and(is_word);
        let Some(c) = t.chars().next() else { break };
        if "{}()[]:,".contains(c) {
            toks.push(Tok::P(c));
            rest = &t[1..];
            continue;
        }
        if c == '\'' || c == '"' {
            let body = &t[1..];
            if let Some(end) = body.find([c, '\\', '\r', '\n']) {
                if body[end..].starts_with(c) {
                    toks.push(Tok::V(Lit::Str(body[..end].to_string())));
                    rest = &body[end + 1..];
                    continue;
                }
            }
            return None;
        }
        let mut matched = false;
        for (word, b) in [("True", true), ("False", false)] {
            if let Some(after) = t.strip_prefix(word) {
                if boundary(after) {
                    toks.push(Tok::V(Lit::Bool(b)));
                    rest = after;
                    matched = true;
                    break;
                }
            }
        }
        if matched {
            continue;
        }
        let (neg, body) = match t.strip_prefix('-') {
            Some(b) => (true, b),
            None => (false, t),
        };
        let nd = body.bytes().take_while(u8::is_ascii_digit).count();
        if nd > 0 && boundary(&body[nd..]) {
            let digits = &body[..nd];
            let trimmed = digits.trim_start_matches('0');
            if nd > 40 || (nd > 1 && digits.starts_with('0') && !trimmed.is_empty()) {
                return None; // Python refuses leading zeros (07); 00 is 0
            }
            let d = if trimmed.is_empty() {
                "0".to_string()
            } else {
                trimmed.to_string()
            };
            toks.push(Tok::V(Lit::Int(neg && d != "0", d)));
            rest = &body[nd..];
            continue;
        }
        return None;
    }
    Some(toks)
}

/// `io._npy_header`: the dict of a .npy header, or None.
fn npy_header(text: &str) -> Option<HashMap<String, Lit>> {
    let toks = npy_tokens(text)?;
    fn value(toks: &[Tok], i: &mut usize, depth: usize) -> Option<Lit> {
        if *i >= toks.len() || depth > 8 {
            return None;
        }
        let t = toks[*i].clone();
        *i += 1;
        let close = match t {
            Tok::V(v) => return Some(v),
            Tok::P('(') => ')',
            Tok::P('[') => ']',
            Tok::P(_) => return None,
        };
        let (mut items, mut comma) = (Vec::new(), false);
        loop {
            if toks.get(*i) == Some(&Tok::P(close)) {
                *i += 1;
                if close == ']' {
                    return Some(Lit::List(items));
                }
                return Some(if items.len() != 1 || comma {
                    Lit::Tuple(items)
                } else {
                    items.pop().unwrap()
                });
            }
            items.push(value(toks, i, depth + 1)?);
            if toks.get(*i) == Some(&Tok::P(',')) {
                *i += 1;
                comma = true;
            } else if toks.get(*i) != Some(&Tok::P(close)) {
                return None;
            }
        }
    }
    if toks.first() != Some(&Tok::P('{')) {
        return None;
    }
    let mut i = 1;
    let mut meta = HashMap::new();
    loop {
        if toks.get(i) == Some(&Tok::P('}')) {
            i += 1;
            break;
        }
        let Some(Tok::V(Lit::Str(k))) = toks.get(i).cloned() else {
            return None;
        };
        if toks.get(i + 1) != Some(&Tok::P(':')) {
            return None;
        }
        i += 2;
        let v = value(&toks, &mut i, 0)?;
        meta.insert(k, v);
        if toks.get(i) == Some(&Tok::P(',')) {
            i += 1;
        } else if toks.get(i) != Some(&Tok::P('}')) {
            return None;
        }
    }
    if i == toks.len() {
        Some(meta)
    } else {
        None
    }
}

fn half_to_f64(h: u16) -> f64 {
    let sign = if h >> 15 == 1 { -1.0 } else { 1.0 };
    let e = ((h >> 10) & 0x1f) as i32;
    let m = (h & 0x3ff) as f64;
    sign * match e {
        0 => m * crate::fmath::scalbn(1.0, -24),
        31 if m == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1024.0 + m) * crate::fmath::scalbn(1.0, e - 25),
    }
}

pub fn read_npy(path: &str, data: &[u8]) -> Result<Grid, String> {
    if data.len() < 6 || &data[..6] != b"\x93NUMPY" {
        return Err(format!("{path}: not a .npy file"));
    }
    let truncated = || format!("{path}: the .npy header is truncated");
    if data.len() < 8 {
        return Err(truncated());
    }
    let major = data[6];
    if !(1..=3).contains(&major) {
        return Err(format!("{path}: .npy format {major} is not supported"));
    }
    let start = if major == 1 { 10 } else { 12 };
    if data.len() < start {
        return Err(truncated());
    }
    let hlen = if major == 1 {
        u16::from_le_bytes([data[8], data[9]]) as usize
    } else {
        u32::from_le_bytes([data[8], data[9], data[10], data[11]]) as usize
    };
    if data.len() < start + hlen {
        return Err(truncated());
    }
    let bad = || format!("{path}: bad .npy header");
    let hb = &data[start..start + hlen];
    let header: String = if major < 3 {
        hb.iter().map(|&b| b as char).collect() // latin-1
    } else {
        std::str::from_utf8(hb).map_err(|_| bad())?.to_string()
    };
    let meta = npy_header(&header).ok_or_else(bad)?;
    let mut keys: Vec<&str> = meta.keys().map(String::as_str).collect();
    keys.sort();
    if keys != ["descr", "fortran_order", "shape"] {
        return Err(bad());
    }
    let Lit::Bool(fortran) = meta["fortran_order"] else {
        return Err(bad());
    };
    let descr = &meta["descr"];
    let d: Vec<char> = match descr {
        Lit::Str(s) => s.chars().collect(),
        _ => vec![],
    };
    if d.len() < 3 || !"<>|=".contains(d[0]) {
        return Err(format!(
            "{path}: unsupported dtype {} (structured and object arrays are refused)",
            descr.ascii()
        ));
    }
    let digits: String = d[2..].iter().collect();
    let size: i64 = if digits.bytes().all(|b| b.is_ascii_digit()) {
        digits.parse::<i64>().unwrap_or(-1)
    } else {
        -1
    };
    let code = match (d[1], size) {
        ('f', 2) => 'e',
        ('f', 4) => 'f',
        ('f', 8) => 'd',
        ('i', 1) => 'b',
        ('i', 2) => 'h',
        ('i', 4) => 'i',
        ('i', 8) => 'q',
        ('u', 1) => 'B',
        ('u', 2) => 'H',
        ('u', 4) => 'I',
        ('u', 8) => 'Q',
        ('b', 1) => '?',
        _ => return Err(format!("{path}: unsupported dtype {}", descr.ascii())),
    };
    let big = d[0] == '>';
    let shape = &meta["shape"];
    let dims: Option<Vec<u64>> = match shape {
        Lit::Tuple(v) if v.len() == 2 => v
            .iter()
            .map(|n| match n {
                Lit::Int(false, s) if s != "0" => Some(s.parse::<u64>().unwrap_or(u64::MAX)),
                _ => None,
            })
            .collect(),
        _ => None,
    };
    let Some(dims) = dims else {
        return Err(format!(
            "{path}: a grid must be a 2-D array, the shape is {}",
            shape.ascii()
        ));
    };
    let (h, w) = (dims[0], dims[1]);
    if w.saturating_mul(h) > MAX_CELLS {
        let Lit::Tuple(v) = shape else { unreachable!() };
        return Err(format!(
            "{path}: {}×{} cells is more than the limit of {MAX_CELLS}",
            v[1].ascii(),
            v[0].ascii()
        ));
    }
    let (w, h, size) = (w as usize, h as usize, size as usize);
    let body = &data[start + hlen..];
    if body.len() != w * h * size {
        return Err(format!("{path}: {} data bytes, expected {}", body.len(), w * h * size));
    }
    let flat: Vec<f64> = body
        .chunks_exact(size)
        .map(|c| {
            let mut b = [0u8; 8];
            b[..size].copy_from_slice(c);
            if big {
                b[..size].reverse();
            }
            match code {
                'e' => half_to_f64(u16::from_le_bytes([b[0], b[1]])),
                'f' => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                'd' => f64::from_le_bytes(b),
                'b' => b[0] as i8 as f64,
                'h' => i16::from_le_bytes([b[0], b[1]]) as f64,
                'i' => i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                'q' => i64::from_le_bytes(b) as f64,
                'B' => b[0] as f64,
                'H' => u16::from_le_bytes([b[0], b[1]]) as f64,
                'I' => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                'Q' => u64::from_le_bytes(b) as f64,
                _ => (b[0] != 0) as u8 as f64, // '?'
            }
        })
        .collect();
    let rows: Vec<Vec<f64>> = (0..h)
        .map(|y| {
            if fortran {
                (0..w).map(|x| flat[x * h + y]).collect()
            } else {
                flat[y * w..(y + 1) * w].to_vec()
            }
        })
        .collect();
    if rows.iter().flatten().any(|v| v.is_infinite()) {
        return Err(format!("{path}: infinite value"));
    }
    check_grid(rows, path)
}

// ------------------------------------------------------------------------------------------------ instance masks

/// `io.MAX_INSTANCE_PIXELS` and `io.MAX_INSTANCES`.
pub const MAX_INSTANCE_PIXELS: i128 = 2048 * 2048;
pub const MAX_INSTANCES: usize = 10_000;

/// Instance masks of one image (`io.Instances`): `truth` and `prediction` are lists of sorted row-major pixel indices;
/// `meta` maps names to strings or numbers.
#[derive(Debug, Clone, PartialEq)]
pub struct Instances {
    pub width: usize,
    pub height: usize,
    pub truth: Vec<Vec<usize>>,
    pub prediction: Option<Vec<Vec<usize>>>,
    pub meta: Vec<(String, Json)>,
}

/// A JSON integer's value, saturated far beyond any size compared here.
fn int_sat(t: &str) -> i128 {
    t.parse()
        .unwrap_or(if t.starts_with('-') { i128::MIN } else { i128::MAX })
}

/// `io.rle_counts_from_string`: the run lengths of a compressed COCO RLE string (pycocotools' rleToString).
pub fn rle_counts_from_string(s: &str) -> Result<Vec<i128>, String> {
    let chars: Vec<char> = s.chars().collect();
    let (mut counts, mut p): (Vec<i128>, usize) = (Vec::new(), 0);
    while p < chars.len() {
        let (mut x, mut k, mut more) = (0i128, 0u32, true);
        while more {
            if p >= chars.len() {
                return Err("a compressed RLE string ends in the middle of a number".into());
            }
            if k == 13 {
                return Err("a number of a compressed RLE string is longer than 13 characters".into());
            }
            let c = chars[p] as i64 - 48;
            if !(0..64).contains(&c) {
                return Err(format!(
                    "character {} cannot appear in a compressed RLE string",
                    py_ascii(&chars[p].to_string())
                ));
            }
            x |= ((c & 0x1F) as i128) << (5 * k);
            more = c & 0x20 != 0;
            p += 1;
            k += 1;
            if !more && c & 0x10 != 0 {
                x |= -1i128 << (5 * k);
            }
        }
        if counts.len() > 2 {
            x += counts[counts.len() - 2];
        }
        counts.push(x);
    }
    Ok(counts)
}

/// `io._mask_pixels`: the sorted row-major pixel indices (y·W + x) of one mask, COCO RLE (column-major, runs starting
/// with background) or cells.
fn mask_pixels(m: &Json, w: usize, h: usize, at: &str) -> Result<Vec<usize>, String> {
    if !matches!(m, Json::Obj(_)) {
        return Err(format!(
            "{at}: a mask is {{\"size\": [H, W], \"counts\": …}} or {{\"cells\": [[x, y], …]}}"
        ));
    }
    if let Some(cells) = m.get("cells") {
        let pairs: Option<Vec<(&str, &str)>> = match cells {
            Json::Arr(cs) => cs
                .iter()
                .map(|c| match c {
                    Json::Arr(v) => match v.as_slice() {
                        [Json::Int(x), Json::Int(y)] => Some((x.as_str(), y.as_str())),
                        _ => None,
                    },
                    _ => None,
                })
                .collect(),
            _ => None,
        };
        let Some(pairs) = pairs else {
            return Err(format!("{at}: cells must be [[x, y], …] with integer coordinates"));
        };
        let mut out = Vec::with_capacity(pairs.len());
        for (xt, yt) in pairs {
            let (x, y) = (int_sat(xt), int_sat(yt));
            if !(0 <= x && x < w as i128 && 0 <= y && y < h as i128) {
                return Err(format!("{at}: cell ({xt}, {yt}) outside the {w}x{h} image"));
            }
            out.push(y as usize * w + x as usize);
        }
        out.sort_unstable();
        out.dedup();
        return Ok(out);
    }
    let size = match m.get("size") {
        Some(Json::Arr(v)) => match v.as_slice() {
            [Json::Int(a), Json::Int(b)] => Some((a.as_str(), b.as_str())),
            _ => None,
        },
        _ => None,
    };
    let Some((sh, sw)) = size else {
        return Err(format!(
            "{at}: an RLE mask has \"size\": [H, W], two integers ([{h}, {w}] for this image)"
        ));
    };
    if sh != h.to_string() || sw != w.to_string() {
        return Err(format!(
            "{at}: RLE size [{sh}, {sw}] is not the image's [H, W] = [{h}, {w}]"
        ));
    }
    let bad = || format!("{at}: RLE counts must be non-negative integers");
    // the counts as values, and as text when one is too long for i128 (then the sum cannot be w·h)
    let (counts, texts): (Vec<i128>, Vec<String>) = match m.get("counts") {
        Some(Json::Str(s)) => {
            let c = rle_counts_from_string(s).map_err(|e| format!("{at}: {e}"))?;
            if c.iter().any(|&v| v < 0) {
                return Err(bad());
            }
            (c, Vec::new())
        }
        Some(Json::Arr(v)) => {
            let mut texts = Vec::with_capacity(v.len());
            for c in v {
                match c {
                    Json::Int(t) if !t.starts_with('-') => texts.push(t.clone()),
                    _ => return Err(bad()),
                }
            }
            (texts.iter().map(|t| int_sat(t)).collect(), texts)
        }
        _ => return Err(bad()),
    };
    let total = counts.iter().try_fold(0i128, |a, &c| a.checked_add(c));
    let pixels = (w * h) as i128;
    if total != Some(pixels) || counts.contains(&i128::MAX) {
        let sum = match total {
            Some(t) if !counts.contains(&i128::MAX) => t.to_string(),
            _ => {
                // only a list of counts can hold one too long for i128: decoded strings stay far below
                let mut s = BigInt::zero();
                for t in &texts {
                    s = s.add(&BigInt::from_decimal(false, t));
                }
                s.to_string()
            }
        };
        return Err(format!(
            "{at}: RLE counts add up to {sum}, the image has {} pixels",
            w * h
        ));
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    for (k, &run) in counts.iter().enumerate() {
        let run = run as usize;
        if k % 2 == 1 {
            // odd runs are the mask (COCO starts with background), and COCO runs go down the columns
            out.extend((i..i + run).map(|j| (j % h) * w + j / h));
        }
        i += run;
    }
    out.sort_unstable();
    Ok(out)
}

/// `io.read_instances`: {"width", "height", "truth": [mask…], "prediction": [mask…] (optional), "meta": {str:
/// str|number} (optional)}.
pub fn read_instances(path: &str, raw: &[u8]) -> Result<Instances, String> {
    let obj = read_json(path, raw)?;
    const KEYS: [&str; 5] = ["width", "height", "truth", "prediction", "meta"];
    let ok = matches!(&obj, Json::Obj(kv) if kv.iter().all(|(k, _)| KEYS.contains(&k.as_str())));
    if !ok {
        return Err(format!(
            "{path}: expected {{\"width\", \"height\", \"truth\", \"prediction\", \"meta\"}}"
        ));
    }
    let side = |k: &str| match obj.get(k) {
        Some(Json::Int(t)) if int_sat(t) >= 1 => Some(int_sat(t)),
        _ => None,
    };
    let (w, h) = match (side("width"), side("height")) {
        (Some(w), Some(h)) if w.saturating_mul(h) <= MAX_INSTANCE_PIXELS => (w as usize, h as usize),
        _ => {
            return Err(format!(
                "{path}: width and height must be positive integers, at most {MAX_INSTANCE_PIXELS} pixels in all"
            ))
        }
    };
    let meta = match obj.get("meta") {
        None => Vec::new(),
        Some(Json::Obj(kv))
            if kv
                .iter()
                .all(|(_, v)| matches!(v, Json::Str(_) | Json::Int(_) | Json::Float(_))) =>
        {
            kv.clone()
        }
        _ => return Err(format!("{path}: meta must map names to strings or numbers")),
    };
    let mut sets: Vec<Option<Vec<Vec<usize>>>> = Vec::new();
    for role in ["truth", "prediction"] {
        let masks = match obj.get(role) {
            None | Some(Json::Null) => {
                if role == "truth" {
                    return Err(format!("{path}: no \"truth\" list"));
                }
                sets.push(None);
                continue;
            }
            Some(Json::Arr(v)) if v.len() <= MAX_INSTANCES => v,
            _ => {
                return Err(format!(
                    "{path}: \"{role}\" must be a list of at most {MAX_INSTANCES} masks"
                ))
            }
        };
        let mut out = Vec::with_capacity(masks.len());
        for (k, m) in masks.iter().enumerate() {
            out.push(mask_pixels(m, w, h, &format!("{path}, {role} {}", k + 1))?);
        }
        sets.push(Some(out));
    }
    let prediction = sets.pop().unwrap();
    let truth = sets.pop().unwrap().unwrap();
    Ok(Instances {
        width: w,
        height: h,
        truth,
        prediction,
        meta,
    })
}

// ------------------------------------------------------------------------------------------------ JSON

/// `io._json`: the JSON value of a data file, deep nesting and over-long integers refused as Python refuses them.
fn read_json(path: &str, raw: &[u8]) -> Result<Json, String> {
    parse_json(&text(raw, path)?, path)
}

/// `jsontext.parse_json`: `json.loads` of a text, the same on every Python: nesting deeper than MAX_JSON_DEPTH, an
/// integer of more than MAX_DIGITS digits and a lone surrogate are refused, with messages that name `path`.
pub fn parse_json(text: &str, path: &str) -> Result<Json, String> {
    if json::depth(text) > MAX_JSON_DEPTH {
        return Err(format!("{path}: JSON nested more than {MAX_JSON_DEPTH} deep"));
    }
    if text.starts_with('\u{feff}') {
        // a second BOM (the first was taken off by `text`): json.loads refuses it before parsing
        return Err(format!(
            "{path}: not valid JSON (Unexpected UTF-8 BOM (decode using utf-8-sig), line 1, column 1)"
        ));
    }
    json::parse_limited(text, Some(MAX_DIGITS)).map_err(|e| match e {
        ParseError::Syntax { msg, line, col, .. } => {
            format!("{path}: not valid JSON ({msg}, line {line}, column {col})")
        }
        ParseError::LongInt(n) => format!("{path}: an integer of {n} digits (at most {MAX_DIGITS})"),
        ParseError::LoneSurrogate => format!("{path}: not valid JSON ({})", json::LONE_SURROGATE),
    })
}

/// `io._json_num`.
fn json_num(v: &Json, at: &str) -> Result<f64, String> {
    let x = match v {
        Json::Null => return Ok(f64::NAN),
        Json::Float(x) => *x,
        Json::Int(t) => match t.parse::<f64>() {
            Ok(x) if x.is_finite() => x,
            _ => return Err(format!("{at}: an integer too large for a double")),
        },
        other => return Err(format!("{at}: {} is not a number", other.py_ascii())),
    };
    if x.is_infinite() {
        return Err(format!("{at}: infinite value"));
    }
    Ok(x)
}

pub fn read_grid_json(path: &str, raw: &[u8]) -> Result<Grid, String> {
    let obj = read_json(path, raw)?;
    let rows = match &obj {
        Json::Obj(_) => obj.get("values"),
        other => Some(other),
    };
    let rows = match rows {
        Some(Json::Arr(rs)) if rs.iter().all(|r| matches!(r, Json::Arr(_))) => rs,
        _ => return Err(format!("{path}: expected {{\"values\": [[…], …]}} or a list of rows")),
    };
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let Json::Arr(r) = r else { unreachable!() };
        out.push(r.iter().map(|v| json_num(v, path)).collect::<Result<Vec<_>, _>>()?);
    }
    check_grid(out, path)
}

/// `io.read_frames_json`: equal-shaped grids from {"frames": [[[…], …], …]}.
pub fn read_frames_json(path: &str, raw: &[u8]) -> Result<Vec<Grid>, String> {
    let obj = read_json(path, raw)?;
    let frames = match (&obj, obj.get("frames")) {
        (Json::Obj(_), Some(Json::Arr(f))) if !f.is_empty() => f,
        _ => return Err(format!("{path}: expected {{\"frames\": [[[…], …], …]}}")),
    };
    if frames.len() > MAX_FRAMES {
        return Err(format!(
            "{path}: {} frames is more than the limit of {MAX_FRAMES}",
            frames.len()
        ));
    }
    let mut grids: Vec<Grid> = Vec::with_capacity(frames.len());
    for (k, rows) in frames.iter().enumerate() {
        let rows = match rows {
            Json::Arr(rs) if rs.iter().all(|r| matches!(r, Json::Arr(_))) => rs,
            _ => return Err(format!("{path}: frame {k} is not a list of rows")),
        };
        let at = format!("{path} frame {k}");
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            let Json::Arr(r) = r else { unreachable!() };
            out.push(r.iter().map(|v| json_num(v, &at)).collect::<Result<Vec<_>, _>>()?);
        }
        let g = check_grid(out, &at)?;
        if let Some(g0) = grids.first() {
            if (g.width, g.height) != (g0.width, g0.height) {
                return Err(format!(
                    "{path}: frame {k} is {}×{}, frame 0 is {}×{}",
                    g.width, g.height, g0.width, g0.height
                ));
            }
        }
        grids.push(g);
    }
    if grids.iter().map(|g| (g.width * g.height) as u64).sum::<u64>() > MAX_CELLS {
        return Err(format!("{path}: more than {MAX_CELLS} cells in all"));
    }
    Ok(grids)
}

pub fn read_points_json(path: &str, raw: &[u8]) -> Result<Points, String> {
    let obj = read_json(path, raw)?;
    let is_obj = matches!(obj, Json::Obj(_));
    let cols: [Vec<&Json>; 3] = if is_obj && obj.get("points").is_some() {
        let pts = match obj.get("points") {
            Some(Json::Arr(p)) if p.iter().all(|q| matches!(q, Json::Arr(v) if v.len() == 3)) => p,
            _ => return Err(format!("{path}: 'points' must be a list of [x, y, value]")),
        };
        let col = |k: usize| {
            pts.iter()
                .map(|q| if let Json::Arr(v) = q { &v[k] } else { unreachable!() })
                .collect()
        };
        [col(0), col(1), col(2)]
    } else if is_obj && ["x", "y", "value"].iter().all(|k| obj.get(k).is_some()) {
        let c: Vec<&Json> = ["x", "y", "value"].iter().map(|k| obj.get(k).unwrap()).collect();
        if !c.iter().all(|v| matches!(v, Json::Arr(_))) {
            return Err(format!("{path}: x, y and value must be lists"));
        }
        fn items(v: &Json) -> Vec<&Json> {
            match v {
                Json::Arr(a) => a.iter().collect(),
                _ => unreachable!(),
            }
        }
        let (a, b, d) = (items(c[0]), items(c[1]), items(c[2]));
        if a.len() != b.len() || a.len() != d.len() {
            return Err(format!("{path}: x, y and value have different lengths"));
        }
        [a, b, d]
    } else {
        return Err(format!(
            "{path}: expected {{\"points\": [[x, y, v], …]}} or {{\"x\": […], \"y\": […], \"value\": […]}}"
        ));
    };
    let mut nums: Vec<Vec<f64>> = Vec::with_capacity(3);
    for c in &cols {
        nums.push(c.iter().map(|v| json_num(v, path)).collect::<Result<Vec<_>, _>>()?);
    }
    if nums.iter().flatten().any(|v| v.is_nan()) {
        return Err(format!(
            "{path}: a scattered sample cannot have a missing coordinate or value"
        ));
    }
    let vs = nums.pop().unwrap();
    let ys = nums.pop().unwrap();
    let xs = nums.pop().unwrap();
    check_points(xs, ys, vs, path)
}

// ------------------------------------------------------------------------------------------------ circuits

/// Gates of a `circuit` file.
pub const MAX_GATES: usize = 100_000;
/// Inputs of a circuit: the check evaluates all 2^n inputs, bit-parallel.
pub const MAX_CIRCUIT_INPUTS: usize = 20;
/// The named two-input operations and their truth tables op(0,0), op(0,1), op(1,0), op(1,1) (`io.GATE_OPS`).
pub const GATE_OPS: [(&str, &str); 10] = [
    ("and", "0001"),
    ("or", "0111"),
    ("xor", "0110"),
    ("nand", "1110"),
    ("nor", "1000"),
    ("xnor", "1001"),
    ("andnot", "0010"),
    ("notand", "0100"),
    ("ornot", "1011"),
    ("notor", "1101"),
];

/// A circuit in file order (`io.Circuit`): `inputs` = n, the names x1..xn, the gates (name, table, a, b) with table
/// op(0,0), op(0,1), op(1,0), op(1,1) and a, b names of inputs or earlier gates, and the output's name.
#[derive(Debug, Clone, PartialEq)]
pub struct Circuit {
    pub inputs: usize,
    pub input_names: Vec<String>,
    pub gates: Vec<(String, [bool; 4], String, String)>,
    pub output: String,
}

/// `io._NAME`: a letter or _, then up to 63 letters, digits or _ (ASCII).
fn circuit_name(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && (b[0].is_ascii_alphabetic() || b[0] == b'_')
        && b.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
}

fn gate_table(t: &str) -> [bool; 4] {
    let b = t.as_bytes();
    [b[0] == b'1', b[1] == b'1', b[2] == b'1', b[3] == b'1']
}

/// `io.read_circuit`: `inputs n`, then `name = op a b` per gate, then `output name`; names are checked to be defined
/// before use.
pub fn read_circuit(path: &str, raw: &[u8]) -> Result<Circuit, String> {
    let text = text(raw, path)?;
    let mut n: Option<usize> = None;
    let mut gates = Vec::new();
    let mut output: Option<String> = None;
    let mut known: HashMap<String, usize> = HashMap::new(); // name → the line that defines it
    for (k, raw_line) in splitlines(&text).into_iter().enumerate() {
        let k = k + 1;
        let line = strip(raw_line);
        if line.is_empty() || line.starts_with(['#', '!']) {
            continue;
        }
        let at = format!("{path}, line {k}");
        let toks = split_ws(line);
        if output.is_some() {
            return Err(format!("{at}: nothing may follow the `output` line"));
        }
        if n.is_none() {
            if toks.len() != 2 || toks[0] != "inputs" || !digits(toks[1]) {
                return Err(format!("{at}: the first line is `inputs n`"));
            }
            let d = toks[1].trim_start_matches('0'); // int() refuses more than 4300 digits with its own error
            let v = if d.len() <= 6 {
                d.parse().unwrap_or(0)
            } else {
                MAX_CIRCUIT_INPUTS + 1
            };
            if !(1..=MAX_CIRCUIT_INPUTS).contains(&v) {
                return Err(format!("{at}: between 1 and {MAX_CIRCUIT_INPUTS} inputs"));
            }
            n = Some(v);
            for i in 1..=v {
                known.insert(format!("x{i}"), k);
            }
            continue;
        }
        if toks[0] == "output" {
            if toks.len() != 2 || !known.contains_key(toks[1]) {
                return Err(format!("{at}: `output name`, with a gate or input defined above"));
            }
            output = Some(toks[1].to_string());
            continue;
        }
        if toks.len() != 5 || toks[1] != "=" {
            return Err(format!("{at}: a gate is `name = op a b`"));
        }
        let (name, op, a, b) = (toks[0], toks[2], toks[3], toks[4]);
        if !circuit_name(name) {
            let head: String = name.chars().take(40).collect();
            return Err(format!(
                "{at}: {} is not a name (a letter, then letters, digits or _)",
                py_ascii(&head)
            ));
        }
        if let Some(line_of) = known.get(name) {
            return Err(format!("{at}: {name} is already defined (line {line_of})"));
        }
        let table = if let Some((_, t)) = GATE_OPS.iter().find(|(o, _)| *o == op) {
            gate_table(t)
        } else if op.chars().count() == 5 && op.starts_with('t') && op[1..].bytes().all(|c| c == b'0' || c == b'1') {
            gate_table(&op[1..])
        } else {
            let head: String = op.chars().take(20).collect();
            let names: Vec<&str> = GATE_OPS.iter().map(|g| g.0).collect();
            return Err(format!(
                "{at}: unknown gate {} (use {} or a table such as t0110)",
                py_ascii(&head),
                names.join(", ")
            ));
        };
        for arg in [a, b] {
            if !known.contains_key(arg) {
                let head: String = arg.chars().take(40).collect();
                return Err(format!(
                    "{at}: {} is used before it is defined (a circuit has no cycles)",
                    py_ascii(&head)
                ));
            }
        }
        known.insert(name.to_string(), k);
        gates.push((name.to_string(), table, a.to_string(), b.to_string()));
        if gates.len() > MAX_GATES {
            return Err(format!("{path}: more than {MAX_GATES} gates"));
        }
    }
    let Some(n) = n else {
        return Err(format!("{path}: no `inputs` line"));
    };
    let Some(output) = output else {
        return Err(format!("{path}: no `output` line"));
    };
    Ok(Circuit {
        inputs: n,
        input_names: (1..=n).map(|i| format!("x{i}")).collect(),
        gates,
        output,
    })
}

// ------------------------------------------------------------------------------------------------ LRAT proofs

/// Steps of a `proof` file.
pub const MAX_PROOF_STEPS: usize = 2_000_000;

/// One step of an LRAT proof (`io.Proof`): an added clause (id, literals, hints), or the ids a deletion removes.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Add(i64, Vec<i64>, Vec<i64>),
    Delete(Vec<i64>),
}

/// An LRAT proof in file order (`io.Proof`).
#[derive(Debug, Clone, PartialEq)]
pub struct Proof {
    pub steps: Vec<Step>,
}

/// `io._lrat_int`: ASCII digits after an optional minus, leading zeros skipped, at most 18 digits; None if `t` is not
/// one.
fn lrat_int(t: &str, at: &str) -> Result<Option<i64>, String> {
    let (neg, d) = match t.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, t),
    };
    if d.is_empty() || !d.bytes().all(|c| c.is_ascii_digit()) {
        return Ok(None);
    }
    let d = d.trim_start_matches('0');
    if d.len() > 18 {
        return Err(format!("{at}: a number of more than 18 digits"));
    }
    let v: i64 = if d.is_empty() {
        0
    } else {
        d.parse().expect("at most 18 ASCII digits")
    };
    Ok(Some(if neg { -v } else { v }))
}

/// `io.read_lrat`: textual LRAT, `id lit … 0 hint … 0` adds a clause, `id d id … 0` deletes clauses; `c …` is a
/// comment. Binary LRAT is refused with a hint.
pub fn read_lrat(path: &str, raw: &[u8]) -> Result<Proof, String> {
    if raw[..raw.len().min(4096)].contains(&0) || matches!(raw.first(), Some(b'a' | b'd')) {
        return Err(format!(
            "{path}: binary LRAT; write the proof as text (e.g. CaDiCaL --lrat --binary=false)"
        ));
    }
    let text = text(raw, path)?;
    let mut steps = Vec::new();
    for (k, line) in splitlines(&text).into_iter().enumerate() {
        let toks = split_ws(line);
        if toks.is_empty() || toks[0] == "c" {
            continue;
        }
        let at = format!("{path}, line {}", k + 1);
        let deletion = toks.len() >= 2 && toks[1] == "d";
        let mut nums = Vec::with_capacity(toks.len());
        for (i, t) in toks.iter().enumerate() {
            if !(deletion && i == 1) {
                nums.push(lrat_int(t, &at)?);
            }
        }
        if deletion {
            let bad = nums.iter().any(|v| v.is_none())
                || nums.len() < 2
                || nums[nums.len() - 1] != Some(0)
                || nums[..nums.len() - 1].iter().any(|v| v.is_some_and(|v| v < 1));
            if bad {
                return Err(format!("{at}: a deletion is 'id d id … 0'"));
            }
            steps.push(Step::Delete(
                nums[1..nums.len() - 1].iter().flatten().copied().collect(),
            ));
        } else {
            if nums.iter().any(|v| v.is_none()) {
                return Err(format!("{at}: an LRAT line is integers, 'id lit … 0 hint … 0'"));
            }
            let nums: Vec<i64> = nums.into_iter().flatten().collect();
            let zeros = nums.iter().filter(|&&v| v == 0).count();
            if nums.len() < 3 || nums[0] < 1 || nums[nums.len() - 1] != 0 || zeros != 2 {
                return Err(format!("{at}: an added clause is 'id lit … 0 hint … 0' (two zeros)"));
            }
            let z = nums.iter().position(|&v| v == 0).expect("two zeros");
            steps.push(Step::Add(
                nums[0],
                nums[1..z].to_vec(),
                nums[z + 1..nums.len() - 1].to_vec(),
            ));
        }
        if steps.len() > MAX_PROOF_STEPS {
            return Err(format!("{path}: more than {MAX_PROOF_STEPS} proof steps"));
        }
    }
    if steps.is_empty() {
        return Err(format!("{path}: no proof step"));
    }
    Ok(Proof { steps })
}

// ------------------------------------------------------------------------------------------------ bounds tables

/// Rows and columns of a bounds table, and the longest label.
pub const MAX_TABLE_SIDE: usize = 64;
pub const MAX_LABEL: usize = 16;

/// A table of exact values and bounds (`io.Bounds`): the corner label, the column labels, and the rows (label, cells),
/// a cell None where the table has no entry.
#[derive(Debug, Clone, PartialEq)]
pub struct Bounds {
    pub corner: String,
    pub cols: Vec<String>,
    pub rows: Vec<(String, Vec<Option<Cell>>)>,
}

type HeadRow = (usize, Option<Vec<String>>, usize);

/// `io._table_head`: the first `rows` rows of `table(text)` as (line number, tokens, number of tokens), read one line
/// at a time; the tokens are None when there are more than `cells` of them.
fn table_head(text: &str, rows: usize, cells: usize) -> Vec<HeadRow> {
    let mut out: Vec<HeadRow> = Vec::new();
    let mut sep = None;
    for (i, ln) in crate::pystr::lines(text).enumerate() {
        let ln = strip(ln.split('#').next().unwrap());
        if ln.is_empty() {
            continue;
        }
        if out.is_empty() {
            sep = [',', ';', '\t'].into_iter().find(|s| ln.contains(*s));
        }
        let (k, toks) = match sep {
            Some(s) => {
                let k = ln.matches(s).count() + 1;
                (
                    k,
                    (k <= cells).then(|| ln.split(s).map(|t| strip(t).to_string()).collect()),
                )
            }
            None => {
                let k = ln.split(is_space).filter(|t| !t.is_empty()).count();
                (
                    k,
                    (k <= cells).then(|| split_ws(ln).into_iter().map(String::from).collect()),
                )
            }
        };
        out.push((i + 1, toks, k));
        if out.len() == rows {
            break;
        }
    }
    out
}

/// `io.read_bounds`: the first row is the corner and the column labels, then one row per label, every row with as
/// many cells as there are columns.
pub fn read_bounds(path: &str, raw: &[u8]) -> Result<Bounds, String> {
    let text = text(raw, path)?;
    let rows = table_head(&text, MAX_TABLE_SIDE + 2, MAX_TABLE_SIDE + 1); // enough to see a table too large
    if rows.len() < 2 {
        return Err(format!(
            "{path}: a bounds table needs a row of column labels and at least one row"
        ));
    }
    let (n0, head, k0) = &rows[0];
    if *k0 < 2 {
        return Err(format!(
            "{path}, line {n0}: the first row is the corner label and at least one column label"
        ));
    }
    if k0 - 1 > MAX_TABLE_SIDE || rows.len() - 1 > MAX_TABLE_SIDE {
        return Err(format!("{path}: more than {MAX_TABLE_SIDE} rows or columns"));
    }
    let head = head.as_ref().expect("at most MAX_TABLE_SIDE + 1 tokens");
    let (corner, cols) = (head[0].clone(), head[1..].to_vec());
    let mut out = Vec::with_capacity(rows.len() - 1);
    for (n, toks, k) in &rows[1..] {
        let at = format!("{path}, line {n}");
        if *k != cols.len() + 1 {
            return Err(format!(
                "{at}: {} cells, the first row has {} column labels",
                k - 1,
                cols.len()
            ));
        }
        let toks = toks.as_ref().expect("as many tokens as the head");
        let mut cells = Vec::with_capacity(cols.len());
        for (j, t) in toks[1..].iter().enumerate() {
            cells.push(parse_cell(t).map_err(|e| format!("{at}, column {}: {e}", j + 1))?);
        }
        out.push((toks[0].clone(), cells));
    }
    let labels = std::iter::once(&corner).chain(&cols).chain(out.iter().map(|r| &r.0));
    for lab in labels {
        if lab.chars().count() > MAX_LABEL {
            let head: String = lab.chars().take(20).collect();
            return Err(format!(
                "{path}: label {} is longer than {MAX_LABEL} characters",
                py_ascii(&head)
            ));
        }
    }
    let rows_seen: std::collections::HashSet<&String> = out.iter().map(|r| &r.0).collect();
    let cols_seen: std::collections::HashSet<&String> = cols.iter().collect();
    if rows_seen.len() != out.len() || cols_seen.len() != cols.len() {
        return Err(format!("{path}: two rows or two columns have the same label"));
    }
    Ok(Bounds {
        corner,
        cols,
        rows: out,
    })
}

// ------------------------------------------------------------------------------------------------ enclosures
/// The most balls in an enclosures file (`io.MAX_ENCLOSURES`).
pub const MAX_ENCLOSURES: usize = 256;

/// `io.read_enclosures`: one ball per line, `label, re, im, radius` in exact decimals, a positive radius.
pub fn read_enclosures(path: &str, raw: &[u8]) -> Result<Vec<Ball>, String> {
    let text = text(raw, path)?;
    let rows = table_head(&text, MAX_ENCLOSURES + 1, 4); // enough to see a file too long
    if rows.is_empty() {
        return Err(format!("{path}: no enclosures"));
    }
    if rows.len() > MAX_ENCLOSURES {
        return Err(format!("{path}: more than {MAX_ENCLOSURES} enclosures"));
    }
    let mut out: Vec<Ball> = Vec::with_capacity(rows.len());
    for (n, toks, k) in &rows {
        let at = format!("{path}, line {n}");
        if *k != 4 {
            return Err(format!("{at}: {k} fields; write label, re, im, radius"));
        }
        let toks = toks.as_ref().expect("four tokens");
        let lab = &toks[0];
        if lab.is_empty() || lab.chars().count() > MAX_LABEL || lab.contains(':') {
            return Err(format!(
                "{at}: the label must have 1 to {MAX_LABEL} characters and no ':'"
            ));
        }
        let mut v = Vec::with_capacity(3);
        for t in &toks[1..] {
            v.push(parse_decimal(t).map_err(|e| format!("{at}: {e}"))?);
        }
        let (r, im, re) = (v.pop().unwrap(), v.pop().unwrap(), v.pop().unwrap());
        if r.signum() <= 0 {
            return Err(format!(
                "{at}: the radius must be positive (an exact value is a ball of positive radius too)"
            ));
        }
        out.push((lab.clone(), re, im, r));
    }
    let seen: std::collections::HashSet<&String> = out.iter().map(|b| &b.0).collect();
    if seen.len() != out.len() {
        return Err(format!("{path}: two enclosures have the same label"));
    }
    Ok(out)
}

/// Python's `min()` of a non-empty run of floats: the first value no later value is below (NaN as Python orders it).
fn py_min(v: &[f64]) -> f64 {
    v[1..].iter().fold(v[0], |m, &x| if x < m { x } else { m })
}

/// Python's `max()` of a non-empty run of floats.
fn py_max(v: &[f64]) -> f64 {
    v[1..].iter().fold(v[0], |m, &x| if x > m { x } else { m })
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

    #[test]
    fn npy_header_grammar() {
        let m = npy_header("{'descr': '<f8', 'fortran_order': False, 'shape': (3, 4), }    \n").unwrap();
        assert_eq!(m["shape"].ascii(), "(3, 4)");
        assert_eq!(npy_header("{'a': (5)}").unwrap()["a"].ascii(), "5");
        assert_eq!(npy_header("{'a': (5,)}").unwrap()["a"].ascii(), "(5,)");
        assert_eq!(npy_header("{'a': ()}").unwrap()["a"].ascii(), "()");
        assert_eq!(
            npy_header("{'a': [('x', '<f8')]}").unwrap()["a"].ascii(),
            "[('x', '<f8')]"
        );
        assert_eq!(npy_header("{'a': 00, 'a': -0}").unwrap()["a"].ascii(), "0");
        for bad in [
            "{[]: 1}",
            "{'a': 07}",
            "{'a': 1 'b': 2}",
            "{'a': True5}",
            "{'a': {'b': 1}}",
            "{'a': 'x\\'}",
            "{'a': 1}}",
        ] {
            assert!(npy_header(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn half_floats() {
        assert_eq!(half_to_f64(0x3c00), 1.0);
        assert_eq!(half_to_f64(0x0001), 5.960464477539063e-8);
        assert_eq!(half_to_f64(0x7bff), 65504.0);
        assert_eq!(half_to_f64(0xfc00), f64::NEG_INFINITY);
        assert!(half_to_f64(0x7e00).is_nan());
        assert_eq!(half_to_f64(0x8000).to_bits(), (-0.0f64).to_bits());
    }
}
