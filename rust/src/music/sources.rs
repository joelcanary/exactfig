//! The mathematical sources of the music, as `exactfig/music/sources.py`: each gives the scale degrees of the melody's
//! structural notes (one per strong beat) and, for some, a layer of bells that draws the structure, percussion,
//! dynamics per bar and which layers sound in each bar. Every float operation is done in Python's order, one rounding
//! each, with the portable functions of [`crate::fmath`]; so every source gives the bits Python gives.

use crate::bigint::BigInt;
use crate::fmath as fm;
use crate::json::Json;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::f64::consts::PI;

/// What a source gives (`dict` in Python; empty `feature`/`perc` and `None` stand for absent keys).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Src {
    pub skeleton: Vec<i64>,
    /// (time in bars, index of the chord note).
    pub feature: Vec<(f64, i64)>,
    /// (time in bars, General MIDI percussion note, velocity).
    pub perc: Vec<(f64, i64, i64)>,
    pub dynamics: Option<Vec<f64>>,
    pub mask_acc: Option<Vec<bool>>,
    pub mask_bass: Option<Vec<bool>>,
    pub mask_feature: Option<Vec<bool>>,
}

/// The names of the sources, in the order of `SOURCES` (the schema's choices).
pub const NAMES: [&str; 57] = [
    "pisano",
    "phyllotaxis",
    "silver",
    "tides",
    "gould",
    "bresenham",
    "thue_morse",
    "fifths",
    "koch",
    "heat",
    "bessel",
    "logistic",
    "lissajous",
    "kepler",
    "zeta",
    "primes",
    "pendulum",
    "coupled",
    "still_lifes",
    "ulam",
    "cantor",
    "hilbert",
    "lo_shu",
    "lsystem",
    "mandel_pi",
    "harmonics",
    "b37_glider",
    "farey",
    "tetractys",
    "lorenz",
    "fourier_square",
    "dihedral",
    "sieve",
    "mobius",
    "gray",
    "catalan",
    "quadratic_residues",
    "pi_base7",
    "e_fraction",
    "token_bucket",
    "ghz",
    "conway_glider",
    "replicator",
    "divisors12",
    "lunar",
    "triples",
    "free_fall",
    "swells",
    "nautilus",
    "barnsley",
    "sandpile",
    "three_body",
    "quasicrystal",
    "dark_matter",
    "coastline",
    "menger",
    "packard",
];

/// One keyword argument of a source: (name, kind, low, high), the bounds as Python prints them.
type Arg = (&'static str, &'static str, &'static str, &'static str);

/// `ARGS`: the keyword arguments each source takes.
const ARGS: [(&str, &[Arg]); 10] = [
    ("pisano", &[("m", "int", "1", "1000"), ("start", "int", "0", "100000")]),
    ("phyllotaxis", &[("alpha", "float", "0", "1")]),
    ("bresenham", &[("k", "int", "0", "64"), ("m", "int", "1", "64")]),
    ("koch", &[("level", "int", "0", "5")]),
    ("kepler", &[("e", "float", "0", "0.95")]),
    ("token_bucket", &[("C", "float", "0", "64"), ("r", "float", "0", "8")]),
    ("free_fall", &[("g", "float", "0.1", "100")]),
    ("nautilus", &[("turns", "int", "1", "16")]),
    ("sandpile", &[("n", "int", "1", "64")]),
    ("packard", &[("gens", "int", "1", "128")]),
];

/// `check_args`: every argument one the source takes, of its kind and in its range, or Python's message. Returns the
/// arguments as numbers (ints exactly, as their own value).
pub fn check_args(source: &str, args: &Json) -> Result<Vec<(String, f64)>, String> {
    let spec: &[(&str, &str, &str, &str)] = ARGS.iter().find(|(s, _)| *s == source).map_or(&[], |(_, a)| a);
    let Json::Obj(kv) = args else {
        return Err("args must be an object".into());
    };
    let mut out = Vec::new();
    for (name, v) in kv {
        let Some(&(_, kind, lo, hi)) = spec.iter().find(|(n, ..)| n == name) else {
            let takes = if spec.is_empty() {
                "it takes none".to_string()
            } else {
                format!("it takes {}", spec.iter().map(|a| a.0).collect::<Vec<_>>().join(", "))
            };
            return Err(format!(
                "source {source} takes no argument {} ({takes})",
                crate::pystr::py_ascii(name)
            ));
        };
        let (lo_f, hi_f): (f64, f64) = (lo.parse().unwrap(), hi.parse().unwrap());
        let x = match v {
            Json::Int(t) => t.parse::<i64>().ok().map(|i| i as f64),
            Json::Float(x) if kind == "float" => Some(*x),
            _ => None,
        };
        match x {
            Some(x) if lo_f <= x && x <= hi_f => out.push((name.clone(), x)),
            _ => {
                return Err(format!(
                    "source {source}: argument {name} = {} is not a valid {kind} in [{lo}, {hi}]",
                    v.py_ascii()
                ))
            }
        }
    }
    Ok(out)
}

fn arg(args: &[(String, f64)], name: &str, default: f64) -> f64 {
    args.iter().find(|(n, _)| n == name).map_or(default, |(_, v)| *v)
}

// ------------------------------------------------------------------------------------------------ Python's arithmetic

/// `round(x)` of a float: halves to the even neighbour.
pub fn py_round(x: f64) -> i64 {
    let f = x.floor();
    let d = x - f;
    if d > 0.5 || (d == 0.5 && (f as i64).rem_euclid(2) == 1) {
        f as i64 + 1
    } else {
        f as i64
    }
}

/// `x % y` of floats: the sign of the divisor.
pub fn py_mod(x: f64, y: f64) -> f64 {
    let m = x % y;
    if m != 0.0 {
        if (y < 0.0) != (m < 0.0) {
            m + y
        } else {
            m
        }
    } else {
        0.0f64.copysign(y)
    }
}

fn sin(x: f64) -> f64 {
    fm::sin(x).expect("finite angle")
}

fn cos(x: f64) -> f64 {
    fm::cos(x).expect("finite angle")
}

fn log2(x: f64) -> f64 {
    fm::log2(x).expect("positive")
}

fn pow(x: f64, y: f64) -> f64 {
    fm::pow(x, y).expect("in range")
}

/// `i / j` of two ints: their quotient rounded once.
fn div(i: i64, j: i64) -> f64 {
    i as f64 / j as f64
}

fn phi() -> f64 {
    (1.0 + fm::sqrt(5.0)) / 2.0
}

fn cyc(seq: &[i64], n: usize) -> Vec<i64> {
    (0..n).map(|i| seq[i % seq.len()]).collect()
}

fn isqrt(n: i64) -> i64 {
    let mut r = (n as f64).sqrt() as i64;
    while r * r > n {
        r -= 1;
    }
    while (r + 1) * (r + 1) <= n {
        r += 1;
    }
    r
}

/// The primes up to n.
pub fn primes_upto(n: usize) -> Vec<i64> {
    let mut s = vec![true; n + 1];
    s[0] = false;
    if n >= 1 {
        s[1] = false;
    }
    let mut p = 2;
    while p * p <= n {
        if s[p] {
            let mut q = p * p;
            while q <= n {
                s[q] = false;
                q += p;
            }
        }
        p += 1;
    }
    (0..=n).filter(|&i| s[i]).map(|i| i as i64).collect()
}

pub fn is_prime(n: i64) -> bool {
    n > 1 && (2..=isqrt(n)).all(|p| n % p != 0)
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 {
        a.abs()
    } else {
        gcd(b, a % b)
    }
}

