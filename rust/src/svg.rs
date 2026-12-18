//! SVG output: the same pixels as the PNG, with the provenance inside (pixel/svg.py).
//!
//! Each palette colour is one `<path>` of axis-aligned rectangles (the runs of a row, merged with the identical runs
//! of the rows below), drawn with `shape-rendering="crispEdges"` in a `viewBox` of the unscaled grid. The file holds
//! the figure's exact alternative text in `<title>` and `<desc>`, and exactfig's provenance as JSON in `<metadata>`.
//! `decode` reads back only what `encode` writes and refuses anything else, with Python's messages.

use crate::dataio;
use crate::json::{self, Json};
use std::collections::{BTreeMap, HashMap};

pub const FORMAT: &str = "exactfig.svg/1";
pub const NS: &str = "https://github.com/joelcanary/exactfig";
pub const MAX_PIXELS: u64 = 64 * 1024 * 1024;

const PROLOG: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
const META_OPEN: &str =
    "<metadata><exactfig:provenance xmlns:exactfig=\"https://github.com/joelcanary/exactfig\"><![CDATA[";
const META_CLOSE: &str = "]]></exactfig:provenance></metadata>";

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `svg._rects`: {colour index: [(x, y, width, height)]}, row runs merged downwards while the rows below repeat them,
/// each colour's rectangles sorted.
fn rects(w: usize, h: usize, px: &[Option<u8>]) -> BTreeMap<u8, Vec<(usize, usize, usize, usize)>> {
    let mut out: BTreeMap<u8, Vec<(usize, usize, usize, usize)>> = BTreeMap::new();
    let mut open: HashMap<(usize, usize, u8), usize> = HashMap::new();
    for y in 0..=h {
        let mut runs = Vec::new();
        if y < h {
            let row = &px[y * w..(y + 1) * w];
            let mut x = 0;
            while x < w {
                let c = row[x];
                let x0 = x;
                while x < w && row[x] == c {
                    x += 1;
                }
                if let Some(c) = c {
                    runs.push((x0, x - x0, c));
                }
            }
        }
        let closed: Vec<(usize, usize, u8)> = open.keys().filter(|k| !runs.contains(k)).copied().collect();
        for key in closed {
            let y0 = open.remove(&key).expect("open");
            out.entry(key.2).or_default().push((key.0, y0, key.1, y - y0));
        }
        for key in runs {
            open.entry(key).or_insert(y);
        }
    }
    for rs in out.values_mut() {
        rs.sort_unstable();
    }
    out
}

/// `svg.encode`: the SVG of a w×h grid of palette indices (None = transparent), drawn `scale` times larger, with the
/// alternative text and the provenance `meta` (a JSON object; its "format" is set to FORMAT).
pub fn encode(
    w: usize,
    h: usize,
    px: &[Option<u8>],
    palette_hex: &[String],
    scale: usize,
    alt: &str,
    meta: &Json,
) -> Vec<u8> {
    let title = if alt.is_empty() {
        "exactfig figure".to_string()
    } else {
        let first = alt.split(". ").next().expect("split gives one part at least");
        format!("{}.", first.trim_end_matches('.'))
    };
    let mut kv: Vec<(String, Json)> = match meta {
        Json::Obj(kv) => kv.iter().filter(|(k, _)| k != "format").cloned().collect(),
        _ => vec![],
    };
    kv.push(("format".into(), Json::Str(FORMAT.into())));
    let blob = json::dumps(&Json::Obj(kv), true).replace("]]>", "]]]]><![CDATA[>");
    let mut lines = vec![
        PROLOG.to_string(),
        format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {w} {h}\" \
             shape-rendering=\"crispEdges\" role=\"img\" aria-labelledby=\"t d\">",
            w * scale,
            h * scale
        ),
        format!("<title id=\"t\">{}</title>", esc(&title)),
        format!("<desc id=\"d\">{}</desc>", esc(alt)),
        format!("{META_OPEN}{blob}{META_CLOSE}"),
    ];
    for (c, rs) in rects(w, h, px) {
        let mut d = String::new();
        for (x, y, rw, rh) in rs {
            d += &format!("M{x} {y}h{rw}v{rh}h-{rw}z");
        }
        lines.push(format!("<path fill=\"{}\" d=\"{d}\"/>", palette_hex[c as usize]));
    }
    lines.push("</svg>".into());
    (lines.join("\n") + "\n").into_bytes()
}

/// What `decode` reads back.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    /// Size of the scaled picture.
    pub width: u64,
    pub height: u64,
    /// RGBA8 of the scaled picture, transparent pixels as 00000000.
    pub rgba: Vec<u8>,
    /// The provenance, as a JSON object with "format": FORMAT.
    pub meta: Json,
    pub alt: String,
}

/// A decimal number of 1 to 9 ASCII digits (the regexes' `[0-9]{1,9}`), and the rest of the text.
fn number(s: &str) -> Option<(u64, &str)> {
    let n = s.bytes().take_while(u8::is_ascii_digit).count();
    if n == 0 || n > 9 {
        return None;
    }
    Some((s[..n].parse().expect("digits"), &s[n..]))
}

