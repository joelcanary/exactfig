//! The composer, as `exactfig/music/composer.py`: a source gives the structural notes of the melody; they are folded
//! into a singable register, harmonised by dynamic programming with cadences in place, decorated with passing notes
//! from a vocabulary of rhythm cells, and accompanied with optimal voice leading (pad, accompaniment, bass, counter-
//! melody, bells that draw the source's structure, percussion). "night" is the same theme slower and quieter; "combat"
//! a layer that plays over "day".

use super::smf::Track;
use super::sources::{self, py_round, Src};
use super::theory::{best_voicing, cadence, chord_pcs, functions, harmonize, pitch, scale};
use crate::fmath as fm;
use std::collections::{BTreeMap, HashMap};

/// An eighth note, with 480 ticks per quarter.
pub const E8: i64 = 240;

/// A metre: beats per bar, the beat's unit, ticks per bar, structural notes per bar, eighths per structural note.
#[derive(Debug, Clone, Copy)]
pub struct Meter {
    pub beats: i64,
    pub unit: i64,
    pub bar: i64,
    pub slots: usize,
    pub seg: i64,
}

/// `METERS`, in the order of the Python dict (the schema's choices).
pub const METERS: [(&str, Meter); 3] = [
    (
        "4/4",
        Meter {
            beats: 4,
            unit: 4,
            bar: 1920,
            slots: 2,
            seg: 4,
        },
    ),
    (
        "3/4",
        Meter {
            beats: 3,
            unit: 4,
            bar: 1440,
            slots: 1,
            seg: 6,
        },
    ),
    (
        "6/8",
        Meter {
            beats: 6,
            unit: 8,
            bar: 1440,
            slots: 2,
            seg: 3,
        },
    ),
];

fn cells(seg: i64) -> &'static [&'static [i64]] {
    match seg {
        4 => &[
            &[4],
            &[3, 1],
            &[2, 2],
            &[2, 1, 1],
            &[1, 1, 2],
            &[1, 1, 1, 1],
            &[1, 2, 1],
        ],
        6 => &[
            &[6],
            &[4, 2],
            &[2, 2, 2],
            &[3, 1, 2],
            &[2, 1, 1, 2],
            &[4, 1, 1],
            &[2, 4],
            &[3, 3],
        ],
        _ => &[&[3], &[2, 1], &[1, 1, 1], &[1, 2]],
    }
}

/// The night's cell: one note for the whole structural slot.
fn whole_cell(seg: i64) -> &'static [i64] {
    match seg {
        4 => &[4],
        6 => &[6],
        _ => &[3],
    }
}

fn cadence_cells(seg: i64) -> &'static [&'static [i64]] {
    match seg {
        4 => &[&[4], &[3, -1], &[2, -2]],
        6 => &[&[6], &[4, -2], &[5, -1]],
        _ => &[&[3], &[2, -1]],
    }
}

/// `DENSITY`: the weight of a cell by its number of notes (index 1..4).
pub const DENSITY: [(&str, [f64; 5]); 3] = [
    ("calm", [0.0, 1.5, 5.0, 3.0, 0.8]),
    ("flow", [0.0, 0.6, 4.0, 5.0, 2.0]),
    ("lively", [0.0, 0.2, 2.0, 5.0, 5.0]),
];

/// General MIDI programs and their comfortable register.
const GM_RANGE: [(i64, i64, i64); 45] = [
    (0, 36, 96),
    (4, 40, 88),
    (8, 60, 108),
    (9, 72, 108),
    (10, 60, 100),
    (11, 53, 89),
    (12, 45, 96),
    (13, 65, 108),
    (14, 60, 77),
    (15, 48, 84),
    (19, 36, 96),
    (24, 40, 83),
    (32, 28, 55),
    (33, 28, 55),
    (35, 28, 55),
    (42, 36, 76),
    (43, 28, 55),
    (45, 36, 96),
    (46, 24, 103),
    (47, 36, 57),
    (48, 36, 96),
    (49, 36, 96),
    (52, 48, 79),
    (53, 48, 79),
    (60, 41, 77),
    (61, 36, 79),
    (68, 58, 91),
    (69, 52, 81),
    (70, 34, 72),
    (71, 50, 91),
    (73, 60, 96),
    (74, 60, 96),
    (75, 60, 96),
    (79, 60, 96),
    (88, 36, 96),
    (89, 36, 96),
    (91, 36, 96),
    (92, 36, 96),
    (94, 36, 96),
    (104, 48, 77),
    (107, 48, 84),
    (108, 55, 84),
    (112, 72, 96),
    (113, 60, 84),
    (115, 60, 84),
];

const PROGRAMS: [(&str, i64); 43] = [
    ("piano", 0),
    ("epiano", 4),
    ("celesta", 8),
    ("glock", 9),
    ("musicbox", 10),
    ("vibes", 11),
    ("marimba", 12),
    ("xylo", 13),
    ("tubular", 14),
    ("organ", 19),
    ("guitar", 24),
    ("bass", 32),
    ("fbass", 33),
    ("fretless", 35),
    ("cello", 42),
    ("contrabass", 43),
    ("pizz", 45),
    ("harp", 46),
    ("timpani", 47),
    ("strings", 48),
    ("slowstr", 49),
    ("choir", 52),
    ("oohs", 53),
    ("horn", 60),
    ("brass", 61),
    ("oboe", 68),
    ("ehorn", 69),
    ("bassoon", 70),
    ("clarinet", 71),
    ("flute", 73),
    ("recorder", 74),
    ("panflute", 75),
    ("ocarina", 79),
    ("newage", 88),
    ("warm", 89),
    ("choirpad", 91),
    ("glass", 92),
    ("halo", 94),
    ("sitar", 104),
    ("koto", 107),
    ("kalimba", 108),
    ("agogo", 113),
    ("woodblock", 115),
];

