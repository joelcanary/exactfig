//! Canvas: an integer grid of palette indices, the Rust port of `exactfig/pixel/canvas.py`.
//!
//! `None` is transparent. Nothing ever blends: every pixel is decided by a rule. Every drawing call checks the index
//! against the palette (the palette lock), so a canvas can only ever hold palette colours. Point sets are `BTreeSet`s,
//! whose order is Python's `sorted()` of (x, y) tuples: everything that Python paints "in sorted order" is painted in
//! the same order here.

use crate::fmath as fm;
use crate::palette::Palette;
use crate::png;
use crate::pxmath::{self, py_max, py_round};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::fmt;
use std::sync::Arc;

pub type Mask = BTreeSet<(i64, i64)>;

#[derive(Debug, Clone, PartialEq)]
pub struct CanvasError(pub String);

impl fmt::Display for CanvasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CanvasError {}

fn err<T>(m: impl Into<String>) -> Result<T, CanvasError> {
    Err(CanvasError(m.into()))
}

const N4: [(i64, i64); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

/// A w×h grid of palette indices (`None` = transparent).
#[derive(Debug, Clone)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub palette: Arc<Palette>,
    /// Row-major, `w * h` cells.
    pub px: Vec<Option<u8>>,
}

impl Canvas {
    pub fn new(w: usize, h: usize, palette: Arc<Palette>) -> Result<Canvas, CanvasError> {
        if !((1..=4096).contains(&w) && (1..=4096).contains(&h)) {
            return err("canvas size must be 1..4096");
        }
        Ok(Canvas {
            w,
            h,
            palette,
            px: vec![None; w * h],
        })
    }

    /// True when (x, y) is on the canvas.
    pub fn inside(&self, x: i64, y: i64) -> bool {
        0 <= x && x < self.w as i64 && 0 <= y && y < self.h as i64
    }

    /// Set pixel (x, y) to palette index c (or `None`); silently clipped outside the canvas.
    pub fn set(&mut self, x: i64, y: i64, c: Option<i64>) -> Result<(), CanvasError> {
        if self.inside(x, y) {
            if let Some(k) = c {
                if !(0 <= k && (k as usize) < self.palette.len()) {
                    return err(format!("colour index {k} outside the palette"));
                }
            }
            self.px[y as usize * self.w + x as usize] = c.map(|k| k as u8);
        }
        Ok(())
    }

    /// `set` at the pixel nearest a point given in floats (Python's `int(round(v))`).
    pub fn set_f(&mut self, x: f64, y: f64, c: Option<i64>) -> Result<(), CanvasError> {
        self.set(py_round(x), py_round(y), c)
    }

    /// The index at (x, y); `None` when transparent or outside the canvas.
    pub fn get(&self, x: i64, y: i64) -> Option<u8> {
        if self.inside(x, y) {
            self.px[y as usize * self.w + x as usize]
        } else {
            None
        }
    }

