//! The theory the composer uses, as `exactfig/music/theory.py`: seven-note modes and degrees, chords in thirds and
//! their function per mode, harmonisation of a melody by dynamic programming (Viterbi) with cadences as constraints,
//! and optimal voice leading (fewest semitones moved, plus 4 per parallel fifth or octave).

use std::collections::BTreeMap;

/// The modes, in the order of the Python dict (the schema lists them in this order).
pub const MODES: [(&str, [i64; 7]); 8] = [
    ("ionian", [0, 2, 4, 5, 7, 9, 11]),
    ("dorian", [0, 2, 3, 5, 7, 9, 10]),
    ("phrygian", [0, 1, 3, 5, 7, 8, 10]),
    ("lydian", [0, 2, 4, 6, 7, 9, 11]),
    ("mixolydian", [0, 2, 4, 5, 7, 9, 10]),
    ("aeolian", [0, 2, 3, 5, 7, 8, 10]),
    ("harmonic", [0, 2, 3, 5, 7, 8, 11]),
    ("phrygian_dominant", [0, 1, 4, 5, 7, 8, 10]),
];

/// The names of the modes, in order (the schema's choices).
pub const MODE_NAMES: [&str; 8] = [
    "ionian",
    "dorian",
    "phrygian",
    "lydian",
    "mixolydian",
    "aeolian",
    "harmonic",
    "phrygian_dominant",
];

pub fn scale(mode: &str) -> Option<[i64; 7]> {
    MODES.iter().find(|(m, _)| *m == mode).map(|(_, s)| *s)
}

/// Function of each degree as a chord root: T tonic, P predominant, D dominant, C colour.
pub fn functions(mode: &str) -> &'static [u8; 7] {
    match mode {
        "ionian" | "mixolydian" => b"TPTPDTD",
        "lydian" => b"TCTPDTD",
        "dorian" => b"TPTCDTD",
        "aeolian" | "harmonic" => b"TPTPDPD",
        _ => b"TDTPPPD", // phrygian, phrygian_dominant
    }
}

/// (roots that close a phrase by half, roots that prepare the close).
pub fn cadence(mode: &str) -> (Vec<i64>, Vec<i64>) {
    match mode {
        "ionian" | "harmonic" => (vec![4], vec![4]),
        "lydian" => (vec![4, 1], vec![4, 1]),
        "mixolydian" => (vec![6, 4], vec![6]),
        "dorian" => (vec![4, 6], vec![6, 3]),
        "aeolian" => (vec![4, 6], vec![6, 4]),
        _ => (vec![1, 6], vec![1]),
    }
}

fn trans(a: u8, b: u8) -> f64 {
    match (a, b) {
        (b'T', b'T') => 1.4,
        (b'T', b'P') => 0.6,
        (b'T', b'D') => 1.0,
        (b'T', b'C') => 0.8,
        (b'P', b'T') => 1.6,
        (b'P', b'P') => 1.3,
        (b'P', b'D') => 0.4,
        (b'P', b'C') => 1.2,
        (b'D', b'T') => 0.3,
        (b'D', b'P') => 2.6,
        (b'D', b'D') => 1.6,
        (b'D', b'C') => 2.0,
        (b'C', b'T') => 0.5,
        (b'C', b'P') => 1.0,
        (b'C', b'D') => 0.8,
        _ => 1.8, // C → C
    }
}

/// MIDI note of degree `degree` (any integer: octaves wrap) of `scale` above `root`.
pub fn pitch(scale: &[i64; 7], root: i64, degree: i64) -> i64 {
    root + 12 * degree.div_euclid(7) + scale[degree.rem_euclid(7) as usize]
}

/// Pitch classes (0..11) of the chord in thirds on `deg`.
pub fn chord_pcs(scale: &[i64; 7], root: i64, deg: i64, seventh: bool) -> Vec<i64> {
    let mut ks = vec![deg, deg + 2, deg + 4];
    if seventh {
        ks.push(deg + 6);
    }
    ks.iter().map(|&k| (root + pitch(scale, 0, k)).rem_euclid(12)).collect()
}