fn program(name: &str) -> i64 {
    PROGRAMS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, p)| *p)
        .expect("instrument")
}

/// An ensemble: melody, melody B, counter-melody, pad, (accompaniment, style), (bass, style), bells, and the night
/// voicing (melody, pad, accompaniment) if it has one.
#[derive(Debug, Clone, Copy)]
pub struct Ensemble {
    pub mel: &'static str,
    pub mel2: &'static str,
    pub ctr: &'static str,
    pub pad: &'static str,
    pub acc: (&'static str, &'static str),
    pub bass: (&'static str, &'static str),
    pub feat: &'static str,
    pub night: Option<(&'static str, &'static str, &'static str)>,
}

type E = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    (&'static str, &'static str),
    (&'static str, &'static str),
    &'static str,
    Option<(&'static str, &'static str, &'static str)>,
);

/// `ENSEMBLES`, in the order of the Python dict (the schema's choices).
const ENSEMBLE_ROWS: [E; 33] = [
    (
        "town",
        "flute",
        "clarinet",
        "cello",
        "strings",
        ("harp", "arp"),
        ("bass", "root5"),
        "glock",
        Some(("flute", "warm", "harp")),
    ),
    (
        "forest",
        "panflute",
        "oboe",
        "cello",
        "slowstr",
        ("guitar", "arp"),
        ("contrabass", "whole"),
        "kalimba",
        Some(("ocarina", "halo", "harp")),
    ),
    (
        "coast",
        "oboe",
        "flute",
        "horn",
        "choir",
        ("harp", "arp"),
        ("bass", "root5"),
        "tubular",
        Some(("flute", "halo", "harp")),
    ),
    (
        "meadow",
        "clarinet",
        "flute",
        "bassoon",
        "strings",
        ("guitar", "arp"),
        ("pizz", "root5"),
        "marimba",
        Some(("ehorn", "warm", "guitar")),
    ),
    (
        "hills",
        "horn",
        "oboe",
        "cello",
        "strings",
        ("harp", "harp"),
        ("contrabass", "root5"),
        "tubular",
        Some(("clarinet", "slowstr", "harp")),
    ),
    (
        "snow",
        "celesta",
        "flute",
        "cello",
        "glass",
        ("harp", "arp"),
        ("contrabass", "whole"),
        "glock",
        Some(("musicbox", "halo", "harp")),
    ),
    (
        "frost",
        "ehorn",
        "clarinet",
        "cello",
        "warm",
        ("harp", "harp"),
        ("fretless", "whole"),
        "vibes",
        Some(("oohs", "halo", "harp")),
    ),
    (
        "glow",
        "vibes",
        "flute",
        "cello",
        "newage",
        ("marimba", "arp"),
        ("fretless", "root5"),
        "kalimba",
        Some(("vibes", "halo", "harp")),
    ),
    (
        "fire",
        "horn",
        "cello",
        "bassoon",
        "slowstr",
        ("pizz", "pulse"),
        ("contrabass", "root5"),
        "tubular",
        Some(("ehorn", "warm", "harp")),
    ),
    (
        "wind",
        "panflute",
        "flute",
        "cello",
        "glass",
        ("harp", "arp"),
        ("fretless", "whole"),
        "glock",
        Some(("ocarina", "halo", "harp")),
    ),
    (
        "desert",
        "oboe",
        "panflute",
        "bassoon",
        "slowstr",
        ("sitar", "arp"),
        ("bass", "root5"),
        "kalimba",
        Some(("flute", "halo", "koto")),
    ),
    (
        "dark",
        "cello",
        "ehorn",
        "clarinet",
        "choir",
        ("harp", "harp"),
        ("contrabass", "whole"),
        "celesta",
        Some(("oohs", "choirpad", "harp")),
    ),
    (
        "grey",
        "horn",
        "cello",
        "bassoon",
        "strings",
        ("harp", "arp"),
        ("contrabass", "root5"),
        "tubular",
        Some(("clarinet", "warm", "harp")),
    ),
    (
        "ruins",
        "recorder",
        "ocarina",
        "cello",
        "choir",
        ("harp", "harp"),
        ("contrabass", "pedal"),
        "tubular",
        Some(("ocarina", "choirpad", "harp")),
    ),
    (
        "mist",
        "ocarina",
        "ehorn",
        "cello",
        "halo",
        ("harp", "arp"),
        ("fretless", "whole"),
        "vibes",
        Some(("ocarina", "halo", "harp")),
    ),
    (
        "island",
        "flute",
        "oboe",
        "cello",
        "choir",
        ("harp", "arp"),
        ("bass", "root5"),
        "kalimba",
        Some(("flute", "halo", "harp")),
    ),
    (
        "mine",
        "marimba",
        "clarinet",
        "bassoon",
        "strings",
        ("pizz", "pulse"),
        ("fbass", "walk"),
        "xylo",
        None,
    ),
    (
        "roots",
        "cello",
        "clarinet",
        "bassoon",
        "slowstr",
        ("kalimba", "arp"),
        ("contrabass", "whole"),
        "vibes",
        None,
    ),
    (
        "crypt",
        "celesta",
        "oohs",
        "cello",
        "choir",
        ("harp", "harp"),
        ("contrabass", "whole"),
        "glock",
        None,
    ),
    (
        "archive",
        "flute",
        "celesta",
        "cello",
        "glass",
        ("harp", "arp"),
        ("contrabass", "whole"),
        "musicbox",
        None,
    ),
    (
        "vault",
        "vibes",
        "horn",
        "cello",
        "strings",
        ("harp", "arp"),
        ("bass", "root5"),
        "glock",
        None,
    ),
    (
        "forge",
        "horn",
        "cello",
        "bassoon",
        "slowstr",
        ("pizz", "pulse"),
        ("contrabass", "root5"),
        "tubular",
        None,
    ),
    (
        "throne",
        "horn",
        "choir",
        "cello",
        "organ",
        ("strings", "chorale"),
        ("contrabass", "whole"),
        "tubular",
        None,
    ),
    (
        "battle",
        "brass",
        "horn",
        "cello",
        "strings",
        ("pizz", "pulse"),
        ("contrabass", "root5"),
        "tubular",
        None,
    ),
    (
        "home",
        "piano",
        "flute",
        "cello",
        "strings",
        ("harp", "arp"),
        ("bass", "root5"),
        "musicbox",
        Some(("epiano", "warm", "harp")),
    ),
    (
        "moon",
        "celesta",
        "oohs",
        "cello",
        "halo",
        ("harp", "harp"),
        ("fretless", "whole"),
        "glock",
        Some(("musicbox", "halo", "harp")),
    ),
    (
        "sea",
        "horn",
        "oboe",
        "cello",
        "strings",
        ("harp", "lilt"),
        ("contrabass", "lilt"),
        "tubular",
        Some(("clarinet", "halo", "harp")),
    ),
    (
        "spiral",
        "ocarina",
        "panflute",
        "cello",
        "halo",
        ("kalimba", "arp"),
        ("fretless", "whole"),
        "vibes",
        Some(("ocarina", "halo", "harp")),
    ),
    (
        "grove",
        "recorder",
        "oboe",
        "cello",
        "slowstr",
        ("koto", "arp"),
        ("contrabass", "whole"),
        "kalimba",
        Some(("ocarina", "halo", "koto")),
    ),
    (
        "flame",
        "cello",
        "horn",
        "bassoon",
        "warm",
        ("pizz", "pulse"),
        ("contrabass", "pedal"),
        "tubular",
        Some(("ehorn", "warm", "harp")),
    ),
    (
        "gravity",
        "horn",
        "cello",
        "bassoon",
        "slowstr",
        ("strings", "chorale"),
        ("contrabass", "pedal"),
        "tubular",
        Some(("cello", "slowstr", "harp")),
    ),
    (
        "ether",
        "celesta",
        "flute",
        "cello",
        "glass",
        ("musicbox", "arp"),
        ("fretless", "whole"),
        "glock",
        Some(("musicbox", "halo", "harp")),
    ),
    (
        "void",
        "ehorn",
        "cello",
        "clarinet",
        "choirpad",
        ("harp", "harp"),
        ("contrabass", "whole"),
        "celesta",
        Some(("oohs", "choirpad", "harp")),
    ),
];

/// The names of the ensembles, in order.
pub fn ensemble_names() -> Vec<&'static str> {
    ENSEMBLE_ROWS.iter().map(|r| r.0).collect()
}

