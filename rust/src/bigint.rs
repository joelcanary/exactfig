//! Arbitrary-precision integers, without dependencies: what Python's `int` gives for +, −, ×, floor division `//`,
//! `str()` and `int(str)`, and for `float(int)`, true division `/`, `bit_length()` and `>>`. Used where exactfig computes exactly with big numbers (the order of the sandpile group).
//!
//! Sign and magnitude; the magnitude is little-endian base-2³² limbs with no high zero limbs, so zero is the empty
//! vector (and never negative). Division is Knuth's algorithm D (TAOCP vol. 2, §4.3.1).

use std::cmp::Ordering;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct BigInt {
    neg: bool,
    mag: Vec<u32>,
}

fn trim(mut v: Vec<u32>) -> Vec<u32> {
    while v.last() == Some(&0) {
        v.pop();
    }
    v
}

fn cmp_mag(a: &[u32], b: &[u32]) -> Ordering {
    if a.len() != b.len() {
        return a.len().cmp(&b.len());
    }
    for i in (0..a.len()).rev() {
        if a[i] != b[i] {
            return a[i].cmp(&b[i]);
        }
    }
    Ordering::Equal
}

fn add_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let (a, b) = if a.len() >= b.len() { (a, b) } else { (b, a) };
    let mut out = Vec::with_capacity(a.len() + 1);
    let mut carry = 0u64;
    for (i, &x) in a.iter().enumerate() {
        let s = x as u64 + *b.get(i).unwrap_or(&0) as u64 + carry;
        out.push(s as u32);
        carry = s >> 32;
    }
    if carry != 0 {
        out.push(carry as u32);
    }
    out
}

/// a − b for |a| ≥ |b|.
fn sub_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    let mut out = Vec::with_capacity(a.len());
    let mut borrow = 0i64;
    for (i, &x) in a.iter().enumerate() {
        let mut d = x as i64 - *b.get(i).unwrap_or(&0) as i64 - borrow;
        borrow = 0;
        if d < 0 {
            d += 1 << 32;
            borrow = 1;
        }
        out.push(d as u32);
    }
    trim(out)
}

fn mul_mag(a: &[u32], b: &[u32]) -> Vec<u32> {
    if a.is_empty() || b.is_empty() {
        return Vec::new();
    }
    let mut out = vec![0u32; a.len() + b.len()];
    for (i, &x) in a.iter().enumerate() {
        let mut carry = 0u64;
        for (j, &y) in b.iter().enumerate() {
            let t = x as u64 * y as u64 + out[i + j] as u64 + carry;
            out[i + j] = t as u32;
            carry = t >> 32;
        }
        out[i + b.len()] = carry as u32;
    }
    trim(out)
}

/// (a / d, a % d) for a one-limb divisor d > 0.
fn divmod_small(a: &[u32], d: u32) -> (Vec<u32>, u32) {
    let mut q = vec![0u32; a.len()];
    let mut r = 0u64;
    for i in (0..a.len()).rev() {
        let cur = (r << 32) | a[i] as u64;
        q[i] = (cur / d as u64) as u32;
        r = cur % d as u64;
    }
    (trim(q), r as u32)
}

