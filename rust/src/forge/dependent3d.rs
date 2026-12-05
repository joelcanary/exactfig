//! Sets of cubes in which every cube has at most k neighbours, checked before they are drawn in isometric view: the
//! Rust port of `data.dependent3d` and `anim.dependent3d` in `exactfig/forge/dependent3d.py`.
//!
//! The 3D kings graph gives every cell 26 neighbours. The boxes are checked against the recipe (k, the topology, the
//! population, the count, distinct up to the symmetries of the box) with Python's messages, and then each point is
//! painted as a cube sprite of three faces, computed with integer inequalities, in increasing x + y + z. The animation
//! turns one box by quarter turns about the vertical axis, built layer by layer. The work is bounded before it starts:
//! telling the boxes apart (as in data.dependent), the cube pixels to paint, and the frames (checked by `render`).

use super::dependent::MAX_CANONICAL_WORK;
use super::motion::{check_delay, Frames};
use super::{new_canvas, ramp};
use crate::canvas::{Canvas, CanvasError};
use crate::dataio::{Box3, Data};
use crate::fmath as fm;
use crate::palette::Palette;
use crate::registry::Params;
use std::collections::HashMap;
use std::sync::Arc;

/// Pixels of cube pictures that one picture or animation may paint (`dependent3d.MAX_DRAW_WORK`).
pub const MAX_DRAW_WORK: u128 = 40_000_000;

type P3 = (usize, usize, usize);
/// A box up to its symmetries: its sides and its smallest image.
type Key = (P3, Vec<P3>);

const PERMS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
const TOP: u8 = 1;
const LEFT: u8 = 2;
const RIGHT: u8 = 3;
const EDGE: u8 = 4;

fn ce(e: CanvasError) -> String {
    e.0
}

fn arr(p: P3) -> [usize; 3] {
    [p.0, p.1, p.2]
}

/// Points of the box among the 26 neighbours of c, with multiplicity on a small torus (`dependent3d.neighbours`).
fn neighbours(dims: P3, occ: &[bool], c: P3, torus: bool) -> usize {
    let (w, h, d) = (dims.0 as i64, dims.1 as i64, dims.2 as i64);
    let at = |u: i64, v: i64, t: i64| occ[((t * h + v) * w + u) as usize];
    let mut s = 0;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                if dx == 0 && dy == 0 && dz == 0 {
                    continue;
                }
                let (u, v, t) = (c.0 as i64 + dx, c.1 as i64 + dy, c.2 as i64 + dz);
                if torus {
                    s += at(u.rem_euclid(w), v.rem_euclid(h), t.rem_euclid(d)) as usize;
                } else if (0..w).contains(&u) && (0..h).contains(&v) && (0..d).contains(&t) {
                    s += at(u, v, t) as usize;
                }
            }
        }
    }
    s
}

/// (largest number of neighbours of a point, the first point in (x, y, z) order that has it); None for no point.
fn worst(b: &Box3, torus: bool) -> Option<(usize, P3)> {
    let (w, h, d) = b.dims;
    let mut occ = vec![false; w * h * d];
    for &(x, y, z) in &b.cells {
        occ[(z * h + y) * w + x] = true;
    }
    let mut best: Option<(usize, P3)> = None;
    for &c in &b.cells {
        let n = neighbours(b.dims, &occ, c, torus);
        if best.is_none_or(|(m, _)| n > m) {
            best = Some((n, c));
        }
    }
    best
}

/// The maps of the box onto itself (`dependent3d.symmetries`): a permutation of the axes that keeps the sides, then a
/// reflection of each axis, in Python's order.
fn symmetries(dims: P3) -> Vec<([usize; 3], [bool; 3])> {
    let d = arr(dims);
    let mut out = Vec::new();
    for p in PERMS {
        if (0..3).all(|i| d[p[i]] == d[i]) {
            for f in 0..8 {
                out.push((p, [f & 1 != 0, f >> 1 & 1 != 0, f >> 2 & 1 != 0]));
            }
        }
    }
    out
}

fn apply(sym: &([usize; 3], [bool; 3]), d: [usize; 3], c: P3) -> P3 {
    let c = arr(c);
    let v = |i: usize| {
        if sym.1[i] {
            d[i] - 1 - c[sym.0[i]]
        } else {
            c[sym.0[i]]
        }
    };
    (v(0), v(1), v(2))
}

