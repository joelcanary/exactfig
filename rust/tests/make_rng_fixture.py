"""Write rust/tests/fixtures/rng.txt: what hashlib.sha256 and exactfig.rng (the Python oracle) give, one case per line,
texts as the hex of their UTF-8 bytes and floats as IEEE 754 bit patterns. rust/tests/rng_oracle.rs must agree on every
line.

  sha    <data hex> <digest hex>
  u32    <seed hex> <v1> … <v12>                   twelve draws
  random <seed hex> <bits> … (8)
  randint <seed hex> <a> <b> <v1> … (8)
  uniform <seed hex> <a bits> <b bits> <bits> … (6)
  weighted <seed hex> <k:w,k:w,…> <key> … (10)     keys are ASCII words, weights integers or decimals
  fork   <seed hex> <label hex> <v1> … (6)        three draws first, then a fork and six draws from it
  seedint <seed hex> <salt hex> <value>

Run from the repository root:  python rust/tests/make_rng_fixture.py
"""
import hashlib
import os
import struct
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig.rng import Rng, seed_int  # noqa: E402


def hx(text):
    return text.encode("utf-8").hex() or "-"


def fb(x):
    return "%016x" % struct.unpack("<Q", struct.pack("<d", x))[0]


SEEDS = ["", "0", "42", "congruent-ranks", "kings3d-even", "ñandú · π ≈ 3,14", "a" * 200, "seed with spaces",
         "漢字", "-7", "18446744073709551616"] + [f"s{i}" for i in range(40)]


def main():
    out = []
    for n in list(range(0, 130)) + [200, 1000, 4097]:
        data = bytes((i * 31 + n) & 0xFF for i in range(n))
        out.append(f"sha {data.hex() or '-'} {hashlib.sha256(data).hexdigest()}")
    for s in SEEDS:
        r = Rng(s)
        out.append("u32 " + hx(s) + " " + " ".join(str(r.u32()) for _ in range(12)))
        r = Rng(s)
        out.append("random " + hx(s) + " " + " ".join(fb(r.random()) for _ in range(8)))
        for a, b in ((0, 0), (1, 6), (-50, 50), (0, 4294967295), (10, 1000000)):
            r = Rng(s)
            out.append(f"randint {hx(s)} {a} {b} " + " ".join(str(r.randint(a, b)) for _ in range(8)))
        for a, b in ((0.0, 1.0), (-3.5, 2.25), (1e-3, 1e3)):
            r = Rng(s)
            out.append(f"uniform {hx(s)} {fb(a)} {fb(b)} " + " ".join(fb(r.uniform(a, b)) for _ in range(6)))
        for opts in ({"small": 60, "big": 25, "none": 15}, {"a": 0.1, "b": 0.2, "c": 0.7}, {"x": 1},
                     {c: 0.1 for c in "abcdefghij"}, {"p": 1e16, "q": 1.0, "r": 0.3}):
            r = Rng(s)
            spec = ",".join(f"{k}:{w!r}" for k, w in opts.items())
            out.append(f"weighted {hx(s)} {spec} " + " ".join(r.weighted(opts) for _ in range(10)))
        for label in ("terrain", "", "capa 2"):
            r = Rng(s)
            for _ in range(3):
                r.u32()
            f = r.fork(label)
            out.append(f"fork {hx(s)} {hx(label)} " + " ".join(str(f.u32()) for _ in range(6)))
        for salt in ("", "fbm", "worley"):
            out.append(f"seedint {hx(s)} {hx(salt)} {seed_int(s, salt)}")
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "rng.txt")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="ascii", newline="\n") as fh:
        fh.write("# hashlib.sha256 and exactfig.rng (Python); made by rust/tests/make_rng_fixture.py\n")
        fh.write("\n".join(out) + "\n")
    print(path, len(out), "cases")


if __name__ == "__main__":
    main()
