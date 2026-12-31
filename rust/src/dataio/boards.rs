//! Cell patterns, boards, boxes and colourings.
//! Port of `exactfig/data/readers/boards.py`.

use super::common::{digits, text};
use super::exact::MAX_DIGITS;
use crate::pystr::{py_ascii, split_ws, splitlines, strip};

/// Boards (patterns, boxes) in one file, and the longest side of a board.
pub const MAX_PATTERNS: usize = 100_000;

pub const MAX_PATTERN_SIDE: usize = 256;

/// The longest side of a box of a `boards3d` file.
pub const MAX_BOX_SIDE: usize = 64;

pub const MAX_COLORING: usize = 5000;

pub const MAX_COLORS: u8 = 64;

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