pub fn ensemble(name: &str) -> Option<Ensemble> {
    ENSEMBLE_ROWS.iter().find(|r| r.0 == name).map(|r| Ensemble {
        mel: r.1,
        mel2: r.2,
        ctr: r.3,
        pad: r.4,
        acc: r.5,
        bass: r.6,
        feat: r.7,
        night: r.8,
    })
}

/// The melody's octave by instrument (octaves only: anything else would transpose).
fn mel_shift(name: &str) -> i64 {
    match name {
        "celesta" | "glock" | "musicbox" => 12,
        "cello" | "bassoon" => -12,
        _ => 0,
    }
}

/// xorshift32: the same seed, the same piece.
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Rng {
        Rng(if seed == 0 { 1 } else { seed })
    }

    fn next(&mut self) -> u32 {
        let mut s = self.0;
        s ^= s << 13;
        s ^= s >> 17;
        s ^= s << 5;
        self.0 = s;
        s
    }

    /// The index of the item drawn with these weights.
    fn pick(&mut self, weights: &[f64]) -> usize {
        let tot = fm::total(weights.iter().copied());
        let mut x = (self.next() as f64 / 4294967295.0) * tot;
        for (i, w) in weights.iter().enumerate() {
            x -= w;
            if x <= 0.0 {
                return i;
            }
        }
        weights.len() - 1
    }
}

