//! Annotations: the Rust port of `draw.annotate` in `exactfig/forge/annotate.py`, vector marks on a transparent canvas
//! meant as the top layer of a `compose` figure.
//!
//! Each shape costs at most about the canvas, whatever its coordinates: the primitives give the pixels of the Canvas
//! methods of the same names but compute only the part on the canvas, as Python does. Coordinates are kept as doubles;
//! the schema bounds them (|x|, |y|, r ≤ 10⁴, times at most 2047 in unit coordinates), so every product and sum that
//! Python computes on integers is exact here too.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::fmath as fm;
use crate::json::Json;
use crate::palette::Palette;
use crate::pxmath::py_round;
use crate::registry::Params;
use std::collections::BTreeSet;
use std::sync::Arc;

/// The 3×5 bitmap font of exactfig: five rows of three cells per glyph, '#' = ink.
const FONT: &[(char, &str)] = &[
    ('0', "### #.# #.# #.# ###"),
    ('1', ".#. ##. .#. .#. ###"),
    ('2', "### ..# ### #.. ###"),
    ('3', "### ..# ### ..# ###"),
    ('4', "#.# #.# ### ..# ..#"),
    ('5', "### #.. ### ..# ###"),
    ('6', "### #.. ### #.# ###"),
    ('7', "### ..# ..# ..# ..#"),
    ('8', "### #.# ### #.# ###"),
    ('9', "### #.# ### ..# ###"),
    ('A', ".#. #.# ### #.# #.#"),
    ('B', "##. #.# ##. #.# ##."),
    ('C', "### #.. #.. #.. ###"),
    ('D', "##. #.# #.# #.# ##."),
    ('E', "### #.. ### #.. ###"),
    ('F', "### #.. ### #.. #.."),
    ('G', "### #.. #.# #.# ###"),
    ('H', "#.# #.# ### #.# #.#"),
    ('I', "### .#. .#. .#. ###"),
    ('J', "..# ..# ..# #.# ###"),
    ('K', "#.# #.# ##. #.# #.#"),
    ('L', "#.. #.. #.. #.. ###"),
    ('M', "#.# ### ### #.# #.#"),
    ('N', "##. #.# #.# #.# #.#"),
    ('O', "### #.# #.# #.# ###"),
    ('P', "### #.# ### #.. #.."),
    ('Q', "### #.# #.# ### ..#"),
    ('R', "##. #.# ##. #.# #.#"),
    ('S', "### #.. ### ..# ###"),
    ('T', "### .#. .#. .#. .#."),
    ('U', "#.# #.# #.# #.# ###"),
    ('V', "#.# #.# #.# #.# .#."),
    ('W', "#.# #.# ### ### #.#"),
    ('X', "#.# #.# .#. #.# #.#"),
    ('Y', "#.# #.# .#. .#. .#."),
    ('Z', "### ..# .#. #.. ###"),
    (' ', "... ... ... ... ..."),
    ('.', "... ... ... ... .#."),
    (',', "... ... ... .#. #.."),
    (':', "... .#. ... .#. ..."),
    ('-', "... ... ### ... ..."),
    ('+', "... .#. ### .#. ..."),
    ('/', "..# ..# .#. #.. #.."),
    ('(', ".#. #.. #.. #.. .#."),
    (')', ".#. ..# ..# ..# .#."),
    ('=', "... ### ... ### ..."),
    ('%', "#.# ..# .#. #.. #.#"),
    ('\'', ".#. .#. ... ... ..."),
    ('!', ".#. .#. .#. ... .#."),
    ('?', "### ..# .#. ... .#."),
    ('<', "..# .#. #.. .#. ..#"),
    ('>', "#.. .#. ..# .#. #.."),
    ('_', "... ... ... ... ###"),
    ('*', "... #.# .#. #.# ..."),
    ('#', "#.# ### #.# ### #.#"),
];

/// The 15 cells of `ch`'s glyph, row by row, if the font has it.
fn glyph(ch: char) -> Option<Vec<bool>> {
    FONT.iter()
        .find(|(c, _)| *c == ch)
        .map(|(_, g)| g.chars().filter(|&c| c != ' ').map(|c| c == '#').collect())
}

/// True when the font draws `ch` (after upper-casing): what the schema allows in a text.
pub fn in_font(ch: char) -> bool {
    ch.is_ascii() && glyph(ch.to_ascii_uppercase()).is_some()
}

/// Width in pixels of `s` in the 3×5 font at the given pixel size (4 columns per character, minus one).
pub fn text_width(s: &str, size: i64) -> i64 {
    (4 * s.chars().count() as i64 - 1).max(0) * size
}

