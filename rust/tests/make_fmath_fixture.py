"""Write rust/tests/fixtures/fmath.txt: inputs and outputs of exactfig.fmath (the Python oracle) as IEEE 754 bit
patterns, one case per line: `function x_bits [y_bits] -> result_bits` or `-> error`. The Rust port must give the same
bits on every line (rust/tests/fmath_oracle.rs). Deterministic: SplitMix64 from a fixed seed, plus the edge cases.

Run from the repository root:  python rust/tests/make_fmath_fixture.py
"""
import math
import os
import struct
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig import fmath as fm  # noqa: E402

M64 = (1 << 64) - 1


class SplitMix:
    def __init__(self, seed):
        self.s = seed

    def next(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & M64
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        return z ^ (z >> 31)

    def unit(self):
        return (self.next() >> 11) / float(1 << 53)

    def uniform(self, a, b):
        return a + (b - a) * self.unit()

    def anybits(self):
        return struct.unpack("<d", struct.pack("<Q", self.next()))[0]


def bits(x):
    return "%016x" % struct.unpack("<Q", struct.pack("<d", x))[0]


EDGE = [0.0, -0.0, 1.0, -1.0, 0.5, 2.0, math.pi, -math.pi, math.pi / 2, math.pi / 4, 1e-300, 5e-324, -5e-324,
        2.2250738585072014e-308, 1e300, -1e300, math.inf, -math.inf, math.nan, 7.0, 1e6, 1.6e6, 1.7e6, 709.78, 709.79,
        -745.13, -745.14, 3.7e-09, 0.4375, 0.6875, 1.1875, 2.4375, 7.4e19, 64.0, 65.0, -3.0, 1e-5, 123456.789]


def main():
    r = SplitMix(20261204)
    out = []

    def one(name, fn, *args):
        try:
            v = fn(*args)
            res = bits(v)
        except ValueError:
            res = "error"
        out.append(" ".join([name] + [bits(a) for a in args] + ["->", res]))

    ranges = {"sin": (-1.6e6, 1.6e6), "cos": (-1.6e6, 1.6e6), "atan": (-1e3, 1e3), "exp": (-750.0, 712.0),
              "log": (1e-300, 1e300), "log2": (1e-10, 1e10), "cbrt": (-1e6, 1e6), "radians": (-720.0, 720.0)}
    unary = {"sin": fm.sin, "cos": fm.cos, "atan": fm.atan, "exp": fm.exp, "log": fm.log, "log2": fm.log2,
             "cbrt": fm.cbrt, "radians": fm.radians}
    for name, fn in unary.items():
        for x in EDGE:
            one(name, fn, x)
        lo, hi = ranges[name]
        for _ in range(400):
            one(name, fn, r.uniform(lo, hi))
        for _ in range(100):                       # small arguments, where the kernels and the reductions switch
            one(name, fn, r.uniform(-4.0, 4.0) if name not in ("log", "log2") else r.uniform(1e-3, 4.0))
        for _ in range(50):
            one(name, fn, r.anybits())
    for _ in range(20):
        one("log", fm.log, math.ldexp(r.unit() + 0.5, -1070))          # subnormal inputs
    binary = {"atan2": fm.atan2, "hypot": fm.hypot, "pow": fm.pow}
    pairs = [(a, b) for a in EDGE[:20] for b in EDGE[:20]]
    for name, fn in binary.items():
        for a, b in pairs:
            one(name, fn, a, b)
        for _ in range(300):
            if name == "pow":
                one(name, fn, r.uniform(0.0, 100.0), r.uniform(-20.0, 20.0))
                one(name, fn, r.uniform(-10.0, 10.0), float(int(r.uniform(-70.0, 70.0))))
            else:
                one(name, fn, r.uniform(-1e3, 1e3), r.uniform(-1e3, 1e3))
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "fmath.txt")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="ascii", newline="\n") as fh:
        fh.write("# exactfig.fmath (Python) as bit patterns; made by rust/tests/make_fmath_fixture.py\n")
        fh.write("\n".join(out) + "\n")
    print(path, len(out), "cases")


if __name__ == "__main__":
    main()
