"""Write rust/tests/fixtures/bigint.txt: what Python's int gives for +, -, *, //, % and str() on random big integers
(signed, 0 to 300 digits, with the edges of long division: powers of 2**32 and their neighbours, one-limb divisors,
exact quotients), and the order of the sandpile group of the n x n grid for n = 1..14 (exactfig.forge.sandpile).
rust/tests/bigint_oracle.rs must agree on every line.

Run from the repository root:  python rust/tests/make_bigint_fixture.py
"""
import os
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
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "bigint.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    print(f"{path}: {CASES} operations, {sandpile.MAX_N_ORDER} group orders")


if __name__ == "__main__":
    main()
