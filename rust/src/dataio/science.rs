//! The grids that scientific programs exchange: Esri ASCII, Matrix Market and FITS. Port of
//! `exactfig/data/readers/science.py`.

use super::common::{check_grid, num, text, Grid, MAX_CELLS};
use crate::pystr::{lines, py_ascii, split_ws};
use std::collections::HashSet;

/// `science._count`: a size or an index, one to nine ASCII digits.
fn count(tok: &str, at: &str, what: &str) -> Result<usize, String> {
    if (1..=9).contains(&tok.len()) && tok.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(tok.parse().expect("at most nine digits"));
    }
    Err(format!(
        "{at}: {what} {} is not a whole number of at most 9 digits",
        py_ascii(tok)
    ))
}

fn cells(w: usize, h: usize, path: &str) -> Result<(), String> {
    if w < 1 || h < 1 {
        return Err(format!("{path}: an empty grid, {w}×{h}"));
    }
    if w as u64 * h as u64 > MAX_CELLS {
        return Err(format!("{path}: {w}×{h} cells is more than the limit of {MAX_CELLS}"));
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------ Esri ASCII grid

const ASC_KEYS: [&str; 8] = [
    "ncols",
    "nrows",
    "xllcorner",
    "xllcenter",
    "yllcorner",
    "yllcenter",
    "cellsize",
    "nodata_value",
];

pub fn read_asc(path: &str, raw: &[u8]) -> Result<Grid, String> {
    let text = text(raw, path)?;
    let mut head: Vec<(String, &str)> = Vec::new();
    let mut toks: Vec<(usize, &str)> = Vec::new();
    let mut in_head = true;
    let (mut w, mut h) = (0, 0);
    for (n, ln) in lines(&text).enumerate() {
        let n = n + 1;
        let words = split_ws(ln);
        let Some(first) = words.first() else { continue };
        let key = first.to_lowercase();
        let value =
            |head: &[(String, &str)], k: &str| head.iter().find(|(name, _)| name == k).map(|(_, v)| v.to_string());
        if in_head && ASC_KEYS.contains(&key.as_str()) {
            if words.len() != 2 {
                return Err(format!(
                    "{path}:{n}: the header line {key} needs one value, found {}",
                    words.len() - 1
                ));
            }
            if value(&head, &key).is_some() {
                return Err(format!("{path}:{n}: {key} appears twice in the header"));
            }
            head.push((key, words[1]));
            continue;
        }
        if in_head {
            in_head = false;
            if let Some(k) = ["ncols", "nrows", "cellsize"]
                .iter()
                .find(|k| value(&head, k).is_none())
            {
                return Err(format!("{path}:{n}: the header of an Esri ASCII grid has no {k}"));
            }
            w = count(&value(&head, "ncols").expect("checked"), path, "ncols")?;
            h = count(&value(&head, "nrows").expect("checked"), path, "nrows")?;
            cells(w, h, path)?;
        }
        if toks.len() + words.len() > w * h {
            return Err(format!("{path}:{n}: more than the {w}×{h} values the header states"));
        }
        toks.extend(words.into_iter().map(|t| (n, t)));
    }
    if in_head {
        return Err(format!("{path}: no data"));
    }
    if toks.len() != w * h {
        return Err(format!("{path}: {} values, the header states {w}×{h}", toks.len()));
    }
    let nodata = match head.iter().find(|(k, _)| k == "nodata_value") {
        Some((_, v)) => num(v, &format!("{path}: nodata_value"))?,
        None => f64::NAN,
    };
    let mut vals = Vec::with_capacity(toks.len());
    for (n, t) in toks {
        let v = num(t, &format!("{path}:{n}"))?;
        vals.push(if v == nodata { f64::NAN } else { v });
    }
    check_grid(vals.chunks(w).map(<[f64]>::to_vec).collect(), path)
}

// ------------------------------------------------------------------------------------------------ Matrix Market

const LAYOUTS: [&str; 2] = ["coordinate", "array"];
const FIELDS: [&str; 3] = ["real", "integer", "pattern"];
const SYMMETRIES: [&str; 3] = ["general", "symmetric", "skew-symmetric"];

/// The lines of a file as (line number, words).
type Body<'a> = [(usize, Vec<&'a str>)];
/// An entry: line, row and column from 1, value.
type Entry = (usize, usize, usize, f64);