fn comb(n: i64, k: i64) -> i64 {
    let mut c = 1i64;
    for i in 0..k {
        c = c * (n - i) / (i + 1);
    }
    c
}

fn xorshift(s: &mut u32) -> u32 {
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    *s
}

/// Nearest degree of a major scale to `s` semitones (the `deg` of bessel, harmonics, fourier_square).
fn major_degree(s: f64) -> i64 {
    const MAJOR: [i64; 7] = [0, 2, 4, 5, 7, 9, 11];
    let r0 = py_round(s);
    let (o, r) = (r0.div_euclid(12), r0.rem_euclid(12));
    let mut best = 0;
    for (k, &m) in MAJOR.iter().enumerate().take(7).skip(1) {
        if (m - r).abs() < (MAJOR[best] - r).abs() {
            best = k;
        }
    }
    7 * o + best as i64
}

fn sk(skeleton: Vec<i64>) -> Src {
    Src {
        skeleton,
        ..Src::default()
    }
}

fn skf(skeleton: Vec<i64>, feature: Vec<(f64, i64)>) -> Src {
    Src {
        skeleton,
        feature,
        ..Src::default()
    }
}

fn sort_feat(f: &mut [(f64, i64)]) {
    f.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.1.cmp(&b.1)));
}

// ------------------------------------------------------------------------------------------- numbers and proportions

fn pisano(slots: usize, m: i64, start: i64) -> Src {
    let (mut a, mut b) = (0i64, 1i64);
    for _ in 0..start {
        (a, b) = (b, (a + b) % m);
    }
    let mut out = Vec::with_capacity(slots);
    for _ in 0..slots {
        out.push(a % 7);
        (a, b) = (b, (a + b) % m);
    }
    sk(out)
}

fn phyllotaxis(slots: usize, bars: usize, alpha: f64) -> Src {
    let s = (0..slots)
        .map(|k| (7.0 * py_mod(k as f64 * alpha, 1.0)).trunc() as i64)
        .collect();
    let mut feat = Vec::new();
    for k in 0..bars * 2 {
        let f = py_mod(k as f64 * alpha, 1.0);
        if f < 3.0 / 7.0 {
            feat.push((k as f64 / 2.0, (4.0 * f).trunc() as i64));
        }
    }
    skf(s, feat)
}

// -------------------------------------------------------------------------------- waves, recurrences and curves

fn tides(slots: usize, bars: usize) -> Src {
    let s = (0..slots)
        .map(|i| {
            let t = div((i * bars) as i64, slots as i64);
            let h = cos(2.0 * PI * t / 12.42) + 0.46 * cos(2.0 * PI * t / 12.0);
            py_round(2.0 + 2.2 * h)
        })
        .collect();
    let dynamics = (0..bars)
        .map(|b| {
            let b = b as f64;
            0.5 + 0.35 * (cos(2.0 * PI * b / 12.42) + 0.46 * cos(2.0 * PI * b / 12.0)) / 1.46
        })
        .collect();
    Src {
        skeleton: s,
        dynamics: Some(dynamics),
        ..Src::default()
    }
}

fn gould(slots: usize, bars: usize) -> Src {
    let s = (0..slots).map(|r| (r as u64).count_ones() as i64).collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        let n = (b % 8) as i64;
        for k in 0..=n {
            if comb(n, k) % 2 == 1 {
                feat.push((b as f64 + k as f64 / 8.0, k % 4));
            }
        }
    }
    skf(s, feat)
}

fn bresenham(slots: usize, bars: usize, k: i64, m: i64) -> Src {
    let s = (0..slots as i64).map(|i| (i * k) / m).collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        for i in 0..8i64 {
            if (i * k) % m < k {
                feat.push((b as f64 + i as f64 / 8.0, i % 3));
            }
        }
    }
    skf(s, feat)
}

fn thue_morse(slots: usize) -> Src {
    let motif = [0, 2, 1, 3];
    sk((0..slots)
        .map(|i| {
            let t = ((i / 4) as u64).count_ones() % 2;
            if t == 0 {
                motif[i % 4]
            } else {
                4 - motif[i % 4]
            }
        })
        .collect())
}

fn fifths(slots: usize) -> Src {
    sk((0..slots as i64).map(|i| (3 * i) % 7).collect())
}

fn koch_turns(l: u32) -> Vec<i64> {
    if l == 0 {
        return vec![];
    }
    let sub = koch_turns(l - 1);
    let mut out = sub.clone();
    out.push(60);
    out.extend(&sub);
    out.push(-120);
    out.extend(&sub);
    out.push(60);
    out.extend(&sub);
    out
}

fn koch(slots: usize, level: i64) -> Src {
    let turns = koch_turns(level as u32);
    let (mut y, mut ang) = (0.0f64, 0.0f64);
    let mut ys = vec![0.0f64];
    for t in std::iter::once(0).chain(turns) {
        ang += t as f64;
        y += sin(fm::radians(ang));
        ys.push(y);
    }
    let mut top = ys[0];
    for &v in &ys[1..] {
        if v > top {
            top = v;
        }
    }
    if top == 0.0 {
        top = 1.0;
    }
    let vals: Vec<i64> = ys.iter().map(|&v| py_round(6.0 * v / top)).collect();
    sk(cyc(&vals, slots))
}

fn heat(slots: usize) -> Src {
    let mut u: Vec<f64> = primes_upto(60)[..8].iter().map(|p| (p % 7) as f64).collect();
    let n = u.len();
    let mut s = Vec::new();
    while s.len() < slots {
        s.extend(u.iter().map(|&v| py_round(v)));
        u = (0..n)
            .map(|i| u[i] + 0.25 * (u[(i + n - 1) % n] - 2.0 * u[i] + u[(i + 1) % n]))
            .collect();
    }
    s.truncate(slots);
    sk(s)
}

const BESSEL_ZEROS: [f64; 10] = [
    2.404826, 3.831706, 5.135622, 5.520078, 6.380162, 7.015587, 7.588342, 8.417244, 8.653728, 8.771484,
];

fn bessel(slots: usize, bars: usize) -> Src {
    let semis: Vec<f64> = BESSEL_ZEROS.iter().map(|z| 12.0 * log2(z / BESSEL_ZEROS[0])).collect();
    let mut arch: Vec<i64> = semis[..6].iter().map(|&s| major_degree(s)).collect();
    arch.extend([4, 3, 2, 1].iter().map(|&i| major_degree(semis[i])));
    let mut feat = Vec::new();
    for b in 0..bars {
        for i in 0..4 {
            if (b * 4 + i) % 3 != 2 {
                feat.push((b as f64 + i as f64 / 4.0, ((b + i) % 4) as i64));
            }
        }
    }
    skf(cyc(&arch, slots), feat)
}

fn logistic(slots: usize) -> Src {
    let per = (slots / 4).max(1);
    let mut s = Vec::new();
    for r in [3.2, 3.5, 3.56, 3.5] {
        let mut x = 0.5f64;
        for _ in 0..500 {
            x = r * x * (1.0 - x);
        }
        for _ in 0..per {
            x = r * x * (1.0 - x);
            s.push(((7.0 * x).trunc() as i64).rem_euclid(7));
        }
    }
    sk(cyc(&s, slots))
}

fn lissajous(slots: usize, bars: usize) -> Src {
    let s = (0..slots)
        .map(|i| py_round(3.0 + 3.0 * sin(6.0 * PI * i as f64 / 16.0)))
        .collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        for k in 0..3 {
            feat.push((b as f64 + k as f64 / 3.0, 2));
        }
    }
    for b in 0..bars {
        for k in 0..2 {
            feat.push((b as f64 + k as f64 / 2.0, 0));
        }
    }
    sort_feat(&mut feat);
    skf(s, feat)
}