/// (⌊a / b⌋, a mod b) of magnitudes, b ≠ 0: Knuth's algorithm D.
fn divmod_mag(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    assert!(!b.is_empty(), "division by zero");
    if cmp_mag(a, b) == Ordering::Less {
        return (Vec::new(), a.to_vec());
    }
    if b.len() == 1 {
        let (q, r) = divmod_small(a, b[0]);
        return (q, trim(vec![r]));
    }
    // D1: normalise so that the divisor's top limb has its high bit set
    let s = b[b.len() - 1].leading_zeros();
    let shl = |v: &[u32], extra: bool| -> Vec<u32> {
        let mut out = Vec::with_capacity(v.len() + 1);
        let mut carry = 0u32;
        for &x in v {
            out.push(if s == 0 { x } else { (x << s) | carry });
            carry = if s == 0 { 0 } else { x >> (32 - s) };
        }
        if extra {
            out.push(carry);
        }
        out
    };
    let v = shl(b, false);
    let mut u = shl(a, true);
    let (n, m) = (v.len(), a.len() - b.len());
    let mut q = vec![0u32; m + 1];
    let base = 1u64 << 32;
    let (vt, vs) = (v[n - 1] as u64, v[n - 2] as u64);
    for j in (0..=m).rev() {
        // D3: estimate the quotient digit from the top two limbs, then correct it at most twice
        let num = ((u[j + n] as u64) << 32) | u[j + n - 1] as u64;
        let mut qhat = num / vt;
        let mut rhat = num % vt;
        while qhat >= base || qhat * vs > ((rhat << 32) | u[j + n - 2] as u64) {
            qhat -= 1;
            rhat += vt;
            if rhat >= base {
                break;
            }
        }
        // D4: u[j..j+n+1] −= qhat · v
        let mut borrow = 0i64;
        let mut carry = 0u64;
        for i in 0..n {
            let p = qhat * v[i] as u64 + carry;
            carry = p >> 32;
            let t = u[i + j] as i64 - borrow - (p & 0xffff_ffff) as i64;
            u[i + j] = t as u32;
            borrow = if t < 0 { 1 } else { 0 };
        }
        let t = u[j + n] as i64 - borrow - carry as i64;
        u[j + n] = t as u32;
        // D5–D6: if it went negative, qhat was one too large: add v back
        if t < 0 {
            qhat -= 1;
            let mut c = 0u64;
            for i in 0..n {
                let s2 = u[i + j] as u64 + v[i] as u64 + c;
                u[i + j] = s2 as u32;
                c = s2 >> 32;
            }
            u[j + n] = u[j + n].wrapping_add(c as u32);
        }
        q[j] = qhat as u32;
    }
    // D8: the remainder is u[0..n] shifted back
    let mut r = vec![0u32; n];
    for i in 0..n {
        r[i] = if s == 0 {
            u[i]
        } else {
            (u[i] >> s) | (u[i + 1] << (32 - s))
        };
    }
    (trim(q), trim(r))
}

impl BigInt {
    pub fn zero() -> BigInt {
        BigInt::default()
    }

    pub fn from_i64(x: i64) -> BigInt {
        let m = x.unsigned_abs();
        BigInt {
            neg: x < 0,
            mag: trim(vec![m as u32, (m >> 32) as u32]),
        }
    }

    fn make(neg: bool, mag: Vec<u32>) -> BigInt {
        let mag = trim(mag);
        BigInt {
            neg: neg && !mag.is_empty(),
            mag,
        }
    }

    /// self · 2^k.
    pub fn shl(&self, k: usize) -> BigInt {
        if self.mag.is_empty() {
            return BigInt::zero();
        }
        let (limbs, bits) = (k / 32, (k % 32) as u32);
        let mut mag = vec![0u32; limbs];
        let mut carry = 0u32;
        for &x in &self.mag {
            mag.push(if bits == 0 { x } else { (x << bits) | carry });
            carry = if bits == 0 { 0 } else { x >> (32 - bits) };
        }
        mag.push(carry);
        BigInt::make(self.neg, mag)
    }

    /// −1, 0 or 1.
    pub fn signum(&self) -> i32 {
        if self.mag.is_empty() {
            0
        } else if self.neg {
            -1
        } else {
            1
        }
    }

    pub fn is_zero(&self) -> bool {
        self.mag.is_empty()
    }

    pub fn is_negative(&self) -> bool {
        self.neg
    }

    pub fn neg(&self) -> BigInt {
        BigInt::make(!self.neg, self.mag.clone())
    }

    pub fn add(&self, o: &BigInt) -> BigInt {
        if self.neg == o.neg {
            return BigInt::make(self.neg, add_mag(&self.mag, &o.mag));
        }
        match cmp_mag(&self.mag, &o.mag) {
            Ordering::Less => BigInt::make(o.neg, sub_mag(&o.mag, &self.mag)),
            _ => BigInt::make(self.neg, sub_mag(&self.mag, &o.mag)),
        }
    }

