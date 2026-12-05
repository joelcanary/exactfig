//! Palettes and palette lock: the Rust port of `exactfig/pixel/palette.py`.
//!
//! A generator never invents a colour: every opaque pixel is an index into a fixed palette. Colour distance is OKLab
//! (Björn Ottosson, 2020). The built-in palettes are made by code (OKLCh ramps with hue shifting) and frozen in hex; a
//! test checks that the builders below still produce them, which also checks this port of the builders and of `fmath`.
//!
//! Every expression keeps the order of operations of the Python source (`0.71 * k / 11` is `(0.71 · k) / 11`), Python's
//! `round` (ties to even), and Python's `max`/`min`, which return the first argument on a tie.

use crate::fmath as fm;
use crate::pystr::py_ascii;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct PaletteError(pub String);

impl fmt::Display for PaletteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PaletteError {}

fn py_max(a: f64, b: f64) -> f64 {
    if b > a {
        b
    } else {
        a
    }
}

fn py_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

// ------------------------------------------------------------------------------------------------ OKLab

/// sRGB byte (0..255) → linear light.
pub fn lin(c: f64) -> f64 {
    let c = c / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        fm::pow((c + 0.055) / 1.055, 2.4).expect("positive base")
    }
}

/// Linear light → sRGB in 0..255 (clamped).
pub fn srgb(c: f64) -> f64 {
    let c = if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * fm::pow(py_max(0.0, c), 1.0 / 2.4).expect("positive base") - 0.055
    };
    py_min(255.0, py_max(0.0, c * 255.0))
}

/// sRGB (0–255 per channel) → OKLab (L, a, b), with portable arithmetic.
pub fn oklab(rgb: [f64; 3]) -> [f64; 3] {
    let (r, g, b) = (lin(rgb[0]), lin(rgb[1]), lin(rgb[2]));
    let l = 0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b;
    let m = 0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b;
    let s = 0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b;
    let (l, m, s) = (fm::cbrt(l).unwrap(), fm::cbrt(m).unwrap(), fm::cbrt(s).unwrap());
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

fn cube(t: f64) -> f64 {
    t * t * t
}

/// OKLab → sRGB (0–255, clamped).
pub fn oklab_to_rgb(lab: [f64; 3]) -> [f64; 3] {
    let [ll, a, b] = lab;
    let l = cube(ll + 0.3963377774 * a + 0.2158037573 * b);
    let m = cube(ll - 0.1055613458 * a - 0.0638541728 * b);
    let s = cube(ll - 0.0894841775 * a - 1.2914855480 * b);
    [
        srgb(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
        srgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
        srgb(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
    ]
}

/// Perceptual difference of two RGB colours (OKLab distance).
pub fn delta_e(c1: [f64; 3], c2: [f64; 3]) -> f64 {
    fm::sqrt(fm::dist2(&oklab(c1), &oklab(c2)))
}

/// "#rrggbb" of an RGB triple (truncated toward zero, as Python's int()).
pub fn to_hex(rgb: [f64; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0] as i64, rgb[1] as i64, rgb[2] as i64)
}

/// RGB triple of "#rrggbb" (the "#" optional, as Python's lstrip).
pub fn from_hex(h: &str) -> Result<[u8; 3], PaletteError> {
    let t = h.trim_start_matches('#');
    if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(PaletteError(format!("bad colour {}: use #rrggbb", py_ascii(t))));
    }
    let p = |i: usize| u8::from_str_radix(&t[i..i + 2], 16).unwrap();
    Ok([p(0), p(2), p(4)])
}

fn rounded_hex(rgb: [f64; 3]) -> String {
    to_hex([
        rgb[0].round_ties_even(),
        rgb[1].round_ties_even(),
        rgb[2].round_ties_even(),
    ])
}

// ------------------------------------------------------------------------------------------------ builders

fn ramp_tones(hue_deg: f64, chroma: f64, n: usize, l_lo: f64, l_hi: f64, shift: f64) -> Vec<String> {
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let t = k as f64 / (n - 1) as f64;
        let l = l_lo + (l_hi - l_lo) * t;
        let c = chroma * (0.55 + 0.45 * fm::sin(fm::PI * (0.15 + 0.7 * t)).unwrap());
        let warm = 85.0;
        let side = if (hue_deg - warm).rem_euclid(360.0) < 180.0 {
            1.0
        } else {
            -1.0
        };
        let h = hue_deg + shift * (0.5 - t) * side;
        let (a, b) = (
            c * fm::cos(fm::radians(h)).unwrap(),
            c * fm::sin(fm::radians(h)).unwrap(),
        );
        out.push(rounded_hex(oklab_to_rgb([l, a, b])));
    }
    out
}

/// Named ramps in their order of definition (as a Python dict keeps them).
pub type Ramps = Vec<(String, Vec<usize>)>;

const MF32_RAMPS: [(&str, f64, f64); 6] = [
    ("stone", 60.0, 0.025),
    ("moss", 135.0, 0.11),
    ("sea", 235.0, 0.10),
    ("ember", 35.0, 0.15),
    ("sun", 85.0, 0.13),
    ("dusk", 305.0, 0.10),
];