/// `<svg …>` exactly as encode writes it: (width, height, viewBox width, viewBox height).
fn svg_element(line: &str) -> Option<[u64; 4]> {
    let s = line.strip_prefix("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"")?;
    let (big_w, s) = number(s)?;
    let (big_h, s) = number(s.strip_prefix("\" height=\"")?)?;
    let (w, s) = number(s.strip_prefix("\" viewBox=\"0 0 ")?)?;
    let (h, s) = number(s.strip_prefix(' ')?)?;
    (s == "\" shape-rendering=\"crispEdges\" role=\"img\" aria-labelledby=\"t d\">").then_some([big_w, big_h, w, h])
}

/// The text of `<tag id="i">…</tag>` when it holds no '<'.
fn element<'a>(line: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let inner = line.strip_prefix(open)?.strip_suffix(close)?;
    (!inner.contains('<')).then_some(inner)
}

/// A `<path>` exactly as encode writes it: its colour and its rectangles (x, y, width, height, the width written back).
fn path_element(line: &str) -> Option<([u8; 3], Vec<[u64; 5]>)> {
    let s = line.strip_prefix("<path fill=\"#")?;
    let hex = s.get(..6)?;
    if !hex.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return None;
    }
    let mut rgb = [0u8; 3];
    for (k, c) in rgb.iter_mut().enumerate() {
        *c = u8::from_str_radix(&hex[2 * k..2 * k + 2], 16).expect("hex");
    }
    let mut s = s[6..].strip_prefix("\" d=\"")?;
    let mut out = Vec::new();
    while let Some(rest) = s.strip_prefix('M') {
        let (x, r) = number(rest)?;
        let (y, r) = number(r.strip_prefix(' ')?)?;
        let (rw, r) = number(r.strip_prefix('h')?)?;
        let (rh, r) = number(r.strip_prefix('v')?)?;
        let (back, r) = number(r.strip_prefix("h-")?)?;
        s = r.strip_prefix('z')?;
        out.push([x, y, rw, rh, back]);
    }
    (s == "\"/>").then_some((rgb, out))
}

/// `svg.decode`: the picture, provenance and alternative text of an SVG that exactfig wrote; Python's message for
/// anything that is not exactly what `encode` writes.
pub fn decode(data: &[u8]) -> Result<Decoded, String> {
    let text = std::str::from_utf8(data).map_err(|_| "not an exactfig SVG (not UTF-8)".to_string())?;
    let lines: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
    if lines.len() < 6 || lines[0] != PROLOG || lines[lines.len() - 1] != "</svg>" {
        return Err("not an exactfig SVG (prolog or closing tag)".into());
    }
    let [big_w, big_h, w, h] =
        svg_element(lines[1]).ok_or("not an exactfig SVG (the <svg> element is not the one exactfig writes)")?;
    if w == 0 || h == 0 || big_w % w != 0 || big_h % h != 0 || big_w / w != big_h / h {
        return Err("not an exactfig SVG (width and height must be the viewBox times one integer scale)".into());
    }
    let scale = big_w / w;
    if big_w * big_h > MAX_PIXELS {
        return Err(format!("SVG of {big_w}x{big_h} pixels is larger than {MAX_PIXELS}"));
    }
    let title = element(lines[2], "<title id=\"t\">", "</title>");
    let desc = element(lines[3], "<desc id=\"d\">", "</desc>");
    let blob = lines[4]
        .strip_prefix(META_OPEN)
        .and_then(|s| s.strip_suffix(META_CLOSE));
    let (Some(_), Some(desc), Some(blob)) = (title, desc, blob) else {
        return Err("not an exactfig SVG (title, desc or metadata)".into());
    };
    let meta = dataio::parse_json(&blob.replace("]]]]><![CDATA[>", "]]>"), "the SVG's provenance")?;
    if !matches!(&meta, Json::Obj(_)) || meta.get("format") != Some(&Json::Str(FORMAT.into())) {
        return Err(format!("the SVG's provenance is not {FORMAT}"));
    }
    let alt = desc
        .replace("&quot;", "\"")
        .replace("&gt;", ">")
        .replace("&lt;", "<")
        .replace("&amp;", "&");
    let (w, h) = (w as usize, h as usize);
    let mut grid: Vec<Option<[u8; 3]>> = vec![None; w * h];
    for line in &lines[5..lines.len() - 1] {
        let Some((rgb, rs)) = path_element(line) else {
            let head: String = line.chars().take(60).collect();
            return Err(format!("not an exactfig SVG (unexpected element: {head})"));
        };
        for [x, y, rw, rh, back] in rs {
            if back != rw || rw < 1 || rh < 1 || x + rw > w as u64 || y + rh > h as u64 {
                return Err("not an exactfig SVG (a rectangle is malformed or outside the picture)".into());
            }
            for yy in y as usize..(y + rh) as usize {
                for xx in x as usize..(x + rw) as usize {
                    let cell = &mut grid[yy * w + xx];
                    if cell.is_some() {
                        return Err(format!("not an exactfig SVG (rectangles overlap at x={xx}, y={yy})"));
                    }
                    *cell = Some(rgb);
                }
            }
        }
    }
    let (bw, bh, k) = (big_w as usize, big_h as usize, scale as usize);
    let mut rgba = vec![0u8; bw * bh * 4];
    for yy in 0..bh {
        let row = (yy / k) * w;
        for xx in 0..bw {
            if let Some([r, g, b]) = grid[row + xx / k] {
                let i = (yy * bw + xx) * 4;
                rgba[i..i + 4].copy_from_slice(&[r, g, b, 255]);
            }
        }
    }
    Ok(Decoded {
        width: big_w,
        height: big_h,
        rgba,
        meta,
        alt,
    })
}