    /// Every (x, y, index) in row order.
    pub fn cells(&self) -> impl Iterator<Item = (i64, i64, Option<u8>)> + '_ {
        let w = self.w;
        self.px
            .iter()
            .enumerate()
            .map(move |(i, &c)| ((i % w) as i64, (i / w) as i64, c))
    }

    /// The set of opaque (x, y).
    pub fn mask(&self) -> Mask {
        self.cells().filter(|c| c.2.is_some()).map(|(x, y, _)| (x, y)).collect()
    }

    /// Paint the points of `mask`, in sorted order, with one index (or clear them with `None`).
    pub fn fill_mask(&mut self, mask: &Mask, c: Option<i64>) -> Result<(), CanvasError> {
        for &(x, y) in mask {
            self.set(x, y, c)?;
        }
        Ok(())
    }

    /// Paint the points of `mask`, in sorted order, with a function of (x, y).
    pub fn fill_mask_with(
        &mut self,
        mask: &Mask,
        mut f: impl FnMut(i64, i64) -> Option<i64>,
    ) -> Result<(), CanvasError> {
        for &(x, y) in mask {
            self.set(x, y, f(x, y))?;
        }
        Ok(())
    }

    fn paint(&mut self, pts: Mask, c: Option<i64>) -> Result<Mask, CanvasError> {
        if c.is_some() {
            self.fill_mask(&pts, c)?;
        }
        Ok(pts)
    }

    /// The Bresenham line between two points (rounded), painted with c if given; returns its points.
    pub fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Option<i64>) -> Result<Mask, CanvasError> {
        let pts = pxmath::line(py_round(x0), py_round(y0), py_round(x1), py_round(y1))
            .into_iter()
            .collect();
        self.paint(pts, c)
    }

    /// The midpoint circle of radius r around (cx, cy), painted with c if given; returns its points.
    pub fn circle(&mut self, cx: f64, cy: f64, r: f64, c: Option<i64>) -> Result<Mask, CanvasError> {
        let (cx, cy) = (py_round(cx), py_round(cy));
        let pts = pxmath::circle(py_round(r))
            .into_iter()
            .map(|(a, b)| (cx + a, cy + b))
            .collect();
        self.paint(pts, c)
    }

    /// Every pixel centre with (x − cx)² + (y − cy)² ≤ r² + 0.25.
    pub fn disc(&mut self, cx: f64, cy: f64, r: f64, c: Option<i64>) -> Result<Mask, CanvasError> {
        let mut pts = Mask::new();
        for y in (cy - r - 1.0) as i64..(cy + r + 2.0) as i64 {
            for x in (cx - r - 1.0) as i64..(cx + r + 2.0) as i64 {
                let (dx, dy) = (x as f64 - cx, y as f64 - cy);
                if dx * dx + dy * dy <= r * r + 0.25 {
                    pts.insert((x, y));
                }
            }
        }
        self.paint(pts, c)
    }

    /// The filled axis-aligned ellipse ((x − cx)/rx)² + ((y − cy)/ry)² ≤ 1.05.
    pub fn ellipse(&mut self, cx: f64, cy: f64, rx: f64, ry: f64, c: Option<i64>) -> Result<Mask, CanvasError> {
        let mut pts = Mask::new();
        for y in (cy - ry - 1.0) as i64..(cy + ry + 2.0) as i64 {
            for x in (cx - rx - 1.0) as i64..(cx + rx + 2.0) as i64 {
                if rx > 0.0 && ry > 0.0 {
                    let (u, v) = ((x as f64 - cx) / rx, (y as f64 - cy) / ry);
                    if u * u + v * v <= 1.05 {
                        pts.insert((x, y));
                    }
                }
            }
        }
        self.paint(pts, c)
    }

    /// The filled rectangle between two corners (each truncated toward zero, as Python's `int()`).
    pub fn rect(&mut self, x0: f64, y0: f64, x1: f64, y1: f64, c: Option<i64>) -> Result<Mask, CanvasError> {
        let mut pts = Mask::new();
        for y in y0 as i64..=y1 as i64 {
            for x in x0 as i64..=x1 as i64 {
                pts.insert((x, y));
            }
        }
        self.paint(pts, c)
    }

    /// Scanline fill (even-odd rule) sampling each pixel centre; a centre exactly on an edge is filled.
    pub fn polygon(&mut self, pts_in: &[(f64, f64)], c: Option<i64>) -> Result<Mask, CanvasError> {
        let mut pts = Mask::new();
        if pts_in.len() < 3 {
            return Ok(pts);
        }
        let ys = pts_in.iter().map(|p| p.1);
        let lo = ys.clone().fold(f64::INFINITY, |a, b| if b < a { b } else { a });
        let hi = ys.fold(f64::NEG_INFINITY, |a, b| if b > a { b } else { a });
        let n = pts_in.len();
        for y in lo.floor() as i64..=hi.ceil() as i64 {
            let yc = y as f64 + 0.5;
            let mut xs: Vec<f64> = Vec::new();
            for k in 0..n {
                let ((x0, y0), (x1, y1)) = (pts_in[k], pts_in[(k + 1) % n]);
                if (y0 <= yc && yc < y1) || (y1 <= yc && yc < y0) {
                    xs.push(x0 + (yc - y0) * (x1 - x0) / (y1 - y0));
                }
            }
            xs.sort_by(|a, b| a.partial_cmp(b).expect("polygon: NaN coordinate"));
            for pair in xs.chunks_exact(2) {
                for x in (pair[0] - 0.5).ceil() as i64..=(pair[1] - 0.5).floor() as i64 {
                    pts.insert((x, y));
                }
            }
        }
        self.paint(pts, c)
    }

    /// Copy another canvas's opaque pixels at offset (ox, oy).
    pub fn paste(&mut self, other: &Canvas, ox: i64, oy: i64) -> Result<(), CanvasError> {
        for (x, y, c) in other.cells() {
            if let Some(k) = c {
                self.set(x + ox, y + oy, Some(k as i64))?;
            }
        }
        Ok(())
    }

    /// Each point takes a tone of the ramp by where it faces (offset from the centre and distance to the edge) with
    /// respect to the light; with `rim`, the edge away from the light takes the darkest tone.
    pub fn shade_by_light(
        &mut self,
        mask: &Mask,
        ramp: &[i64],
        light: (f64, f64),
        rim: bool,
    ) -> Result<(), CanvasError> {
        if mask.is_empty() {
            return Ok(());
        }
        let n = ramp.len() as i64;
        let len = mask.len() as f64;
        let cx = mask.iter().map(|p| p.0).sum::<i64>() as f64 / len;
        let cy = mask.iter().map(|p| p.1).sum::<i64>() as f64 / len;
        let mut ln = fm::hypot(light.0, light.1);
        if ln == 0.0 {
            ln = 1.0;
        }
        let (lx, ly) = (light.0 / ln, light.1 / ln);
        let depth = distance_to_edge(mask);
        let maxd = depth.values().copied().max().filter(|&m| m != 0).unwrap_or(1);
        let fmax = |it: &mut dyn Iterator<Item = f64>| it.fold(f64::NEG_INFINITY, py_max);
        let rx = py_max(1.0, fmax(&mut mask.iter().map(|p| (p.0 as f64 - cx).abs())));
        let ry = py_max(1.0, fmax(&mut mask.iter().map(|p| (p.1 as f64 - cy).abs())));
        for &(x, y) in mask {
            let facing = (x as f64 - cx) / rx * lx + (y as f64 - cy) / ry * ly;
            let d = depth[&(x, y)];
            let v = (1.6 + 1.4 * facing + 0.6 * d as f64 / maxd as f64) / 3.6;
            let mut level = 0.max((n - 1).min((v * n as f64) as i64));
            if rim && d == 1 && facing < -0.2 {
                level = 0;
            }
            self.set(x, y, Some(ramp[level as usize]))?;
        }
        Ok(())
    }

    /// A 1 px outline outside what is painted (4 neighbours).
    pub fn outline(&mut self, color: i64) -> Result<(), CanvasError> {
        let filled = self.mask();
        let mut ring = Mask::new();
        for &(x, y) in &filled {
            for (dx, dy) in N4 {
                if !filled.contains(&(x + dx, y + dy)) {
                    ring.insert((x + dx, y + dy));
                }
            }
        }
        self.fill_mask(&ring, Some(color))
    }

    /// Integer scaling by nearest neighbour (never smoothed).
    pub fn scaled(&self, k: usize) -> Result<Canvas, CanvasError> {
        if k == 1 {
            return Ok(self.clone());
        }
        let mut out = Canvas::new(self.w * k, self.h * k, self.palette.clone())?;
        for y in 0..out.h {
            for x in 0..out.w {
                out.px[y * out.w + x] = self.px[(y / k) * self.w + x / k];
            }
        }
        Ok(out)
    }

    /// RGBA8 bytes of the canvas, transparent pixels as 00000000.
    pub fn to_rgba(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(self.px.len() * 4);
        for &c in &self.px {
            match c {
                None => b.extend_from_slice(&[0, 0, 0, 0]),
                Some(k) => {
                    let [r, g, bl] = self.palette.rgb[k as usize];
                    b.extend_from_slice(&[r, g, bl, 255]);
                }
            }
        }
        b
    }

    /// An indexed PNG: the whole palette in PLTE, plus a transparent index at the end when needed.
    pub fn to_png(&self) -> Result<Vec<u8>, CanvasError> {
        let mut pal = self.palette.rgb.clone();
        let mut t = None;
        if self.px.iter().any(|c| c.is_none()) {
            if pal.len() >= 256 {
                return err("no room for a transparent index");
            }
            t = Some(pal.len() as u8);
            pal.push([0, 0, 0]);
        }
        let idx: Vec<u8> = self.px.iter().map(|c| c.or(t).unwrap()).collect();
        png::encode_indexed(self.w as u32, self.h as u32, &idx, &pal, t).map_err(|e| CanvasError(e.0))
    }
}