/// FNV-1a, 32 bits, over the UTF-8 bytes.
pub fn fnv(text: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for c in text.bytes() {
        h = (h ^ c as u32).wrapping_mul(16777619);
    }
    h
}

fn sections(bars: usize) -> Vec<&'static str> {
    let rep = |s, n| std::iter::repeat_n(s, n);
    if bars <= 16 {
        rep("A", 8).chain(rep("B", bars - 8)).collect()
    } else if bars <= 24 {
        rep("A", 8).chain(rep("B", 8)).chain(rep("A2", bars - 16)).collect()
    } else {
        rep("A", 8)
            .chain(rep("A2", 8))
            .chain(rep("B", 8))
            .chain(rep("A3", bars - 24))
            .collect()
    }
}

/// The octave of each degree: the nearest to the previous note, within [lo, hi].
fn fold(raw: &[i64], lo: i64, hi: i64) -> Vec<i64> {
    let mut out = Vec::with_capacity(raw.len());
    let mut prev: Option<i64> = None;
    for &d in raw {
        let base = d.rem_euclid(7);
        let mut cands: Vec<i64> = (-3..4).map(|k| base + 7 * k).filter(|&c| lo <= c && c <= hi).collect();
        if cands.is_empty() {
            cands = vec![base.max(lo).min(hi)];
        }
        let cur = match prev {
            None => {
                let mid = (lo + hi) as f64 / 2.0;
                first_min(&cands, |&c| (c as f64 - mid).abs())
            }
            Some(p) => first_min_by(&cands, |&c| ((c - p).abs(), c)),
        };
        out.push(cur);
        prev = Some(cur);
    }
    out
}

/// `min(items, key=…)` for a float key: the first item with the least key.
fn first_min<T: Copy>(items: &[T], key: impl Fn(&T) -> f64) -> T {
    let mut best = items[0];
    let mut bk = key(&best);
    for it in &items[1..] {
        let k = key(it);
        if k < bk {
            best = *it;
            bk = k;
        }
    }
    best
}

/// `min(items, key=…)` for an ordered key.
fn first_min_by<T: Copy, K: PartialOrd>(items: &[T], key: impl Fn(&T) -> K) -> T {
    let mut best = items[0];
    let mut bk = key(&best);
    for it in &items[1..] {
        let k = key(it);
        if k < bk {
            best = *it;
            bk = k;
        }
    }
    best
}

fn in_chord(d: i64, r: i64) -> bool {
    (0..3).any(|k| (r + 2 * k).rem_euclid(7) == d.rem_euclid(7))
}

fn snap_to_chord(d: i64, r: i64, prev: i64) -> i64 {
    if in_chord(d, r) {
        return d;
    }
    let cands: Vec<i64> = [-1, 1, -2, 2]
        .iter()
        .map(|s| d + s)
        .filter(|&c| in_chord(c, r))
        .collect();
    first_min_by(&cands, |&c| ((c - d).abs(), (c - prev).abs()))
}

/// n notes from a towards b (b comes on the next strong beat): passing notes, neighbours or turns.
fn figure(a: i64, b: i64, n: usize) -> Vec<i64> {
    if n == 1 {
        return vec![a];
    }
    let diff = b - a;
    let s = if diff > 0 { 1 } else { -1 };
    if diff == 0 {
        return if n != 3 {
            [a, a + 1, a, a - 1][..n.min(4)].to_vec()
        } else {
            vec![a, a + 1, a - 1]
        };
    }
    if diff.unsigned_abs() as usize >= n {
        return (0..n as i64)
            .map(|k| a + py_round((diff * k) as f64 / n as f64))
            .collect();
    }
    let mut core = vec![a];
    core.extend((1..diff.abs()).map(|k| a + s * k));
    let need = n - core.len();
    let mut out = match need {
        1 => vec![a, a - s],
        2 => vec![a, a - s, a],
        _ => return [a, a + s, a, a - s][..n.min(4)].to_vec(),
    };
    out.extend(&core[1..]);
    out
}

/// What day, night and combat share: metre, scale, structural notes and chords.
pub struct Plan {
    pub m: Meter,
    pub bars: usize,
    pub slots: usize,
    pub mode: String,
    pub scale: [i64; 7],
    pub tonic: i64,
    pub src: Src,
    pub deg: Vec<i64>,
    pub roots: Vec<i64>,
    pub sect: Vec<&'static str>,
}

/// The recipe of a piece (`spec` in Python).
pub struct Spec {
    pub seed: String,
    pub title: String,
    pub math: String,
    pub source: String,
    pub args: Vec<(String, f64)>,
    pub mode: String,
    pub tonic: i64,
    pub bpm: i64,
    pub meter: String,
    pub bars: usize,
    pub ensemble: String,
    pub density: String,
    pub lush: bool,
    pub perc: String,
}

