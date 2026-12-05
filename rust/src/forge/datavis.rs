//! Data → picture: the Rust port of `data.field` and `data.scatter` in `exactfig/forge/datavis.py`.
//!
//! field    a gridded field resampled to the output size and drawn as value (colour along a ramp), shade (Horn's
//!          hill-shading) or relief (colour moved along its ramp by the shading), with optional iso-lines
//! scatter  scattered samples reconstructed on the raster (Delaunay piecewise-linear, or nearest sample), drawn like a
//!          field, the samples marked if asked
//!
//! image    a true-colour picture resampled to the output size (nearest, or area-weighted in linear light), each pixel
//!          the nearest colour of a ramp in OKLab (directly, after a Bayer offset, or with Floyd–Steinberg diffusion),
//!          with a Sobel outline where OKLab lightness changes fast, if asked
//!
//! Pixels with no value stay transparent unless `nodata_ramp` is set.

use super::{new_canvas, ramp};
use crate::canvas::Canvas;
use crate::convert;
use crate::dataio::{Data, Grid, Points};
use crate::dither::{rgb_diffused, rgb_ordered, to_ramp_diffused, to_ramp_ordered};
use crate::field as f;
use crate::fmath as fm;
use crate::palette::Palette;
use crate::registry::Params;
use crate::scatter as s;
use std::sync::Arc;

fn quantise(t: &[f64], w: usize, h: usize, ramp: &[usize], dither: &str) -> Vec<usize> {
    let filled: Vec<f64> = t.iter().map(|&v| if v.is_nan() { 0.0 } else { v }).collect(); // masked afterwards
    match dither {
        "bayer" => to_ramp_ordered(&filled, w, h, ramp, 8),
        "floyd" | "atkinson" => to_ramp_diffused(&filled, w, h, ramp, dither),
        _ => {
            let steps = (ramp.len() - 1) as f64;
            filled
                .iter()
                .map(|&v| ramp[fm::floor(v * steps + 0.5) as usize])
                .collect()
        }
    }
}

fn paint(cv: &mut Canvas, z: &[f64], lo: f64, hi: f64, pal: &Palette, p: &Params, cell: f64) -> Result<(), String> {
    let (w, h) = (cv.w, cv.h);
    let r = ramp(pal, p.str("ramp"))?.to_vec();
    let dither = p.str("dither");
    let idx: Vec<usize> = match p.str("mode") {
        "value" => quantise(&f::unit(z, lo, hi), w, h, &r, dither),
        mode => {
            let shade = f::hillshade(
                z,
                w,
                h,
                cell,
                p.float("azimuth"),
                p.float("altitude"),
                p.float("exaggeration"),
            )?;
            if mode == "shade" {
                quantise(&shade, w, h, &r, dither)
            } else {
                let steps: Vec<usize> = (0..r.len()).collect();
                let base = quantise(&f::unit(z, lo, hi), w, h, &steps, dither);
                let relief = p.float("relief");
                base.iter()
                    .zip(&shade)
                    .map(|(&k, &sh)| {
                        if sh.is_nan() {
                            return r[k];
                        }
                        let shift = fm::floor((sh - 0.5) * 2.0 * relief + 0.5) as i64;
                        r[(r.len() as i64 - 1).min(0.max(k as i64 + shift)) as usize]
                    })
                    .collect()
            }
        }
    };
    let nodata = match p.str("nodata_ramp") {
        "" => None,
        name => Some(ramp(pal, name)?[0] as i64),
    };
    for (i, &v) in z.iter().enumerate() {
        let c = if v.is_nan() { nodata } else { Some(idx[i] as i64) };
        cv.set((i % w) as i64, (i / w) as i64, c).map_err(|e| e.0)?;
    }
    let (n, interval) = (p.int("contours"), p.float("interval"));
    if n != 0 || interval != 0.0 {
        let ink = ramp(pal, p.str("contour_ramp"))?[0] as i64;
        for level in f::levels(lo, hi, n, interval)? {
            for (x0, y0, x1, y1) in f::contours(z, w, h, level) {
                cv.line(fm::floor(x0), fm::floor(y0), fm::floor(x1), fm::floor(y1), Some(ink))
                    .map_err(|e| e.0)?;
            }
        }
    }
    Ok(())
}