fn triad_steps(scale: &[i64; 7], deg: i64) -> (i64, i64) {
    let (a, b, c) = (pitch(scale, 0, deg), pitch(scale, 0, deg + 2), pitch(scale, 0, deg + 4));
    ((b - a).rem_euclid(12), (c - b).rem_euclid(12))
}

pub fn is_diminished(scale: &[i64; 7], deg: i64) -> bool {
    triad_steps(scale, deg) == (3, 3)
}

pub fn is_augmented(scale: &[i64; 7], deg: i64) -> bool {
    triad_steps(scale, deg) == (4, 4)
}

/// Least movement (semitones) from one set of pitch classes to another, each note to its nearest.
pub fn vl_cost(prev: &[i64], cur: &[i64]) -> i64 {
    cur.iter()
        .map(|&p| {
            prev.iter()
                .map(|&q| (p - q).rem_euclid(12).min((q - p).rem_euclid(12)))
                .min()
                .unwrap()
        })
        .sum()
}

/// Viterbi over the bars: one chord per bar containing the downbeat degree; `cadences` maps a bar to its allowed
/// roots. Returns (roots, the skeleton with any downbeat moved to the nearest chord tone a cadence forces).
pub fn harmonize(mode: &str, skeleton_deg: &[i64], cadences: &BTreeMap<usize, Vec<i64>>) -> (Vec<i64>, Vec<i64>) {
    let sc = scale(mode).expect("mode");
    let fun = functions(mode);
    let n = skeleton_deg.len();
    let mut skel = skeleton_deg.to_vec();
    let mut cands: Vec<Vec<i64>> = Vec::with_capacity(n);
    for (i, sk) in skel.iter_mut().enumerate() {
        let d = *sk;
        let dd = d.rem_euclid(7);
        let mut opts: Vec<i64> = (0..7)
            .filter(|&r| [r % 7, (r + 2) % 7, (r + 4) % 7].contains(&dd))
            .collect();
        if let Some(allowed) = cadences.get(&i) {
            let mut ok: Vec<i64> = opts.iter().copied().filter(|r| allowed.contains(r)).collect();
            if ok.is_empty() {
                let r = allowed[0];
                let tones = [(r).rem_euclid(7), (r + 2).rem_euclid(7), (r + 4).rem_euclid(7)];
                let key = |t: i64| ((t - dd).rem_euclid(7).min((dd - t).rem_euclid(7)), t);
                let mut best = tones[0];
                for &t in &tones[1..] {
                    if key(t) < key(best) {
                        best = t;
                    }
                }
                let mut delta = (best - dd).rem_euclid(7);
                if delta > 3 {
                    delta -= 7;
                }
                *sk = d + delta;
                ok = vec![r];
            }
            opts = ok;
        }
        cands.push(opts);
    }
    // per bar, (root, cost, back) in candidate order, as the Python dicts keep insertion order
    let mut cost: Vec<Vec<(i64, f64, Option<i64>)>> = cands
        .iter()
        .map(|c| c.iter().map(|&r| (r, f64::INFINITY, None)).collect())
        .collect();
    for e in cost[0].iter_mut() {
        let r = e.0;
        let mut c = if r == 0 { 0.0 } else { 2.0 };
        if is_diminished(&sc, r) && mode != "harmonic" {
            c += 3.0;
        }
        e.1 = c;
    }
    for i in 1..n {
        let prev = cost[i - 1].clone();
        for e in cost[i].iter_mut() {
            let r = e.0;
            for &(q, cq, _) in &prev {
                if cq == f64::INFINITY {
                    continue;
                }
                let mut c = cq + trans(fun[q as usize], fun[r as usize]);
                c += 0.15 * vl_cost(&chord_pcs(&sc, 0, q, false), &chord_pcs(&sc, 0, r, false)) as f64;
                if r == q {
                    c += 0.9;
                }
                if is_diminished(&sc, r) {
                    c += 2.5;
                }
                if is_augmented(&sc, r) {
                    c += 4.0;
                }
                if c < e.1 {
                    e.1 = c;
                    e.2 = Some(q);
                }
            }
        }
    }
    let last = &cost[n - 1];
    let mut best = 0;
    for (k, e) in last.iter().enumerate() {
        if e.1 < last[best].1 {
            best = k;
        }
    }
    let mut r = last[best].0;
    let mut roots = vec![r];
    for i in (1..n).rev() {
        r = cost[i]
            .iter()
            .find(|e| e.0 == r)
            .and_then(|e| e.2)
            .expect("back pointer");
        roots.push(r);
    }
    roots.reverse();
    (roots, skel)
}