pub fn plan(spec: &Spec) -> Plan {
    let m = METERS.iter().find(|(n, _)| *n == spec.meter).expect("meter").1;
    let bars = spec.bars;
    let slots = bars * m.slots;
    let src = sources::source(&spec.source, slots, bars, &spec.args);
    let mut raw: Vec<i64> = src.skeleton.iter().take(slots).copied().collect();
    if raw.len() < slots && !raw.is_empty() {
        let reps = slots / raw.len() + 1;
        raw = raw.repeat(reps);
        raw.truncate(slots);
    }
    let mut deg = fold(&raw, -2, 8);
    let (half, pre) = cadence(&spec.mode);
    let mut cad: BTreeMap<usize, Vec<i64>> = BTreeMap::new();
    cad.insert(0, vec![0]);
    for b in 1..bars {
        let pos = b % 8;
        if b == bars - 1 || pos == 3 {
            cad.insert(b, half.clone());
        } else if pos == 6 && b != bars - 2 {
            cad.insert(b, pre.clone());
        } else if pos == 7 {
            cad.insert(b, vec![0]);
        }
    }
    let downbeats: Vec<i64> = (0..bars).map(|b| deg[b * m.slots]).collect();
    let (roots, down) = harmonize(&spec.mode, &downbeats, &cad);
    for b in 0..bars {
        deg[b * m.slots] = down[b];
        for k in 1..m.slots {
            let j = b * m.slots + k;
            deg[j] = snap_to_chord(deg[j], roots[b], deg[j - 1]);
        }
    }
    Plan {
        m,
        bars,
        slots,
        mode: spec.mode.clone(),
        scale: scale(&spec.mode).expect("mode"),
        tonic: spec.tonic,
        src,
        deg,
        roots,
        sect: sections(bars),
    }
}

fn vel(x: f64) -> i64 {
    py_round(x).clamp(1, 127)
}

type Note = (i64, i64, i64, i64);

/// Move the whole track by octaves so that its median falls in the instrument's comfortable register.
fn fit(notes: Vec<Note>, prog: i64) -> Vec<Note> {
    let (lo, hi) = GM_RANGE.iter().find(|r| r.0 == prog).map_or((24, 108), |r| (r.1, r.2));
    if notes.is_empty() {
        return notes;
    }
    let mut ps: Vec<i64> = notes.iter().map(|n| n.2).collect();
    ps.sort();
    let med = ps[ps.len() / 2];
    let mut shift = 0;
    while med + shift < lo + 4 && shift < 36 {
        shift += 12;
    }
    while med + shift > hi - 4 && shift > -36 {
        shift -= 12;
    }
    notes.into_iter().map(|(t, d, p, v)| (t, d, p + shift, v)).collect()
}

fn track(name: &str, ch: i64, prog: Option<i64>, notes: Vec<Note>, volume: i64, pan: i64) -> Track {
    let mut notes = match prog {
        Some(p) => fit(notes, p),
        None => notes,
    };
    notes.sort();
    Track {
        name: name.into(),
        channel: ch,
        program: prog,
        volume,
        pan,
        notes,
    }
}

fn voicings_for(pl: &Plan, lush: bool) -> Result<Vec<Vec<i64>>, String> {
    let fun = functions(&pl.mode);
    let (mut out, mut prev): (Vec<Vec<i64>>, Option<Vec<i64>>) = (Vec::new(), None);
    for &r in &pl.roots {
        let seventh = lush && fun[r as usize] != b'T';
        let pcs = chord_pcs(&pl.scale, pl.tonic % 12, r, seventh);
        let v = best_voicing(prev.as_deref(), &pcs, pl.tonic - 19, pl.tonic + 2, 4)?;
        prev = Some(v.clone());
        out.push(v);
    }
    Ok(out)
}

