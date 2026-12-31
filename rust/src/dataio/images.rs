//! True-colour pictures: PNG and Netpbm PPM.
//! Port of `exactfig/data/readers/images.py`.

use super::grids::{netpbm_head, netpbm_samples};

/// Pixels of an `image` (`io.MAX_IMAGE_PIXELS`).
pub const MAX_IMAGE_PIXELS: u64 = 4096 * 4096;

/// A decoded picture: width, height and RGBA8 bytes, row 0 at the top (`io.Image`).
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

/// `io.read_png`: an 8-bit, non-interlaced PNG of any colour type, decoded by exactfig's own reader.
pub fn read_png(path: &str, data: &[u8]) -> Result<Image, String> {
    let (w, h, rgba) = crate::png::decode(data, Some(MAX_IMAGE_PIXELS)).map_err(|e| format!("{path}: {e}"))?;
    if w as u64 * h as u64 > MAX_IMAGE_PIXELS {
        return Err(format!(
            "{path}: {w}×{h} pixels is more than the limit of {MAX_IMAGE_PIXELS}"
        ));
    }
    Ok(Image {
        width: w as usize,
        height: h as usize,
        rgba,
    })
}

/// `io.read_ppm`: a Netpbm pixmap, ASCII (P3) or binary (P6), with maxval up to 255 (scaled to 0..255).
pub fn read_ppm(path: &str, data: &[u8]) -> Result<Image, String> {
    let magic = &data[..data.len().min(2)];
    if magic != b"P3" && magic != b"P6" {
        return Err(format!("{path}: not a PPM file (P3 or P6)"));
    }
    let (head, pos) = netpbm_head(data, "PPM", path)?;
    let (w, h, maxval) = (head[0].0, head[1].0, head[2].0);
    if !(w > 0 && h > 0 && 0 < maxval && maxval < 256) {
        return Err(format!("{path}: only 8-bit PPM (maxval ≤ 255) is read"));
    }
    if w.saturating_mul(h) > MAX_IMAGE_PIXELS {
        return Err(format!(
            "{path}: {}×{} pixels is more than the limit of {MAX_IMAGE_PIXELS}",
            head[0].1, head[1].1
        ));
    }
    let n = (3 * w * h) as usize;
    let vals: Vec<u64> = if magic == b"P6" {
        let (a, b) = ((pos + 1).min(data.len()), (pos + 1 + n).min(data.len()));
        let raw = &data[a..b];
        if raw.len() != n {
            return Err(format!("{path}: the raster is truncated"));
        }
        raw.iter().map(|&b| b as u64).collect()
    } else {
        netpbm_samples(data, pos, n, path)?
    };
    if vals.iter().any(|&v| v > maxval) {
        return Err(format!("{path}: a sample is larger than maxval {maxval}"));
    }
    let mut rgba = Vec::with_capacity(n / 3 * 4);
    for c in vals.chunks_exact(3) {
        rgba.extend(c.iter().map(|&v| (v * 255 / maxval) as u8));
        rgba.push(255);
    }
    Ok(Image {
        width: w as usize,
        height: h as usize,
        rgba,
    })
}
