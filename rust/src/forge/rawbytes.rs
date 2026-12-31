//! data.bytes: the bytes of a file as a picture, with exact statistics (`forge/rawbytes.py`): value, class or repeated
//! blocks, in rows or along a Hilbert curve, after the recipe's claims about them have been checked.

use super::{new_canvas, ramp, rect};
use crate::canvas::Canvas;
use crate::dataio::values::{check_claims, Fact};
use crate::dataio::Data;
use crate::fmath as fm;
use crate::palette::Palette;
use crate::registry::Params;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

const CLASSES: usize = 5;

/// `rawbytes.statistics`, in Python's order: size, distinct, blocks, repeats, entropy, chi2.
pub fn statistics(data: &[u8], block: usize) -> Vec<(String, Fact)> {
    let n = data.len();
    let mut counts = [0i64; 256];
    for &b in data {
        counts[b as usize] += 1;
    }
    let mut entropy = 0.0;
    for c in counts.into_iter().filter(|c| *c > 0) {
        let p = c as f64 / n as f64;
        entropy -= p * fm::log2(p).expect("a positive share");
    }
    let whole = n / block;
    let different = data.chunks_exact(block).collect::<HashSet<_>>().len();
    let squares: i64 = counts.iter().map(|c| c * c).sum();
    let facts = [
        ("size", Fact::Int(n as i64)),
        ("distinct", Fact::Int(counts.iter().filter(|c| **c > 0).count() as i64)),
        ("blocks", Fact::Int(whole as i64)),
        ("repeats", Fact::Int((whole - different) as i64)),
        ("entropy", Fact::Float(entropy)),
        ("chi2", Fact::Float((256 * squares - (n * n) as i64) as f64 / n as f64)),
    ];
    facts.map(|(k, v)| (k.to_string(), v)).to_vec()
}

/// `rawbytes.hilbert`: the cell at distance d along the Hilbert curve of a side × side square.
fn hilbert(side: usize, mut d: usize) -> (usize, usize) {
    let (mut x, mut y, mut s) = (0, 0, 1);
    while s < side {
        let rx = (d / 2) & 1;
        let ry = (d ^ rx) & 1;
        if ry == 0 {
            if rx == 1 {
                (x, y) = (s - 1 - x, s - 1 - y);
            }
            (x, y) = (y, x);
        }
        (x, y) = (x + s * rx, y + s * ry);
        d /= 4;
        s *= 2;
    }
    (x, y)
}

fn byte_class(b: u8) -> usize {
    match b {
        0 => 0,
        255 => 4,
        128.. => 3,
        32..=126 => 2,
        _ => 1,
    }
}

/// `rawbytes.selected`: the part of the file that is drawn.
pub fn selected<'a>(raw: &'a [u8], p: &Params) -> Result<&'a [u8], String> {
    let (offset, length) = (p.int("offset") as usize, p.int("length") as usize);
    if offset >= raw.len() {
        return Err(format!("offset {offset} is beyond the {} bytes of the file", raw.len()));
    }
    let rest = &raw[offset..];
    Ok(if length > 0 {
        &rest[..length.min(rest.len())]
    } else {
        rest
    })
}

/// `rawbytes.layout`: (columns, rows, cell size) of n bytes on a w × h canvas.
fn layout(n: usize, w: usize, h: usize, p: &Params) -> Result<(usize, usize, usize), String> {
    let (cols, rows) = if p.str("order") == "hilbert" {
        let mut side = 1;
        while side * side < n {
            side *= 2;
        }
        (side, side)
    } else {
        let cols = match p.int("columns") as usize {
            0 => ((n - 1) as f64).sqrt() as usize + 1,
            c => c,
        };
        (cols, n.div_ceil(cols))
    };
    let cell = match p.int("cell") as usize {
        0 => (w / cols).min(h / rows).max(1),
        c => c,
    };
    if cols * cell > w || rows * cell > h {
        return Err(format!(
            "{n} bytes need {} × {} pixels; give a larger size, or draw a part with offset and length",
            cols * cell,
            rows * cell
        ));
    }
    Ok((cols, rows, cell))
}

pub fn rawbytes(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Raw(raw) = data else {
        return Err("data.bytes needs bytes".into());
    };
    let data = selected(raw, p)?;
    let block = p.int("block") as usize;
    check_claims(p.str("claims"), &statistics(data, block))?;
    let (cols, rows, cell) = layout(data.len(), w, h, p)?;
    let r = ramp(pal, p.str("ramp"))?;
    let colour: Vec<usize> = match p.str("color_by") {
        "value" => data.iter().map(|&b| r[b as usize * r.len() / 256]).collect(),
        "class" => data
            .iter()
            .map(|&b| r[byte_class(b) * (r.len() - 1) / (CLASSES - 1)])
            .collect(),
        _ => {
            let plain = ramp(pal, p.str("plain_ramp"))?;
            // the blocks in the order in which each first occurs, then the place of each repeated one among them
            let (mut times, mut seen): (HashMap<&[u8], usize>, Vec<&[u8]>) = (HashMap::new(), vec![]);
            for piece in data.chunks_exact(block) {
                let t = times.entry(piece).or_insert(0);
                *t += 1;
                if *t == 1 {
                    seen.push(piece);
                }
            }
            let order: HashMap<&[u8], usize> = seen
                .into_iter()
                .filter(|q| times[q] > 1)
                .enumerate()
                .map(|(k, q)| (q, k))
                .collect();
            data.chunks(block)
                .flat_map(|piece| {
                    let c = match order.get(piece) {
                        Some(k) => r[k % r.len()],
                        None => plain[plain.len() / 2],
                    };
                    std::iter::repeat_n(c, piece.len())
                })
                .collect()
        }
    };
    let mut cv = new_canvas(w, h, pal)?;
    if !p.str("background").is_empty() {
        let bg = ramp(pal, p.str("background"))?[0] as i64;
        rect(&mut cv, 0, 0, w as i64 - 1, h as i64 - 1, bg)?;
    }
    let (ox, oy) = ((w - cols * cell) / 2, (h - rows * cell) / 2);
    for (i, c) in colour.into_iter().enumerate() {
        let (x, y) = if p.str("order") == "hilbert" {
            hilbert(cols, i)
        } else {
            (i % cols, i / cols)
        };
        let (x, y) = ((ox + x * cell) as i64, (oy + y * cell) as i64);
        rect(&mut cv, x, y, x + cell as i64 - 1, y + cell as i64 - 1, c as i64)?;
    }
    Ok(cv)
}