fn kepler(slots: usize, e: f64) -> Src {
    let per = 16;
    let s = (0..slots)
        .map(|i| {
            let m = 2.0 * PI * (i % per) as f64 / per as f64;
            let mut en = m;
            for _ in 0..30 {
                en -= (en - e * sin(en) - m) / (1.0 - e * cos(en));
            }
            let nu = 2.0 * fm::atan2(fm::sqrt(1.0 + e) * sin(en / 2.0), fm::sqrt(1.0 - e) * cos(en / 2.0));
            py_round(7.0 * py_mod(nu, 2.0 * PI) / (2.0 * PI)).rem_euclid(7)
        })
        .collect();
    sk(s)
}

// ------------------------------------------------------------------------------------------- analysis and physics

const ZETA: [f64; 16] = [
    14.134725, 21.022040, 25.010858, 30.424876, 32.935062, 37.586178, 40.918719, 43.327073, 48.005151, 49.773832,
    52.970321, 56.446248, 59.347044, 60.831779, 65.112544, 67.079811,
];

fn zeta(slots: usize) -> Src {
    let z: Vec<i64> = ZETA.iter().map(|g| (g.trunc() as i64) % 7).collect();
    sk(cyc(&z, slots))
}

fn primes(slots: usize, bars: usize) -> Src {
    let ps = primes_upto(2000);
    let s = ps[..slots].iter().map(|p| p % 7).collect();
    let mut feat = Vec::new();
    let mut t = 0.0f64;
    for w in ps.windows(2) {
        if t >= bars as f64 {
            break;
        }
        feat.push((t, ((w[1] - w[0]) / 2) % 4));
        t += (w[1] - w[0]) as f64 / 16.0;
    }
    skf(s, feat)
}

fn pendulum(slots: usize) -> Src {
    sk((0..slots)
        .map(|i| py_round(4.0 + 3.0 * cos(2.0 * PI * i as f64 / 4.0)))
        .collect())
}

fn coupled(slots: usize, bars: usize) -> Src {
    let (w1, w2) = (2.0 * PI / 4.0, 2.0 * PI / 4.5);
    let s = (0..slots)
        .map(|i| py_round(3.0 + 1.6 * (cos(w1 * i as f64) + cos(w2 * i as f64))))
        .collect();
    let dynamics = (0..bars)
        .map(|b| 0.35 + 0.6 * cos((w2 - w1) * b as f64).abs())
        .collect();
    Src {
        skeleton: s,
        dynamics: Some(dynamics),
        ..Src::default()
    }
}

type Cells = &'static [(i64, i64)];

const STILL_LIFES: [Cells; 8] = [
    &[(0, 0), (1, 0), (0, 1), (1, 1)],
    &[(1, 0), (0, 1), (2, 1), (1, 2)],
    &[(0, 0), (1, 0), (0, 1), (2, 1), (1, 2)],
    &[(1, 0), (2, 0), (0, 1), (3, 1), (1, 2), (2, 2)],
    &[(0, 0), (1, 0), (0, 1), (2, 1), (1, 2), (2, 2)],
    &[(1, 0), (2, 0), (0, 1), (3, 1), (1, 2), (3, 2), (2, 3)],
    &[(0, 0), (1, 0), (0, 1), (2, 1), (1, 2), (3, 2), (2, 3)],
    &[(1, 0), (2, 0), (0, 1), (3, 1), (0, 2), (3, 2), (1, 3), (2, 3)],
];

fn still_lifes(slots: usize, bars: usize) -> Src {
    let mut feat = Vec::new();
    for b in 0..bars {
        let mut cells = STILL_LIFES[b % 8].to_vec();
        cells.sort();
        for (x, y) in cells {
            feat.push((b as f64 + x as f64 / 4.0 + y as f64 / 16.0, y));
        }
    }
    let s = (0..slots)
        .map(|i| STILL_LIFES[(i / 2) % 8].len() as i64 - 4 + (i % 2) as i64 * 2)
        .collect();
    skf(s, feat)
}

/// Coordinates of n on the Ulam spiral (1 at the centre).
pub fn ulam_xy(n: i64) -> (i64, i64) {
    if n == 1 {
        return (0, 0);
    }
    let k = ((fm::sqrt(n as f64) - 1.0) / 2.0).ceil() as i64;
    let mut t = 2 * k + 1;
    let mut m = t * t;
    t -= 1;
    if n >= m - t {
        return (k - (m - n), -k);
    }
    m -= t;
    if n >= m - t {
        return (-k, -k + (m - n));
    }
    m -= t;
    if n >= m - t {
        return (-k + (m - n), k);
    }
    (k, k - (m - n - t))
}

fn ulam(slots: usize, bars: usize) -> Src {
    let mut feat = Vec::new();
    for i in 0..bars * 8 {
        let n = i as i64 + 1;
        if is_prime(n) {
            let (x, y) = ulam_xy(n);
            feat.push((i as f64 / 8.0, (x + y).rem_euclid(4)));
        }
    }
    let ps = primes_upto(5000);
    let s = ps[..slots]
        .iter()
        .map(|&p| {
            let (x, y) = ulam_xy(p);
            (x + y).rem_euclid(7)
        })
        .collect();
    skf(s, feat)
}

fn cantor_fn(mut x: f64) -> f64 {
    let (mut y, mut scale) = (0.0f64, 0.5f64);
    for _ in 0..12 {
        x *= 3.0;
        let d = x.trunc() as i64;
        x -= d as f64;
        if d == 1 {
            return y + scale;
        }
        y += scale * (d / 2) as f64;
        scale /= 2.0;
    }
    y
}

fn cantor(slots: usize, bars: usize) -> Src {
    let s = (0..slots)
        .map(|i| py_round(7.0 * cantor_fn(div(i as i64, slots as i64))))
        .collect();
    let pts = [0i64, 2, 6, 8, 18, 20, 24, 26];
    let mut feat = Vec::new();
    for blk in 0..bars / 2 {
        for &p in &pts {
            feat.push(((2 * blk) as f64 + (2 * p) as f64 / 27.0, (p / 3) % 4));
        }
    }
    skf(s, feat)
}

// ------------------------------------------------------------------------------------------- plane-filling curves

/// Position (x, y) of index d along the Hilbert curve of the given order.
pub fn hilbert_d2xy(order: u32, d: i64) -> (i64, i64) {
    let n = 1i64 << order;
    let (mut x, mut y) = (0i64, 0i64);
    let (mut s, mut t) = (1i64, d);
    while s < n {
        let rx = 1 & (t / 2);
        let ry = 1 & (t ^ rx);
        if ry == 0 {
            if rx == 1 {
                x = s - 1 - x;
                y = s - 1 - y;
            }
            std::mem::swap(&mut x, &mut y);
        }
        x += s * rx;
        y += s * ry;
        t /= 4;
        s *= 2;
    }
    (x, y)
}

fn hilbert(slots: usize) -> Src {
    let v: Vec<i64> = (0..64)
        .map(|d| {
            let (x, y) = hilbert_d2xy(3, d);
            x + y
        })
        .collect();
    sk(cyc(&v, slots))
}