/// The smallest image of the set under the symmetries of its box; on the torus only the translations that bring a
/// point to (0, 0, 0) can give it (`dependent3d.canonical`).
fn canonical(b: &Box3, torus: bool) -> Key {
    let (w, h, d) = b.dims;
    let mut best: Option<Vec<P3>> = None;
    let mut t = Vec::with_capacity(b.cells.len());
    for s in symmetries(b.dims) {
        let img: Vec<P3> = b.cells.iter().map(|&c| apply(&s, arr(b.dims), c)).collect();
        let mut shifts: Vec<P3> = if torus && !img.is_empty() {
            img.iter()
                .map(|&(x, y, z)| ((w - x) % w, (h - y) % h, (d - z) % d))
                .collect()
        } else {
            vec![(0, 0, 0)]
        };
        shifts.sort_unstable();
        shifts.dedup();
        for (a, bb, e) in shifts {
            t.clear();
            t.extend(img.iter().map(|&(x, y, z)| ((x + a) % w, (y + bb) % h, (z + e) % d)));
            t.sort_unstable();
            if best.as_ref().is_none_or(|bst| t < *bst) {
                best = Some(t.clone());
            }
        }
    }
    (b.dims, best.unwrap_or_default())
}

/// `dependent3d.canonical_work`.
fn canonical_work(boxes: &[Box3], torus: bool) -> u128 {
    boxes
        .iter()
        .map(|b| {
            let n = b.cells.len() as u128;
            symmetries(b.dims).len() as u128 * n * if torus { n } else { 1 }
        })
        .sum()
}