pub fn read_mtx(path: &str, raw: &[u8]) -> Result<Grid, String> {
    let text = text(raw, path)?;
    let mut rows = lines(&text).enumerate().map(|(i, ln)| (i + 1, split_ws(ln)));
    let first: Vec<String> = rows
        .next()
        .map_or(vec![], |(_, t)| t.iter().map(|w| w.to_lowercase()).collect());
    if first.len() != 5 || first[0] != "%%matrixmarket" || first[1] != "matrix" {
        return Err(format!(
            "{path}: a Matrix Market file starts with '%%MatrixMarket matrix LAYOUT FIELD SYMMETRY'"
        ));
    }
    let known: [(&str, &[&str]); 3] = [("layout", &LAYOUTS), ("field", &FIELDS), ("symmetry", &SYMMETRIES)];
    for ((what, known), got) in known.iter().zip(&first[2..]) {
        if !known.contains(&got.as_str()) {
            return Err(format!(
                "{path}: the {what} {} is not read (use one of {})",
                py_ascii(got),
                known.join(", ")
            ));
        }
    }
    let (layout, field, symmetry) = (first[2].as_str(), first[3].as_str(), first[4].as_str());
    if layout == "array" && field == "pattern" {
        return Err(format!("{path}: an array has values, its field cannot be 'pattern'"));
    }
    if field == "pattern" && symmetry == "skew-symmetric" {
        return Err(format!("{path}: a pattern cannot be skew-symmetric"));
    }
    let body: Vec<(usize, Vec<&str>)> = rows
        .filter(|(_, t)| t.first().is_some_and(|w| !w.starts_with('%')))
        .collect();
    let Some((n, size)) = body.first() else {
        return Err(format!("{path}: no size line"));
    };
    let want = if layout == "coordinate" { 3 } else { 2 };
    if size.len() != want {
        return Err(format!(
            "{path}:{n}: the size line of {layout} data has {want} numbers, found {}",
            size.len()
        ));
    }
    let at = format!("{path}:{n}");
    let (h, w) = (count(size[0], &at, "size")?, count(size[1], &at, "size")?);
    cells(w, h, path)?;
    if symmetry != "general" && w != h {
        return Err(format!("{path}: a {symmetry} matrix is square, this one is {h}×{w}"));
    }
    let entries = if layout == "coordinate" {
        coordinates(&body, field, w, h, path)?
    } else {
        array(&body, symmetry, w, h, path)?
    };
    let mut grid = vec![vec![0.0; w]; h];
    for (n, i, j, v) in entries {
        if symmetry != "general" && (i < j || (i == j && symmetry == "skew-symmetric")) {
            let part = if symmetry == "symmetric" {
                "on or below"
            } else {
                "below"
            };
            return Err(format!(
                "{path}:{n}: entry ({i}, {j}): a {symmetry} file lists only the entries {part} the diagonal"
            ));
        }
        grid[i - 1][j - 1] = v;
        if symmetry != "general" && i != j {
            grid[j - 1][i - 1] = if symmetry == "symmetric" { v } else { 0.0 - v };
        }
    }
    check_grid(grid, path)
}

fn coordinates(body: &Body, field: &str, w: usize, h: usize, path: &str) -> Result<Vec<Entry>, String> {
    let (n, size) = &body[0];
    let stated = count(size[2], &format!("{path}:{n}"), "size")?;
    if body.len() - 1 != stated {
        return Err(format!(
            "{path}: {} entries, the size line states {stated}",
            body.len() - 1
        ));
    }
    let want = if field == "pattern" { 2 } else { 3 };
    let (mut seen, mut out) = (HashSet::new(), Vec::with_capacity(stated));
    for (n, toks) in &body[1..] {
        let at = format!("{path}:{n}");
        if toks.len() != want {
            return Err(format!(
                "{at}: an entry of a {field} matrix has {want} numbers, found {}",
                toks.len()
            ));
        }
        let (i, j) = (count(toks[0], &at, "row")?, count(toks[1], &at, "column")?);
        if !(1..=h).contains(&i) || !(1..=w).contains(&j) {
            return Err(format!("{at}: entry ({i}, {j}) is outside the {h}×{w} matrix"));
        }
        if !seen.insert((i, j)) {
            return Err(format!("{at}: entry ({i}, {j}) is listed twice"));
        }
        out.push((*n, i, j, if field == "pattern" { 1.0 } else { num(toks[2], &at)? }));
    }
    Ok(out)
}