    pub fn sub(&self, o: &BigInt) -> BigInt {
        self.add(&o.neg())
    }

    pub fn mul(&self, o: &BigInt) -> BigInt {
        BigInt::make(self.neg != o.neg, mul_mag(&self.mag, &o.mag))
    }

    /// Python's `self // o` (rounded towards −∞) and `self % o` (with the sign of o). Panics when o is 0, as Python
    /// raises ZeroDivisionError.
    pub fn divmod_floor(&self, o: &BigInt) -> (BigInt, BigInt) {
        let (q, r) = divmod_mag(&self.mag, &o.mag);
        let (q, r) = (BigInt::make(self.neg != o.neg, q), BigInt::make(self.neg, r));
        if !r.is_zero() && r.neg != o.neg {
            (q.sub(&BigInt::from_i64(1)), r.add(o))
        } else {
            (q, r)
        }
    }

    pub fn div_floor(&self, o: &BigInt) -> BigInt {
        self.divmod_floor(o).0
    }

    /// |self|.
    pub fn abs(&self) -> BigInt {
        BigInt::make(false, self.mag.clone())
    }

    /// Python's `int.bit_length()`: the number of bits of |self|, 0 for 0.
    pub fn bit_length(&self) -> usize {
        match self.mag.last() {
            None => 0,
            Some(&top) => 32 * (self.mag.len() - 1) + (32 - top.leading_zeros() as usize),
        }
    }

    /// The positions of the ones of |self| in binary, from the units bit up.
    pub fn ones(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for (i, &x) in self.mag.iter().enumerate() {
            let mut b = x;
            while b != 0 {
                out.push(32 * i + b.trailing_zeros() as usize);
                b &= b - 1;
            }
        }
        out
    }

    /// Python's `self >> k` for self ≥ 0 (the bits below k dropped).
    pub fn shr(&self, k: usize) -> BigInt {
        debug_assert!(!self.neg);
        let (limbs, bits) = (k / 32, (k % 32) as u32);
        if limbs >= self.mag.len() {
            return BigInt::zero();
        }
        let src = &self.mag[limbs..];
        let mag = (0..src.len())
            .map(|i| {
                let hi = src.get(i + 1).copied().unwrap_or(0);
                if bits == 0 {
                    src[i]
                } else {
                    (src[i] >> bits) | (hi << (32 - bits))
                }
            })
            .collect();
        BigInt::make(false, mag)
    }

    /// |self| mod d, for d ≥ 1.
    pub fn rem_u32(&self, d: u32) -> u32 {
        let mut r = 0u64;
        for &x in self.mag.iter().rev() {
            r = ((r << 32) | x as u64) % d as u64;
        }
        r as u32
    }

    /// Python's `pow(self, e, m)` for self ≥ 0, e ≥ 0 and m ≥ 1: square and multiply from the top bit of e, each
    /// product reduced modulo m with Knuth's division.
    pub fn pow_mod(&self, e: &BigInt, m: &BigInt) -> BigInt {
        debug_assert!(!self.neg && !e.neg && !m.neg && !m.mag.is_empty());
        let red = |v: &[u32]| divmod_mag(v, &m.mag).1;
        let base = red(&self.mag);
        let mut acc = red(&[1]);
        for i in (0..e.bit_length()).rev() {
            acc = red(&mul_mag(&acc, &acc));
            if (e.mag[i / 32] >> (i % 32)) & 1 == 1 {
                acc = red(&mul_mag(&acc, &base));
            }
        }
        BigInt::make(false, acc)
    }

    /// Python's `math.isqrt(self)` for self ≥ 0: Newton's iteration from above.
    pub fn isqrt(&self) -> BigInt {
        debug_assert!(!self.neg);
        if self.mag.is_empty() {
            return BigInt::zero();
        }
        let mut x = BigInt::from_i64(1).shl(self.bit_length().div_ceil(2));
        loop {
            let y = x.add(&self.div_floor(&x)).shr(1);
            if y >= x {
                return x;
            }
            x = y;
        }
    }

