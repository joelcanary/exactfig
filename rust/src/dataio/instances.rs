//! Instance masks of one image, run-length encoded or as cells.
//! Port of `exactfig/data/readers/instances.py`.

use crate::bigint::BigInt;
use crate::json::Json;
use crate::pystr::py_ascii;

use super::common::read_json;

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