fn array(body: &Body, symmetry: &str, w: usize, h: usize, path: &str) -> Result<Vec<Entry>, String> {
    let low = |j: usize| match symmetry {
        "general" => 1,
        "symmetric" => j,
        _ => j + 1,
    };
    let stated: usize = (1..=w).map(|j| h + 1 - low(j)).sum();
    if body.len() - 1 != stated {
        return Err(format!(
            "{path}: {} values, a {symmetry} {h}×{w} array has {stated}",
            body.len() - 1
        ));
    }
    let mut out = Vec::with_capacity(stated);
    let mut rest = body[1..].iter();
    for j in 1..=w {
        for i in low(j)..=h {
            let (n, toks) = rest.next().expect("counted");
            if toks.len() != 1 {
                return Err(format!(
                    "{path}:{n}: an array has one value per line, found {}",
                    toks.len()
                ));
            }
            out.push((*n, i, j, num(toks[0], &format!("{path}:{n}"))?));
        }
    }
    Ok(out)
}

// ------------------------------------------------------------------------------------------------ FITS

const FITS_BLOCK: usize = 2880;
const BITPIX: [&str; 6] = ["8", "16", "32", "64", "-32", "-64"];

type Cards = Vec<(String, String)>;

fn card<'a>(cards: &'a Cards, key: &str) -> Option<&'a str> {
    cards.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

/// `science._fits_header`: the cards `KEYWORD = value` of the header at `pos`, and where its data start.
fn fits_header(raw: &[u8], mut pos: usize, path: &str) -> Result<(Cards, usize), String> {
    let mut cards: Cards = Vec::new();
    loop {
        let Some(block) = raw.get(pos..pos + FITS_BLOCK) else {
            return Err(format!(
                "{path}: the FITS header at byte {pos} is cut short (no END card)"
            ));
        };
        pos += FITS_BLOCK;
        for c in block.chunks(80) {
            if c.iter().any(|b| !(32..=126).contains(b)) {
                return Err(format!(
                    "{path}: a FITS header card holds a byte that is not printable ASCII"
                ));
            }
            let text = std::str::from_utf8(c).expect("ASCII");
            let key = text[..8].trim_end_matches(' ');
            if key == "END" {
                return Ok((cards, pos));
            }
            if &text[8..10] != "= " || card(&cards, key).is_some() {
                continue;
            }
            let value = text[10..].trim_matches(' ');
            let value = match value.strip_prefix('\'') {
                Some(v) => v.split('\'').next().expect("a part").trim_end_matches(' '),
                None => value.split('/').next().expect("a part").trim_matches(' '),
            };
            cards.push((key.to_string(), value.to_string()));
        }
    }
}

fn fits_int(cards: &Cards, key: &str, default: Option<i64>, path: &str) -> Result<i64, String> {
    let text = match (card(cards, key), default) {
        (None, Some(d)) => return Ok(d),
        (t, _) => t.unwrap_or(""),
    };
    let digits = text.strip_prefix('-').unwrap_or(text);
    if !(1..=18).contains(&digits.len()) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!(
            "{path}: the FITS keyword {key} is {}, not a whole number",
            py_ascii(text)
        ));
    }
    Ok(text.parse().expect("at most 18 digits"))
}

