//! The pixels of an image as other programs read them: CSV, NumPy, PPM, text and TikZ. Port of `exactfig/pixel/export.py`.

use std::collections::{BTreeSet, HashMap};

pub const FORMATS: [&str; 5] = ["csv", "npy", "ppm", "txt", "tex"];
const LETTERS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const MAX_RUNS: usize = 100_000;

/// The palette index of each pixel, None where it is transparent.
type Rows = Vec<Vec<Option<usize>>>;

fn rgb(c: &str) -> [u8; 3] {
    crate::palette::from_hex(c).expect("a colour of the palette")
}

/// `export.indices`.
fn indices(w: usize, rgba: &[u8], palette: &[String]) -> Rows {
    let mut known: HashMap<[u8; 3], usize> = HashMap::new();
    for (i, c) in palette.iter().enumerate() {
        known.entry(rgb(c)).or_insert(i);
    }
    rgba.chunks(w * 4)
        .map(|row| {
            row.chunks(4)
                .map(|p| (p[3] != 0).then(|| known[&[p[0], p[1], p[2]]]))
                .collect()
        })
        .collect()
}

fn used(rows: &Rows) -> BTreeSet<usize> {
    rows.iter().flatten().flatten().copied().collect()
}

fn joined(lines: Vec<String>) -> Vec<u8> {
    (lines.join("\n") + "\n").into_bytes()
}

fn csv(rows: &Rows, palette: &[String]) -> Vec<u8> {
    let mut out = vec!["# palette index of each pixel, one row per line; empty = transparent".to_string()];
    out.extend(used(rows).into_iter().map(|i| format!("# {i} = {}", &palette[i][1..])));
    out.extend(rows.iter().map(|r| {
        let cells: Vec<String> = r.iter().map(|c| c.map_or(String::new(), |c| c.to_string())).collect();
        cells.join(",")
    }));
    joined(out)
}

fn npy(rows: &Rows) -> Vec<u8> {
    let mut header = format!(
        "{{'descr': '<i2', 'fortran_order': False, 'shape': ({}, {}), }}",
        rows.len(),
        rows[0].len()
    );
    while (10 + header.len() + 1) % 64 != 0 {
        header.push(' ');
    }
    header.push('\n');
    let mut out = b"\x93NUMPY\x01\x00".to_vec();
    out.extend((header.len() as u16).to_le_bytes());
    out.extend(header.as_bytes());
    for c in rows.iter().flatten() {
        out.extend(c.map_or(-1, |c| c as i16).to_le_bytes());
    }
    out
}

fn ppm(rows: &Rows, palette: &[String]) -> Result<Vec<u8>, String> {
    let mut out = format!("P6\n{} {}\n255\n", rows[0].len(), rows.len()).into_bytes();
    for c in rows.iter().flatten() {
        let Some(c) = c else {
            return Err(
                "a PPM file has no transparency and this image has transparent pixels: give the recipe a background, or \
                 export csv, npy, txt or tex"
                    .into(),
            );
        };
        out.extend(rgb(&palette[*c]));
    }
    Ok(out)
}

fn txt(rows: &Rows, palette: &[String]) -> Result<Vec<u8>, String> {
    let used = used(rows);
    if let Some(last) = used.last().filter(|c| **c >= LETTERS.len()) {
        return Err(format!(
            "a text picture has {} characters for colours and this image uses colour {last} of its palette: export csv or \
             npy",
            LETTERS.len()
        ));
    }
    let letter = |c: usize| LETTERS[c] as char;
    let mut out: Vec<String> = rows
        .iter()
        .map(|r| r.iter().map(|c| c.map_or('.', letter)).collect())
        .collect();
    out.push(String::new());
    out.extend(used.into_iter().map(|i| format!("{} = {}", letter(i), palette[i])));
    Ok(joined(out))
}

fn tex(rows: &Rows, palette: &[String]) -> Result<Vec<u8>, String> {
    let mut runs = Vec::new();
    for (y, r) in rows.iter().enumerate() {
        let mut x0 = 0;
        for x in 1..=r.len() {
            if x == r.len() || r[x] != r[x0] {
                if let Some(c) = r[x0] {
                    runs.push((c, x0, y, x));
                }
                x0 = x;
            }
        }
    }
    if runs.len() > MAX_RUNS {
        return Err(format!(
            "{} runs of equal pixels is more than {MAX_RUNS} for a TikZ picture: include the PNG in the document instead",
            runs.len()
        ));
    }
    let mut out = vec![
        "% needs \\usepackage{tikz}; one unit is one pixel".to_string(),
        "\\begin{tikzpicture}[x=1bp,y=-1bp]".to_string(),
    ];
    out.extend(
        used(rows)
            .into_iter()
            .map(|i| format!("\\definecolor{{xf{i}}}{{HTML}}{{{}}}", palette[i][1..].to_uppercase())),
    );
    out.extend(
        runs.into_iter()
            .map(|(c, a, y, b)| format!("\\fill[xf{c}] ({a},{y}) rectangle ({b},{});", y + 1)),
    );
    out.push("\\end{tikzpicture}".to_string());
    Ok(joined(out))
}

/// `export.encode`: the file of the image in one of FORMATS, or why the format cannot hold it exactly.
pub fn encode(fmt: &str, w: usize, rgba: &[u8], palette: &[String]) -> Result<Vec<u8>, String> {
    let rows = indices(w, rgba, palette);
    match fmt {
        "csv" => Ok(csv(&rows, palette)),
        "npy" => Ok(npy(&rows)),
        "ppm" => ppm(&rows, palette),
        "txt" => txt(&rows, palette),
        _ => tex(&rows, palette),
    }
}