fn lo_shu(slots: usize, bars: usize) -> Src {
    let sq = [[4i64, 9, 2], [3, 5, 7], [8, 1, 6]];
    let mut lines: Vec<[i64; 3]> = sq.to_vec();
    for c in 0..3 {
        lines.push([sq[0][c], sq[1][c], sq[2][c]]);
    }
    lines.push([sq[0][0], sq[1][1], sq[2][2]]);
    lines.push([sq[0][2], sq[1][1], sq[2][0]]);
    let seq: Vec<i64> = lines.iter().flat_map(|l| l.iter().map(|v| v - 1)).collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        for (k, &v) in lines[b % 8].iter().enumerate() {
            feat.push((b as f64 + k as f64 / 3.0, (v - 1) % 4));
        }
    }
    skf(cyc(&seq, slots), feat)
}

fn lsystem(slots: usize) -> Src {
    let mut s = String::from("X");
    for _ in 0..3 {
        s = s
            .chars()
            .map(|c| match c {
                'X' => "F[+X][-X]FX".to_string(),
                'F' => "FF".to_string(),
                c => c.to_string(),
            })
            .collect();
    }
    let (mut cur, mut stack, mut out) = (0i64, Vec::new(), Vec::new());
    for c in s.chars() {
        match c {
            'F' => out.push(cur),
            '+' => cur += 1,
            '-' => cur -= 1,
            '[' => stack.push(cur),
            ']' => cur = stack.pop().unwrap(),
            _ => {}
        }
    }
    let ded: Vec<i64> = out
        .iter()
        .enumerate()
        .filter(|&(i, v)| i == 0 || *v != out[i - 1])
        .map(|(_, &v)| v)
        .collect();
    sk(cyc(&ded, slots))
}

fn mandel_pi(slots: usize, bars: usize) -> Src {
    let (mut s, mut feat) = (Vec::new(), Vec::new());
    for i in 0..slots {
        let eps = 0.5 * pow(0.01, div(i as i64, (slots as i64 - 1).max(1)));
        let (mut zr, mut zi) = (0.0f64, 0.0f64);
        let mut n = 0i64;
        while fm::hypot(zr, zi) <= 2.0 && n < 5000 {
            (zr, zi) = (zr * zr - zi * zi - 0.75, zr * zi + zi * zr + eps);
            n += 1;
        }
        s.push(n % 7);
        if (n as f64 * eps - PI).abs() < 0.25 {
            feat.push((div((i * bars) as i64, slots as i64), 2));
        }
    }
    skf(s, feat)
}

fn harmonics(slots: usize) -> Src {
    let up: Vec<i64> = (2..11).map(|n| major_degree(12.0 * log2(n as f64)) - 7).collect();
    let mut seq = up.clone();
    seq.extend(up[1..up.len() - 1].iter().rev());
    sk(cyc(&seq, slots))
}

fn b37_step(g: &BTreeSet<(i64, i64)>) -> BTreeSet<(i64, i64)> {
    const W: i64 = 8;
    let mut cnt: HashMap<(i64, i64), u32> = HashMap::new();
    for &(x, y) in g {
        for dx in -1..=1 {
            for dy in -1..=1 {
                if dx != 0 || dy != 0 {
                    *cnt.entry(((x + dx).rem_euclid(W), (y + dy).rem_euclid(W))).or_insert(0) += 1;
                }
            }
        }
    }
    cnt.into_iter()
        .filter(|(c, k)| {
            if g.contains(c) {
                [2, 3, 7, 8].contains(k)
            } else {
                [3, 7].contains(k)
            }
        })
        .map(|(c, _)| c)
        .collect()
}

fn b37_glider(slots: usize, bars: usize) -> Src {
    let mut s = 231u32;
    let mut g = BTreeSet::new();
    for x in 0..8 {
        for y in 0..8 {
            if xorshift(&mut s) % 100 < 35 {
                g.insert((x, y));
            }
        }
    }
    for _ in 0..12 {
        g = b37_step(&g);
    }
    let mut gens = Vec::new();
    for _ in 0..32 {
        let next = b37_step(&g);
        gens.push(g);
        g = next;
    }
    assert!(g == gens[0], "el planeador no cerró el ciclo");
    let (mut feat, mut out) = (Vec::new(), Vec::new());
    for b in 0..bars {
        let cells = &gens[b % 32];
        for &(x, y) in cells {
            feat.push((b as f64 + x as f64 / 8.0, y % 4));
        }
        let len = cells.len() as i64;
        let cx = py_round(div(cells.iter().map(|c| c.0).sum(), len));
        let cy = py_round(div(cells.iter().map(|c| c.1).sum(), len));
        out.push((cx + cy).rem_euclid(7));
        out.push((cx + cy + [0, 2, 4, 1][b % 4]).rem_euclid(7));
    }
    out.truncate(slots);
    skf(out, feat)
}

fn farey(slots: usize, bars: usize) -> Src {
    let mut fr: Vec<(i64, i64)> = (1..6)
        .flat_map(|b| (0..b).map(move |a| (a, b)))
        .filter(|&(a, b)| gcd(a, b) == 1)
        .collect();
    fr.sort_by(|p, q| div(p.0, p.1).partial_cmp(&div(q.0, q.1)).unwrap());
    let seq: Vec<i64> = fr.iter().map(|(a, b)| (a + b) % 7).collect();
    let mut feat = Vec::new();
    for bar in 0..bars {
        for &(a, b) in &fr {
            if bar % 2 == 0 || b <= 3 {
                feat.push((bar as f64 + div(a, b), b % 4));
            }
        }
    }
    skf(cyc(&seq, slots), feat)
}

fn tetractys(slots: usize) -> Src {
    let (mut s, mut cur) = (Vec::new(), 0i64);
    for i in 0..slots as i64 {
        s.push(cur);
        let tri = (i + 1) * (i + 2) / 2;
        cur += if tri % 2 == 1 { 4 } else { -3 };
        if cur > 6 {
            cur -= 7;
        }
        if cur < -3 {
            cur += 7;
        }
    }
    sk(s)
}

fn lorenz(slots: usize) -> Src {
    fn f(v: [f64; 3]) -> [f64; 3] {
        let [x, y, z] = v;
        [10.0 * (y - x), x * (28.0 - z) - y, x * y - 8.0 / 3.0 * z]
    }
    fn step(v: [f64; 3], h: f64, k: [f64; 3]) -> [f64; 3] {
        [v[0] + h * k[0], v[1] + h * k[1], v[2] + h * k[2]]
    }
    let (mut v, dt) = ([1.0f64, 1.0, 1.0], 0.01f64);
    let mut s = Vec::new();
    for it in 0..800 {
        let k1 = f(v);
        let k2 = f(step(v, dt / 2.0, k1));
        let k3 = f(step(v, dt / 2.0, k2));
        let k4 = f(step(v, dt, k3));
        v = [0, 1, 2].map(|i| v[i] + dt / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]));
        if it >= 200 && it % 18 == 0 {
            s.push(if v[0] > 0.0 { 0 } else { -2 } + py_round((v[2] - 24.0) / 7.0));
        }
    }
    sk(cyc(&s, slots))
}

fn fourier_square(slots: usize, bars: usize) -> Src {
    let odd: Vec<i64> = [1.0, 3.0, 5.0, 7.0, 9.0]
        .iter()
        .map(|&n| major_degree(12.0 * log2(n)))
        .collect();
    let per_phrase = (slots / 4).max(1);
    let mut s = Vec::new();
    for ph in 0..4 {
        let terms = &odd[..ph + 2];
        for i in 0..per_phrase {
            let v = terms[i % terms.len()];
            s.push(v - if v > 9 { 7 } else { 0 });
        }
    }
    let mut feat = Vec::new();
    for b in 0..bars {
        for k in 0..4.min(1 + b * 4 / bars + 1) {
            feat.push((b as f64 + k as f64 / 4.0, k as i64));
        }
    }
    skf(cyc(&s, slots), feat)
}

