//! Portable floating-point maths: the same last bit on every machine.
//!
//! The Rust port of `exactfig/fmath.py`, bit for bit. IEEE 754 rounds `+ - * /` and `sqrt` correctly, so those give
//! identical results everywhere; `sin`, `cos`, `atan2`, `exp`, `log` and `pow` from a platform library do not. The
//! functions below are written with basic arithmetic, `sqrt`, `floor` and exact scalings by powers of two only, so a
//! recipe gives the same bytes on any platform by construction. Rust never contracts `a * b + c` into a fused
//! multiply-add unless asked to (`mul_add`), which this module never does.
//!
//! The algorithms and coefficients are those of fdlibm (s_sin.c, k_sin.c, k_cos.c, s_atan.c, e_atan2.c, e_exp.c,
//! e_log.c), accurate to about one unit in the last place over the ranges used here:
//!
//! ```text
//!     Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved.
//!     Developed at SunPro, a Sun Microsystems, Inc. business.
//!     Permission to use, copy, modify, and distribute this software is freely granted, provided that this notice
//!     is preserved.
//! ```
//!
//! `scalbn` follows the method of musl's scalbn.c (MIT licence), which scales in at most three exact steps and rounds
//! once, as C's `ldexp` (and Python's `math.ldexp`) must.
//!
//! Constants are written as their IEEE 754 bit patterns (the hex words of the fdlibm sources).

use std::fmt;

/// An argument outside the domain of a function (the Python version raises `ValueError` with the same message).
#[derive(Debug, Clone, PartialEq)]
pub struct DomainError(pub String);

impl fmt::Display for DomainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DomainError {}

const fn d(hi: u32, lo: u32) -> f64 {
    f64::from_bits(((hi as u64) << 32) | lo as u64)
}

pub const PI: f64 = std::f64::consts::PI;
pub const TAU: f64 = 2.0 * std::f64::consts::PI;

