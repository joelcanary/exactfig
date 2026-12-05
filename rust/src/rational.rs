//! Exact fractions with the values and the text of Python's `fractions.Fraction`.
//!
//! A fraction is kept as it was built (numerator and positive denominator, not reduced): equality, order, the integer
//! test and the floor are all exact by cross-multiplication, so the checks of a file need no greatest common divisor.
//! The text, as `str(Fraction)`, is reduced; it is only written into messages.

use crate::bigint::BigInt;
use std::cmp::Ordering;
use std::fmt;

#[derive(Clone, Debug)]
pub struct Rational {
    num: BigInt,
    den: BigInt,
}

/// The greatest common divisor of |a| and |b| (Euclid).
fn gcd(a: &BigInt, b: &BigInt) -> BigInt {
    let (mut a, mut b) = (a.abs(), b.abs());
    while !b.is_zero() {
        let r = a.divmod_floor(&b).1;
        a = b;
        b = r;
    }
    a
}

impl Rational {
    /// num / den; den is not zero.
    pub fn new(num: BigInt, den: BigInt) -> Rational {
        assert!(!den.is_zero(), "a zero denominator");
        if den.is_negative() {
            Rational {
                num: num.neg(),
                den: den.neg(),
            }
        } else {
            Rational { num, den }
        }
    }

    pub fn int(v: BigInt) -> Rational {
        Rational {
            num: v,
            den: BigInt::from_i64(1),
        }
    }

    pub fn from_i64(v: i64) -> Rational {
        Rational::int(BigInt::from_i64(v))
    }

    pub fn signum(&self) -> i32 {
        self.num.signum()
    }

    pub fn add(&self, o: &Rational) -> Rational {
        Rational {
            num: self.num.mul(&o.den).add(&o.num.mul(&self.den)),
            den: self.den.mul(&o.den),
        }
    }

    pub fn sub(&self, o: &Rational) -> Rational {
        self.add(&Rational {
            num: o.num.neg(),
            den: o.den.clone(),
        })
    }

    pub fn mul(&self, o: &Rational) -> Rational {
        Rational {
            num: self.num.mul(&o.num),
            den: self.den.mul(&o.den),
        }
    }

    /// self / o; o is not zero.
    pub fn div(&self, o: &Rational) -> Rational {
        Rational::new(self.num.mul(&o.den), self.den.mul(&o.num))
    }

    /// Whether the fraction is an integer (`denominator == 1` once reduced).
    pub fn is_integer(&self) -> bool {
        self.num.divmod_floor(&self.den).1.is_zero()
    }

    /// floor(self), as Python's `math.floor` (and `int()` of a fraction that is not negative).
    pub fn floor(&self) -> BigInt {
        self.num.div_floor(&self.den)
    }

    pub fn num(&self) -> &BigInt {
        &self.num
    }

    pub fn den(&self) -> &BigInt {
        &self.den
    }

    /// The same fraction in lowest terms (what every `Fraction` operation returns): for a chain of operations whose
    /// sizes would otherwise multiply, such as the addition of points on a curve.
    pub fn normalized(&self) -> Rational {
        let (num, den) = self.reduced();
        Rational { num, den }
    }

    /// (numerator, denominator) in lowest terms, the denominator positive.
    pub fn reduced(&self) -> (BigInt, BigInt) {
        let g = gcd(&self.num, &self.den);
        if g.is_zero() {
            return (BigInt::zero(), BigInt::from_i64(1));
        }
        (self.num.div_floor(&g), self.den.div_floor(&g))
    }
}

impl PartialEq for Rational {
    fn eq(&self, o: &Self) -> bool {
        self.num.mul(&o.den) == o.num.mul(&self.den)
    }
}

impl Eq for Rational {}

impl PartialOrd for Rational {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

impl Ord for Rational {
    fn cmp(&self, o: &Self) -> Ordering {
        self.num.mul(&o.den).cmp(&o.num.mul(&self.den))
    }
}

/// `str(Fraction)`: "p/q" in lowest terms, or "p" when the denominator is 1.
impl fmt::Display for Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (n, d) = self.reduced();
        if d == BigInt::from_i64(1) {
            write!(f, "{n}")
        } else {
            write!(f, "{n}/{d}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: i64, d: i64) -> Rational {
        Rational::new(BigInt::from_i64(n), BigInt::from_i64(d))
    }

    #[test]
    fn text_and_order() {
        assert_eq!(q(-5, 10).to_string(), "-1/2");
        assert_eq!(q(4, -2).to_string(), "-2");
        assert_eq!(q(0, -7).to_string(), "0");
        assert_eq!(q(6, 4), q(3, 2));
        assert!(q(1, 3) < q(1, 2) && q(-1, 2) < q(-1, 3));
        assert_eq!(q(7, 2).floor(), BigInt::from_i64(3));
        assert_eq!(q(-7, 2).floor(), BigInt::from_i64(-4));
        assert!(q(8, 4).is_integer() && !q(9, 4).is_integer());
        assert_eq!(q(3, 2).mul(&q(20, 3)).div(&Rational::from_i64(2)).to_string(), "5");
    }
}
