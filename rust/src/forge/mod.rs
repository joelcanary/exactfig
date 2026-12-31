//! The pixel-art generators of `exactfig/forge/`, ported one file at a time.

pub mod annotate;
pub mod bits;
pub mod bounds;
pub mod catalog;
pub mod circuit;
pub mod circuit_refutation;
pub mod coloring;
pub mod datavis;
pub mod dependent;
pub mod dependent3d;
pub mod descent;
pub mod describe;
pub mod enclosures;
pub mod flora;
pub mod icons;
pub mod instances;
pub mod mathviz;
pub mod motion;
pub mod pratt;
pub mod rank;
pub mod rawbytes;
pub mod refutation;
pub mod sandpile;
pub mod sequence;
pub mod skies;
pub mod sprites;
pub mod table;
pub mod tiles;
pub mod triangle;

use crate::canvas::Canvas;
use crate::palette::Palette;
use std::sync::Arc;

/// The ramp called `name`, with the palette's error message.
pub fn ramp<'a>(pal: &'a Palette, name: &str) -> Result<&'a [usize], String> {
    pal.ramp(name).map_err(|e| e.0)
}

/// A transparent canvas of w × h on `pal`.
pub fn new_canvas(w: usize, h: usize, pal: &Arc<Palette>) -> Result<Canvas, String> {
    Canvas::new(w, h, Arc::clone(pal)).map_err(|e| e.0)
}

pub(crate) fn rect(cv: &mut Canvas, x0: i64, y0: i64, x1: i64, y1: i64, c: i64) -> Result<(), String> {
    cv.rect(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(c))
        .map(|_| ())
        .map_err(|e| e.0)
}

pub(crate) fn line(cv: &mut Canvas, x0: i64, y0: i64, x1: i64, y1: i64, c: i64) -> Result<(), String> {
    cv.line(x0 as f64, y0 as f64, x1 as f64, y1 as f64, Some(c))
        .map(|_| ())
        .map_err(|e| e.0)
}
