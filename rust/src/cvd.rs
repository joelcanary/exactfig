//! Colour vision deficiency: which colours of a figure run together, as `exactfig/pixel/cvd.py` measures it.
//!
//! The three dichromacies are simulated with the severity-1.0 matrices of Machado, Oliveira and Fernandes (2009),
//! "A Physiologically-based Model for Simulation of Color Vision Deficiency", IEEE TVCG 15(6), 1291–1298,
//! doi:10.1109/TVCG.2009.113, applied to linear sRGB; two colours are as far apart as their OKLab distance.

use crate::palette::{delta_e, lin, srgb};

/// severity 1.0, rows sum to 1 so white and greys are unchanged
const MACHADO: [(&str, [[f64; 3]; 3]); 3] = [
    (
        "protan",
        [
            [0.152286, 1.052583, -0.204868],
            [0.114503, 0.786281, 0.099216],
            [-0.003882, -0.048116, 1.051998],
        ],
    ),
    (
        "deutan",
        [
            [0.367322, 0.860646, -0.227968],
            [0.280085, 0.672501, 0.047413],
            [-0.011820, 0.042940, 0.968881],
        ],
    ),
    (
        "tritan",
        [
            [1.255528, -0.076749, -0.178779],
            [-0.078411, 0.930809, 0.147602],
            [0.004733, 0.691367, 0.303900],
        ],
    ),
];

/// The visions compared, in the order a report gives them.
pub const VISIONS: [&str; 4] = ["normal", "protan", "deutan", "tritan"];

/// An sRGB colour (0–255 per channel) as a dichromat of this kind would see it, as sRGB 0–255.
pub fn simulate(rgb: [f64; 3], vision: &str) -> [f64; 3] {
    let Some((_, m)) = MACHADO.iter().find(|(v, _)| *v == vision) else {
        return rgb;
    };
    let l = [lin(rgb[0]), lin(rgb[1]), lin(rgb[2])];
    let mut out = [0.0; 3];
    for (o, row) in out.iter_mut().zip(m) {
        let v = row[0] * l[0] + row[1] * l[1] + row[2] * l[2];
        let up = if 0.0 < v { v } else { 0.0 }; // max(0.0, v), then min(1.0, …), as Python writes it
        *o = srgb(if up < 1.0 { up } else { 1.0 });
    }
    out
}

/// One vision's result: the closest pair (distance, i, j) and every pair closer than the threshold, closest first.
pub struct Audit {
    pub closest: Option<(f64, usize, usize)>,
    pub below: Vec<(f64, usize, usize)>,
}

/// `cvd.audit`: for each vision, the closest pair of `colours` and the pairs closer than `minimum`.
pub fn audit(colours: &[[f64; 3]], minimum: f64) -> Vec<(&'static str, Audit)> {
    VISIONS
        .iter()
        .map(|&v| {
            let s: Vec<[f64; 3]> = colours.iter().map(|&c| simulate(c, v)).collect();
            let mut pairs = Vec::new();
            for i in 0..s.len() {
                for j in i + 1..s.len() {
                    pairs.push((delta_e(s[i], s[j]), i, j));
                }
            }
            // Python sorts the tuples: by distance, then i, then j (no NaN arises from colours in 0..255)
            pairs.sort_by(|a, b| a.partial_cmp(b).expect("finite"));
            let below = pairs.iter().copied().filter(|p| p.0 < minimum).collect();
            (
                v,
                Audit {
                    closest: pairs.first().copied(),
                    below,
                },
            )
        })
        .collect()
}