/// Generator data.field: resample the grid to w×h, colour it (value, shade or relief) and add the iso-lines.
pub fn field(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Grid(grid) = data else {
        return Err("data.field needs a grid".into());
    };
    let grid: &Grid = grid;
    let z = f::sample(grid, w, h, p.str("resample") == "nearest");
    let (lo, hi) = f::extent(&grid.finite(), p.pair("range"))?;
    let mut cv = new_canvas(w, h, pal)?;
    paint(
        &mut cv,
        &z,
        lo,
        hi,
        pal,
        p,
        p.float("cell") * grid.width as f64 / w as f64,
    )?;
    Ok(cv)
}

/// Generator data.scatter: reconstruct the samples on w×h pixels over their bounding box, colour as data.field, and
/// mark the sample positions if asked.
pub fn scatter(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Points(pts) = data else {
        return Err("data.scatter needs points".into());
    };
    let pts: &Points = pts;
    let b = s::bbox(&pts.xs, &pts.ys)?;
    let z = if p.str("method") == "linear" {
        s::linear(&pts.xs, &pts.ys, &pts.vs, w, h, b)?
    } else {
        s::nearest(&pts.xs, &pts.ys, &pts.vs, w, h, b)?
    };
    let (lo, hi) = f::extent(&pts.vs, p.pair("range"))?;
    let mut cv = new_canvas(w, h, pal)?;
    let (x0, x1, y0, y1) = b;
    paint(&mut cv, &z, lo, hi, pal, p, p.float("cell") * (x1 - x0) / w as f64)?;
    let marks = p.str("points");
    if marks != "none" {
        let mark = ramp(pal, p.str("point_ramp"))?[0] as i64;
        for (&x, &y) in pts.xs.iter().zip(&pts.ys) {
            let i = (w as i64 - 1).min(fm::floor((x - x0) / (x1 - x0) * w as f64) as i64);
            let j = (h as i64 - 1).min(fm::floor((y1 - y) / (y1 - y0) * h as f64) as i64);
            cv.set(i, j, Some(mark)).map_err(|e| e.0)?;
            if marks == "cross" {
                for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    cv.set(i + dx, j + dy, Some(mark)).map_err(|e| e.0)?;
                }
            }
        }
    }
    Ok(cv)
}

/// Generator data.image (`datavis.image`): a true-colour picture resampled to w×h (nearest, or area-weighted in linear
/// light), each pixel mapped to the nearest palette colour of `ramp` in OKLab (directly, after a Bayer offset, or with
/// Floyd–Steinberg error diffusion), and, if asked, a Sobel outline where OKLab lightness changes by more than
/// `edge_threshold`.
pub fn image(_seed: &str, pal: &Arc<Palette>, w: usize, h: usize, p: &Params, data: &Data) -> Result<Canvas, String> {
    let Data::Image(img) = data else {
        return Err("data.image needs an image".into());
    };
    let px = convert::resample(img.width, img.height, &img.rgba, w, h, p.str("resample") == "nearest");
    let among = ramp(pal, p.str("ramp"))?;
    let rgb: Vec<[f64; 3]> = px.iter().map(|c| c.unwrap_or([0.0; 3])).collect();
    let idx = match p.str("dither") {
        "bayer" => rgb_ordered(&rgb, w, h, pal, p.float("spread"), 8, Some(among)),
        "floyd" => rgb_diffused(&rgb, w, h, pal, Some(among)),
        _ => rgb
            .iter()
            .map(|c| pal.nearest(c.map(|v| fm::floor(v + 0.5)), Some(among)))
            .collect(),
    };
    let mut cv = new_canvas(w, h, pal)?;
    for (i, c) in px.iter().enumerate() {
        cv.px[i] = c.map(|_| idx[i] as u8);
    }
    if p.bool("edges") {
        let ink = ramp(pal, p.str("edge_ramp"))?[0] as u8;
        let grad = convert::sobel(&convert::lightness(&px), w, h);
        let t = p.float("edge_threshold");
        for (i, &g) in grad.iter().enumerate() {
            if !g.is_nan() && g > t {
                cv.px[i] = Some(ink);
            }
        }
    }
    Ok(cv)
}