/// 6 ramps of 5 tones, plus ink and bone: 32 colours.
pub fn build_mf32() -> (Vec<String>, Ramps) {
    let mut colors = Vec::new();
    let mut ramps: Ramps = Vec::new();
    let ink = rounded_hex(oklab_to_rgb([0.18, 0.01, -0.025]));
    let bone = rounded_hex(oklab_to_rgb([0.96, 0.002, 0.015]));
    colors.push(ink);
    for (name, hue, chroma) in MF32_RAMPS {
        let start = colors.len();
        colors.extend(ramp_tones(hue, chroma, 5, 0.30, 0.90, 28.0));
        ramps.push((name.to_string(), (start..start + 5).collect()));
    }
    colors.push(bone);
    let last = colors.len() - 1;
    let stone = ramps[0].1.clone();
    ramps.push(("ink".into(), vec![0]));
    ramps.push(("bone".into(), vec![last]));
    let mut grey = vec![0];
    grey.extend(stone);
    grey.push(last);
    ramps.push(("grey".into(), grey));
    (colors, ramps)
}

/// 4 greenish tones of a classic pocket screen.
pub fn build_mono4() -> (Vec<String>, Ramps) {
    (
        ramp_tones(125.0, 0.06, 4, 0.25, 0.85, 10.0),
        vec![("all".into(), vec![0, 1, 2, 3])],
    )
}

fn oklch(l: f64, c: f64, h: f64) -> String {
    rounded_hex(oklab_to_rgb([
        l,
        c * fm::cos(fm::radians(h)).unwrap(),
        c * fm::sin(fm::radians(h)).unwrap(),
    ]))
}

const SCI_SEQ_CHROMA: [f64; 12] = [
    0.110, 0.110, 0.093, 0.078, 0.077, 0.083, 0.097, 0.110, 0.110, 0.110, 0.110, 0.110,
];
const SCI_DIV_CHROMA: [f64; 11] = [
    0.124, 0.104, 0.078, 0.052, 0.026, 0.0, 0.026, 0.052, 0.078, 0.104, 0.124,
];

/// The palette for data (53 colours): seq, div, grey, ink, paper, mark, cyc, then "all" (the first 46), then cat.
pub fn build_sci() -> (Vec<String>, Ramps) {
    let mut colors: Vec<String> = Vec::new();
    let mut ramps: Ramps = Vec::new();
    let ramp = |name: &str, tones: Vec<String>, colors: &mut Vec<String>, ramps: &mut Ramps| {
        let start = colors.len();
        let n = tones.len();
        colors.extend(tones);
        ramps.push((name.into(), (start..start + n).collect()));
    };
    ramp(
        "seq",
        (0..12)
            .map(|k| {
                let kf = k as f64;
                oklch(0.22 + 0.71 * kf / 11.0, SCI_SEQ_CHROMA[k], 285.0 - 185.0 * kf / 11.0)
            })
            .collect(),
        &mut colors,
        &mut ramps,
    );
    ramp(
        "div",
        (0..11)
            .map(|k| {
                let x = (2 * k) as f64 / 10.0 - 1.0;
                oklch(
                    0.42 + 0.51 * (1.0 - x.abs()),
                    SCI_DIV_CHROMA[k],
                    if k < 5 { 255.0 } else { 30.0 },
                )
            })
            .collect(),
        &mut colors,
        &mut ramps,
    );
    ramp(
        "grey",
        (0..8).map(|k| oklch(0.15 + 0.82 * k as f64 / 7.0, 0.0, 0.0)).collect(),
        &mut colors,
        &mut ramps,
    );
    ramp("ink", vec![oklch(0.12, 0.0, 0.0)], &mut colors, &mut ramps);
    ramp("paper", vec![oklch(0.995, 0.0, 0.0)], &mut colors, &mut ramps);
    ramp("mark", vec![oklch(0.62, 0.20, 350.0)], &mut colors, &mut ramps);
    ramp(
        "cyc",
        (0..12).map(|k| oklch(0.72, 0.10, 30.0 * k as f64)).collect(),
        &mut colors,
        &mut ramps,
    );
    ramps.push(("all".into(), (0..colors.len()).collect()));
    let cat = [
        "#e69f00", "#56b4e9", "#009e73", "#f0e442", "#0072b2", "#d55e00", "#cc79a7",
    ];
    ramp(
        "cat",
        cat.iter().map(|s| s.to_string()).collect(),
        &mut colors,
        &mut ramps,
    );
    (colors, ramps)
}