/// The distance (in 4-neighbour steps) from each point of the mask to the outside: 1 on the edge (breadth first).
pub fn distance_to_edge(mask: &Mask) -> HashMap<(i64, i64), i64> {
    let mut dist = HashMap::new();
    let mut q = VecDeque::new();
    for &(x, y) in mask {
        if N4.iter().any(|(dx, dy)| !mask.contains(&(x + dx, y + dy))) {
            dist.insert((x, y), 1);
            q.push_back((x, y));
        }
    }
    while let Some((x, y)) = q.pop_front() {
        let d = dist[&(x, y)];
        for (dx, dy) in N4 {
            let p = (x + dx, y + dy);
            if mask.contains(&p) && !dist.contains_key(&p) {
                dist.insert(p, d + 1);
                q.push_back(p);
            }
        }
    }
    dist
}

/// The signature of a drawing: its silhouette on a cells×cells grid and its share of each colour.
#[derive(Debug, Clone, PartialEq)]
pub struct Signature {
    pub shape: Vec<u8>,
    pub hist: BTreeMap<u8, f64>,
}

pub fn signature(cv: &Canvas, cells: usize) -> Signature {
    let mut shape = Vec::with_capacity(cells * cells);
    let (bw, bh) = (cv.w as f64 / cells as f64, cv.h as f64 / cells as f64);
    for j in 0..cells {
        for i in 0..cells {
            let mut n = 0usize;
            for y in (j as f64 * bh) as usize..((j + 1) as f64 * bh) as usize {
                for x in (i as f64 * bw) as usize..((i + 1) as f64 * bw) as usize {
                    if cv.px[y * cv.w + x].is_some() {
                        n += 1;
                    }
                }
            }
            shape.push((n as f64 > bw * bh * 0.35) as u8);
        }
    }
    let mut counts: BTreeMap<u8, usize> = BTreeMap::new();
    for c in cv.px.iter().flatten() {
        *counts.entry(*c).or_insert(0) += 1;
    }
    let total = counts.values().sum::<usize>().max(1) as f64;
    Signature {
        shape,
        hist: counts.into_iter().map(|(k, v)| (k, v as f64 / total)).collect(),
    }
}

/// 0 = equal, 1 = nothing in common: half silhouette (Hamming), half colours (total variation, in index order).
pub fn distance(a: &Signature, b: &Signature) -> f64 {
    let diff = a.shape.iter().zip(b.shape.iter()).filter(|(x, y)| x != y).count();
    let shape = diff as f64 / a.shape.len().max(1) as f64;
    let keys: BTreeSet<u8> = a.hist.keys().chain(b.hist.keys()).copied().collect();
    let color = 0.5
        * fm::total(
            keys.iter()
                .map(|k| (a.hist.get(k).copied().unwrap_or(0.0) - b.hist.get(k).copied().unwrap_or(0.0)).abs()),
        );
    0.5 * shape + 0.5 * color
}
