"""Write rust/tests/fixtures/palette.txt: what exactfig.pixel.palette (the Python oracle) gives, one case per line, floats
as IEEE 754 bit patterns. rust/tests/palette_oracle.rs must agree on every line.

  oklab   <r> <g> <b> <L bits> <a bits> <b bits>          r, g, b as bit patterns too (they may be fractional)
  tolab   <L> <a> <b> <r bits> <g bits> <b bits>          oklab_to_rgb
  build   <name> <hex,hex,…> <ramp:i.i.i;ramp:i.i;…>      what the builder gives (colours and ramps, in order)
  nearest <palette> <r> <g> <b> <among i.i.i or -> <index>

Run from the repository root:  python rust/tests/make_palette_fixture.py
"""
import os
import struct
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig.pixel import palette as P  # noqa: E402


def fb(x):
    return "%016x" % struct.unpack("<Q", struct.pack("<d", float(x)))[0]


class SplitMix:
    def __init__(self, s):
        self.s = s

    def next(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        return z ^ (z >> 31)

    def unit(self):
        return (self.next() >> 11) / 9007199254740992.0


def main():
    rnd = SplitMix(20261204)
    out = []
    rgbs = [(0, 0, 0), (255, 255, 255), (255, 0, 0), (0, 255, 0), (0, 0, 255), (10, 10, 10), (11, 11, 11)]
    rgbs += [(r, g, b) for r in range(0, 256, 51) for g in range(0, 256, 51) for b in range(0, 256, 51)]
    rgbs += [tuple(int(rnd.unit() * 256) for _ in range(3)) for _ in range(400)]
    rgbs += [tuple(rnd.unit() * 255 for _ in range(3)) for _ in range(200)]
    for c in rgbs:
        out.append("oklab " + " ".join(fb(v) for v in c) + " " + " ".join(fb(v) for v in P.oklab(c)))
    labs = [(0.0, 0.0, 0.0), (1.0, 0.0, 0.0), (0.5, 0.4, -0.4), (2.0, 1.0, 1.0), (-0.1, 0.0, 0.0)]
    labs += [(rnd.unit(), rnd.unit() * 0.6 - 0.3, rnd.unit() * 0.6 - 0.3) for _ in range(500)]
    for lab in labs:
        out.append("tolab " + " ".join(fb(v) for v in lab) + " " + " ".join(fb(v) for v in P.oklab_to_rgb(lab)))
    for name, build in (("mf32", P.build_mf32), ("mono4", P.build_mono4), ("sci", P.build_sci)):
        colors, ramps = build()
        out.append(f"build {name} {','.join(colors)} " + ";".join(f"{k}:{'.'.join(map(str, v))}" for k, v in ramps.items()))
    for name in P.builtin_names():
        pal = P.builtin(name)
        rampnames = list(pal.ramps)
        for k in range(300):
            c = tuple(rnd.unit() * 255 for _ in range(3)) if k % 2 else tuple(int(rnd.unit() * 256) for _ in range(3))
            among = None if k % 3 == 0 else pal.ramps[rampnames[k % len(rampnames)]]
            got = pal.nearest(c, among)
            spec = ".".join(map(str, among)) if among else "-"
            out.append(f"nearest {name} " + " ".join(fb(v) for v in c) + f" {spec} {got}")
        for i, h in enumerate(pal.hex):   # every colour of the palette is its own nearest
            out.append(f"nearest {name} " + " ".join(fb(v) for v in P.from_hex(h)) + f" - {i}")
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "palette.txt")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="ascii", newline="\n") as fh:
        fh.write("# exactfig.pixel.palette (Python); made by rust/tests/make_palette_fixture.py\n")
        fh.write("\n".join(out) + "\n")
    print(path, len(out), "cases")


if __name__ == "__main__":
    main()
