"""Write rust/tests/fixtures/canvas.txt: what exactfig.pixel.pxmath, exactfig.pixel.canvas and fmath.total (the Python
oracle) give, one case per line; floats as IEEE 754 bit patterns, long outputs as the SHA-256 of their text.
rust/tests/canvas_oracle.rs must agree on every line. The first word names the case; the inputs and outputs of each kind
are written by the function of the same name below, and read the same way by the Rust test.

Run from the repository root:  python rust/tests/make_canvas_fixture.py
"""
import hashlib
import os
import struct
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig import fmath as fm  # noqa: E402
from exactfig.pixel import pxmath as M  # noqa: E402
from exactfig.pixel import palette as P  # noqa: E402
from exactfig.pixel.canvas import Canvas, distance, signature  # noqa: E402
from exactfig.rng import Rng  # noqa: E402


def fb(x):
    return "%016x" % struct.unpack("<Q", struct.pack("<d", float(x)))[0]


def sha(text):
    return hashlib.sha256(text.encode("ascii")).hexdigest()


def pts_text(pts):
    return ",".join(f"{x}.{y}" for x, y in pts)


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

    def below(self, n):
        return self.next() % n

    def span(self, a, b):
        return a + (b - a) * self.unit()


R = SplitMix(20261204)
OUT = []


def period():
    return None if R.below(3) == 0 else R.below(9)   # None, or 0 (no wrap) .. 8


def per(p):
    return "-" if p is None else str(p)


