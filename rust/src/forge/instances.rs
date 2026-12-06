//! data.instances: instance masks (segmentation), checked before they are drawn (`forge/instances.py`, whose module
//! text gives the reasons): no empty mask, no two instances of one image sharing a pixel (unless `partition` is off),
//! stated TP, FP, FN and PQ equal to the exact ones (IoU > 1/2 matching, one-to-one between partitions), and a caption
//! (`expect`) equal to the data's `meta`. Then one set of instances is drawn, each in its own hue, or truth and
//! prediction compared on one panel.

use super::{new_canvas, ramp};
use crate::bigint::BigInt;
use crate::canvas::Canvas;
use crate::dataio::{Data, Instances};
use crate::json::Json;
use crate::palette::Palette;
use crate::pystr::{py_ascii, strip};
use crate::rational::Rational;
use crate::registry::Params;
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

const NONE: u32 = u32::MAX;

/// `instances.overlap`: (i, j, shared pixels) for the first pair (i, j) of masks that share a pixel, where a pixel
/// counts for the mask that had it first; None if no two masks share one.
pub fn overlap(masks: &[Vec<usize>], pixels: usize) -> Option<(usize, usize, usize)> {
    let mut owner = vec![NONE; pixels];
    let mut shared: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (k, m) in masks.iter().enumerate() {
        for &px in m {
            if owner[px] == NONE {
                owner[px] = k as u32;
            } else {
                *shared.entry((owner[px] as usize, k)).or_insert(0) += 1;
            }
        }
    }
    shared.into_iter().next().map(|((i, j), n)| (i, j, n))
}

/// `instances.match`: the pairs (truth index, prediction index, intersection, union) with IoU > 1/2 (2·inter > union),
/// sorted. Between two partitions every index appears at most once.
pub fn match_pairs(truth: &[Vec<usize>], pred: &[Vec<usize>], pixels: usize) -> Vec<(usize, usize, usize, usize)> {
    let mut owner = vec![NONE; pixels];
    for (i, m) in truth.iter().enumerate() {
        for &px in m {
            owner[px] = i as u32;
        }
    }
    let mut pairs = Vec::new();
    for (j, m) in pred.iter().enumerate() {
        let mut inter: HashMap<usize, usize> = HashMap::new();
        for &px in m {
            if owner[px] != NONE {
                *inter.entry(owner[px] as usize).or_insert(0) += 1;
            }
        }
        for (i, n) in inter {
            let union = truth[i].len() + m.len() - n;
            if 2 * n > union {
                pairs.push((i, j, n, union));
            }
        }
    }
    pairs.sort();
    pairs
}

/// `instances.panoptic_quality`, the parts the generator uses: TP, FP, FN and PQ = Σ IoU / (TP + FP/2 + FN/2), exact
/// (None when there is no annotation and no prediction).
pub struct Quality {
    pub tp: usize,
    pub fp: usize,
    pub fn_: usize,
    pub pq: Option<Rational>,
}

fn big(n: usize) -> BigInt {
    BigInt::from_i64(n as i64)
}

pub fn panoptic_quality(pairs: &[(usize, usize, usize, usize)], n_truth: usize, n_pred: usize) -> Quality {
    let tp = pairs.len();
    let (fp, fn_) = (n_pred - tp, n_truth - tp);
    let mut iou = Rational::from_i64(0);
    for &(_, _, n, u) in pairs {
        iou = iou.add(&Rational::new(big(n), big(u))).normalized();
    }
    let den = Rational::from_i64(tp as i64)
        .add(&Rational::new(big(fp + fn_), big(2)))
        .normalized();
    let pq = (den.signum() != 0).then(|| iou.div(&den).normalized());
    Quality { tp, fp, fn_, pq }
}

fn digits(t: &str) -> bool {
    !t.is_empty() && t.bytes().all(|c| c.is_ascii_digit())
}

fn ten_to(k: usize) -> BigInt {
    BigInt::from_decimal(false, &format!("1{}", "0".repeat(k)))
}