/// Check the boxes against the recipe (`dependent3d.check`): the message of the first box that fails.
fn check(boxes: &[Box3], p: &Params) -> Result<(), String> {
    let torus = p.str("topology") == "torus";
    let count = p.int("count");
    if count != 0 && boxes.len() as i64 != count {
        return Err(format!("boxes: {} boxes, the recipe states {count}", boxes.len()));
    }
    let distinct = p.bool("distinct");
    if distinct {
        let work = canonical_work(boxes, torus);
        if work > MAX_CANONICAL_WORK as u128 {
            return Err(format!(
                "boxes: telling {} boxes apart up to symmetry takes {work} steps, more than {MAX_CANONICAL_WORK}: set \
                 distinct to false, or give fewer or smaller boxes",
                boxes.len()
            ));
        }
    }
    let (k, population) = (p.int("k") as usize, p.int("population") as usize);
    let mut seen: HashMap<Key, usize> = HashMap::new();
    for (i, b) in boxes.iter().enumerate() {
        let (w, h, d) = b.dims;
        let at = format!("box {} ({w}x{h}x{d})", i + 1);
        let n = b.cells.len();
        if population != 0 && n != population {
            return Err(format!("{at}: {n} points, the recipe states {population}"));
        }
        if let Some((m, (x, y, z))) = worst(b, torus) {
            if m > k {
                let place = if torus { "on the torus" } else { "in the box" };
                return Err(format!(
                    "{at}: the point ({x}, {y}, {z}) has {m} neighbours ({place}), more than k = {k}"
                ));
            }
        }
        if distinct {
            let c = canonical(b, torus);
            if let Some(j) = seen.get(&c) {
                let what = if torus { "torus" } else { "box" };
                return Err(format!(
                    "{at}: the same as box {} up to the symmetries of the {what}",
                    j + 1
                ));
            }
            seen.insert(c, i);
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------ drawing

/// The picture of one cube, 4a × 4a classes (`dependent3d.sprite`): each pixel tested at its centre in doubled
/// coordinates, then the pixels that touch another class or the border become EDGE.
fn sprite(a: i64) -> Vec<u8> {
    let n = 4 * a;
    let mut cls = vec![0u8; (n * n) as usize];
    for v in 0..n {
        let vv = 2 * v + 1;
        for u in 0..n {
            let uu = 2 * u + 1;
            cls[(v * n + u) as usize] = if (uu - 4 * a).abs() + 2 * (vv - 2 * a).abs() <= 4 * a {
                TOP
            } else if uu < 4 * a && 4 * a + uu <= 2 * vv && 2 * vv < 12 * a + uu {
                LEFT
            } else if uu >= 4 * a && 12 * a - uu <= 2 * vv && 2 * vv < 20 * a - uu {
                RIGHT
            } else {
                0
            };
        }
    }
    let mut out = cls.clone();
    for v in 0..n {
        for u in 0..n {
            let c = cls[(v * n + u) as usize];
            if c == 0 {
                continue;
            }
            for (du, dv) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (uu, vv) = (u + du, v + dv);
                if !((0..n).contains(&uu) && (0..n).contains(&vv)) || cls[(vv * n + uu) as usize] != c {
                    out[(v * n + u) as usize] = EDGE;
                    break;
                }
            }
        }
    }
    out
}

/// Width and height of the isometric picture of a full box (`dependent3d.extent`).
fn extent(dims: P3, a: i64, e: i64) -> (i64, i64) {
    let (w, h, d) = (dims.0 as i64, dims.1 as i64, dims.2 as i64);
    ((w + h) * 2 * a, (w + h) * a + 2 * a * ((d - 1) * (1 + e) + 1))
}

/// The largest cube unit whose picture of the box fits (`dependent3d.unit_for`); 0 if none.
fn unit_for(dims: P3, room_w: i64, room_h: i64, e: i64) -> i64 {
    let (w, h, d) = (dims.0 as i64, dims.1 as i64, dims.2 as i64);
    0.max(
        room_w
            .div_euclid(2 * (w + h))
            .min(room_h.div_euclid(w + h + 2 * ((d - 1) * (1 + e) + 1))),
    )
}

/// For each height z < d the (top, left, right) palette indices (`dependent3d.shades`).
fn shades(pal: &Palette, p: &Params, d: usize) -> Result<Vec<[Option<i64>; 3]>, String> {
    let r = ramp(pal, p.str("ramp"))?;
    let n = r.len() - 1;
    Ok((0..d)
        .map(|z| {
            let t = if p.str("color_by") == "one" || d == 1 {
                p.float("tone")
            } else {
                0.35 + 0.6 * z as f64 / (d - 1) as f64
            };
            let i = (t * n as f64 + 0.5) as usize;
            [
                Some(r[n.min(i + 2)] as i64),
                Some(r[i] as i64),
                Some(r[i.saturating_sub(2)] as i64),
            ]
        })
        .collect())
}

struct Look {
    spr: Vec<u8>,
    a: i64,
    e: i64,
    edge: Option<i64>,
    floor: Option<i64>,
}

/// Paint the cubes of `cells` with the picture's top-left corner at (ox, oy) (`dependent3d.draw_box`).
fn draw_box(
    cv: &mut Canvas,
    ox: i64,
    oy: i64,
    dims: P3,
    cells: &[P3],
    look: &Look,
    sh: &[[Option<i64>; 3]],
) -> Result<(), String> {
    let (a, e) = (look.a, look.e);
    let (w, h, d) = (dims.0 as i64, dims.1 as i64, dims.2 as i64);
    let x0 = ox + (h - 1) * 2 * a;
    let y0 = oy + (d - 1) * (1 + e) * 2 * a;
    if let Some(fl) = look.floor {
        let (ew, eh) = extent(dims, a, e);
        let fp = |x: i64, y: i64| {
            (
                (ox + ew - 1).min(x0 + 2 * a + (x - y) * 2 * a),
                (oy + eh - 1).min(y0 + 2 * a + (x + y) * a),
            )
        };
        let pts = [fp(0, 0), fp(w, 0), fp(w, h), fp(0, h)];
        for i in 0..4 {
            let ((xa, ya), (xb, yb)) = (pts[i], pts[(i + 1) % 4]);
            cv.line(xa as f64, ya as f64, xb as f64, yb as f64, Some(fl))
                .map_err(ce)?;
        }
    }
    let mut order: Vec<P3> = cells.to_vec();
    order.sort_unstable_by_key(|&(x, y, z)| (x as i64 + y as i64 + z as i64 * (1 + e), z, y, x));
    let n = 4 * a;
    for (x, y, z) in order {
        let (xi, yi, zi) = (x as i64, y as i64, z as i64);
        let sx = x0 + (xi - yi) * 2 * a;
        let sy = y0 + (xi + yi) * a - zi * (1 + e) * 2 * a;
        let [top, left, right] = sh[z];
        let col = [None, top, left, right, look.edge];
        for v in 0..n {
            for u in 0..n {
                let c = look.spr[(v * n + u) as usize];
                if c != 0 {
                    cv.set(sx + u, sy + v, col[c as usize]).map_err(ce)?;
                }
            }
        }
    }
    Ok(())
}

/// The cells repeated r times along each axis: a box of sides r·dims (`dependent3d.periodic`).
fn periodic(b: &Box3, r: usize) -> (P3, Vec<P3>) {
    let (w, h, d) = b.dims;
    let mut out = Vec::with_capacity(b.cells.len() * r * r * r);
    for i in 0..r {
        for j in 0..r {
            for k in 0..r {
                out.extend(b.cells.iter().map(|&(x, y, z)| (x + i * w, y + j * h, z + k * d)));
            }
        }
    }
    ((w * r, h * r, d * r), out)
}

fn scaled(dims: P3, r: usize) -> P3 {
    (dims.0 * r, dims.1 * r, dims.2 * r)
}

/// `dependent3d._draw_budget`.
fn draw_budget(name: &str, cubes: u128, a: i64) -> Result<(), String> {
    let s = 4 * a;
    if cubes * (s * s) as u128 > MAX_DRAW_WORK {
        return Err(format!(
            "{name}: {cubes} cubes of {s}×{s} pixels is more than {MAX_DRAW_WORK} pixels to paint: give a smaller size, \
             a smaller repeat or a max_unit"
        ));
    }
    Ok(())
}

/// The outline, background and floor colours; a colour that is not drawn is `None`.
type Colours = (Option<i64>, Option<i64>, Option<i64>);

/// `dependent3d._colours`: the outline, background and floor colours, each ramp looked up in Python's order.
fn colours(pal: &Palette, p: &Params) -> Result<Colours, String> {
    let edge = ramp(pal, p.str("edge_ramp"))?[0] as i64;
    let bg = match p.str("background") {
        "" => None,
        name => Some(ramp(pal, name)?[0] as i64),
    };
    let fr = ramp(pal, p.str("frame_ramp"))?;
    let floor = p.bool("floor").then(|| fr[fr.len() / 2] as i64);
    Ok((Some(edge), bg, floor))
}

fn boxes_of(data: &Data) -> &[Box3] {
    match data {
        Data::Boxes(b) => b,
        _ => unreachable!("the dependent3d generators read boxes"),
    }
}

/// Generator data.dependent3d: check the boxes, then draw each in isometric view, in file order.
pub fn dependent3d(
    _seed: &str,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    p: &Params,
    data: &Data,
) -> Result<Canvas, String> {
    let boxes = boxes_of(data);
    check(boxes, p)?;
    let n = boxes.len() as i64;
    let (wi, hi) = (w as i64, h as i64);
    let cols = match p.int("columns") {
        0 => 1.max(n.min(fm::floor(fm::sqrt((n * wi) as f64 / hi as f64) + 0.5) as i64)),
        c => c,
    };
    let rows = (n + cols - 1) / cols;
    let (tw, th) = (wi / cols, hi / rows);
    let pad = p.int("padding");
    let (r, e) = (p.int("repeat") as usize, p.int("explode"));
    let a = boxes
        .iter()
        .map(|b| unit_for(scaled(b.dims, r), tw - 2 * pad, th - 2 * pad, e))
        .min()
        .unwrap_or(0);
    if a < 1 {
        return Err(format!(
            "data.dependent3d: {n} boxes do not fit in {w}x{h} ({cols} columns, tiles of {tw}x{th} px); give a larger \
             size, fewer columns or a smaller repeat"
        ));
    }
    let a = match p.int("max_unit") {
        0 => a,
        m => a.min(m),
    };
    let cubes: u128 = boxes.iter().map(|b| b.cells.len() as u128).sum::<u128>() * (r * r * r) as u128;
    draw_budget("data.dependent3d", cubes, a)?;
    let spr = sprite(a);
    let (edge, bg, floor) = colours(pal, p)?;
    let look = Look { spr, a, e, edge, floor };
    let mut cv = new_canvas(w, h, pal)?;
    if let Some(bg) = bg {
        cv.rect(0.0, 0.0, (w - 1) as f64, (h - 1) as f64, Some(bg))
            .map_err(ce)?;
    }
    let (ox, oy) = ((wi - cols * tw).div_euclid(2), (hi - rows * th).div_euclid(2));
    for (k, b) in boxes.iter().enumerate() {
        let (dims, cells) = periodic(b, r);
        let (ew, eh) = extent(dims, a, e);
        let k = k as i64;
        let tx = ox + (k % cols) * tw + (tw - ew).div_euclid(2);
        let ty = oy + (k / cols) * th + (th - eh).div_euclid(2);
        let sh = shades(pal, p, dims.2)?;
        draw_box(&mut cv, tx, ty, dims, &cells, &look, &sh)?;
    }
    Ok(cv)
}

/// The frames spin3d draws (`dependent3d.spin_frames`): per quarter turn one for each layer of the repeated box if it
/// is built, else one; None if the file has no box `box`.
pub fn spin_frames(p: &Params, data: &Data) -> Option<usize> {
    let boxes = boxes_of(data);
    let k = p.int("box") as usize;
    if k > boxes.len() {
        return None;
    }
    let layers = if p.bool("build") {
        boxes[k - 1].dims.2 * p.int("repeat") as usize
    } else {
        1
    };
    Some(p.int("turns") as usize * layers)
}

/// Cubes painted over all the frames of spin3d (`dependent3d.spun_cubes`).
fn spun_cubes(b: &Box3, p: &Params) -> u128 {
    let (r, d) = (p.int("repeat") as u128, b.dims.2 as u128);
    let per = if p.bool("build") {
        let s: u128 = b
            .cells
            .iter()
            .map(|&(_, _, z)| (0..r).map(|k| d * r - (z as u128 + k * d)).sum::<u128>())
            .sum();
        r * r * s
    } else {
        b.cells.len() as u128 * r * r * r
    };
    p.int("turns") as u128 * per
}

/// A quarter turn about the vertical axis: (x, y, z) → (h − 1 − y, x, z), onto the box of sides (h, w, d).
fn quarter(dims: P3, cells: &[P3]) -> (P3, Vec<P3>) {
    let (w, h, d) = dims;
    ((h, w, d), cells.iter().map(|&(x, y, z)| (h - 1 - y, x, z)).collect())
}

/// Generator anim.dependent3d: check the boxes, then turn box `box` by quarter turns, building it layer by layer.
pub fn spin3d(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Frames, String> {
    check_delay(p.int("delay"))?;
    let boxes = boxes_of(data);
    check(boxes, p)?;
    let k = p.int("box") as usize;
    if k > boxes.len() {
        return Err(format!("anim.dependent3d: box {k} asked, the file has {}", boxes.len()));
    }
    let b = &boxes[k - 1];
    let (wi, hi) = (w as i64, h as i64);
    let pad = p.int("padding");
    let (r, e) = (p.int("repeat") as usize, p.int("explode"));
    let a = unit_for(scaled(b.dims, r), wi - 2 * pad, hi - 2 * pad, e);
    if a < 1 {
        return Err(format!(
            "anim.dependent3d: the box does not fit in {w}x{h}; give a larger size or a smaller repeat"
        ));
    }
    let a = match p.int("max_unit") {
        0 => a,
        m => a.min(m),
    };
    draw_budget("anim.dependent3d", spun_cubes(b, p), a)?;
    let (mut dims, mut cells) = periodic(b, r);
    let spr = sprite(a);
    let (edge, bg, floor) = colours(pal, p)?;
    let sh = shades(pal, p, dims.2)?;
    let look = Look { spr, a, e, edge, floor };
    let (delay, hold, top) = (p.int("delay"), p.int("hold"), dims.2);
    let mut frames = Vec::new();
    for _ in 0..p.int("turns") {
        let (ew, eh) = extent(dims, a, e);
        let (ox, oy) = ((wi - ew).div_euclid(2), (hi - eh).div_euclid(2));
        let levels: Vec<usize> = if p.bool("build") {
            (1..=top).collect()
        } else {
            vec![top]
        };
        for lev in levels {
            let mut cv = new_canvas(w, h, pal)?;
            if let Some(bg) = bg {
                cv.rect(0.0, 0.0, (w - 1) as f64, (h - 1) as f64, Some(bg))
                    .map_err(ce)?;
            }
            let below: Vec<P3> = cells.iter().copied().filter(|c| c.2 < lev).collect();
            draw_box(&mut cv, ox, oy, dims, &below, &look, &sh)?;
            frames.push((delay * if lev == top { hold } else { 1 }, cv));
        }
        (dims, cells) = quarter(dims, &cells);
    }
    Ok(frames)
}