fn compose_day(pl: &Plan, spec: &Spec, night: bool) -> Result<Vec<Track>, String> {
    let (m, scale, tonic) = (pl.m, &pl.scale, pl.tonic);
    let pal = ensemble(&spec.ensemble).expect("ensemble");
    let (mut mel_i, mut pad_i, mut acc_i, mut acc_style) = (pal.mel, pal.pad, pal.acc.0, pal.acc.1);
    if night {
        let (a, b, c) = pal.night.expect("checked by the generator");
        (mel_i, pad_i, acc_i) = (a, b, c);
        acc_style = "harp";
    }
    let (bar, seg, slots_pb) = (m.bar, m.seg, m.slots);
    let slot_ticks = bar / slots_pb as i64;
    let mut rng = Rng::new(fnv(&format!("{}{}", spec.seed, if night { "n" } else { "" })));
    let dens = DENSITY.iter().find(|(n, _)| *n == spec.density).expect("density").1;
    let src = &pl.src;
    let dynamics: Vec<f64> = match &src.dynamics {
        Some(d) if !d.is_empty() => d.clone(),
        _ => vec![0.6; pl.bars],
    };
    let dy = |b: usize| dynamics[b % dynamics.len()];
    let voic = voicings_for(pl, spec.lush)?;
    let sect = &pl.sect;
    let deg = &pl.deg;
    let mshift = mel_shift(mel_i);

    // ---- melody
    let (mut mel, mut mel2): (Vec<Note>, Vec<Note>) = (Vec::new(), Vec::new());
    let mut rhythm_cache: HashMap<(bool, usize, usize), &'static [i64]> = HashMap::new();
    for j in 0..pl.slots {
        let (b, k) = (j / slots_pb, j % slots_pb);
        let (a, nxt) = (deg[j], deg[(j + 1) % pl.slots]);
        let cad = k == slots_pb - 1 && b % 4 == 3;
        let is_b = sect[b] == "B";
        let cell: &[i64] = if night {
            if cad {
                cadence_cells(seg)[1]
            } else {
                whole_cell(seg)
            }
        } else if cad {
            let cc = cadence_cells(seg);
            let w: Vec<f64> = [3.0, 4.0, 2.0][..cc.len()].to_vec();
            cc[rng.pick(&w)]
        } else {
            let key = (is_b, if b % 4 == 0 || b % 4 == 2 { 0 } else { b % 4 }, k);
            if let Some(&c) = rhythm_cache.get(&key) {
                c
            } else {
                let cs = cells(seg);
                let w: Vec<f64> = cs
                    .iter()
                    .map(|c| {
                        dens[c.len()]
                            * if is_b && c.len() >= 3 { 1.3 } else { 1.0 }
                            * if seg == 6 && c.len() == 1 { 0.25 } else { 1.0 }
                    })
                    .collect();
                let c = cs[rng.pick(&w)];
                rhythm_cache.insert(key, c);
                c
            }
        };
        let notes_n = cell.iter().filter(|&&d| d > 0).count();
        let fig = figure(a, nxt, notes_n);
        let mut t = b as i64 * bar + k as i64 * slot_ticks;
        let mut idx = 0;
        let arc = 0.9 + 0.12 * [0.2, 0.6, 1.0, 0.4][b % 4];
        for &d in cell {
            if d > 0 {
                let accent = if idx == 0 && k == 0 {
                    1.0
                } else if idx == 0 {
                    0.93
                } else {
                    0.84
                };
                let v = if night { 64.0 } else { 86.0 } * accent * arc * (0.82 + 0.36 * dy(b));
                let p = pitch(scale, tonic + mshift, fig[idx]);
                let dur = d * E8 - if night { 10 } else { 30 };
                if is_b && !night {
                    mel2.push((t, dur, p, vel(v)));
                } else {
                    mel.push((t, dur, p, vel(v)));
                }
                idx += 1;
            }
            t += d.abs() * E8;
        }
    }
    if night {
        // two equal structural notes in a row are one long note at night
        mel.sort();
        let mut merged: Vec<Note> = Vec::new();
        for n in mel {
            if let Some(last) = merged.last_mut() {
                if last.2 == n.2 && last.0 + last.1 + 10 >= n.0 && n.0 % bar != 0 {
                    last.1 = n.0 + n.1 - last.0;
                    continue;
                }
            }
            merged.push(n);
        }
        mel = merged;
    }

    // ---- pad (optimal voice leading; equal chords in a row are tied)
    let mut pad: Vec<Note> = Vec::new();
    for (b, v) in voic.iter().enumerate() {
        if b > 0 && voic[b - 1] == *v && b % 4 != 0 {
            let start = b as i64 * bar;
            for n in pad.iter_mut() {
                if n.0 + n.1 == start && v.contains(&n.2) {
                    n.1 += bar;
                }
            }
            continue;
        }
        let pv = vel(if night { 46.0 } else { 52.0 } * (0.85 + 0.3 * dy(b)));
        for &p in v {
            pad.push((b as i64 * bar, bar, p, pv));
        }
    }

    // ---- accompaniment
    let mut acc: Vec<Note> = Vec::new();
    let eighths = bar / E8;
    const ARP: [[usize; 8]; 4] = [
        [0, 1, 2, 3, 4, 3, 2, 1],
        [0, 2, 1, 3, 2, 4, 3, 1],
        [0, 1, 2, 4, 3, 2, 1, 2],
        [0, 2, 4, 2, 3, 1, 3, 2],
    ];
    let pat = ARP[(fnv(&spec.seed) % 4) as usize];
    for (b, v) in voic.iter().enumerate() {
        if let Some(mask) = &src.mask_acc {
            if !mask[b] {
                continue;
            }
        }
        let mut up = v.clone();
        up.push(v[1] + 12);
        up.sort();
        let t0 = b as i64 * bar;
        let accv = if night { 44.0 } else { 56.0 } * (0.85 + 0.3 * dy(b));
        match acc_style {
            "arp" => {
                for i in 0..eighths {
                    let note = up[pat[(i % 8) as usize] % up.len()] + 12;
                    acc.push((
                        t0 + i * E8,
                        2 * E8,
                        note,
                        vel(accv * if i % 2 == 0 { 1.0 } else { 0.86 }),
                    ));
                }
            }
            "harp" => {
                for k in 0..if night { 1 } else { slots_pb as i64 } {
                    for (n_i, &p) in up.iter().enumerate() {
                        acc.push((
                            t0 + k * slot_ticks + n_i as i64 * 36,
                            if night { bar } else { slot_ticks },
                            p + 12,
                            vel(accv * (0.9 + 0.03 * n_i as f64)),
                        ));
                    }
                }
            }
            "pulse" => {
                let beats = if m.unit == 4 { m.beats } else { 2 };
                let q = bar / beats;
                for i in 0..beats {
                    for &p in &v[1..] {
                        acc.push((t0 + i * q, E8, p + 12, vel(accv * if i == 0 { 1.0 } else { 0.85 })));
                    }
                }
            }
            "lilt" => {
                for i in [1, 2, 4, 5] {
                    for &p in &v[1..] {
                        acc.push((t0 + i * E8, E8, p + 12, vel(accv * 0.85)));
                    }
                }
            }
            "chorale" => {
                for k in 0..slots_pb as i64 {
                    for &p in v {
                        acc.push((t0 + k * slot_ticks, slot_ticks, p + 12, vel(accv)));
                    }
                }
            }
            _ => {}
        }
    }

    // ---- bass
    let mut bass: Vec<Note> = Vec::new();
    let mut prevb: Option<i64> = None;
    let (blo, bhi) = (tonic - 31, tonic - 13);
    let (bass_i, bass_style) = pal.bass;
    for (b, &r) in pl.roots.iter().enumerate() {
        if let Some(mask) = &src.mask_bass {
            if !mask[b] {
                continue;
            }
        }
        let rpc = (tonic + pitch(scale, 0, r)).rem_euclid(12);
        let fifth_pc = (tonic + pitch(scale, 0, r + 4)).rem_euclid(12);
        let near = |pc: i64| {
            let cands: Vec<i64> = (blo..=bhi).filter(|p| p.rem_euclid(12) == pc).collect();
            let target = prevb.map_or((blo + bhi) as f64 / 2.0, |p| p as f64);
            first_min(&cands, |&p| (p as f64 - target).abs())
        };
        let t0 = b as i64 * bar;
        let vb = if night { 60.0 } else { 72.0 } * (0.85 + 0.3 * dy(b));
        let style = if night { "whole" } else { bass_style };
        let p;
        if style == "pedal" {
            p = near(tonic.rem_euclid(12));
            bass.push((t0, bar, p, vel(vb)));
        } else if style == "root5" && spec.meter != "3/4" {
            let p0 = near(rpc);
            bass.push((t0, bar / 2, p0, vel(vb)));
            let q = near(fifth_pc);
            bass.push((t0 + bar / 2, bar / 2, q, vel(vb * 0.85)));
            p = q;
        } else if style == "walk" && spec.meter == "4/4" {
            let p0 = near(rpc);
            bass.push((t0, 960, p0, vel(vb)));
            let q = near(fifth_pc);
            bass.push((t0 + 960, 480, q, vel(vb * 0.85)));
            let nr = pl.roots[(b + 1) % pl.bars];
            let npc = (tonic + pitch(scale, 0, nr)).rem_euclid(12);
            let target = near(npc);
            bass.push((t0 + 1440, 480, target + if target < q { 1 } else { -1 }, vel(vb * 0.8)));
            p = q;
        } else if style == "lilt" {
            p = near(rpc);
            bass.push((t0, bar / 2, p, vel(vb)));
            let q = near(fifth_pc);
            bass.push((t0 + bar / 2, bar / 2, q, vel(vb * 0.85)));
        } else {
            p = near(rpc);
            bass.push((t0, bar, p, vel(vb)));
        }
        prevb = Some(p);
    }

    // ---- counter-melody (sections B and A2/A3): the chord tone under the melody that moves least
    let mut ctr: Vec<Note> = Vec::new();
    if !night {
        let mut prevc: Option<i64> = None;
        for (j, &d) in deg.iter().enumerate().take(pl.slots) {
            let (b, k) = (j / slots_pb, j % slots_pb);
            if sect[b] == "A" {
                continue;
            }
            let tones: Vec<i64> = (d - 7..d - 1).filter(|&c| in_chord(c, pl.roots[b])).collect();
            let c = match prevc {
                None => *tones.last().expect("a chord tone"),
                Some(pc) => first_min_by(&tones, |&c| ((c - pc).abs(), -c)),
            };
            ctr.push((
                b as i64 * bar + k as i64 * slot_ticks,
                slot_ticks - 20,
                pitch(scale, tonic, c),
                vel(60.0 * (0.85 + 0.3 * dy(b))),
            ));
            prevc = Some(c);
        }
    }

    // ---- bells: the structure of the source
    let mut feat: Vec<Note> = Vec::new();
    for &(tb, idx) in &src.feature {
        let b = tb.trunc() as usize;
        if b >= pl.bars || (!night && sect[b] == "A") {
            continue;
        }
        if let Some(mask) = &src.mask_feature {
            if !mask[b] {
                continue;
            }
        }
        let r = pl.roots[b];
        let off = [0, 2, 4, 7, 9, 11][idx.rem_euclid(6) as usize];
        let p = pitch(scale, tonic + 12, r + off);
        let t = py_round(tb * bar as f64 / 20.0) * 20;
        let base = if night { 40.0 } else { 52.0 };
        feat.push((
            t,
            (3 * E8).min((b as i64 + 1) * bar - t),
            p,
            vel(base * (0.9 + 0.2 * (idx + b as i64).rem_euclid(2) as f64)),
        ));
    }

    // ---- soft percussion
    let mut perc: Vec<Note> = Vec::new();
    if !night {
        if !src.perc.is_empty() {
            for &(tb, note, v) in &src.perc {
                if (tb.trunc() as usize) < pl.bars {
                    perc.push((py_round(tb * bar as f64 / 20.0) * 20, E8 / 2, note, vel(v as f64 * 0.8)));
                }
            }
        } else if spec.perc == "hand" {
            for (b, s) in sect.iter().enumerate().take(pl.bars) {
                if *s == "A" && b < 4 {
                    continue;
                }
                for i in 0..eighths {
                    let t = b as i64 * bar + i * E8;
                    if (i * 3) % eighths < 3 {
                        perc.push((t, E8, if i == 0 { 45 } else { 47 }, if i == 0 { 54 } else { 42 }));
                    }
                    if i % 2 == 1 {
                        perc.push((t, E8 / 2, 70, 30));
                    }
                }
            }
        }
    }

    let mut tracks = vec![track("Melody", 0, Some(program(mel_i)), mel, 100, 72)];
    if !mel2.is_empty() {
        let shift = mel_shift(pal.mel2) - mshift;
        let mel2 = mel2.into_iter().map(|(t, d, p, v)| (t, d, p + shift, v)).collect();
        tracks.push(track("Melody B", 1, Some(program(pal.mel2)), mel2, 96, 56));
    }
    tracks.push(track("Pad", 2, Some(program(pad_i)), pad, 78, 64));
    tracks.push(track("Accompaniment", 3, Some(program(acc_i)), acc, 84, 44));
    tracks.push(track("Bass", 4, Some(program(bass_i)), bass, 96, 64));
    if !ctr.is_empty() {
        tracks.push(track("Counter", 5, Some(program(pal.ctr)), ctr, 80, 84));
    }
    if !feat.is_empty() {
        tracks.push(track("Bells", 6, Some(program(pal.feat)), feat, 74, 96));
    }
    if !perc.is_empty() {
        tracks.push(track("Percussion", 9, None, perc, 70, 64));
    }
    Ok(tracks)
}