def pxmath_cases():
    for _ in range(300):
        xs = [R.span(-1, 1) * 10.0 ** R.below(18) for _ in range(R.below(10))] + [0.1] * R.below(11)
        OUT.append("total " + (",".join(fb(x) for x in xs) or "-") + " " + fb(fm.total(xs)))
    for x in range(-3, 10):
        for y in range(-2, 9, 3):
            for n in (4, 8, 5):
                OUT.append(f"bayer {x} {y} {n} {fb(M.bayer(x, y, n))}")
            t = R.unit()
            OUT.append(f"dither {x} {y} {fb(t)} {int(M.dither(x, y, t))}")
    for _ in range(300):
        ix, iy, s = R.below(2 ** 20) - 2 ** 19, R.below(2 ** 20) - 2 ** 19, R.below(2 ** 31)
        OUT.append(f"hash2 {ix} {iy} {s} {fb(M.hash2(ix, iy, s))}")
    for _ in range(400):
        x, y, s, p = R.span(-50, 50), R.span(-50, 50), R.below(5000), period()
        OUT.append(f"vnoise {fb(x)} {fb(y)} {s} {per(p)} {fb(M.value_noise(x, y, s, p))}")
        o, lac, gain = 1 + R.below(5), (2.0, 3.0, 1.7)[R.below(3)], (0.5, 0.65)[R.below(2)]
        OUT.append(f"fbm {fb(x)} {fb(y)} {s} {o} {fb(lac)} {fb(gain)} {per(p)} {fb(M.fbm(x, y, s, o, lac, gain, p))}")
        OUT.append(f"ridged {fb(x)} {fb(y)} {s} {o} {per(p)} {fb(M.ridged(x, y, s, o, p))}")
        a, sc = R.span(0, 5), R.span(0.5, 10)
        wx, wy = M.warp(x, y, s, a, sc)
        OUT.append(f"warp {fb(x)} {fb(y)} {s} {fb(a)} {fb(sc)} {fb(wx)} {fb(wy)}")
        j = R.unit()
        f1, f2, (cx, cy), dx, dy = M.worley(x / 7, y / 7, s, j, p)
        OUT.append(f"worley {fb(x / 7)} {fb(y / 7)} {s} {fb(j)} {per(p)} {fb(f1)} {fb(f2)} {cx} {cy} {fb(dx)} {fb(dy)}")
    for _ in range(60):
        w, h = 1 + R.below(12), 1 + R.below(9)
        rock = [R.below(100) < 45 for _ in range(w * h)]
        b, sv, outside = 3 + R.below(4), 2 + R.below(4), bool(R.below(2))
        out = M.cave_step(rock, w, h, b, sv, outside)
        bits = lambda v: "".join("1" if c else "0" for c in v)   # noqa: E731
        OUT.append(f"cave {w} {h} {b} {sv} {int(outside)} {bits(rock)} {bits(out)}")
    for k in range(30):
        w, h, fill, steps = 1 + R.below(20), 1 + R.below(20), R.unit(), R.below(5)
        seed = f"cell{k}"
        alive = M.cellular(w, h, Rng(seed), fill, steps, 5, 4)
        OUT.append(f"cellular {w} {h} {seed} {fb(fill)} {steps} {sha(pts_text(sorted(alive)))}")
    for _ in range(300):
        zx, zy, cx, cy, mi = R.span(-2, 2), R.span(-2, 2), R.span(-1, 1), R.span(-1, 1), R.below(80) - 3
        OUT.append(f"julia {fb(zx)} {fb(zy)} {fb(cx)} {fb(cy)} {mi} {M.julia(zx, zy, cx, cy, mi)}")
    for _ in range(100):
        ps = [(R.span(-20, 40), R.span(-20, 40)) for _ in range(4)]
        t = R.unit()
        flat = " ".join(fb(v) for p in ps for v in p)
        b, d = M.bezier(*ps, t), M.bezier_tangent(*ps, t)
        OUT.append(f"bezier {flat} {fb(t)} {fb(b[0])} {fb(b[1])} {fb(d[0])} {fb(d[1])}")
        OUT.append(f"bpoints {flat} {sha(pts_text(M.bezier_points(*ps)))}")
    for n in (0, 1, 2, 50, 300):
        for sc in (1.0, 2.5):
            OUT.append(f"vogel {n} {fb(sc)} {sha(' '.join(fb(v) for p in M.vogel(n, sc) for v in p))}")
    for _ in range(150):
        a = [R.below(41) - 20 for _ in range(4)]
        OUT.append(f"line {' '.join(map(str, a))} {pts_text(M.line(*a))}")
    for r in range(0, 25):
        OUT.append(f"circle {r} {sha(pts_text(M.circle(r)))}")
    for _ in range(200):
        x, y, a, b = R.span(-9, 9), R.span(-9, 9), R.span(0, 6), R.span(0, 6)
        ax, ay, bx, by = (R.span(-9, 9) for _ in range(4))
        if R.below(5) == 0:
            bx, by = ax, ay
        OUT.append(f"sd {fb(x)} {fb(y)} {fb(a)} {fb(b)} {fb(ax)} {fb(ay)} {fb(bx)} {fb(by)} "
                   f"{fb(M.sd_circle(x, y, a))} {fb(M.sd_box(x, y, a, b))} {fb(M.sd_segment(x, y, ax, ay, bx, by))}")
    for k in range(20):
        w, h, r, kk = R.span(5, 120), R.span(5, 90), R.span(2, 15), 1 + R.below(30)
        seed = f"poisson{k}"
        pts = M.poisson_disc(w, h, r, Rng(seed), kk)
        OUT.append(f"poisson {fb(w)} {fb(h)} {fb(r)} {seed} {kk} {len(pts)} {sha(' '.join(fb(v) for p in pts for v in p))}")
    for k in range(40):
        w, h, lv = 1 + R.below(9), 1 + R.below(7), 2 + R.below(4)
        field = [R.span(-0.2, 1.2) for _ in range(w * h)]
        f = ",".join(fb(v) for v in field)
        serp = bool(k % 2)
        fs = "".join(map(str, M.floyd_steinberg(field, w, h, lv, serp)))
        at = "".join(map(str, M.atkinson(field, w, h, lv)))
        OUT.append(f"diffuse {w} {h} {lv} {int(serp)} {f} {fs} {at}")


PALS = {n: P.builtin(n) for n in P.builtin_names()}


def num():
    return R.span(-6, 40) if R.below(4) else float(R.below(40) - 4)


def colour(pal):
    return R.below(len(pal))