fn combinations(n: usize, k: usize, mut f: impl FnMut(&[usize])) {
    if k > n {
        return;
    }
    let mut idx: Vec<usize> = (0..k).collect();
    loop {
        f(&idx);
        let mut i = k;
        let mut found = false;
        while i > 0 {
            i -= 1;
            if idx[i] != i + n - k {
                found = true;
                break;
            }
        }
        if !found {
            return;
        }
        idx[i] += 1;
        for j in i + 1..k {
            idx[j] = idx[j - 1] + 1;
        }
    }
}

/// Every ordered spacing of `voices` notes in [lo, hi] holding the first three classes of the chord, upper voices at
/// most an octave apart (the bass of the pad may be further).
pub fn voicings(pcs: &[i64], lo: i64, hi: i64, voices: usize) -> Vec<Vec<i64>> {
    let pool: Vec<i64> = (lo..=hi).filter(|p| pcs.contains(&p.rem_euclid(12))).collect();
    let need: Vec<i64> = pcs.iter().take(3).copied().collect();
    let mut out = Vec::new();
    combinations(pool.len(), voices, |ix| {
        let combo: Vec<i64> = ix.iter().map(|&i| pool[i]).collect();
        if need.iter().all(|c| combo.iter().any(|p| p.rem_euclid(12) == *c))
            && (1..voices.saturating_sub(1)).all(|k| combo[k + 1] - combo[k] <= 12)
        {
            out.push(combo);
        }
    });
    out
}

/// Semitones moved plus 4 for every pair of voices in parallel fifths or octaves.
pub fn voice_leading_score(prev: &[i64], c: &[i64], voices: usize) -> i64 {
    let mv: i64 = prev.iter().zip(c).map(|(a, b)| (a - b).abs()).sum();
    let mut par = 0;
    for i in 0..voices {
        for j in i + 1..voices {
            let (a0, a1, b0, b1) = (prev[i], c[i], prev[j], c[j]);
            let iv = (b1 - a1).rem_euclid(12);
            if a0 != a1 && (iv == 0 || iv == 7) && (b0 - a0).rem_euclid(12) == iv {
                par += 1;
            }
        }
    }
    mv + 4 * par
}

/// The optimal spacing from `prev` (or, at the start, the one whose mean is nearest the middle of the range).
pub fn best_voicing(prev: Option<&[i64]>, pcs: &[i64], lo: i64, hi: i64, voices: usize) -> Result<Vec<i64>, String> {
    let mut cand = voicings(pcs, lo, hi, voices);
    if cand.is_empty() {
        return Err("sin disposición en el registro".into());
    }
    let mut best = 0;
    match prev {
        None => {
            let mid = (lo + hi) as f64 / 2.0;
            let key = |c: &Vec<i64>| (c.iter().sum::<i64>() as f64 / c.len() as f64 - mid).abs();
            for k in 1..cand.len() {
                if key(&cand[k]) < key(&cand[best]) {
                    best = k;
                }
            }
        }
        Some(p) => {
            for k in 1..cand.len() {
                if voice_leading_score(p, &cand[k], voices) < voice_leading_score(p, &cand[best], voices) {
                    best = k;
                }
            }
        }
    }
    Ok(cand.swap_remove(best))
}