    /// |self| as a u64, for |self| < 2^64.
    fn low_u64(&self) -> u64 {
        debug_assert!(self.mag.len() <= 2);
        self.mag.first().copied().unwrap_or(0) as u64 | (self.mag.get(1).copied().unwrap_or(0) as u64) << 32
    }

    /// Python's `float(self)`: correctly rounded, ties to even; None where Python raises OverflowError.
    pub fn to_f64(&self) -> Option<f64> {
        self.true_div(&BigInt::from_i64(1))
    }

    /// Python's `self / o` on integers (true division): the exact quotient correctly rounded to a double, ties to even,
    /// subnormals included; None where Python raises OverflowError. `o` is not 0.
    pub fn true_div(&self, o: &BigInt) -> Option<f64> {
        assert!(!o.is_zero(), "division by zero");
        let neg = self.neg != o.neg;
        let sign = |v: f64| if neg { -v } else { v };
        if self.is_zero() {
            return Some(sign(0.0));
        }
        let (a, b) = (self.abs(), o.abs());
        // q = floor(a·2^s / b) has 55 or 56 bits; the bits dropped below it are "sticky"
        let e = a.bit_length() as i64 - b.bit_length() as i64;
        let s = 55 - e;
        let (num, den) = if s >= 0 {
            (a.shl(s as usize), b)
        } else {
            (a, b.shl((-s) as usize))
        };
        let (q, r) = num.divmod_floor(&den);
        let (q, sticky) = (q.low_u64(), !r.is_zero());
        let bq = 64 - q.leading_zeros() as i64;
        let top = bq - 1 - s; // the exponent of the leading bit of a / b
        if top > 1024 {
            return None;
        }
        let p = if top >= -1022 { 53 } else { top + 1075 }; // the bits a double keeps at that exponent
        let d = bq - p; // bits to drop, at least 2
        let (m, exp) = if d >= 64 {
            // a / b is below half the smallest subnormal: 0 (q < 2^56 ≤ 2^(d−8))
            (0u64, 0i64)
        } else {
            let mut m = q >> d;
            let rem = q & ((1u64 << d) - 1);
            let half = 1u64 << (d - 1);
            if rem > half || (rem == half && (sticky || m & 1 == 1)) {
                m += 1;
            }
            (m, d - s)
        };
        let v = crate::fmath::scalbn(m as f64, exp as i32);
        if v.is_infinite() {
            return None;
        }
        Some(sign(v))
    }

    /// The integer whose decimal digits (ASCII, no sign, no separators) are `digits`.
    pub fn from_decimal(neg: bool, digits: &str) -> BigInt {
        let mut mag: Vec<u32> = Vec::new();
        for chunk in digits.as_bytes().chunks(9) {
            let mut v = 0u64;
            let mut scale = 1u64;
            for &c in chunk {
                v = v * 10 + (c - b'0') as u64;
                scale *= 10;
            }
            // mag = mag · 10^len + v
            let mut carry = v;
            for x in mag.iter_mut() {
                let t = *x as u64 * scale + carry;
                *x = t as u32;
                carry = t >> 32;
            }
            while carry != 0 {
                mag.push(carry as u32);
                carry >>= 32;
            }
        }
        BigInt::make(neg, mag)
    }
}

impl PartialOrd for BigInt {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for BigInt {
    fn cmp(&self, o: &Self) -> Ordering {
        match (self.neg, o.neg) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => cmp_mag(&self.mag, &o.mag),
            (true, true) => cmp_mag(&o.mag, &self.mag),
        }
    }
}

/// Decimal, as Python's `str(int)`.
impl fmt::Display for BigInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.mag.is_empty() {
            return f.write_str("0");
        }
        let mut parts = Vec::new();
        let mut m = self.mag.clone();
        while !m.is_empty() {
            let (q, r) = divmod_small(&m, 1_000_000_000);
            parts.push(r);
            m = q;
        }
        let mut s = String::new();
        if self.neg {
            s.push('-');
        }
        s += &parts.last().unwrap().to_string();
        for p in parts.iter().rev().skip(1) {
            s += &format!("{p:09}");
        }
        f.write_str(&s)
    }
}