fn dihedral(slots: usize) -> Src {
    let motif = [0i64, 2, 4, 5, 3, 1];
    sk((0..slots as i64)
        .map(|i| {
            let el = (i / 2) % 12;
            let (r, refl) = (el % 6, el >= 6);
            let v = (i % 2) * 2 + (i / 24) % 2;
            let idx = if refl {
                (-v + r).rem_euclid(6)
            } else {
                (v + r).rem_euclid(6)
            };
            motif[idx as usize]
        })
        .collect())
}

fn sieve(slots: usize, bars: usize) -> Src {
    let drums = [(2i64, 45i64, 70i64), (3, 70, 55), (5, 54, 50), (7, 81, 45)];
    let (mut perc, mut feat) = (Vec::new(), Vec::new());
    for i in 0..bars * 8 {
        let n = i as i64 + 2;
        for &(p, note, vel) in &drums {
            if n % p == 0 && n != p {
                perc.push((i as f64 / 8.0, note, vel));
            }
        }
        if is_prime(n) {
            feat.push((i as f64 / 8.0, n % 4));
        }
    }
    Src {
        skeleton: primes_upto(4000)[..slots].iter().map(|p| p % 7).collect(),
        feature: feat,
        perc,
        ..Src::default()
    }
}

fn mobius(slots: usize) -> Src {
    let base = [0i64, 1, 3, 2, 4, 3, 1, 2];
    let half = if slots / 2 == 0 { 1 } else { slots / 2 };
    sk((0..slots)
        .map(|i| {
            let flip = slots >= 16 && (i / half) % 2 == 1;
            let v = base[i % 8];
            if flip {
                4 - v
            } else {
                v
            }
        })
        .collect())
}

// ------------------------------------------------------------------------------------------------- combinatorics

fn gray(slots: usize, bars: usize) -> Src {
    let g: Vec<i64> = (0..8).map(|i| i ^ (i >> 1)).collect();
    let seq: Vec<i64> = g.iter().map(|v| v % 7).collect();
    let (mut bass, mut acc, mut fe) = (Vec::new(), Vec::new(), Vec::new());
    for b in 0..bars {
        let v = g[b % 8] | 1;
        bass.push(true);
        acc.push(v & 2 != 0 || b % 8 == 0);
        fe.push(v & 4 != 0);
    }
    let mut feat = Vec::new();
    for b in 0..bars {
        for i in 0..4 {
            feat.push((b as f64 + i as f64 / 4.0, g[(b + i) % 8] % 4));
        }
    }
    Src {
        skeleton: cyc(&seq, slots),
        feature: feat,
        mask_acc: Some(acc),
        mask_bass: Some(bass),
        mask_feature: Some(fe),
        ..Src::default()
    }
}

fn catalan_tree(d: i64) -> String {
    if d == 0 {
        String::new()
    } else {
        format!(
            "({})({})",
            catalan_tree(d - 1),
            catalan_tree(if d > 1 { d - 2 } else { 0 })
        )
    }
}

fn catalan(slots: usize) -> Src {
    let (mut h, mut path) = (0i64, Vec::new());
    for c in catalan_tree(4).chars() {
        h += if c == '(' { 1 } else { -1 };
        path.push(-h);
    }
    sk(cyc(&path, slots))
}

fn quadratic_residues(slots: usize, bars: usize) -> Src {
    let qr: HashSet<i64> = (1..13).map(|k| (k * k) % 13).collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        for i in 1..13 {
            if qr.contains(&i) {
                feat.push((b as f64 + i as f64 / 12.0, i % 4));
            }
        }
    }
    skf((1..=slots as i64).map(|k| ((k * k) % 13) % 7).collect(), feat)
}

/// The first n digits of π in the given base (Machin, exact integer arithmetic).
pub fn pi_digits(base: i64, n: usize) -> Vec<i64> {
    let bits = 64 + (n as f64 * log2(base as f64)).trunc() as usize + 32;
    let one = BigInt::from_i64(1).shl(bits);
    let arctan_inv = |x: i64| {
        let xx = BigInt::from_i64(x * x);
        let (mut s, mut t, mut k, mut sign) = (BigInt::zero(), one.div_floor(&BigInt::from_i64(x)), 1i64, 1i64);
        while !t.is_zero() {
            let q = t.div_floor(&BigInt::from_i64(k));
            s = if sign > 0 { s.add(&q) } else { s.sub(&q) };
            t = t.div_floor(&xx);
            k += 2;
            sign = -sign;
        }
        s
    };
    let four = BigInt::from_i64(4);
    let p = four.mul(&four.mul(&arctan_inv(5)).sub(&arctan_inv(239)));
    let low = |v: &BigInt| v.sub(&v.shr(bits).shl(bits));
    let small = |v: &BigInt| v.to_f64().unwrap() as i64;
    let mut digits = vec![small(&p.shr(bits))];
    let mut frac = low(&p);
    let b = BigInt::from_i64(base);
    for _ in 1..n {
        frac = frac.mul(&b);
        digits.push(small(&frac.shr(bits)));
        frac = low(&frac);
    }
    digits
}

fn e_fraction(slots: usize, bars: usize) -> Src {
    let mut terms = vec![2i64];
    let mut k = 1;
    while terms.len() < 64 {
        terms.extend([1, 2 * k, 1]);
        k += 1;
    }
    // the numerators of the convergents only matter mod 7, and their recurrence is linear
    let (mut p0, mut p1) = (1i64, terms[0] % 7);
    let mut nums = vec![terms[0] % 7];
    for &a in &terms[1..] {
        (p0, p1) = (p1, (a * p1 + p0) % 7);
        nums.push(p1);
    }
    let mut feat = Vec::new();
    let mut t = 0.0f64;
    for (i, &a) in terms[1..].iter().enumerate() {
        if t >= bars as f64 {
            break;
        }
        feat.push((t, (i % 4) as i64));
        t += a.min(6) as f64 / 8.0;
    }
    nums.truncate(slots);
    skf(nums, feat)
}

fn token_bucket(slots: usize, bars: usize, c: f64, r: f64) -> Src {
    let pattern = [6i64, 0, 0, 2, 1, 0, 3, 0];
    let (mut tokens, mut perc, mut sk_t) = (c, Vec::new(), Vec::new());
    for i in 0..bars * 8 {
        let more = tokens + r;
        tokens = if more < c { more } else { c };
        let want = pattern[(i / 2) % 8] > (i % 2) as i64 * 2;
        if want && tokens >= 1.0 {
            tokens -= 1.0;
            perc.push((
                i as f64 / 8.0,
                if i % 4 != 0 { 56 } else { 60 },
                70 + if i % 2 == 0 { 10 } else { 0 },
            ));
        }
        if i % 4 == 0 {
            sk_t.push(tokens.trunc() as i64);
        }
    }
    Src {
        skeleton: cyc(&sk_t, slots),
        perc,
        ..Src::default()
    }
}

fn ghz(slots: usize) -> Src {
    let root = BigInt::from_i64(2).shl(200).isqrt();
    let len = root.bit_length();
    // bin(root)[3:]: the bits after the leading one, from the top
    let bit = |j: usize| root.shr(len - 2 - j).rem_u32(2) == 1;
    sk((0..slots)
        .map(|i| if bit(i / 2) { 4 } else { 0 } + (i % 2) as i64 * 2)
        .collect())
}

