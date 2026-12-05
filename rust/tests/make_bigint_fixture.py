"""Write rust/tests/fixtures/bigint.txt: what Python's int gives for +, -, *, //, % and str() on random big integers
(signed, 0 to 300 digits, with the edges of long division: powers of 2**32 and their neighbours, one-limb divisors,
exact quotients), the order of the sandpile group of the n x n grid for n = 1..14 (exactfig.forge.sandpile), and
float(a), a / b, a.bit_length(), the ones of a and a >> k, floats written as the hex of their 64 bits: quotients that
overflow, that are subnormal or round to 0, and ties (data.sequence and data.bits use them), and pow(g, e, n) for
g, e >= 0 and n >= 1 (data.pratt uses it).
rust/tests/bigint_oracle.rs must agree on every line.

Run from the repository root:  python rust/tests/make_bigint_fixture.py
"""
import os
import struct
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig.forge import sandpile  # noqa: E402

CASES = 2000


class SplitMix:
    def __init__(self, s):
        self.s = s

    def next(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        return z ^ (z >> 31)

    def below(self, n):
        return self.next() % n

    def pick(self, xs):
        return xs[self.below(len(xs))]


def number(r):
    kind = r.below(6)
    if kind == 0:                                     # around a power of 2**32
        v = (1 << (32 * (1 + r.below(10)))) + r.below(5) - 2
    elif kind == 1:                                   # small: one limb or less
        v = r.below(1 << 32)
    else:
        digits = r.below(301)
        v = int("".join(str(r.below(10)) for _ in range(digits)) or "0")
    return -v if r.below(2) else v


def bits64(f):
    return struct.pack(">d", f).hex()


def quotient(a, b):
    try:
        return bits64(a / b)
    except OverflowError:
        return "overflow"


def real_lines(r):
    """float(), true division, bit_length, ones and >>: random sizes up to 400 digits each side (so quotients from
    10^-800 to 10^800), ties at 53 bits and at the subnormal edge, and the limits of a double."""
    out = []
    for _ in range(REAL_CASES):
        da, db = r.below(401), r.below(401)
        a = int("".join(str(r.below(10)) for _ in range(da)) or "0")
        b = int("".join(str(r.below(10)) for _ in range(db)) or "0") or 1
        k = r.below(4)
        if k == 0:                                    # a tie at 53 bits: an odd 54-bit number over a power of 2
            a, b = (r.next() >> 10) | (1 << 53) | 1, 1 << r.below(80)
        elif k == 1:                                  # around the subnormal and overflow edges
            e = r.pick([-1076, -1075, -1074, -1073, -1023, -1022, -1021, 1022, 1023, 1024])
            m = r.below(1 << 54) or 1
            a, b = (m, 1 << (-e + 53)) if e < 0 else (m << e, 1 << 53)
            if r.below(3) == 0:
                a += r.below(3) - 1
        if r.below(2):
            a = -a
        if r.below(4) == 0:
            b = -b
        try:
            fa = bits64(float(a))
        except OverflowError:
            fa = "overflow"
        aa = abs(a)
        ones = ",".join(str(i) for i, c in enumerate(reversed(bin(aa)[2:])) if c == "1") or "-"
        sh = r.below(aa.bit_length() + 40)
        out.append(f"real {a} {b} {fa} {quotient(a, b)} {aa.bit_length()} {ones} {sh} {aa >> sh}")
    for a, b in [(1, 1 << 1075), (3, 1 << 1076), (1, (1 << 1075) - 1), (1, (1 << 1075) + 1), (1, 1 << 1074),
                 ((1 << 1024) - (1 << 970), 1), ((1 << 1024) - (1 << 970) - 1, 1), ((1 << 1024) - (1 << 971), 1),
                 (1 << 1024, 1), (0, 5), (-1, 1 << 2000), (10 ** 400, 10 ** 92), (7, 10 ** 400)]:
        out.append(f"real {a} {b} {quotient(a, 1)} {quotient(a, b)} {abs(a).bit_length()} "
                   f"{','.join(str(i) for i, c in enumerate(reversed(bin(abs(a))[2:])) if c == '1') or '-'} 3 "
                   f"{abs(a) >> 3}")
    return out


REAL_CASES = 600
POW_CASES = 300


def pow_lines(r):
    """pow(g, e, n): g up to 150 digits, e up to 60, n up to 120; e = 0, g = 0, g a multiple of n, n = 1, n around a
    power of 2**32, and exponents that are powers of 2 or one less."""
    def digits(k):
        return int("".join(str(r.below(10)) for _ in range(r.below(k + 1))) or "0")

    out = []
    for _ in range(POW_CASES):
        g, e, n = digits(150), digits(60), digits(120) or 1
        k = r.below(8)
        if k == 0:
            e = 0
        elif k == 1:
            g = 0 if r.below(2) else n * (1 + r.below(5))
        elif k == 2:
            n = 1 if r.below(3) == 0 else (1 << (32 * (1 + r.below(6)))) + r.below(5) - 2
        elif k == 3:
            e = (1 << r.below(200)) - r.below(2)
        out.append(f"pow {g} {e} {n} {pow(g, e, n)}")
    return out


def main():
    r = SplitMix(0xB16_1A7)
    lines = []
    for _ in range(CASES):
        a, b = number(r), number(r)
        if r.below(5) == 0:                           # an exact quotient
            a = b * number(r)
        if r.below(7) == 0:                           # the top limb of the divisor near 2**32 - 1 (normalisation shift 0)
            b = (1 << (32 * (1 + r.below(6)))) - 1 - r.below(3)
        if b == 0:
            b = 1
        lines.append(" ".join(map(str, (a, b, a + b, a - b, a * b, a // b, a % b))))
    for n in range(1, sandpile.MAX_N_ORDER + 1):
        lines.append(f"order {n} {sandpile.group_order(n)}")
    lines += real_lines(SplitMix(0xB16_F10A7))
    lines += pow_lines(SplitMix(0xB16_9077))
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "bigint.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    print(f"{path}: {CASES} operations, {sandpile.MAX_N_ORDER} group orders, {REAL_CASES + 13} float cases, {POW_CASES} powers")


if __name__ == "__main__":
    main()