/// Python's `repr` of a float (`1e+300`, `-0.0`, `inf`, `nan`): the shortest digits that read back as `x`, written
/// fixed between 1e-4 and 1e16 and with an exponent of at least two digits outside.
///
/// Rust finds the same shortest digits, but when `x` lies exactly halfway between two of them (1059438285926254.25
/// between ...254.2 and ...254.3) it does not always take the one Python takes: Python's dtoa takes the even last
/// digit, as round-half-even does.
pub fn py_repr(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let short = format!("{:e}", x.abs());
    let (mantissa, exp) = short.split_once('e').unwrap();
    let mut digits: Vec<u8> = mantissa.bytes().filter(|b| b.is_ascii_digit()).collect();
    let mut exp: i32 = exp.parse().unwrap();
    // The exact value of a double has at most 767 significant digits; past them the formatter writes zeros.
    let exact = format!("{:.800e}", x.abs());
    let exact: Vec<u8> = exact
        .split_once('e')
        .unwrap()
        .0
        .bytes()
        .filter(|b| b.is_ascii_digit())
        .collect();
    let end = exact.iter().rposition(|&b| b != b'0').map_or(0, |i| i + 1);
    let n = digits.len();
    if end == n + 1 && exact[n] == b'5' && exact[n - 1] % 2 == 1 {
        // A tie, and the truncated candidate is odd: the even one is a unit up in the last place.
        let mut up = exact[..n].to_vec();
        let mut up_exp = exp;
        let mut i = n;
        loop {
            if i == 0 {
                up.insert(0, b'1');
                up.pop();
                up_exp += 1;
                break;
            }
            i -= 1;
            if up[i] == b'9' {
                up[i] = b'0';
            } else {
                up[i] += 1;
                break;
            }
        }
        while up.len() > 1 && up.last() == Some(&b'0') {
            up.pop();
        }
        let text = format!(
            "{}e{}",
            String::from_utf8(up.clone()).unwrap(),
            up_exp - up.len() as i32 + 1
        );
        if text.parse::<f64>() == Ok(x.abs()) {
            digits = up;
            exp = up_exp;
        }
    } else if end == n + 1 && exact[n] == b'5' && exact[n - 1] % 2 == 0 && digits[..] != exact[..n] {
        // A tie, and the truncated candidate is even.
        let text = format!(
            "{}e{}",
            String::from_utf8(exact[..n].to_vec()).unwrap(),
            exp - n as i32 + 1
        );
        if text.parse::<f64>() == Ok(x.abs()) {
            digits = exact[..n].to_vec();
            while digits.len() > 1 && digits.last() == Some(&b'0') {
                digits.pop();
            }
        }
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    let d = String::from_utf8(digits).unwrap();
    if (-4..16).contains(&exp) {
        let e = exp as usize;
        if exp >= 0 {
            if d.len() > e + 1 {
                format!("{}{}.{}", sign, &d[..e + 1], &d[e + 1..])
            } else {
                format!("{}{}{}.0", sign, d, "0".repeat(e + 1 - d.len()))
            }
        } else {
            format!("{}0.{}{}", sign, "0".repeat((-exp - 1) as usize), d)
        }
    } else {
        let frac = if d.len() > 1 {
            format!(".{}", &d[1..])
        } else {
            String::new()
        };
        format!(
            "{}{}{}e{}{:02}",
            sign,
            &d[..1],
            frac,
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    }
}

pub fn sqrt(x: f64) -> f64 {
    x.sqrt()
}

pub fn floor(x: f64) -> f64 {
    x.floor()
}

/// √(x² + y²) with basic arithmetic (a library hypot is not specified to the last bit).
pub fn hypot(x: f64, y: f64) -> f64 {
    sqrt(x * x + y * y)
}

/// Euclidean distance between two points of the same dimension.
pub fn dist(a: &[f64], b: &[f64]) -> f64 {
    sqrt(dist2(a, b))
}

/// The sum of numbers, the same on every Python version: Neumaier's compensated sum, as Python's built-in `sum()` of
/// floats does it from 3.12 on (`exactfig.fmath.total`).
pub fn total<I: IntoIterator<Item = f64>>(xs: I) -> f64 {
    let (mut s, mut c) = (0.0f64, 0.0f64);
    for x in xs {
        let t = s + x;
        if s.abs() >= x.abs() {
            c += (s - t) + x;
        } else {
            c += (x - t) + s;
        }
        s = t;
    }
    if c != 0.0 && c.is_finite() {
        s += c;
    }
    s
}

/// Squared Euclidean distance, summed in order (as `zip` does in Python: the shorter length wins).
pub fn dist2(a: &[f64], b: &[f64]) -> f64 {
    let mut s = 0.0;
    for (u, v) in a.iter().zip(b.iter()) {
        let d = u - v;
        s += d * d;
    }
    s
}

const DEG: f64 = PI / 180.0;

/// Degrees to radians by one multiplication with the double nearest π/180.
pub fn radians(deg: f64) -> f64 {
    deg * DEG
}

/// The exponent e of x = m · 2^e with 0.5 ≤ |m| < 1 (C's frexp); 0 for 0, inf and NaN.
pub fn frexp(x: f64) -> (f64, i32) {
    if x == 0.0 || !x.is_finite() {
        return (x, 0);
    }
    let bits = x.to_bits();
    let ex = ((bits >> 52) & 0x7ff) as i32;
    if ex == 0 {
        // subnormal: scale into the normal range first (exact)
        let (m, e) = frexp(x * f64::from_bits(0x4350000000000000)); // 2^54
        return (m, e - 54);
    }
    let m = f64::from_bits((bits & 0x800fffffffffffff) | 0x3fe0000000000000);
    (m, ex - 1022)
}

/// x · 2^n with a single rounding (C's ldexp / scalbn; the method of musl's scalbn.c).
pub fn scalbn(x: f64, n: i32) -> f64 {
    let mut y = x;
    let mut n = n;
    let p1023 = f64::from_bits(0x7fe0000000000000); // 2^1023
    let pm969 = f64::from_bits(0x0360000000000000); // 2^-1022 · 2^53 = 2^-969
    if n > 1023 {
        y *= p1023;
        n -= 1023;
        if n > 1023 {
            y *= p1023;
            n -= 1023;
            if n > 1023 {
                n = 1023;
            }
        }
    } else if n < -1022 {
        // scale by 2^-969 (not 2^-1022) so that the final multiplication, not this one, does the only rounding
        y *= pm969;
        n += 1022 - 53;
        if n < -1022 {
            y *= pm969;
            n += 1022 - 53;
            if n < -1022 {
                n = -1022;
            }
        }
    }
    y * f64::from_bits(((0x3ff + n) as u64) << 52)
}

// ---------------------------------------------------------------------------------------------- sin and cos
const INVPIO2: f64 = d(0x3FE45F30, 0x6DC9C883);
const PIO2_1: f64 = d(0x3FF921FB, 0x54400000);
const PIO2_1T: f64 = d(0x3DD0B461, 0x1A626331);
const PIO2_2: f64 = d(0x3DD0B461, 0x1A600000);
const PIO2_2T: f64 = d(0x3BA3198A, 0x2E037073);
const PIO2_3: f64 = d(0x3BA3198A, 0x2E000000);
const PIO2_3T: f64 = d(0x397B839A, 0x252049C1);
const PIO4: f64 = d(0x3FE921FB, 0x54442D18);
const REDUCE_MAX: f64 = d(0x413921FB, 0x00000000);

const S1: f64 = d(0xBFC55555, 0x55555549);
const S2: f64 = d(0x3F811111, 0x1110F8A6);
const S3: f64 = d(0xBF2A01A0, 0x19C161D5);
const S4: f64 = d(0x3EC71DE3, 0x57B1FE7D);
const S5: f64 = d(0xBE5AE5E6, 0x8A2B9CEB);
const S6: f64 = d(0x3DE5D93A, 0x5ACFD57C);

const C1: f64 = d(0x3FA55555, 0x5555554C);
const C2: f64 = d(0xBF56C16C, 0x16C15177);
const C3: f64 = d(0x3EFA01A0, 0x19CB1590);
const C4: f64 = d(0xBE927E4F, 0x809C52AD);
const C5: f64 = d(0x3E21EE9E, 0xBDB4B1C4);
const C6: f64 = d(0xBDA8FAE9, 0xBE8838D4);

fn ksin(x: f64, y: f64, iy: i32) -> f64 {
    let z = x * x;
    let v = z * x;
    let r = S2 + z * (S3 + z * (S4 + z * (S5 + z * S6)));
    if iy == 0 {
        return x + v * (S1 + z * r);
    }
    x - ((z * (0.5 * y - v * r) - y) - v * S1)
}

fn kcos(x: f64, y: f64) -> f64 {
    let z = x * x;
    let w = z * z;
    let r = z * (C1 + z * (C2 + z * C3)) + w * w * (C4 + z * (C5 + z * C6));
    let hz = 0.5 * z;
    let w = 1.0 - hz;
    w + (((1.0 - w) - hz) + (z * r - x * y))
}

fn exponent(x: f64) -> i32 {
    frexp(x).1
}

fn reduce(x: f64) -> Result<(i64, f64, f64), DomainError> {
    if x.is_nan() || x.abs() >= REDUCE_MAX {
        return Err(DomainError(format!(
            "fmath: argument {} is too large for the portable reduction (|x| < 1.6e6)",
            py_repr(x)
        )));
    }
    let fnn = floor(x * INVPIO2 + 0.5);
    let n = fnn as i64;
    let mut r = x - fnn * PIO2_1;
    let mut w = fnn * PIO2_1T;
    let mut y0 = r - w;
    let j = exponent(x);
    if j - exponent(y0) > 16 {
        let t = r;
        w = fnn * PIO2_2;
        r = t - w;
        w = fnn * PIO2_2T - ((t - r) - w);
        y0 = r - w;
        if j - exponent(y0) > 49 {
            let t = r;
            w = fnn * PIO2_3;
            r = t - w;
            w = fnn * PIO2_3T - ((t - r) - w);
            y0 = r - w;
        }
    }
    let y1 = (r - y0) - w;
    Ok((n, y0, y1))
}

/// sin x, within 1 ulp; |x| must be below 2^20·π/2.
pub fn sin(x: f64) -> Result<f64, DomainError> {
    if x.abs() <= PIO4 {
        return Ok(ksin(x, 0.0, 0));
    }
    let (n, y0, y1) = reduce(x)?;
    Ok(match n & 3 {
        0 => ksin(y0, y1, 1),
        1 => kcos(y0, y1),
        2 => -ksin(y0, y1, 1),
        _ => -kcos(y0, y1),
    })
}

/// cos x, within 1 ulp; |x| must be below 2^20·π/2.
pub fn cos(x: f64) -> Result<f64, DomainError> {
    if x.abs() <= PIO4 {
        return Ok(kcos(x, 0.0));
    }
    let (n, y0, y1) = reduce(x)?;
    Ok(match n & 3 {
        0 => kcos(y0, y1),
        1 => -ksin(y0, y1, 1),
        2 => -kcos(y0, y1),
        _ => ksin(y0, y1, 1),
    })
}

// ---------------------------------------------------------------------------------------------- atan and atan2
const ATANHI: [f64; 4] = [
    d(0x3FDDAC67, 0x0561BB4F),
    d(0x3FE921FB, 0x54442D18),
    d(0x3FEF730B, 0xD281F69B),
    d(0x3FF921FB, 0x54442D18),
];
const ATANLO: [f64; 4] = [
    d(0x3C7A2B7F, 0x222F65E2),
    d(0x3C81A626, 0x33145C07),
    d(0x3C700788, 0x7AF0CBBD),
    d(0x3C91A626, 0x33145C07),
];
const AT: [f64; 11] = [
    d(0x3FD55555, 0x5555550D),
    d(0xBFC99999, 0x9998EBC4),
    d(0x3FC24924, 0x920083FF),
    d(0xBFBC71C6, 0xFE231671),
    d(0x3FB745CD, 0xC54C206E),
    d(0xBFB3B0F2, 0xAF749A6D),
    d(0x3FB10D66, 0xA0D03D51),
    d(0xBFADDE2D, 0x52DEFD9A),
    d(0x3FA97B4B, 0x24760DEB),
    d(0xBFA2B444, 0x2C6A6C2F),
    d(0x3F90AD3A, 0xE322DA11),
];
const PI_LO: f64 = d(0x3CA1A626, 0x33145C07);

/// atan x in [−π/2, π/2], within 1 ulp (fdlibm s_atan.c).
pub fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    let ax = x.abs();
    if ax >= 7.378697629483821e19 {
        let z = ATANHI[3] + ATANLO[3];
        return if x > 0.0 { z } else { -z };
    }
    let (i, t): (i32, f64);
    if ax < 0.4375 {
        if ax < 3.725290298461914e-09 {
            return x;
        }
        i = -1;
        t = x;
    } else if ax < 1.1875 {
        if ax < 0.6875 {
            i = 0;
            t = (2.0 * ax - 1.0) / (2.0 + ax);
        } else {
            i = 1;
            t = (ax - 1.0) / (ax + 1.0);
        }
    } else if ax < 2.4375 {
        i = 2;
        t = (ax - 1.5) / (1.0 + 1.5 * ax);
    } else {
        i = 3;
        t = -1.0 / ax;
    }
    let z = t * t;
    let w = z * z;
    let s1 = z * (AT[0] + w * (AT[2] + w * (AT[4] + w * (AT[6] + w * (AT[8] + w * AT[10])))));
    let s2 = w * (AT[1] + w * (AT[3] + w * (AT[5] + w * (AT[7] + w * AT[9]))));
    if i < 0 {
        return t - t * (s1 + s2);
    }
    let i = i as usize;
    let z = ATANHI[i] - ((t * (s1 + s2) - ATANLO[i]) - t);
    if x < 0.0 {
        -z
    } else {
        z
    }
}

/// Angle of (x, y) in (−π, π], with the sign conventions of C's atan2 for zeros and infinities (C99 Annex F).
pub fn atan2(y: f64, x: f64) -> f64 {
    if x.is_nan() || y.is_nan() {
        return x + y;
    }
    if y == 0.0 {
        if x.is_sign_positive() {
            return y;
        }
        return PI.copysign(y);
    }
    if x == 0.0 {
        return (ATANHI[3] + ATANLO[3]).copysign(y);
    }
    if x.is_infinite() || y.is_infinite() {
        // the exact special values of C99 F.9.1.4, each a rounded constant (π, 3π/4, π/2, π/4) or a zero
        let v = if x.is_infinite() && y.is_infinite() {
            if x > 0.0 {
                PI / 4.0
            } else {
                3.0 * PI / 4.0
            }
        } else if y.is_infinite() {
            PI / 2.0
        } else if x > 0.0 {
            0.0
        } else {
            PI
        };
        return v.copysign(y);
    }
    let z = atan((y / x).abs());
    if x > 0.0 {
        return z.copysign(y);
    }
    (PI - (z - PI_LO)).copysign(y)
}

// ---------------------------------------------------------------------------------------------- exp, log, pow
const LN2HI: f64 = d(0x3FE62E42, 0xFEE00000);
const LN2LO: f64 = d(0x3DEA39EF, 0x35793C76);
const INVLN2: f64 = d(0x3FF71547, 0x652B82FE);
const P1: f64 = d(0x3FC55555, 0x5555553E);
const P2: f64 = d(0xBF66C16C, 0x16BEBD93);
const P3: f64 = d(0x3F11566A, 0xAF25DE2C);
const P4: f64 = d(0xBEBBBD41, 0xC5D26BF1);
const P5: f64 = d(0x3E663769, 0x72BEA4D0);

/// e^x, within 1 ulp; 0 below −745.13 and inf above 709.78.
pub fn exp(x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    if x > 709.782712893384 {
        return f64::INFINITY;
    }
    if x < -745.1332191019411 {
        return 0.0;
    }
    if x.abs() < 3.725290298461914e-09 {
        return 1.0 + x;
    }
    let k = floor(x * INVLN2 + 0.5);
    let hi = x - k * LN2HI;
    let lo = k * LN2LO;
    let r = hi - lo;
    let t = r * r;
    let c = r - t * (P1 + t * (P2 + t * (P3 + t * (P4 + t * P5))));
    let y = 1.0 - ((lo - (r * c) / (2.0 - c)) - hi);
    scalbn(y, k as i32)
}

const LG1: f64 = d(0x3FE55555, 0x55555593);
const LG2: f64 = d(0x3FD99999, 0x9997FA04);
const LG3: f64 = d(0x3FD24924, 0x94229359);
const LG4: f64 = d(0x3FCC71C5, 0x1D8E78AF);
const LG5: f64 = d(0x3FC74664, 0x96CB03DE);
const LG6: f64 = d(0x3FC39A09, 0xD078C69F);
const LG7: f64 = d(0x3FC2F112, 0xDF3E5244);
const SQRT_HALF: f64 = d(0x3FE6A09E, 0x667F3BCD);

struct LogParts {
    k: i32,
    f: f64,
    s: f64,
    r: f64,
    hfsq: f64,
}

fn log_reduce(x: f64) -> Result<LogParts, DomainError> {
    if x.is_nan() || x <= 0.0 || x.is_infinite() {
        return Err(DomainError(format!("fmath: log of {}", py_repr(x))));
    }
    let (mut m, mut k) = frexp(x);
    if m < SQRT_HALF {
        m *= 2.0;
        k -= 1;
    }
    let f = m - 1.0;
    let s = f / (2.0 + f);
    let z = s * s;
    let w = z * z;
    let t1 = w * (LG2 + w * (LG4 + w * LG6));
    let t2 = z * (LG1 + w * (LG3 + w * (LG5 + w * LG7)));
    Ok(LogParts {
        k,
        f,
        s,
        r: t2 + t1,
        hfsq: 0.5 * f * f,
    })
}

/// Natural logarithm of x > 0, within 1 ulp; an error for x ≤ 0, inf or NaN.
pub fn log(x: f64) -> Result<f64, DomainError> {
    let p = log_reduce(x)?;
    let dk = p.k as f64;
    Ok(dk * LN2HI - ((p.hfsq - (p.s * (p.hfsq + p.r) + dk * LN2LO)) - p.f))
}

/// log₂ x; exact for powers of two.
pub fn log2(x: f64) -> Result<f64, DomainError> {
    let p = log_reduce(x)?;
    Ok(p.k as f64 + (p.f - (p.hfsq - p.s * (p.hfsq + p.r))) * INVLN2)
}

/// x ** y for x > 0 (or any x with an integer y); integer exponents up to 64 by repeated squaring; special values
/// as C99 Annex F; a negative x with a non-integer y is an error (not real).
pub fn pow(x: f64, y: f64) -> Result<f64, DomainError> {
    if y == 0.0 {
        return Ok(1.0);
    }
    if y == 0.5 {
        // the same rules as below: a negative x (−inf included) is not real, and ±0 ** 0.5 = +0 (C99 Annex F)
        if x < 0.0 {
            return Err(DomainError(format!(
                "fmath: {} ** {} is not real",
                py_repr(x),
                py_repr(y)
            )));
        }
        return Ok(if x != 0.0 { sqrt(x) } else { 0.0 });
    }
    if y.is_finite() && y.fract() == 0.0 && y.abs() <= 64.0 {
        let mut n = y.abs() as u32;
        let (mut acc, mut b) = (1.0f64, x);
        while n != 0 {
            if n & 1 == 1 {
                acc *= b;
            }
            b *= b;
            n >>= 1;
        }
        if y > 0.0 {
            return Ok(acc);
        }
        return Ok(1.0 / acc); // 1 / ±0 = ±inf, as C99 says
    }
    if x == 0.0 {
        return Ok(if y > 0.0 { 0.0 } else { f64::INFINITY });
    }
    if x < 0.0 {
        return Err(DomainError(format!(
            "fmath: {} ** {} is not real",
            py_repr(x),
            py_repr(y)
        )));
    }
    if x == 1.0 {
        return Ok(1.0);
    }
    Ok(exp(y * log(x)?))
}

/// Real cube root, one Newton step on top of exp(log(x)/3); an error for ±inf (as `log` refuses it).
pub fn cbrt(x: f64) -> Result<f64, DomainError> {
    if x == 0.0 || x.is_nan() {
        return Ok(x);
    }
    let a = x.abs();
    let mut c = exp(log(a)? / 3.0);
    c = c - (c * c * c - a) / (3.0 * c * c);
    Ok(if x > 0.0 { c } else { -c })
}