fn conway_glider(slots: usize, bars: usize) -> Src {
    let phases: [[(i64, i64); 5]; 4] = [
        [(1, 0), (2, 1), (0, 2), (1, 2), (2, 2)],
        [(0, 1), (2, 1), (1, 2), (2, 2), (1, 3)],
        [(2, 1), (0, 2), (2, 2), (1, 3), (2, 3)],
        [(1, 1), (2, 2), (3, 2), (1, 3), (2, 3)],
    ];
    let mut feat = Vec::new();
    for b in 0..bars {
        let mut cells = phases[b % 4].to_vec();
        cells.sort();
        for (x, y) in cells {
            feat.push((b as f64 + x as f64 / 4.0, y % 4));
        }
    }
    let s = (0..slots)
        .map(|i| {
            let b = i / 2;
            ((b / 4) % 5) as i64 + [0, 2, 1, 3][b % 4] * (i % 2) as i64
        })
        .collect();
    skf(s, feat)
}

// ---------------------------------------------------------------------------------------------- automata and more

fn replicator(slots: usize) -> Src {
    let a = [[0.0f64, -1.0, 1.0], [1.0, 0.0, -1.0], [-1.0, 1.0, 0.0]];
    let mut x = [0.6f64, 0.25, 0.15];
    let dt = 0.05f64;
    let mut s = Vec::new();
    for i in 0..slots * 6 {
        let f: [f64; 3] = [0, 1, 2].map(|k| fm::total((0..3).map(|j| a[k][j] * x[j])));
        let avg = fm::total((0..3).map(|k| x[k] * f[k]));
        x = [0, 1, 2].map(|k| x[k] + dt * x[k] * (f[k] - avg));
        let tot = fm::total(x);
        x = x.map(|v| v / tot);
        if i % 6 == 0 {
            let mut best = 0;
            for k in 1..3 {
                if x[k] > x[best] {
                    best = k;
                }
            }
            s.push([0, 2, 4][best]);
        }
    }
    sk(s)
}

fn divisors12(slots: usize, bars: usize) -> Src {
    let s = (1..=slots as i64)
        .map(|n| (1..=n).filter(|d| n % d == 0).sum::<i64>() % 7)
        .collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        for (idx, d) in [12usize, 6, 4, 3].iter().enumerate() {
            for i in (0..12).step_by(*d) {
                feat.push((b as f64 + i as f64 / 12.0, idx as i64 % 4));
            }
        }
    }
    sort_feat(&mut feat);
    feat.dedup();
    skf(s, feat)
}

fn lunar(slots: usize, bars: usize) -> Src {
    let f: Vec<f64> = (0..8).map(|k| (1.0 - cos(2.0 * PI * k as f64 / 8.0)) / 2.0).collect();
    let s = (0..slots)
        .map(|i| py_round(4.0 * f[(i / 2) % 8]) + (i % 2) as i64)
        .collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        for j in 0..py_round(4.0 * f[b % 8]) {
            feat.push((b as f64 + j as f64 / 4.0, j));
        }
    }
    Src {
        skeleton: s,
        feature: feat,
        dynamics: Some((0..bars).map(|b| 0.45 + 0.4 * f[b % 8]).collect()),
        ..Src::default()
    }
}

fn triples(slots: usize, bars: usize) -> Src {
    let mut ts = Vec::new();
    for m in 2..9i64 {
        for n in 1..m {
            if (m - n) % 2 == 1 && gcd(m, n) == 1 {
                ts.push([m * m - n * n, 2 * m * n, m * m + n * n]);
            }
        }
    }
    ts.sort_by_key(|t| t[2]);
    let seq: Vec<i64> = ts.iter().flat_map(|t| t.iter().map(|v| v % 7)).collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        for (k, s) in [0i64, 3, 7].iter().enumerate() {
            feat.push((b as f64 + *s as f64 / 12.0, k as i64));
        }
    }
    skf(cyc(&seq, slots), feat)
}

fn free_fall(slots: usize, bars: usize, g: f64) -> Src {
    let t_flight = 4.0f64;
    let v0 = g * t_flight / 2.0;
    sk((0..slots)
        .map(|i| {
            let t = py_mod(div((i * bars) as i64, slots as i64), t_flight);
            let y = v0 * t - g * t * t / 2.0;
            py_round(6.0 * y / (v0 * v0 / (2.0 * g)))
        })
        .collect())
}

fn swells(slots: usize, bars: usize) -> Src {
    sk((0..slots)
        .map(|i| {
            let t = div((i * bars) as i64, slots as i64);
            let y = sin(2.0 * PI * t / 3.0) + 0.7 * sin(2.0 * PI * t / 4.0 + 1.0);
            py_round(2.0 + 2.0 * y)
        })
        .collect())
}

// ------------------------------------------------------------------------------------ fractals and dynamical systems

fn nautilus_r(theta: f64) -> f64 {
    pow(phi(), 2.0 * theta / PI)
}

fn nautilus(slots: usize, bars: usize, turns: i64) -> Src {
    let per = (8 * turns) as usize;
    let rmax = nautilus_r((turns * 2) as f64 * PI);
    let s = (0..slots)
        .map(|i| {
            let th = (i % per) as f64 * PI / 4.0;
            py_round(2.0 + 4.0 * nautilus_r(th) / rmax * cos(th))
        })
        .collect();
    let feat = (0..slots)
        .filter(|i| (i % per) % 4 == 0)
        .map(|i| (div((i * bars) as i64, slots as i64), ((i / 2) % 4) as i64))
        .collect();
    skf(s, feat)
}

const BARNSLEY: [([f64; 6], u32); 4] = [
    ([0.0, 0.0, 0.0, 0.16, 0.0, 0.0], 1),
    ([0.85, 0.04, -0.04, 0.85, 0.0, 1.6], 85),
    ([0.2, -0.26, 0.23, 0.22, 0.0, 1.6], 7),
    ([-0.15, 0.28, 0.26, 0.24, 0.0, 0.44], 7),
];

/// The chaos game of Barnsley's fern: [(x, y, map)].
pub fn barnsley_points(n: usize) -> Vec<(f64, f64, usize)> {
    let (mut s, mut x, mut y) = (2463534242u32, 0.0f64, 0.0f64);
    let mut out = Vec::new();
    for i in 0..n + 20 {
        let u = xorshift(&mut s) % 100;
        let (mut acc, mut k) = (0u32, 0usize);
        for (j, (_, w)) in BARNSLEY.iter().enumerate() {
            k = j;
            acc += w;
            if u < acc {
                break;
            }
        }
        let [a, b, c, d, e, f] = BARNSLEY[k].0;
        (x, y) = (a * x + b * y + e, c * x + d * y + f);
        if i >= 20 {
            out.push((x, y, k));
        }
    }
    out
}

fn barnsley(slots: usize, bars: usize) -> Src {
    let pts = barnsley_points(slots);
    let s = pts.iter().map(|&(_, y, _)| py_round(-1.0 + 0.8 * y)).collect();
    let feat = pts
        .iter()
        .enumerate()
        .filter(|(_, p)| p.2 == 2 || p.2 == 3)
        .map(|(i, p)| (div((i * bars) as i64, slots as i64), if p.2 == 2 { 0 } else { 2 }))
        .collect();
    skf(s, feat)
}