pub fn read_fits(path: &str, raw: &[u8]) -> Result<Grid, String> {
    if !raw.starts_with(b"SIMPLE  =") {
        return Err(format!("{path}: not a FITS file (it starts with 'SIMPLE  =')"));
    }
    let (mut pos, mut unit) = (0usize, 0);
    while pos < raw.len() {
        let (cards, data) = fits_header(raw, pos, path)?;
        let naxis = fits_int(&cards, "NAXIS", None, path)?;
        if !(0..=999).contains(&naxis) {
            return Err(format!("{path}: NAXIS = {naxis} is not in 0..999"));
        }
        let mut axes = Vec::new();
        for i in 1..=naxis {
            axes.push(fits_int(&cards, &format!("NAXIS{i}"), None, path)?);
        }
        if axes.iter().any(|a| *a < 0) {
            return Err(format!("{path}: a negative axis in FITS unit {unit}"));
        }
        let bitpix = card(&cards, "BITPIX").unwrap_or("");
        if !BITPIX.contains(&bitpix) {
            return Err(format!(
                "{path}: BITPIX {} is not one of {}",
                py_ascii(bitpix),
                BITPIX.join(", ")
            ));
        }
        let start = if axes.is_empty() { 0 } else { 1i128 };
        let n = axes.iter().fold(start, |n, a| (n * *a as i128).min(1 << 62));
        if (unit == 0 || card(&cards, "XTENSION") == Some("IMAGE")) && n > 0 {
            while axes.len() > 2 && axes.last() == Some(&1) {
                axes.pop();
            }
            if axes.len() != 2 {
                let shape: Vec<String> = axes.iter().map(i64::to_string).collect();
                return Err(format!(
                    "{path}: the image of FITS unit {unit} has {} axes ({}): a grid has two; save the plane to draw as \
                     an image of its own",
                    axes.len(),
                    shape.join("×")
                ));
            }
            return fits_image(raw, data, &cards, bitpix, axes[0], axes[1], path);
        }
        let extra = fits_int(&cards, "PCOUNT", Some(0), path)? as i128;
        let groups = fits_int(&cards, "GCOUNT", Some(1), path)? as i128;
        let size = width_of(bitpix) as i128 * groups * (extra + n);
        if size < 0 || data as i128 + size > raw.len() as i128 {
            return Err(format!("{path}: the data of FITS unit {unit} are cut short"));
        }
        pos = data + (size as usize).div_ceil(FITS_BLOCK) * FITS_BLOCK;
        unit += 1;
    }
    Err(format!(
        "{path}: no 2-D image in the FITS file (tables and compressed images are not read)"
    ))
}

/// Bytes of one stored value.
fn width_of(bitpix: &str) -> usize {
    bitpix.trim_start_matches('-').parse::<usize>().expect("one of BITPIX") / 8
}

fn fits_image(raw: &[u8], pos: usize, cards: &Cards, bitpix: &str, w: i64, h: i64, path: &str) -> Result<Grid, String> {
    let total = w as i128 * h as i128;
    if total > MAX_CELLS as i128 {
        return Err(format!("{path}: {w}×{h} cells is more than the limit of {MAX_CELLS}"));
    }
    let (w, h, size) = (w as usize, h as usize, width_of(bitpix));
    if pos + w * h * size > raw.len() {
        return Err(format!(
            "{path}: {} bytes of data, a {w}×{h} image of BITPIX {bitpix} has {}",
            raw.len() - pos,
            w * h * size
        ));
    }
    let scale = fits_float(cards, "BSCALE", 1.0, path)?;
    let zero = fits_float(cards, "BZERO", 0.0, path)?;
    let blank = if card(cards, "BLANK").is_some() && !bitpix.starts_with('-') {
        Some(fits_int(cards, "BLANK", None, path)?)
    } else {
        None
    };
    let mut rows = Vec::with_capacity(h);
    for y in (0..h).rev() {
        let start = pos + y * w * size;
        let mut row = Vec::with_capacity(w);
        for v in raw[start..start + w * size].chunks(size) {
            let int = |i: i64| if Some(i) == blank { f64::NAN } else { i as f64 };
            let x = match bitpix {
                "8" => int(v[0] as i64),
                "16" => int(i16::from_be_bytes(v.try_into().expect("2 bytes")) as i64),
                "32" => int(i32::from_be_bytes(v.try_into().expect("4 bytes")) as i64),
                "64" => int(i64::from_be_bytes(v.try_into().expect("8 bytes"))),
                "-32" => f32::from_be_bytes(v.try_into().expect("4 bytes")) as f64,
                _ => f64::from_be_bytes(v.try_into().expect("8 bytes")),
            };
            let x = zero + scale * x;
            if x.is_infinite() {
                return Err(format!("{path}: infinite value"));
            }
            row.push(x);
        }
        rows.push(row);
    }
    check_grid(rows, path)
}

fn fits_float(cards: &Cards, key: &str, default: f64, path: &str) -> Result<f64, String> {
    let Some(t) = card(cards, key) else {
        return Ok(default);
    };
    let v = num(&t.replace('D', "E").replace('d', "e"), &format!("{path}: {key}"))?;
    if v.is_nan() {
        return Err(format!("{path}: {key} has no value"));
    }
    Ok(v)
}
