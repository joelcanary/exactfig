//! An upper bound for the rank of y² = x³ − n²x by complete 2-descent: dim Sel² − 2. Port of `exactfig/forge/descent.py`,
//! whose docstring says what is computed and why it is exact.

use crate::bigint::BigInt;
use std::collections::HashMap;

/// n is factored by trial division: at most 10^6 steps.
pub const MAX_N: i64 = 1_000_000_000_000;

/// `descent.prime_factors`: the primes of a squarefree n ≥ 1, in order.
fn prime_factors(n: &BigInt) -> Result<(i64, Vec<i64>), String> {
    let small = n.to_string().parse::<i64>().ok().filter(|v| *v <= MAX_N);
    let Some(n) = small else {
        return Err(format!(
            "n = {n} is more than {MAX_N}: too large to factor for the 2-descent"
        ));
    };
    let (mut out, mut m, mut d) = (Vec::new(), n, 2);
    while d * d <= m {
        if m % d == 0 {
            out.push(d);
            m /= d;
            if m % d == 0 {
                return Err(format!("the 2-descent needs a squarefree n, and {d}² divides {n}"));
            }
        }
        d += 1;
    }
    if m > 1 {
        out.push(m);
    }
    Ok((n, out))
}

/// `descent.class_at_2`: the class of x ≠ 0 modulo squares of Q_2, as three bits.
fn class_at_2(x: i128) -> u8 {
    let v = x.trailing_zeros();
    let u = x >> v;
    (v % 2) as u8 | ((u.rem_euclid(4) == 3) as u8) << 1 | (matches!(u.rem_euclid(8), 3 | 5) as u8) << 2
}

/// `descent.class_at_odd`: the class of x ≠ 0 modulo squares of Q_p, as two bits.
fn class_at_odd(mut x: i128, p: i128) -> u8 {
    let mut v = 0;
    while x % p == 0 {
        x /= p;
        v ^= 1;
    }
    let (mut base, mut e, mut r) = (x.rem_euclid(p), (p - 1) / 2, 1);
    while e > 0 {
        if e & 1 == 1 {
            r = r * base % p;
        }
        base = base * base % p;
        e >>= 1;
    }
    v | ((r == p - 1) as u8) << 1
}

/// `descent.third_point_at_2`: (x, x − n) modulo squares, for a point of E(Q_2) whose image is not a torsion point's.
fn third_point_at_2(n: i128) -> (i128, i128) {
    let torsion = [(1, 1), (-1, -n), (n, 2), (-n, -2 * n)].map(|(u, v)| (class_at_2(u), class_at_2(v)));
    for b in [1, 2, 4, 8] {
        for a in (-32..33).filter(|a| ![0, b, -b].contains(a)) {
            let [x, y, z] = [a, a - b, a + b].map(|t| class_at_2(n * t * b));
            if x ^ y ^ z == 0 && !torsion.contains(&(x, y)) {
                return (n * a * b, n * (a - b) * b);
            }
        }
    }
    unreachable!("E(Q_2)/2E(Q_2) has dimension 3 for every n")
}

/// A set of vectors over F_2 in echelon form: leading bit → vector. n ≤ 10^12 has at most 11 primes, so the classes at
/// all the places fit in 2 + 6 + 4·11 bits.
#[derive(Default)]
struct Basis(HashMap<u32, u64>);

impl Basis {
    /// Add v; whether the span grew.
    fn insert(&mut self, mut v: u64) -> bool {
        while v != 0 {
            let top = v.ilog2();
            match self.0.get(&top) {
                Some(b) => v ^= b,
                None => {
                    self.0.insert(top, v);
                    return true;
                }
            }
        }
        false
    }
}

/// `descent.selmer_bound`: dim Sel²(E_n) − 2, an upper bound for the rank; n squarefree, 1 ≤ n ≤ MAX_N.
pub fn selmer_bound(n: &BigInt) -> Result<usize, String> {
    let (n, primes) = prime_factors(n)?;
    let n = n as i128;
    let odd: Vec<i128> = primes.into_iter().filter(|p| *p > 2).map(i128::from).collect();
    // the class of the pair (a, b) at each place, shifted to its own bits: 2 at ∞, 6 at 2, 4 at each odd prime
    let at_every_place = |a: i128, b: i128| -> Vec<u64> {
        let mut out = vec![
            (a < 0) as u64 | ((b < 0) as u64) << 1,
            ((class_at_2(a) | class_at_2(b) << 3) as u64) << 2,
        ];
        for (i, &p) in odd.iter().enumerate() {
            out.push(((class_at_odd(a, p) | class_at_odd(b, p) << 2) as u64) << (8 + 4 * i));
        }
        out
    };
    let mut basis = Basis::default();
    let mut local = 0;
    for (a, b) in [(-1, -n), (n, 2)] {
        local += at_every_place(a, b).into_iter().filter(|c| basis.insert(*c)).count();
    }
    let (x, y) = third_point_at_2(n);
    local += basis.insert(((class_at_2(x) | class_at_2(y) << 3) as u64) << 2) as usize;
    assert_eq!(
        local,
        1 + 3 + 2 * odd.len(),
        "the dimension of the local images of E_{n}"
    );
    let units: Vec<i128> = [-1, 2].into_iter().chain(odd.iter().copied()).collect();
    let pairs = units.iter().map(|&s| (s, 1)).chain(units.iter().map(|&s| (1, s)));
    let outside = pairs
        .filter(|&(a, b)| basis.insert(at_every_place(a, b).into_iter().sum()))
        .count();
    Ok(2 * units.len() - outside - 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_ranks_and_the_case_where_the_bound_is_larger() {
        let known = [
            (1, 0),
            (2, 0),
            (5, 1),
            (6, 1),
            (7, 1),
            (17, 2),
            (34, 2),
            (41, 2),
            (1254, 3),
        ];
        for (n, r) in known {
            assert_eq!(selmer_bound(&BigInt::from_i64(n)), Ok(r), "{n}");
        }
        assert!(selmer_bound(&BigInt::from_i64(12)).is_err());
        assert!(selmer_bound(&BigInt::from_i64(MAX_N + 1)).is_err());
    }
}