pub const MF32: [&str; 32] = [
    "#120f1d", "#362b26", "#605249", "#8c7d72", "#b8ab9f", "#e6dcd1", "#023914", "#30632b", "#638f49", "#9bbb73",
    "#d5e7a9", "#062f52", "#195a84", "#3a89b3", "#69badd", "#a6eaff", "#5a0613", "#932c25", "#c9593d", "#f78e64",
    "#ffc89b", "#3b2d00", "#6d5100", "#a37800", "#d8a44c", "#ffd395", "#2f2550", "#5c4982", "#8e70b0", "#c29dd9",
    "#f4cffe", "#f7f1e7",
];
pub const MONO4: [&str; 4] = ["#1a260d", "#4d5b37", "#88956e", "#cad3b2"];
pub const SCI: [&str; 53] = [
    "#1a084a", "#14225f", "#0a3b69", "#13526f", "#1a677a", "#217e83", "#279589", "#44ab88", "#74bd85", "#a1ce84",
    "#cedc87", "#f9ea92", "#124c8e", "#3d6ba4", "#678ab6", "#91a9c7", "#bcc8d8", "#e8e8e8", "#d7c1bd", "#c59b93",
    "#b2756b", "#9c5045", "#832b20", "#0b0b0b", "#262626", "#434343", "#636363", "#868686", "#a9a9a9", "#cecece",
    "#f5f5f5", "#060606", "#fdfdfd", "#d84497", "#d88aa2", "#dc8c7f", "#d39562", "#bda257", "#9cae65", "#75b683",
    "#52b9a7", "#4ab6c7", "#67addd", "#8ca2e4", "#ae96da", "#c88ec3", "#e69f00", "#56b4e9", "#009e73", "#f0e442",
    "#0072b2", "#d55e00", "#cc79a7",
];

/// The names of the built-in palettes, in their order.
pub fn builtin_names() -> Vec<&'static str> {
    vec!["mf32", "mono4", "sci"]
}

// ------------------------------------------------------------------------------------------------ Palette

/// An ordered list of distinct colours with named ramps (lists of indices) and an OKLab nearest-colour search.
#[derive(Debug, Clone)]
pub struct Palette {
    pub name: String,
    pub hex: Vec<String>,
    pub rgb: Vec<[u8; 3]>,
    pub lab: Vec<[f64; 3]>,
    pub ramps: Ramps,
}

impl Palette {
    pub fn new(name: &str, colors: &[String], ramps: Option<Ramps>) -> Result<Palette, PaletteError> {
        if colors.is_empty() || colors.len() > 256 {
            return Err(PaletteError("a palette has 1..256 colours".into()));
        }
        let mut hex = Vec::with_capacity(colors.len());
        for c in colors {
            let v = from_hex(c)?;
            hex.push(format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2]));
        }
        let mut seen = std::collections::HashSet::new();
        if !hex.iter().all(|h| seen.insert(h.clone())) {
            return Err(PaletteError(format!("palette {name}: repeated colour")));
        }
        let rgb: Vec<[u8; 3]> = hex.iter().map(|h| from_hex(h).unwrap()).collect();
        let lab = rgb
            .iter()
            .map(|c| oklab([c[0] as f64, c[1] as f64, c[2] as f64]))
            .collect();
        let ramps = ramps.unwrap_or_else(|| vec![("all".into(), (0..colors.len()).collect())]);
        for (k, v) in &ramps {
            if v.is_empty() || v.iter().any(|&i| i >= colors.len()) {
                return Err(PaletteError(format!("palette {name}: ramp {k} out of range")));
            }
        }
        Ok(Palette {
            name: name.into(),
            hex,
            rgb,
            lab,
            ramps,
        })
    }

    pub fn len(&self) -> usize {
        self.hex.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hex.is_empty()
    }

    pub fn ramp(&self, name: &str) -> Result<&[usize], PaletteError> {
        match self.ramps.iter().find(|(k, _)| k == name) {
            Some((_, v)) => Ok(v),
            None => {
                let has: Vec<&str> = self.ramps.iter().map(|(k, _)| k.as_str()).collect();
                Err(PaletteError(format!(
                    "palette {} has no ramp {} (has: {})",
                    self.name,
                    py_ascii(name),
                    has.join(", ")
                )))
            }
        }
    }

    /// Index of the colour nearest to the eye (OKLab), optionally among `among` only; ties go to the lower index.
    pub fn nearest(&self, rgb: [f64; 3], among: Option<&[usize]>) -> usize {
        let lab = oklab(rgb);
        let all: Vec<usize>;
        let idx: &[usize] = match among {
            Some(a) if !a.is_empty() => a,
            _ => {
                all = (0..self.hex.len()).collect();
                &all
            }
        };
        let mut best = (f64::INFINITY, usize::MAX);
        for &i in idx {
            let d = fm::dist2(&self.lab[i], &lab);
            if d < best.0 || (d == best.0 && i < best.1) {
                best = (d, i);
            }
        }
        best.1
    }
}

/// A built-in palette (frozen colours, ramps from its builder).
pub fn builtin(name: &str) -> Result<Palette, PaletteError> {
    let (frozen, ramps): (Vec<String>, Ramps) = match name {
        "mf32" => (MF32.iter().map(|s| s.to_string()).collect(), build_mf32().1),
        "mono4" => (MONO4.iter().map(|s| s.to_string()).collect(), build_mono4().1),
        "sci" => (SCI.iter().map(|s| s.to_string()).collect(), build_sci().1),
        _ => {
            return Err(PaletteError(format!(
                "unknown palette {} (built-in: {})",
                py_ascii(name),
                builtin_names().join(", ")
            )))
        }
    };
    Palette::new(name, &frozen, Some(ramps))
}