/// The steps i in 0..=n for which a + s·i (s = ±1) is in 0..size-1.
fn steps(a: i64, s: i64, n: i64, size: i64) -> std::ops::RangeInclusive<i64> {
    let (lo, hi) = if s > 0 { (-a, size - 1 - a) } else { (a - (size - 1), a) };
    lo.max(0)..=hi.min(n)
}

type R = Result<(), String>;

fn set(cv: &mut Canvas, x: i64, y: i64, c: i64) -> R {
    cv.set(x, y, Some(c)).map_err(|e| e.0)
}

/// Canvas.line: Bresenham's line between the rounded ends, point i off the start by
/// floor((2·minor·i + major) / (2·major)) along the minor axis; only the steps on the canvas are computed.
pub(crate) fn line(cv: &mut Canvas, x0: f64, y0: f64, x1: f64, y1: f64, c: i64) -> R {
    let (x0, y0, x1, y1) = (py_round(x0), py_round(y0), py_round(x1), py_round(y1));
    let (dx, dy) = ((x1 - x0).abs(), (y1 - y0).abs());
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    if dx >= dy {
        for i in steps(x0, sx, dx, cv.w as i64) {
            let off = if dx > 0 {
                (2 * dy * i + dx).div_euclid(2 * dx)
            } else {
                0
            };
            set(cv, x0 + sx * i, y0 + sy * off, c)?;
        }
    } else {
        for i in steps(y0, sy, dy, cv.h as i64) {
            set(cv, x0 + sx * (2 * dx * i + dy).div_euclid(2 * dy), y0 + sy * i, c)?;
        }
    }
    Ok(())
}

/// x of the midpoint circle of radius r on row y of its octant x ≥ y: the largest x with x(x - 1) < r² - y²
/// (-1 when there is none).
fn octant_x(r: i64, y: i64) -> i64 {
    let n = 4 * (r * r - y * y) - 3;
    if n >= 0 {
        (isqrt(n) + 1) / 2
    } else {
        -1
    }
}

/// floor(√n) for n ≥ 0, exact (the double square root, corrected).
fn isqrt(n: i64) -> i64 {
    let mut s = (n as f64).sqrt() as i64;
    while s * s > n {
        s -= 1;
    }
    while (s + 1) * (s + 1) <= n {
        s += 1;
    }
    s
}