/// The combat layer: over the day layer, the same chords, tempo and length.
fn compose_combat(pl: &Plan) -> Result<Vec<Track>, String> {
    let (m, scale, tonic) = (pl.m, &pl.scale, pl.tonic);
    let bar = m.bar;
    let eighths = bar / E8;
    let (mut ost, mut brass, mut timp, mut drums): (Vec<Note>, Vec<Note>, Vec<Note>, Vec<Note>) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let voic = voicings_for(pl, false)?;
    let first = |lo: i64, hi: i64, pc: i64| (lo..hi).find(|p| p.rem_euclid(12) == pc).expect("a pitch of the class");
    for (b, &r) in pl.roots.iter().enumerate() {
        let b64 = b as i64;
        let t0 = b64 * bar;
        let rpc = (tonic + pitch(scale, 0, r)).rem_euclid(12);
        let fpc = (tonic + pitch(scale, 0, r + 4)).rem_euclid(12);
        let root = first(tonic - 30, tonic - 17, rpc);
        let fifth = first(root, root + 12, fpc);
        for i in 0..eighths {
            let p = if i % 4 == 2 {
                fifth
            } else {
                root + if i % 4 == 3 { 12 } else { 0 }
            };
            ost.push((t0 + i * E8, E8 - 15, p, if i % 2 == 0 { 80 } else { 66 }));
        }
        let v = &voic[b];
        brass.extend(v[1..].iter().map(|&p| (t0, 420, p, 84)));
        if b % 2 == 1 {
            brass.extend(v[1..].iter().map(|&p| (t0 + bar - 2 * E8, 2 * E8 - 20, p, 76)));
        }
        timp.push((t0, 300, first(38, 55, rpc), 90));
        timp.push((t0 + bar / 2, 300, first(38, 55, fpc), 74));
        for i in 0..eighths {
            if (i * 3) % eighths < 3 {
                drums.push((t0 + i * E8, E8, 36, if i == 0 { 92 } else { 78 }));
            }
        }
        for i in 0..eighths * 2 {
            if (i * 5) % (eighths * 2) < 5 {
                drums.push((t0 + i * (E8 / 2), E8 / 2, [45, 47, 50][((b64 + i) % 3) as usize], 70));
            }
        }
        if b % 8 == 0 {
            drums.push((t0, E8 * 2, 49, 64));
        }
    }
    Ok(vec![
        track("Ostinato", 0, Some(program("strings")), ost, 92, 54),
        track("Brass", 1, Some(program("brass")), brass, 88, 74),
        track("Timpani", 2, Some(program("timpani")), timp, 96, 64),
        track("War drums", 9, None, drums, 84, 64),
    ])
}

/// What `compose` returns: the arguments of `smf.encode`.
pub struct Composed {
    pub title: String,
    pub text: String,
    pub bpm: i64,
    pub beats_per_bar: i64,
    pub beat_unit: i64,
    pub length_ticks: i64,
    pub tracks: Vec<Track>,
}

pub fn compose(spec: &Spec, kind: &str) -> Result<Composed, String> {
    let pl = plan(spec);
    let bpm = if kind == "night" {
        py_round(spec.bpm as f64 * 0.85)
    } else {
        spec.bpm
    };
    let tracks = if kind == "combat" {
        compose_combat(&pl)?
    } else {
        compose_day(&pl, spec, kind == "night")?
    };
    let suffix = match kind {
        "night" => " (Night)",
        "combat" => " (Combat layer)",
        _ => "",
    };
    Ok(Composed {
        title: format!("{}{suffix}", spec.title),
        text: spec.math.clone(),
        bpm,
        beats_per_bar: pl.m.beats,
        beat_unit: pl.m.unit,
        length_ticks: pl.bars as i64 * pl.m.bar,
        tracks,
    })
}