/// `instances._stated`: a stated value and the half-width it allows ('0.4326' → (0.4326, 0.00005), '3/7' → (3/7, 0));
/// ASCII digits only.
pub fn stated(text: &str) -> Result<(Rational, Rational), String> {
    let t = strip(text);
    if let Some((a, b)) = t.split_once('/') {
        if digits(a) && digits(b) && b.bytes().any(|c| c != b'0') {
            let r = Rational::new(BigInt::from_decimal(false, a), BigInt::from_decimal(false, b));
            return Ok((r, Rational::from_i64(0)));
        }
    } else {
        let (int, frac) = t.split_once('.').unwrap_or((t, ""));
        let ok = if t.contains('.') {
            (int.is_empty() || digits(int)) && (frac.is_empty() || digits(frac)) && !(int.is_empty() && frac.is_empty())
        } else {
            digits(int)
        };
        if ok {
            let all = format!("0{int}{frac}");
            let scale = ten_to(frac.len());
            let half = scale.mul(&big(2));
            return Ok((
                Rational::new(BigInt::from_decimal(false, &all), scale),
                Rational::new(big(1), half),
            ));
        }
    }
    Err(format!(
        "pq {}: give a decimal such as 0.4326 or a fraction such as 3/7",
        py_ascii(text)
    ))
}

/// `instances._expectations`: the key=value pairs of `expect`, stripped, empty parts skipped.
pub fn expectations(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for part in text.split(';') {
        let part = strip(part);
        if part.is_empty() {
            continue;
        }
        match part.split_once('=') {
            Some((key, value)) if !strip(key).is_empty() => {
                out.push((strip(key).to_string(), strip(value).to_string()))
            }
            _ => {
                return Err(format!(
                    "expect {}: write key=value pairs separated by ';'",
                    py_ascii(text)
                ))
            }
        }
    }
    Ok(out)
}

/// Python's `str()` of a meta value (a string, an integer or a float).
fn py_str(v: &Json) -> String {
    match v {
        Json::Str(s) => s.clone(),
        other => other.py_repr(),
    }
}

/// `instances.check`: the first mask, pair or number that breaks the recipe's statement, else the matched pairs.
pub fn check(data: &Instances, p: &Params) -> Result<Vec<(usize, usize, usize, usize)>, String> {
    let pixels = data.width * data.height;
    let mut sets: Vec<(&str, &Vec<Vec<usize>>)> = vec![("truth", &data.truth)];
    if let Some(pred) = &data.prediction {
        sets.push(("prediction", pred));
    }
    for (role, masks) in sets {
        if let Some(k) = masks.iter().position(|m| m.is_empty()) {
            return Err(format!(
                "{role} {} is an empty mask: an empty mask is not an instance",
                k + 1
            ));
        }
        if p.bool("partition") {
            if let Some((i, j, n)) = overlap(masks, pixels) {
                return Err(format!(
                    "{role} {} and {} share {n} pixel(s): instances of one image must not overlap (set partition: \
                     false only to draw raw detections)",
                    i + 1,
                    j + 1
                ));
            }
        }
    }
    for (key, value) in expectations(p.str("expect"))? {
        let stated = format!("{key}={value}");
        match data.meta.iter().find(|(k, _)| *k == key) {
            None => {
                return Err(format!(
                    "expect {}: the data has no {} in its meta",
                    py_ascii(&stated),
                    py_ascii(&key)
                ))
            }
            Some((_, v)) => {
                let said = py_str(v);
                if said != value {
                    return Err(format!(
                        "expect {}: the data says {}",
                        py_ascii(&stated),
                        py_ascii(&format!("{key}={said}"))
                    ));
                }
            }
        }
    }
    if p.str("mode") != "compare" {
        return Ok(Vec::new());
    }
    let Some(pred) = &data.prediction else {
        return Err("mode compare needs a \"prediction\" list in the data".into());
    };
    if !p.bool("partition") {
        return Err("mode compare needs partition: true (IoU > 1/2 is one-to-one only between partitions)".into());
    }
    let pairs = match_pairs(&data.truth, pred, pixels);
    let s = panoptic_quality(&pairs, data.truth.len(), pred.len());
    for (key, have) in [("tp", s.tp), ("fp", s.fp), ("fn", s.fn_)] {
        let said = p.int(key);
        if said >= 0 && said != have as i64 {
            return Err(format!("{key} = {have} in the data, the recipe states {said}"));
        }
    }
    let text = p.str("pq");
    if !text.is_empty() {
        let Some(pq) = &s.pq else {
            return Err("PQ is undefined: no annotation and no prediction".into());
        };
        let (value, slack) = stated(text)?;
        let off = if pq >= &value { pq.sub(&value) } else { value.sub(pq) };
        if off > slack {
            let (n, d) = pq.reduced();
            let x = n.true_div(&d).unwrap_or(f64::INFINITY);
            return Err(format!(
                "PQ = {pq} = {x:.6} exactly, the recipe states {}",
                py_ascii(text)
            ));
        }
    }
    Ok(pairs)
}