/// Relax an abelian sandpile; the number of topplings.
pub fn sandpile_relax(grid: &mut [Vec<i64>]) -> i64 {
    let n = grid.len() as i64;
    let mut topples = 0;
    let mut stack: Vec<(i64, i64)> = Vec::new();
    for i in 0..n {
        for j in 0..n {
            if grid[i as usize][j as usize] >= 4 {
                stack.push((i, j));
            }
        }
    }
    while let Some((i, j)) = stack.pop() {
        let (iu, ju) = (i as usize, j as usize);
        if grid[iu][ju] < 4 {
            continue;
        }
        grid[iu][ju] -= 4;
        topples += 1;
        if grid[iu][ju] >= 4 {
            stack.push((i, j));
        }
        for (a, b) in [(i + 1, j), (i - 1, j), (i, j + 1), (i, j - 1)] {
            if 0 <= a && a < n && 0 <= b && b < n {
                grid[a as usize][b as usize] += 1;
                if grid[a as usize][b as usize] >= 4 {
                    stack.push((a, b));
                }
            }
        }
    }
    topples
}

fn sandpile(slots: usize, bars: usize, n: i64) -> Src {
    let mut grid: Vec<Vec<i64>> = (0..n)
        .map(|i| (0..n).map(|j| (i * j + i + 2 * j) % 4).collect())
        .collect();
    let (mut s, mut perc) = (Vec::new(), Vec::new());
    for k in 0..slots as i64 {
        let (i, j) = (((3 * k + 1) % n) as usize, ((5 * k + 2) % n) as usize);
        grid[i][j] += 1;
        let size = sandpile_relax(&mut grid);
        s.push((2 * grid[i][j] + size) % 7);
        let t = div(k * bars as i64, slots as i64);
        for h in 0..size.min(4) {
            perc.push((
                t + h as f64 / 8.0,
                if h == 0 { 41 } else { 43 },
                64 + size.min(12) * 3 - h * 8,
            ));
        }
    }
    Src {
        skeleton: s,
        perc,
        ..Src::default()
    }
}

const FIGURE_EIGHT_T: f64 = 6.32591398;

type Bodies = [[f64; 2]; 3];

/// The figure-eight orbit of three equal bodies, RK4 over one period: [(x₁, y₁, kinetic energy, total energy)].
pub fn figure_eight(steps: usize) -> Vec<(f64, f64, f64, f64)> {
    let mut p: Bodies = [[0.97000436, -0.24308753], [-0.97000436, 0.24308753], [0.0, 0.0]];
    let w = [-0.93240737f64, -0.86473146];
    let mut v: Bodies = [[-w[0] / 2.0, -w[1] / 2.0], [-w[0] / 2.0, -w[1] / 2.0], w];
    fn acc(p: &Bodies) -> Bodies {
        let mut a = [[0.0f64; 2]; 3];
        for i in 0..3 {
            for j in 0..3 {
                if i != j {
                    let (dx, dy) = (p[j][0] - p[i][0], p[j][1] - p[i][1]);
                    let r2 = dx * dx + dy * dy;
                    let r3 = r2 * fm::sqrt(r2);
                    a[i][0] += dx / r3;
                    a[i][1] += dy / r3;
                }
            }
        }
        a
    }
    fn add(x: &Bodies, k: &Bodies, h: f64) -> Bodies {
        let mut o = [[0.0f64; 2]; 3];
        for i in 0..3 {
            for d in 0..2 {
                o[i][d] = x[i][d] + h * k[i][d];
            }
        }
        o
    }
    let h = FIGURE_EIGHT_T / steps as f64;
    let mut out = Vec::with_capacity(steps + 1);
    for _ in 0..=steps {
        let ke = fm::total(v.iter().map(|q| 0.5 * (q[0] * q[0] + q[1] * q[1])));
        let pe = -fm::total(
            [(0, 1), (0, 2), (1, 2)]
                .iter()
                .map(|&(i, j)| 1.0 / fm::dist(&p[i], &p[j])),
        );
        out.push((p[0][0], p[0][1], ke, ke + pe));
        let a1 = acc(&p);
        let (p2, v2) = (add(&p, &v, h / 2.0), add(&v, &a1, h / 2.0));
        let a2 = acc(&p2);
        let (p3, v3) = (add(&p, &v2, h / 2.0), add(&v, &a2, h / 2.0));
        let a3 = acc(&p3);
        let (p4, v4) = (add(&p, &v3, h), add(&v, &a3, h));
        let a4 = acc(&p4);
        let mut np = p;
        let mut nv = v;
        for i in 0..3 {
            for d in 0..2 {
                np[i][d] = p[i][d] + h / 6.0 * (v[i][d] + 2.0 * v2[i][d] + 2.0 * v3[i][d] + v4[i][d]);
                nv[i][d] = v[i][d] + h / 6.0 * (a1[i][d] + 2.0 * a2[i][d] + 2.0 * a3[i][d] + a4[i][d]);
            }
        }
        p = np;
        v = nv;
    }
    out
}

fn three_body(slots: usize, bars: usize) -> Src {
    let steps = 1200usize;
    let orb = figure_eight(steps);
    let xs: Vec<f64> = (0..slots)
        .map(|i| orb[div((i * steps) as i64, slots as i64).trunc() as usize].0)
        .collect();
    let s = xs.iter().map(|&x| py_round(2.0 + 3.2 * x)).collect();
    let kes: Vec<f64> = (0..bars)
        .map(|b| orb[div((b * steps) as i64, bars as i64).trunc() as usize].2)
        .collect();
    let (mut lo, mut hi) = (kes[0], kes[0]);
    for &k in &kes[1..] {
        if k < lo {
            lo = k;
        }
        if k > hi {
            hi = k;
        }
    }
    let dynamics = kes.iter().map(|&k| 0.25 + 0.7 * (k - lo) / (hi - lo)).collect();
    let feat = (1..slots)
        .filter(|&i| xs[i - 1] * xs[i] <= 0.0)
        .map(|i| (div((i * bars) as i64, slots as i64), 0))
        .collect();
    Src {
        skeleton: s,
        feature: feat,
        dynamics: Some(dynamics),
        ..Src::default()
    }
}

/// The Fibonacci word s(k) = 2 + ⌊kφ⌋ − ⌊(k+1)φ⌋, k = 1..n.
pub fn fibonacci_word(n: usize) -> Vec<i64> {
    let p = phi();
    (1..=n as i64)
        .map(|k| 2 + (k as f64 * p).floor() as i64 - ((k + 1) as f64 * p).floor() as i64)
        .collect()
}

fn quasicrystal(slots: usize, bars: usize) -> Src {
    let p = phi();
    let s = (1..=slots as i64)
        .map(|k| ((k as f64 * p).floor() as i64) % 7)
        .collect();
    let wd = fibonacci_word(bars * 8);
    let feat = (0..bars * 8)
        .filter(|&i| wd[i] == 0 && i % 2 == 0)
        .map(|i| (i as f64 / 8.0, ((i / 3) % 4) as i64))
        .collect();
    skf(s, feat)
}

/// (Kepler's v, the observed v) at radius r: visible mass 1 and an isothermal halo (v_h = 1, a = 1.5).
pub fn rotation_curve(r: f64) -> (f64, f64) {
    let (m, vh, a) = (1.0f64, 1.0f64, 1.5f64);
    let vk2 = m / r;
    let vd2 = vh * vh * (1.0 - (a / r) * fm::atan(r / a));
    (fm::sqrt(vk2), fm::sqrt(vk2 + vd2))
}