/// Canvas.circle: the midpoint circle, on the rows that can reach the canvas only.
fn circle(cv: &mut Canvas, cx: f64, cy: f64, r: f64, c: i64) -> R {
    let (cx, cy, r) = (py_round(cx), py_round(cy), py_round(r));
    if r < 0 {
        return Ok(());
    }
    let (mut lo, mut hi) = (0, r);
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if octant_x(r, mid) >= mid {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let (w, h) = (cv.w as i64, cv.h as i64);
    let mut rows = BTreeSet::new();
    for (a, b) in [
        (-cy, h - 1 - cy),
        (cy - (h - 1), cy),
        (-cx, w - 1 - cx),
        (cx - (w - 1), cx),
    ] {
        for y in a.max(0)..=b.min(lo) {
            rows.insert(y);
        }
    }
    for y in rows {
        let x = if r > 0 { octant_x(r, y) } else { 0 };
        for (a, b) in [(x, y), (y, x), (-y, x), (-x, y), (-x, -y), (-y, -x), (y, -x), (x, -y)] {
            set(cv, cx + a, cy + b, c)?;
        }
    }
    Ok(())
}

/// Canvas.disc: the pixel centres with (x - cx)² + (y - cy)² ≤ r² + 0.25, looked for on the canvas only.
fn disc(cv: &mut Canvas, cx: f64, cy: f64, r: i64, c: i64) -> R {
    let rf = r as f64;
    let (y0, y1) = (
        ((cy - rf - 1.0).trunc() as i64).max(0),
        ((cy + rf + 2.0).trunc() as i64).min(cv.h as i64),
    );
    let (x0, x1) = (
        ((cx - rf - 1.0).trunc() as i64).max(0),
        ((cx + rf + 2.0).trunc() as i64).min(cv.w as i64),
    );
    let lim = (r * r) as f64 + 0.25;
    for y in y0..y1 {
        for x in x0..x1 {
            let (dx, dy) = (x as f64 - cx, y as f64 - cy);
            if dx * dx + dy * dy <= lim {
                set(cv, x, y, c)?;
            }
        }
    }
    Ok(())
}

/// Canvas.rect: the filled rectangle between two corners (truncated to integers), on the canvas only.
fn rect(cv: &mut Canvas, x0: f64, y0: f64, x1: f64, y1: f64, c: i64) -> R {
    for y in (y0.trunc() as i64).max(0)..((y1.trunc() as i64) + 1).min(cv.h as i64) {
        for x in (x0.trunc() as i64).max(0)..((x1.trunc() as i64) + 1).min(cv.w as i64) {
            set(cv, x, y, c)?;
        }
    }
    Ok(())
}

/// Canvas.polygon: even-odd scan fill sampling each pixel centre, on the rows and spans of the canvas only.
fn polygon(cv: &mut Canvas, pts: &[(f64, f64)], c: i64) -> R {
    let lo = pts.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let hi = pts.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    for y in (fm::floor(lo) as i64).max(0)..=(hi.ceil() as i64).min(cv.h as i64 - 1) {
        let yc = y as f64 + 0.5;
        let mut xs = Vec::new();
        for k in 0..pts.len() {
            let ((x0, y0), (x1, y1)) = (pts[k], pts[(k + 1) % pts.len()]);
            if (y0 <= yc && yc < y1) || (y1 <= yc && yc < y0) {
                xs.push(x0 + (yc - y0) * (x1 - x0) / (y1 - y0));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for ab in xs.chunks_exact(2) {
            for x in ((ab[0] - 0.5).ceil() as i64).max(0)..=(fm::floor(ab[1] - 0.5) as i64).min(cv.w as i64 - 1) {
                set(cv, x, y, c)?;
            }
        }
    }
    Ok(())
}

/// `s` in the 3×5 font with its top-left corner at (x, y), each cell of a glyph a size×size block (unknown characters
/// drawn as '?'); only the part of each block on the canvas is painted.
pub fn text(cv: &mut Canvas, x: i64, y: i64, s: &str, size: i64, c: i64) -> R {
    let unknown = glyph('?').unwrap();
    for (k, ch) in s.chars().enumerate() {
        let g = glyph(ch.to_ascii_uppercase()).unwrap_or_else(|| unknown.clone());
        for j in 0..5 {
            for i in 0..3 {
                if g[j * 3 + i] {
                    let (bx, by) = (x + (4 * k as i64 + i as i64) * size, y + j as i64 * size);
                    for py in by.max(0)..(by + size).min(cv.h as i64) {
                        for px in bx.max(0)..(bx + size).min(cv.w as i64) {
                            set(cv, px, py, c)?;
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

fn num(v: &Json) -> f64 {
    v.as_f64().expect("a number the schema checked")
}

/// Draw the recipe's shapes, in order, on a transparent canvas.
pub fn annotate(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params) -> Result<Canvas, String> {
    let mut cv = new_canvas(w, h, pal)?;
    let Json::Arr(shapes) = p.get("shapes") else {
        return Ok(cv);
    };
    let (wf, hf) = ((w - 1) as f64, (h - 1) as f64);
    for s in shapes {
        let c = ramp(pal, s.get("ramp").and_then(|v| v.as_str()).unwrap_or("ink"))?[0] as i64;
        let unit = s.get("units").and_then(|v| v.as_str()) == Some("unit");
        let t = s
            .get("type")
            .and_then(|v| v.as_str())
            .expect("a type the schema checked");
        let pts: Vec<(f64, f64)> = match s.get("points") {
            Some(Json::Arr(q)) => q
                .iter()
                .map(|xy| match xy {
                    Json::Arr(v) if unit => (num(&v[0]) * wf, num(&v[1]) * hf),
                    Json::Arr(v) => (num(&v[0]), num(&v[1])),
                    _ => unreachable!("points the schema checked"),
                })
                .collect(),
            _ => vec![],
        };
        let mut r = s.get("r").map(num).unwrap_or(1.0);
        if unit && (t == "circle" || t == "scalebar") {
            r *= wf.min(hf);
        }
        let fill = matches!(s.get("fill"), Some(Json::Bool(true)));
        match t {
            "line" | "polyline" | "arrow" => {
                for ab in pts.windows(2) {
                    line(&mut cv, ab[0].0, ab[0].1, ab[1].0, ab[1].1, c)?;
                }
                if t == "arrow" {
                    let ((x0, y0), (x1, y1)) = (pts[0], pts[pts.len() - 1]);
                    let ang = fm::atan2(y1 - y0, x1 - x0);
                    for side in [-1.0, 1.0] {
                        let a = ang + fm::PI - side * 0.45;
                        let (ca, sa) = (fm::cos(a).map_err(|e| e.0)?, fm::sin(a).map_err(|e| e.0)?);
                        line(&mut cv, x1, y1, x1 + r * ca, y1 + r * sa, c)?;
                    }
                }
            }
            "polygon" => {
                if fill {
                    polygon(&mut cv, &pts, c)?;
                }
                for k in 0..pts.len() {
                    let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
                    line(&mut cv, a.0, a.1, b.0, b.1, c)?;
                }
            }
            "rect" => {
                let ((x0, y0), (x1, y1)) = (pts[0], pts[1]);
                if fill {
                    rect(&mut cv, x0, y0, x1, y1, c)?;
                }
                for ((ax, ay), (bx, by)) in [
                    ((x0, y0), (x1, y0)),
                    ((x1, y0), (x1, y1)),
                    ((x1, y1), (x0, y1)),
                    ((x0, y1), (x0, y0)),
                ] {
                    line(&mut cv, ax, ay, bx, by, c)?;
                }
            }
            "circle" => {
                let (cx, cy) = pts[0];
                let rr = fm::floor(r + 0.5) as i64;
                if fill {
                    disc(&mut cv, cx, cy, rr, c)?;
                } else {
                    circle(&mut cv, cx, cy, rr as f64, c)?;
                }
            }
            "marker" => {
                let arm = (r.trunc() as i64).max(1) as f64;
                for &(x, y) in &pts {
                    line(&mut cv, x - arm, y, x + arm, y, c)?;
                    line(&mut cv, x, y - arm, x, y + arm, c)?;
                }
            }
            "text" => {
                let (x, y) = pts[0];
                let label = s.get("text").and_then(|v| v.as_str()).unwrap_or("");
                let size = (r.trunc() as i64).max(1);
                text(
                    &mut cv,
                    fm::floor(x + 0.5) as i64,
                    fm::floor(y + 0.5) as i64,
                    label,
                    size,
                    c,
                )?;
            }
            "scalebar" => {
                let (x, y) = pts[0];
                let length = fm::floor(r + 0.5) as i64;
                let lf = length as f64;
                line(&mut cv, x, y, x + lf, y, c)?;
                line(&mut cv, x, y - 2.0, x, y + 2.0, c)?;
                line(&mut cv, x + lf, y - 2.0, x + lf, y + 2.0, c)?;
                let label = s.get("text").and_then(|v| v.as_str()).unwrap_or("");
                if !label.is_empty() {
                    let lx = (x + (length - text_width(label, 1)) as f64 / 2.0).trunc() as i64;
                    text(&mut cv, lx, y.trunc() as i64 - 8, label, 1, c)?;
                }
            }
            _ => unreachable!("a type the schema checked"),
        }
    }
    Ok(cv)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The closed forms against the loops they replace: every line in a 13×13 square, every circle up to radius 3000.
    #[test]
    fn closed_forms_match_the_loops() {
        for x0 in -6..=6 {
            for y0 in -6..=6 {
                for x1 in -6..=6 {
                    for y1 in -6..=6 {
                        let want: BTreeSet<(i64, i64)> = crate::pxmath::line(x0, y0, x1, y1).into_iter().collect();
                        let (dx, dy) = ((x1 - x0).abs(), (y1 - y0).abs());
                        let sx = if x0 < x1 { 1 } else { -1 };
                        let sy = if y0 < y1 { 1 } else { -1 };
                        let got: BTreeSet<(i64, i64)> = if dx >= dy {
                            (0..=dx)
                                .map(|i| {
                                    (
                                        x0 + sx * i,
                                        y0 + sy * if dx > 0 { (2 * dy * i + dx) / (2 * dx) } else { 0 },
                                    )
                                })
                                .collect()
                        } else {
                            (0..=dy)
                                .map(|i| (x0 + sx * ((2 * dx * i + dy) / (2 * dy)), y0 + sy * i))
                                .collect()
                        };
                        assert_eq!(got, want, "{x0} {y0} {x1} {y1}");
                    }
                }
            }
        }
        for r in 1..=3000i64 {
            let (mut x, mut y, mut d) = (r, 0i64, 1 - r);
            while x >= y {
                assert_eq!(octant_x(r, y), x, "r {r} y {y}");
                y += 1;
                if d < 0 {
                    d += 2 * y + 1;
                } else {
                    x -= 1;
                    d += 2 * (y - x) + 1;
                }
            }
            assert!(octant_x(r, y) < y, "r {r}");
        }
    }

    #[test]
    fn isqrt_is_exact() {
        for n in (0..200_000i64).chain([(1 << 52) - 1, 1 << 52, (1 << 53) + 1, 1_766_847_064_778_384_329]) {
            let s = isqrt(n);
            assert!(s * s <= n && (s + 1) * (s + 1) > n, "{n}");
        }
    }
}