/// Generator data.instances: check, then draw one set of instances or truth and prediction compared, resampled to
/// w×h by nearest pixel.
pub fn instances(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let Data::Instances(d) = data else {
        return Err("data.instances needs instances".into());
    };
    let pairs = check(d, p)?;
    let (ww, hh) = (d.width, d.height);
    let bg = match p.str("background") {
        "" => None,
        name => Some(ramp(pal, name)?[0] as u8),
    };
    let mut cv = new_canvas(w, h, pal)?;
    let mut colour: Vec<Option<u8>> = vec![None; ww * hh];
    if p.str("mode") == "instances" {
        let masks = match &d.prediction {
            Some(pred) if p.str("show") != "truth" => pred,
            _ => &d.truth,
        };
        let cyc = ramp(pal, p.str("ramp"))?;
        for (k, m) in masks.iter().enumerate() {
            let c = cyc[(k * 5) % cyc.len()] as u8; // 5 is coprime with 12: neighbours get distant hues
            for &px in m {
                colour[px] = Some(c);
            }
        }
    } else {
        let missing: Vec<String> = ["seq", "grey", "div"]
            .iter()
            .filter(|r| pal.ramp(r).is_err())
            .map(|r| format!("'{r}'"))
            .collect();
        if !missing.is_empty() {
            return Err(format!(
                "mode compare needs a palette with seq, grey and div ramps (such as sci); missing [{}]",
                missing.join(", ")
            ));
        }
        let at = |name: &str, t: f64| -> Result<u8, String> {
            let r = ramp(pal, name)?;
            Ok(r[(t * (r.len() - 1) as f64 + 0.5) as usize] as u8)
        };
        let (both, one) = (at("seq", 0.85)?, at("grey", 0.5)?);
        let (fp_c, fn_c) = (at("div", 0.8)?, at("div", 0.2)?);
        let pred = d.prediction.as_ref().expect("checked: compare has a prediction");
        let mut matched_t = vec![None; d.truth.len()];
        let mut matched_p = vec![false; pred.len()];
        for &(i, j, _, _) in &pairs {
            matched_t[i] = Some(j);
            matched_p[j] = true;
        }
        let mut pred_owner = vec![NONE; ww * hh];
        for (j, m) in pred.iter().enumerate() {
            for &px in m {
                colour[px] = Some(if matched_p[j] { one } else { fp_c });
                pred_owner[px] = j as u32;
            }
        }
        for (i, m) in d.truth.iter().enumerate() {
            match matched_t[i] {
                Some(j) => {
                    for &px in m {
                        colour[px] = Some(if pred_owner[px] == j as u32 { both } else { one });
                    }
                }
                None => {
                    for &px in m {
                        // where a false positive covers it, the false positive shows
                        colour[px].get_or_insert(fn_c);
                    }
                }
            }
        }
    }
    for y in 0..h {
        let row = (y * hh / h) * ww;
        for x in 0..w {
            cv.px[y * w + x] = colour[row + x * ww / w].or(bg);
        }
    }
    Ok(cv)
}