fn dark_matter(slots: usize, bars: usize) -> Src {
    let (mut s, mut feat) = (Vec::new(), Vec::new());
    let half = (slots / 2) as i64;
    for i in 0..slots as i64 {
        let u = if i < half {
            div(i, half)
        } else {
            div(slots as i64 - i, half)
        };
        let (vk, v) = rotation_curve(0.5 + 9.5 * u);
        let f = 1.0 - (vk / v) * (vk / v);
        s.push(py_round(6.0 * f) - (i % 3 == 2) as i64);
        if f > 0.8 && i % 4 == 0 {
            feat.push((div(i * bars as i64, slots as i64), 2));
        }
    }
    Src {
        skeleton: s,
        feature: feat,
        mask_acc: Some((0..bars).map(|b| b % 4 == 2).collect()),
        mask_bass: Some((0..bars).map(|b| b % 2 == 0).collect()),
        ..Src::default()
    }
}

/// The fractal coast by midpoint displacement (6 levels, Hurst exponent 0.75).
pub fn midpoint_coast() -> Vec<f64> {
    let (mut s, mut pts, mut scale) = (2166136261u32, vec![0.0f64, 0.0], 1.0f64);
    for _ in 0..6 {
        let mut nxt = Vec::new();
        for w in pts.windows(2) {
            xorshift(&mut s);
            nxt.push(w[0]);
            nxt.push((w[0] + w[1]) / 2.0 + scale * ((s as f64 / 4294967295.0) * 2.0 - 1.0));
        }
        nxt.push(*pts.last().unwrap());
        pts = nxt;
        scale *= pow(2.0, -0.75);
    }
    pts
}

fn coastline(slots: usize, bars: usize) -> Src {
    let pts = midpoint_coast();
    let ys: Vec<f64> = (0..slots)
        .map(|i| pts[div((i * (pts.len() - 1)) as i64, slots as i64).trunc() as usize])
        .collect();
    let (mut lo, mut hi) = (ys[0], ys[0]);
    for &y in &ys[1..] {
        if y < lo {
            lo = y;
        }
        if y > hi {
            hi = y;
        }
    }
    let s = ys
        .iter()
        .map(|&y| py_round(-1.0 + 7.0 * (y - lo) / (hi - lo)))
        .collect();
    let feat = (1..slots.saturating_sub(1))
        .filter(|&i| ys[i - 1] < ys[i] && ys[i] > ys[i + 1])
        .map(|i| (div((i * bars) as i64, slots as i64), 1))
        .collect();
    skf(s, feat)
}

/// Whether the cube (x, y, z) of the level-2 Menger sponge (9×9×9) is solid.
pub fn menger_solid(mut x: i64, mut y: i64, mut z: i64) -> bool {
    for _ in 0..2 {
        if (x % 3 == 1) as u8 + (y % 3 == 1) as u8 + (z % 3 == 1) as u8 >= 2 {
            return false;
        }
        x /= 3;
        y /= 3;
        z /= 3;
    }
    true
}

fn menger(slots: usize, bars: usize) -> Src {
    let s = (0..slots as i64)
        .map(|j| {
            let (x, y) = (j % 9, (j / 9 + 4 * (j % 2)) % 9);
            (0..9).filter(|&z| menger_solid(x, y, z)).count() as i64 % 7
        })
        .collect();
    let mut feat = Vec::new();
    for b in 0..bars {
        for x in 0..9i64 {
            if !menger_solid(x, (b % 9) as i64, 0) {
                feat.push((b as f64 + x as f64 / 9.0, x % 3));
            }
        }
    }
    skf(s, feat)
}

fn packard(slots: usize, gens: i64) -> Src {
    const NB: [(i64, i64); 6] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, -1), (-1, 1)];
    let mut frozen: HashSet<(i64, i64)> = HashSet::from([(0, 0)]);
    let mut counts = Vec::new();
    for _ in 0..gens {
        let mut cand: HashMap<(i64, i64), u32> = HashMap::new();
        for &(q, r) in &frozen {
            for (dq, dr) in NB {
                let c = (q + dq, r + dr);
                if !frozen.contains(&c) {
                    *cand.entry(c).or_insert(0) += 1;
                }
            }
        }
        let new: Vec<(i64, i64)> = cand.into_iter().filter(|&(_, n)| n == 1).map(|(c, _)| c).collect();
        counts.push(new.len() as i64);
        frozen.extend(new);
    }
    let v: Vec<i64> = counts.iter().map(|n| (n / 6) % 7).collect();
    sk(cyc(&v, slots))
}

/// `SOURCES[name](slots, bars, **args)`, the arguments already checked by [`check_args`].
pub fn source(name: &str, slots: usize, bars: usize, args: &[(String, f64)]) -> Src {
    let ia = |n: &str, d: i64| arg(args, n, d as f64) as i64;
    let fa = |n: &str, d: f64| arg(args, n, d);
    match name {
        "pisano" => pisano(slots, ia("m", 7), ia("start", 0)),
        "phyllotaxis" => phyllotaxis(slots, bars, fa("alpha", 2.0 - phi())),
        "silver" => phyllotaxis(slots, bars, py_mod(1.0 + fm::sqrt(2.0), 1.0)),
        "tides" => tides(slots, bars),
        "gould" => gould(slots, bars),
        "bresenham" => bresenham(slots, bars, ia("k", 5), ia("m", 8)),
        "thue_morse" => thue_morse(slots),
        "fifths" => fifths(slots),
        "koch" => koch(slots, ia("level", 3)),
        "heat" => heat(slots),
        "bessel" => bessel(slots, bars),
        "logistic" => logistic(slots),
        "lissajous" => lissajous(slots, bars),
        "kepler" => kepler(slots, fa("e", 0.6)),
        "zeta" => zeta(slots),
        "primes" => primes(slots, bars),
        "pendulum" => pendulum(slots),
        "coupled" => coupled(slots, bars),
        "still_lifes" => still_lifes(slots, bars),
        "ulam" => ulam(slots, bars),
        "cantor" => cantor(slots, bars),
        "hilbert" => hilbert(slots),
        "lo_shu" => lo_shu(slots, bars),
        "lsystem" => lsystem(slots),
        "mandel_pi" => mandel_pi(slots, bars),
        "harmonics" => harmonics(slots),
        "b37_glider" => b37_glider(slots, bars),
        "farey" => farey(slots, bars),
        "tetractys" => tetractys(slots),
        "lorenz" => lorenz(slots),
        "fourier_square" => fourier_square(slots, bars),
        "dihedral" => dihedral(slots),
        "sieve" => sieve(slots, bars),
        "mobius" => mobius(slots),
        "gray" => gray(slots, bars),
        "catalan" => catalan(slots),
        "quadratic_residues" => quadratic_residues(slots, bars),
        "pi_base7" => sk(pi_digits(7, slots)),
        "e_fraction" => e_fraction(slots, bars),
        "token_bucket" => token_bucket(slots, bars, fa("C", 4.0), fa("r", 0.5)),
        "ghz" => ghz(slots),
        "conway_glider" => conway_glider(slots, bars),
        "replicator" => replicator(slots),
        "divisors12" => divisors12(slots, bars),
        "lunar" => lunar(slots, bars),
        "triples" => triples(slots, bars),
        "free_fall" => free_fall(slots, bars, fa("g", 1.62)),
        "swells" => swells(slots, bars),
        "nautilus" => nautilus(slots, bars, ia("turns", 2)),
        "barnsley" => barnsley(slots, bars),
        "sandpile" => sandpile(slots, bars, ia("n", 7)),
        "three_body" => three_body(slots, bars),
        "quasicrystal" => quasicrystal(slots, bars),
        "dark_matter" => dark_matter(slots, bars),
        "coastline" => coastline(slots, bars),
        "menger" => menger(slots, bars),
        "packard" => packard(slots, ia("gens", 48)),
        other => panic!("unknown source {other}"),
    }
}
