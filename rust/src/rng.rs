//! Deterministic randomness: the Rust port of `exactfig/rng.py`, stream for stream.
//!
//! xorshift32 (Marsaglia 2003) seeded with the first 4 bytes, little-endian, of the SHA-256 of the seed's text: equal
//! seeds give equal streams on every platform and in every process. A seed given as an integer is its decimal text, as
//! Python's `str(seed)`.

use crate::sha256::sha256;

/// The generator; `s` is the 32-bit state (never 0).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rng {
    pub s: u32,
}

fn seed_word(text: &str) -> u32 {
    let h = sha256(text.as_bytes());
    u32::from_le_bytes([h[0], h[1], h[2], h[3]])
}

impl Rng {
    /// Seeded from a text (an integer seed: pass its decimal text, e.g. `&42.to_string()`).
    pub fn new(seed: &str) -> Self {
        let s = seed_word(seed);
        Rng {
            s: if s == 0 { 0x9E3779B9 } else { s },
        }
    }

    /// The next 32 random bits.
    pub fn u32(&mut self) -> u32 {
        let mut x = self.s;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.s = x;
        x
    }

    /// A float in [0, 1) with 32 bits (exact: u32 / 2^32).
    pub fn random(&mut self) -> f64 {
        self.u32() as f64 / 4294967296.0
    }

    /// An integer in [a, b], both ends included, as a + u32 mod (b − a + 1); `b ≥ a`.
    pub fn randint(&mut self, a: i64, b: i64) -> i64 {
        let m = (b - a + 1) as u64;
        assert!(m > 0, "randint: empty range [{a}, {b}]");
        a + (self.u32() as u64 % m) as i64
    }

    /// A uniform float in [a, b).
    pub fn uniform(&mut self, a: f64, b: f64) -> f64 {
        a + (b - a) * self.random()
    }

    /// True with probability p.
    pub fn chance(&mut self, p: f64) -> bool {
        self.random() < p
    }

    /// An element of a non-empty slice (u32 mod its length).
    pub fn pick<'a, T>(&mut self, seq: &'a [T]) -> &'a T {
        let n = seq.len();
        &seq[self.u32() as usize % n]
    }

    /// One key by its weight, the options in their given order (as a Python dict keeps insertion order); the weights
    /// are summed left to right, as Python's `sum`.
    pub fn weighted<'a, K>(&mut self, options: &'a [(K, f64)]) -> &'a K {
        let total: f64 = options.iter().map(|(_, w)| *w).fold(0.0, |a, w| a + w);
        let mut r = self.random() * total;
        for (k, w) in options {
            r -= w;
            if r < 0.0 {
                return k;
            }
        }
        &options.last().expect("weighted: no options").0
    }

    /// An independent sub-stream: Rng(f"{state}:{label}").
    pub fn fork(&self, label: &str) -> Rng {
        Rng::new(&format!("{}:{}", self.s, label))
    }
}

/// A 31-bit integer seed from any text and a salt (SHA-256 of `seed|salt`).
pub fn seed_int(seed: &str, salt: &str) -> u32 {
    seed_word(&format!("{seed}|{salt}")) & 0x7FFF_FFFF
}