def canvas_cases():
    for k in range(120):
        name = P.builtin_names()[k % 3]
        pal = PALS[name]
        w, h = 1 + R.below(40), 1 + R.below(30)
        cv = Canvas(w, h, pal)
        ops, seen = [], []
        for _ in range(1 + R.below(9)):
            kind = R.below(11)
            c = colour(pal)
            if kind == 0:
                x, y = R.below(w + 4) - 2, R.below(h + 4) - 2
                cc = None if R.below(4) == 0 else c
                cv.set(x, y, cc)
                ops.append(f"set:{x}:{y}:{'-' if cc is None else cc}")
            elif kind == 1:
                x, y = num(), num()
                cv.set(x, y, c)
                ops.append(f"setf:{fb(x)}:{fb(y)}:{c}")
            elif kind in (2, 3, 4, 5, 6):
                a = [num() for _ in range(4)]
                paint = R.below(5) != 0
                cc = c if paint else None
                if kind == 2:
                    pts = cv.line(*a, cc); op = "line"
                elif kind == 3:
                    a[2] = abs(a[2]) / 3; pts = cv.circle(a[0], a[1], a[2], cc); op = "circle"
                elif kind == 4:
                    a[2] = abs(a[2]) / 3; pts = cv.disc(a[0], a[1], a[2], cc); op = "disc"
                elif kind == 5:
                    a[2], a[3] = a[2] / 3, a[3] / 4; pts = cv.ellipse(*a, cc); op = "ellipse"
                else:
                    pts = cv.rect(*a, cc); op = "rect"
                seen.append(pts_text(sorted(pts)))
                ops.append(f"{op}:" + ":".join(fb(v) for v in a) + f":{'-' if cc is None else cc}")
            elif kind == 7:
                poly = [(num(), num()) for _ in range(R.below(7))]
                pts = cv.polygon(poly, c)
                seen.append(pts_text(sorted(pts)))
                ops.append("polygon:" + (",".join(f"{fb(x)}/{fb(y)}" for x, y in poly) or "-") + f":{c}")
            elif kind == 8:
                cx, cy, r = num(), num(), R.span(0, 9)
                mask = cv.disc(cx, cy, r)
                ramp = list(pal.ramps)[R.below(len(pal.ramps))]
                light = (R.span(-1, 1), R.span(-1, 1)) if R.below(3) else (0.0, 0.0)
                rim = bool(R.below(2))
                cv.shade_by_light(mask, pal.ramp(ramp), light, rim)
                ops.append(f"shade:{fb(cx)}:{fb(cy)}:{fb(r)}:{ramp}:{fb(light[0])}:{fb(light[1])}:{int(rim)}")
            elif kind == 9:
                cv.outline(c)
                ops.append(f"outline:{c}")
            else:
                sub = Canvas(1 + R.below(8), 1 + R.below(8), pal)
                sx, sy, sr = R.span(0, 8), R.span(0, 8), R.span(0, 4)
                sub.disc(sx, sy, sr, c)
                ox, oy = R.below(w + 6) - 3, R.below(h + 6) - 3
                cv.paste(sub, ox, oy)
                ops.append(f"paste:{sub.w}:{sub.h}:{fb(sx)}:{fb(sy)}:{fb(sr)}:{c}:{ox}:{oy}")
        scale = 1 + R.below(3)
        out = cv.scaled(scale)
        png_sha = hashlib.sha256(out.to_rgba()).hexdigest()
        OUT.append(f"canvas {name} {w} {h} {scale} {';'.join(ops)} {png_sha} {sha('|'.join(seen))}")
        # the signature and the distance to the previous canvas of the same palette
        sig = signature(cv)
        OUT.append(f"sig {name} {w} {h} {';'.join(ops)} {''.join(map(str, sig[0]))} "
                   + (",".join(f"{c}:{fb(v)}" for c, v in sorted(sig[1].items())) or "-"))
        if k >= 3:
            OUT.append(f"dist {k} {k - 3} {fb(distance(sig, SIGS[k - 3]))}")
        SIGS.append(sig)
    # the palette lock and the size limits
    for args in ((0, 5), (4097, 1), (3, 3)):
        try:
            cv = Canvas(args[0], args[1], PALS["mono4"])
            cv.set(1, 1, 4)
            msg = "no error"
        except ValueError as e:
            msg = str(e)
        OUT.append(f"error {args[0]} {args[1]} {msg}")


SIGS = []


def main():
    pxmath_cases()
    canvas_cases()
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "canvas.txt")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="ascii", newline="\n") as fh:
        fh.write("# exactfig.pixel.pxmath, exactfig.pixel.canvas and fmath.total (Python); made by "
                 "rust/tests/make_canvas_fixture.py\n")
        fh.write("\n".join(OUT) + "\n")
    print(os.path.basename(path), len(OUT), "cases")


if __name__ == "__main__":
    main()
