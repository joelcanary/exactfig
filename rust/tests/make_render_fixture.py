"""Write rust/tests/fixtures/render.txt: random recipes for the generators ported to Rust, and what exactfig.render (the
Python oracle) gives for each: the content hash of the canonical pixels, or the message of the ValueError it raises.
rust/tests/render_oracle.rs must give the same on every line.

The data generators get their own file, render_data.txt (rust/tests/render_data_oracle.rs), because their recipes read
files: the small grids and point sets this script writes to rust/tests/fixtures/data/, pinned by SHA-256, rendered with
that folder as the base (a relative path, from the repository root, since the messages quote it). Some recipes point at
the wrong kind of file, pin the wrong hash, leave the hash to be computed, or give a path that leaves the folder.

Each line is  <recipe as canonical JSON> TAB <ok:sha256 | err:message>.  The recipes come from a SplitMix stream, so the
file is the same on every machine and every Python; about one in six is invalid on purpose (a value out of its range,
a wrong type, an unknown key, a bad size or scale, a palette without the ramp), so the messages are compared too.

Run from the repository root:  python rust/tests/make_render_fixture.py
"""
import hashlib
import itertools
import json
import os
import struct
import sys
from fractions import Fraction

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig import registry, render  # noqa: E402
from exactfig.data import io as dataio  # noqa: E402

PORTED = ["forge.tile.stone", "forge.tile.terrain", "forge.tile.cave", "forge.sprite.critters", "forge.icon.gem",
          "forge.flora.tree", "forge.sky.gradient", "forge.fractal.julia",
          "math.domain", "math.logistic", "math.ulam", "math.modmult", "math.fourier", "math.sandpile"]
DATA = ["data.field", "data.scatter"]
PER_GENERATOR = 40
PER_DATA = 70
DATA_BASE = "rust/tests/fixtures/data"
GRID_FILES = ["field.csv", "field.npy", "field16.pgm", "field.json", "flat.csv", "one.csv", "holes.csv"]
POINT_FILES = ["points.csv", "lattice.json", "three.json", "collinear.csv", "near.json", "huge.csv", "tiny.json"]
PER_MATH = 60
SCI_RAMPS = ("seq", "div", "grey", "ink", "paper", "mark", "cyc", "all", "cat")
# upper bounds kept small so the fixture is written in seconds; the full ranges are the schema's, checked on the edges
CAP = {"iterations": 6, "max_iter": 160, "count": 6, "cell": 24, "cols": 3, "steps": 8, "cells": 12,
       "warmup": 300, "samples": 300, "n": 600}
# math.sandpile: small grids (n is also the side), and orders: the right one, a wrong one, or not an integer
SANDPILE_ORDERS = {1: "4", 2: "192", 3: "100352", 4: "557568000"}
# strings for int(): what Python accepts (spaces, a sign, underscores between digits, leading zeros) and what it refuses
ODD_INTS = ["", " 7 ", "+3", "0_1_2", "007", "1__0", "_1", "1_", "-3", "0", "2001", "a", "\x1c3", "\t5\n", "\x0b4\x0c",
            "\r6", "3.0", "1e2", "99999999999999999999"]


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

    def unit(self):
        return (self.next() >> 11) / 9007199254740992.0

    def pick(self, seq):
        return seq[self.below(len(seq))]


def value(r, name, p):
    """A valid value for parameter p, near its edges one time in five."""
    if p.kind == "int":
        hi = min(int(p.hi), CAP.get(name, int(p.hi)))
        lo = int(p.lo)
        return r.pick([lo, hi]) if r.below(5) == 0 else lo + r.below(hi - lo + 1)
    if p.kind == "float":
        if r.below(5) == 0:
            return r.pick([p.lo, p.hi, int(p.lo) if float(p.lo).is_integer() else p.lo])
        return round(p.lo + (p.hi - p.lo) * r.unit(), 4)
    if p.kind == "str":
        return r.pick(list(p.choices))
    if p.kind == "bool":
        return r.below(2) == 1
    if p.kind == "strlist":
        return [r.pick(list(p.choices)) for _ in range(1 + r.below(min(3, p.maxlen)))]
    if p.kind == "pair":
        if p.default is None and r.below(2) == 0:
            return None
        v = [round(p.lo + (p.hi - p.lo) * r.unit(), 4) for _ in range(2)]
        return sorted(v) if r.below(4) else v
    if p.kind == "text":
        parts = [str(1 + r.below(60)) for _ in range(1 + r.below(4))]
        if r.below(4) == 0:
            parts[r.below(len(parts))] = r.pick(ODD_INTS)
        return ",".join(parts)
    raise AssertionError(p.kind)


def invalid(r, name, p):
    """A value that p refuses."""
    if p.kind in ("int", "float"):
        return r.pick([p.hi + 1, p.lo - 1, "3", True, None, [1]])
    if p.kind == "str":
        return r.pick(["nope", 3, None])
    if p.kind == "bool":
        return r.pick([0, 1, "true"])
    if p.kind == "strlist":
        return r.pick([[], "moss", ["nope"], [1], ["moss"] * (p.maxlen + 1)])
    if p.kind == "pair":
        return r.pick([[0.0], [0.0, 9.0e6], 0.5, [True, 0.0], None])
    if p.kind == "text":
        return r.pick([3, None, "é", "1" * 70])
    raise AssertionError(p.kind)


def recipe(r, gname):
    gen = registry.get(gname)
    params = {}
    for name, p in gen.params.items():
        if r.below(10) < 7:
            params[name] = value(r, name, p)
    if gname.startswith(("math.", "data.")):           # mostly the ramps of the sci palette, which these pictures use
        for name, p in gen.params.items():
            if p.kind == "str" and "seq" in p.choices and name in params and r.below(8):
                params[name] = r.pick(SCI_RAMPS + ("",) if "" in p.choices else SCI_RAMPS)
    if gname == "math.sandpile":
        n = params["n"] = 1 + r.below(12) if r.below(10) else 14 + r.below(3)
        params["order"] = r.pick(["", "", SANDPILE_ORDERS.get(n, ""), " 1_92 ", "100353", "-4", "x", "9" * 120])
    if gname == "forge.sprite.critters":
        cell, cols, count = (params.get(k, gen.params[k].default) for k in ("cell", "cols", "count"))
        size = [cell * cols, cell * (-(-count // cols))]
    else:
        size = [1 + r.below(40), 1 + r.below(40)]
    seed = r.pick([f"s-{r.below(10 ** 6)}", r.below(10 ** 9) - 5 * 10 ** 8, "", "ñandú-🌲"])
    out = {"generator": gname, "seed": seed, "size": size, "scale": 1 + r.below(3), "params": params}
    if gname.startswith(("math.", "data.")) and r.below(6) != 0:
        out["palette"] = "sci"
    elif r.below(3) == 0:
        out["palette"] = "mf32"
    if r.below(6) == 0:                               # one defect, of one kind
        kind = r.below(7)
        names = list(gen.params)
        if kind == 0:
            k = r.pick(names)
            params[k] = invalid(r, k, gen.params[k])
        elif kind == 1:
            params["colour"] = 1
        elif kind == 2:
            out["size"] = r.pick([[0, 8], [8, 513], [8], [8.0, 8], [True, 8], "8x8"])
        elif kind == 3:
            out["scale"] = r.pick([0, 17, 2.0, False, "2"])
        elif kind == 4:
            out["seed"] = r.pick(["x" * 65, 1.5, None, True, ["a"]])
        elif kind == 5:
            out["palette"] = r.pick(["mono4", "sci", "nope", {"colors": ["#000000", "#ffffff"]}, {"colors": "x"}])
        else:
            out[r.pick(["layers", "input", "colour"])] = []
    return out


def outcome(rec, base="."):
    try:
        got = render.render(rec, base)
    except ValueError as ex:
        return "err:" + str(ex)
    return "ok:" + got.content_sha256


def data_files(r):
    """name -> bytes of the files the data recipes read: grids and point sets small enough to render in an instant,
    with missing values, a flat field, one cell, collinear and cocircular samples, near-coincident and subnormal
    coordinates, and a span too wide for the pixels. Numbers are written exactly (repr or fixed decimals)."""
    out = {}
    rows = []
    for y in range(7):
        row = [f"{(x - 4) ** 2 * 0.75 - (y - 3) ** 3 * 0.5 + x * y / 7:.3f}" for x in range(9)]
        rows.append(row)
    rows[2][5], rows[4][1] = "", "NA"
    out["field.csv"] = ("# a smooth field\n" + "\n".join(",".join(row) for row in rows) + "\n").encode()
    holes = [[("" if (x * 3 + y * 5) % 4 == 0 else f"{x * 1.5 - y:.1f}") for x in range(6)] for y in range(5)]
    out["holes.csv"] = "\n".join(";".join(row) for row in holes).encode() + b"\n"
    grid = [[((x * x - 3 * y) % 17) * 0.5 + r.unit() for x in range(11)] for y in range(13)]
    grid[6][6] = float("nan")
    h, w = len(grid), len(grid[0])
    header = "{'descr': '<f8', 'fortran_order': False, 'shape': (%d, %d), }" % (h, w)
    header += " " * ((64 - (10 + len(header) + 1) % 64) % 64) + "\n"
    out["field.npy"] = (b"\x93NUMPY\x01\x00" + struct.pack("<H", len(header)) + header.encode("latin-1")
                        + struct.pack(f"<{w * h}d", *(v for row in grid for v in row)))
    pgm = [[(x * 97 + y * 31) % 1001 for x in range(10)] for y in range(8)]
    out["field16.pgm"] = b"P5\n10 8\n1000\n" + b"".join(struct.pack(">10H", *row) for row in pgm)
    vals = [[None if (x, y) in ((1, 1), (4, 0)) else x * y - 2.5 * x + y for x in range(6)] for y in range(5)]
    out["field.json"] = json.dumps({"values": vals}).encode() + b"\n"
    out["flat.csv"] = b"7 7 7 7\n7 7 7 7\n7 7 7 7\n"
    out["one.csv"] = b"5\n"
    seen, pts = set(), []
    while len(pts) < 40:
        x, y = r.below(1000) / 10, r.below(800) / 10
        if (x, y) not in seen:
            seen.add((x, y))
            pts.append(f"{x!r},{y!r},{round((x - 50) ** 2 / 100 - y / 3, 3)!r}")
    out["points.csv"] = ("x,y,value\n" + "\n".join(pts) + "\n").encode()
    lat = [(x, y) for y in range(5) for x in range(5)]
    out["lattice.json"] = json.dumps({"x": [x for x, _ in lat], "y": [y for _, y in lat],
                                      "value": [x * y - 2 * x for x, y in lat]}).encode()
    out["three.json"] = b'{"points": [[0, 0, 1], [1, 0, 2], [0, 1, 3]]}'
    out["collinear.csv"] = "".join(f"{i},{2 * i},{i}\n" for i in range(5)).encode()
    eps = 2.0 ** -48
    near = [[1 + i * eps, 1 + (i * i % 7) * eps, float(i)] for i in range(8)] + [[1, 1 + 9 * eps, 9.0],
                                                                                  [1 + 9 * eps, 1, -1.0]]
    out["near.json"] = json.dumps({"points": near}).encode()
    out["huge.csv"] = b"-1e308,0,1\n1e308,0,2\n0,1e308,3\n0,-1e308,4\n"
    tiny = [[i * 5e-324 * 7, (i * 3 % 5) * 5e-324 * 11, float(i)] for i in range(6)]
    out["tiny.json"] = json.dumps({"points": tiny}).encode()
    return out


def data_recipe(r, gname, shas):
    rec = recipe(r, gname)
    mine, other = (GRID_FILES, POINT_FILES) if gname == "data.field" else (POINT_FILES, GRID_FILES)
    path = r.pick(mine) if r.below(8) else r.pick(other)
    inp = {"path": path, "sha256": shas[path]}
    k = r.below(20)
    if k == 0:
        inp["sha256"] = shas[r.pick(GRID_FILES + POINT_FILES)]        # pinned to another file (or, by chance, this one)
    elif k == 1:
        del inp["sha256"]                                          # computed under the base
    elif k == 2:
        inp["path"] = r.pick(["missing.csv", "../data/field.csv", "sub/../field.csv", "C:field.csv", "field.csv/",
                              "sub/field.csv"])   # no case variants: macOS and Windows would find them
        if r.below(2):
            del inp["sha256"]
    elif k == 3:
        inp["sha256"] = r.pick(["0" * 64, shas[path].upper(), shas[path] + "\n", 3, None])
    if r.below(8) == 0:
        inp["format"] = r.pick(["csv", "json", "npy", "pgm", "png", ""])
    if "input" not in rec or r.below(12):                            # recipe() may have set a defect "input": []
        rec["input"] = inp
    return rec


def write_data():
    r = SplitMix(0x5EED_0006)
    here = os.getcwd()
    os.chdir(ROOT)                                                 # DATA_BASE is relative to the repository root
    try:
        folder = DATA_BASE
        os.makedirs(folder, exist_ok=True)
        files = data_files(r)
        for name, raw in files.items():
            with open(os.path.join(folder, name), "wb") as fh:
                fh.write(raw)
        shas = {name: hashlib.sha256(raw).hexdigest() for name, raw in files.items()}
        lines = []
        for gname in DATA:
            for _ in range(PER_DATA):
                rec = data_recipe(r, gname, shas)
                text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
                res = outcome(rec, DATA_BASE)
                assert "\t" not in text and "\n" not in res, (text, res)
                lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_data.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


# ------------------------------------------------------------------------------------------------ boards of cells

BOARD_FILES = ["b-mixed.boards", "b-dup-torus.boards", "b-dup-plane.boards", "b-small.boards", "b-empty.boards",
               "b-dense.boards", "b-many.boards", "b-big.boards"]
PER_BOARDS = 400


def board_files(r):
    """name -> bytes of the `boards` files data.dependent reads: random sets, a set and a translated or rotated copy
    (the same on the torus, or on both topologies), the 1- and 2-cell sides where a neighbour counts twice, empty
    boards, dense ones, many small ones, and one too large to tell apart on the torus within the budget."""
    def rnd(w, h, dens):
        return tuple(sorted((x, y) for y in range(h) for x in range(w) if r.unit() < dens))

    def text(boards, star=False):
        out = ["# boards for data.dependent"]
        for w, h, cells in boards:
            on = set(cells)
            rows = ["".join(("*" if star and (x + y) % 3 == 0 else "O") if (x, y) in on else "." for x in range(w))
                    for y in range(h)]
            out.append(f"{w}x{h}: " + " ".join(rows))
        return ("\n".join(out) + "\n").encode()

    base = (6, 6, rnd(6, 6, 0.35))
    shifted = (6, 6, tuple(sorted(((x + 2) % 6, (y + 1) % 6) for x, y in base[2])))
    turned = (6, 6, tuple(sorted((5 - y, x) for x, y in base[2])))
    return {
        "b-mixed.boards": text([(w, h, rnd(w, h, 0.3)) for w, h in [(5, 5), (6, 4), (4, 6), (7, 7), (3, 3), (8, 5)]],
                               star=True),
        "b-dup-torus.boards": text([base, (5, 5, rnd(5, 5, 0.3)), shifted]),
        "b-dup-plane.boards": text([base, turned]),
        "b-small.boards": text([(1, 1, ((0, 0),)), (2, 1, ((0, 0), (1, 0))), (1, 2, ((0, 0),)), (2, 2, ((0, 0), (1, 1))),
                                (1, 1, ()), (2, 2, ((0, 0), (0, 1), (1, 0), (1, 1)))]),
        "b-empty.boards": text([(3, 3, ()), (4, 2, ())]),
        "b-dense.boards": text([(6, 6, rnd(6, 6, 0.8)), (5, 5, rnd(5, 5, 0.7))]),
        "b-many.boards": text([(5, 5, rnd(5, 5, 0.3)) for _ in range(40)]),
        "b-big.boards": text([(120, 120, tuple(sorted((x, y) for x in range(120) for y in range(120)
                                                      if (x + 2 * y) % 5 < 2)))]),
    }


def board_recipe(r, shas, truth):
    rec = recipe(r, "data.dependent")
    p = rec["params"]
    path = r.pick(BOARD_FILES) if r.below(10) else r.pick(GRID_FILES)
    if r.below(10):                                 # else the small sizes recipe() gives, which seldom fit
        rec["size"] = r.pick([[120 + r.below(300), 120 + r.below(300)], [256, 256], [480, 248], [300, 120]])
        rec["scale"] = 1 + (r.below(4) == 0)
    if path == "b-big.boards":
        rec["size"], rec["scale"] = [r.pick([128, 256, 300]), 256], 1
    pops, count = truth.get(path, ([], 0))
    if r.below(4):
        p["k"] = 8                                  # a random k fails on most random sets: draw them too
    k = r.below(10)
    if k < 7:
        p["populations"] = ""
    elif k < 9 and pops:
        p["populations"] = ",".join(map(str, pops))
    k = r.below(10)
    if k < 6:
        p["count"] = 0
    elif k < 9:
        p["count"] = count
    if r.below(10):
        p["population"] = 0
    if r.below(10) < 7:
        p["columns"] = r.pick([0, 0, 0, 1, 2, 3, 7])
    if r.below(10) < 8:
        p["padding"] = r.below(4)
    inp = {"path": path, "sha256": shas[path]}
    if r.below(8):
        inp["format"] = "boards"
    elif r.below(2):
        inp["format"] = r.pick(["csv", "json", "catalog", ""])
    if r.below(15) == 0:
        inp["sha256"] = shas[r.pick(BOARD_FILES)]
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_boards():
    r = SplitMix(0x5EED_000D)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        files = board_files(r)
        shas, truth = {}, {}
        for name, raw in files.items():
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            boards = dataio.read_boards(os.path.join(DATA_BASE, name)).boards
            truth[name] = ([len(c) for _, _, c in boards], len(boards))
        for name in GRID_FILES:
            with open(os.path.join(DATA_BASE, name), "rb") as fh:
                shas[name] = hashlib.sha256(fh.read()).hexdigest()
        lines = []
        for _ in range(PER_BOARDS):
            rec = board_recipe(r, shas, truth)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_boards.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


# ------------------------------------------------------------------------------------------------ rank lower bounds

RANK_FILES = ["e-gal.ecpoints", "e-small.ecpoints", "e-two.ecpoints", "e-off.ecpoints", "e-tors.ecpoints",
              "e-dup.ecpoints", "e-2e.ecpoints", "e-nosq.ecpoints", "e-frac.ecpoints", "e-big.ecpoints",
              "e-many.ecpoints", "e-65.ecpoints"]
PER_RANK = 400


def curve_points(n, count):
    """Up to `count` points (x, y) of y² = x³ − n²x with y > 0 and x = a/d² in lowest terms, d ≤ 5, by search."""
    from math import gcd, isqrt
    out = []
    for d in range(1, 6):
        for a in range(-n * d * d, 3 * n * d * d + 1):
            t = a * a * a - n * n * a * d * d * d * d
            if a and t > 0 and gcd(a, d) == 1 and isqrt(t) * isqrt(t) == t:
                out.append((Fraction(a, d * d), Fraction(isqrt(t), d * d * d)))
                if len(out) == count:
                    return out
    return out


def rank_files(r):
    """name -> bytes of the curve files: the gallery's, curves with one or two points found by search, a point off the
    curve, a torsion point, a repeated n, a point that is twice another, an n that is not squarefree, fractional and
    zero n, points of hundreds of digits, many curves, and one curve too many."""
    from exactfig.forge import rank

    def line(n, pts):
        return " ".join([str(n)] + [f"{x} {y}" for x, y in pts])

    def text(lines, head="# n x1 y1 x2 y2"):
        return (head + "\n" + "".join(t + "\n" for t in lines)).encode()

    congruent = [5, 6, 7, 13, 14, 15, 21, 22, 30, 31, 34, 39, 41, 46, 65, 70]
    found = {n: curve_points(n, 6) for n in congruent}
    found = {n: v for n, v in found.items() if v}
    ns = sorted(found)
    small = [line(n, found[n][:1]) for n in ns]

    def proves(n, pts):
        try:
            rank.check([(Fraction(n), pts)], {"curves": 0, "rank": 0, "squarefree": True, "max_prime": 1000})
            return True
        except ValueError:
            return False

    two = []                                    # pairs that prove rank >= 2, and the first pair that does not
    for n in ns:
        pairs = [(P, Q) for i, P in enumerate(found[n]) for Q in found[n][i + 1:]]
        good = [pq for pq in pairs if proves(n, list(pq))]
        if good:
            two.append(line(n, good[0]))
    two += [line(n, found[n][:2]) for n in ns[:2] if len(found[n]) > 1]
    n0 = ns[0]
    (x, y), = found[n0][:1]
    off = small[:2] + [line(n0 + 1000, [(x, y + 1)])]
    dbl = rank.add((x, y), (x, y), n0)
    big = []
    pts = [(Fraction(-1058), Fraction(21896)), (Fraction(-912), Fraction(25992)), (Fraction(-528), Fraction(26136))]
    for k, P in zip((5, 7, 9), pts):
        Q = None
        for _ in range(k):
            Q = rank.add(Q, P, 1254)
        big.append(Q)
    with open(os.path.join(ROOT, "gallery", "data", "congruent-ranks.ecpoints"), "rb") as fh:
        gal = fh.read()
    many = [line(n, found[n][:1 + r.below(len(found[n]))]) for n in ns]
    return {
        "e-gal.ecpoints": gal, "e-small.ecpoints": text(small), "e-two.ecpoints": text(two),
        "e-off.ecpoints": text(off), "e-tors.ecpoints": text(small[:1] + [line(6, [(Fraction(6), Fraction(0))])]),
        "e-dup.ecpoints": text(small[:3] + small[1:2]), "e-2e.ecpoints": text([line(n0, [dbl])]),
        "e-nosq.ecpoints": text([line(24, [(Fraction(-12), Fraction(72))])] + small[:1]),
        "e-frac.ecpoints": text(small[:1] + ["3/2 -3 9", "0 -3 9"]), "e-big.ecpoints": text([line(1254, big)]),
        "e-many.ecpoints": text(many, "! many curves"),
        "e-65.ecpoints": text([line(6, found[6][:1])] * 65),
    }


def rank_recipe(r, shas, truth):
    rec = recipe(r, "data.rank")
    p = rec["params"]
    if r.below(12) == 0:
        path = r.pick(TRI_FILES[:2] + COL_FILES[:2])
    elif r.below(3):                                    # mostly the files whose curves prove their bounds
        path = r.pick(["e-gal.ecpoints", "e-small.ecpoints", "e-two.ecpoints", "e-many.ecpoints", "e-big.ecpoints"])
    else:
        path = r.pick(RANK_FILES)
    curves = truth.get(path, [(6, [None])])
    k = r.below(10)
    p["curves"] = 0 if k < 6 else len(curves) if k < 9 else r.pick([1, 3, 64])
    k = r.below(10)
    p["rank"] = 0 if k < 8 else len(curves[0][1]) if k < 9 else r.pick([1, 2, 8])
    p["squarefree"] = r.below(6) != 0
    p["max_prime"] = 1000 if r.below(10) < 6 else r.pick([3, 5, 7, 13, 100, 100000])
    p["text_size"] = r.pick([1, 1, 1, 2, 2, 3, 4])
    p["legend"] = r.below(4) != 0
    if r.below(10):
        rec["size"] = r.pick([[420, 420], [320, 320], [640, 640], [200, 100], [900, 1100], [600, 1400],
                              [300 + r.below(700), 300 + r.below(900)]])
        rec["scale"] = 1
    inp = {"path": path, "sha256": shas[path]}
    if r.below(16):
        inp["format"] = "ecpoints"
    elif r.below(2):
        inp["format"] = r.pick(["csv", "triangles", "coloring", ""])
    if r.below(15) == 0:
        inp["sha256"] = shas[r.pick(RANK_FILES)]
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_ranks():
    r = SplitMix(0x5EED_0011)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas, truth = {}, {}
        for name, raw in rank_files(r).items():
            path = os.path.join(DATA_BASE, name)
            with open(path, "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            if name != "e-65.ecpoints":
                truth[name] = dataio.read_ecpoints(path).curves
        for name in TRI_FILES[:2] + COL_FILES[:2]:
            with open(os.path.join(DATA_BASE, name), "rb") as fh:
                shas[name] = hashlib.sha256(fh.read()).hexdigest()
        lines = []
        for _ in range(PER_RANK):
            rec = rank_recipe(r, shas, truth)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_rank.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


# ------------------------------------------------------------------------------------------------ triangles and colourings

TRI_FILES = ["t-small.txt", "t-157.txt", "t-bad.txt", "t-area.txt", "t-dup.txt", "t-nosq.txt", "t-frac.txt",
             "t-neg.txt", "t-big.txt", "t-many.txt", "t-work.txt"]
COL_FILES = ["c-vdw.txt", "c-schur.txt", "c-w8.txt", "c-s13.txt", "c-ws8.txt", "c-rand.txt", "c-long.txt", "c-mixed.txt"]
PER_TRICOL = 400


def squarefree_part(v):
    """(m, s) with v = m·s² and m squarefree (trial division: v is small)."""
    m, s, d = v, 1, 2
    while d * d <= m:
        while m % (d * d) == 0:
            m //= d * d
            s *= d
        d += 1
    return m, s


def congruent(p, q):
    """The triangle of the triple (p² − q², 2pq, p² + q²) scaled to the squarefree part m of its area: (m, a, b, c)."""
    m, s = squarefree_part(p * q * (p * p - q * q))
    return m, Fraction(p * p - q * q, s), Fraction(2 * p * q, s), Fraction(p * p + q * q, s)


def tri_text(tris, head="# n a b c"):
    return (head + "\n" + "".join(" ".join(map(str, t)) + "\n" for t in tris)).encode()


def tri_files(r):
    """name -> bytes of the triangle files: small and many congruent triangles, Zagier's 157 (the gallery's file), one
    that is not right-angled, a wrong area, a repeated n, an area that is not squarefree, fractional, zero and negative
    entries, areas of a hundred digits, and areas just below 10^18 whose squarefree checks exceed the file's budget."""
    from exactfig.forge import triangle

    def distinct(count, top):
        out, seen = [], set()
        while len(out) < count:
            p = 2 + r.below(top)
            t = congruent(p, 1 + r.below(p - 1))
            if t[0] not in seen:
                seen.add(t[0])
                out.append(t)
        return out

    small, many = distinct(12, 14), distinct(120, 60)
    work, seen = [], set()
    while len(work) < 16:                       # squarefree areas of 2.4·10^17 to 10^18: about 8·10^5 steps each
        p = 30000 + r.below(10000)
        q = p // 3 + r.below(p // 6)
        if (p - q) % 2 == 0:
            continue
        n = p * q * (p * p - q * q)
        if n < 10 ** 18 and n not in seen and triangle.squarefree(n):
            seen.add(n)
            work.append((n, p * p - q * q, 2 * p * q, p * p + q * q))
    big = []
    for _ in range(3):
        p = 10 ** 24 + r.below(10 ** 24)
        q = 10 ** 23 + r.below(10 ** 23)
        big.append((p * q * (p * p - q * q), p * p - q * q, 2 * p * q, p * p + q * q))
    bad, area = list(small), list(small)
    n, a, b, c = bad[5]
    bad[5] = (n, a, b, c + Fraction(1, 7))
    n, a, b, c = area[7]
    area[7] = (n + 1, a, b, c)
    with open(os.path.join(ROOT, "gallery", "data", "congruent-triangles.txt"), "rb") as fh:
        zagier = fh.read()
    return {
        "t-small.txt": tri_text(small), "t-157.txt": zagier, "t-bad.txt": tri_text(bad), "t-area.txt": tri_text(area),
        "t-dup.txt": tri_text(small[:6] + [small[2]] + small[6:]),
        "t-nosq.txt": tri_text(small[:3] + [(24, 6, 8, 10)] + small[3:]),
        "t-frac.txt": tri_text(small[:4] + [(Fraction(3, 2), Fraction(3, 2), 2, Fraction(5, 2))]),
        "t-neg.txt": tri_text(small[:2] + [(6, -3, -4, 5)] + [(0, 0, 0, 0)]),
        "t-big.txt": tri_text(big), "t-many.txt": tri_text(many, "! 120 triangles"), "t-work.txt": tri_text(work),
    }


def col_text(cols, head="# colourings"):
    rows = ["".join(map(str, c)) if max(c) < 10 else " ".join(map(str, c)) for c in cols]
    return (head + "\n" + "\n".join(rows) + "\n").encode()


def col_files(r):
    """name -> bytes of the colouring files: the gallery's two, every 2-colouring of 1..8 without a monochromatic
    3-term progression, partitions of 1..13 into 3 sum-free sets and of 1..8 into 2 weakly sum-free sets, random ones
    (which break every rule), a long one in up to 64 colours, and two lengths in one file."""
    from exactfig.forge import coloring

    def classes(col):
        out = {}
        for i, c in enumerate(col, 1):
            out.setdefault(c, []).append(i)
        return out.values()

    def sumfree(n, k, want, distinct):
        out, col = [], []

        def go():
            if len(out) >= want:
                return
            if len(col) == n:
                out.append(tuple(col))
                return
            for c in range(k):
                col.append(c)
                if coloring.sum_in_class([i + 1 for i, v in enumerate(col) if v == c], distinct) is None:
                    go()
                col.pop()
        go()
        return out

    w8 = [c for c in itertools.product((0, 1), repeat=8)
          if all(coloring.progression(cells, 3) is None for cells in classes(c))]
    out = {}
    for name in ("vdw-2-3-3-3.txt", "schur-3.txt"):
        with open(os.path.join(ROOT, "gallery", "data", name), "rb") as fh:
            out["c-" + name.split("-")[0] + ".txt"] = fh.read()
    out["c-w8.txt"] = col_text(w8)
    out["c-s13.txt"] = col_text(sumfree(13, 3, 4, False))
    out["c-ws8.txt"] = col_text(sumfree(8, 2, 3, True))
    out["c-rand.txt"] = col_text([tuple(r.below(3) for _ in range(30)) for _ in range(5)])
    top = r.pick([12, 12, 64])
    out["c-long.txt"] = col_text([tuple(r.below(top) for _ in range(2000))], "! one long colouring")
    out["c-mixed.txt"] = col_text([tuple(r.below(2) for _ in range(10)), tuple(r.below(2) for _ in range(12))])
    return out


def tri_recipe(r, shas, truth):
    rec = recipe(r, "data.triangle")
    p = rec["params"]
    if r.below(12) == 0:
        path = r.pick(COL_FILES + SEQ_FILES)
    elif r.below(60) == 0:
        path = "t-work.txt"
    else:
        path = r.pick([f for f in TRI_FILES if f != "t-work.txt"])
    ns = truth.get(path, [6])
    if r.below(10):
        rec["size"] = r.pick([[640, 180], [256, 256], [512, 512], [100, 60], [2048, 400], [40 + r.below(400), 30 + r.below(300)]])
        rec["scale"] = 1
    p["count"] = 0 if r.below(10) < 5 else len(ns) if r.below(4) else r.below(20)
    p["squarefree"] = r.below(5) != 0 if path not in ("t-big.txt",) else r.below(3) == 0
    p["distinct"] = r.below(5) != 0
    p["columns"] = 0 if r.below(10) < 6 else r.pick([1, 2, 4, len(ns), len(ns) + 3, 1000])
    inp = {"path": path, "sha256": shas[path]}
    if r.below(16):
        inp["format"] = "triangles"
    elif r.below(2):
        inp["format"] = r.pick(["csv", "coloring", "bfile", ""])
    if r.below(15) == 0:
        inp["sha256"] = shas[r.pick(TRI_FILES)]
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def col_recipe(r, shas, truth):
    rec = recipe(r, "data.coloring")
    p = rec["params"]
    path = r.pick(TRI_FILES[:2] + SEQ_FILES[:2]) if r.below(12) == 0 else r.pick(COL_FILES)
    cols = truth[path] if path in COL_FILES else [(0,)]
    if r.below(10) < 7:                          # mostly what the file satisfies
        p["check"], p["lengths"], p["distinct"] = {
            "c-vdw.txt": ("ap", "2,3,3,3", False), "c-schur.txt": ("schur", "3", False), "c-w8.txt": ("ap", "3", False),
            "c-s13.txt": ("schur", "3", False), "c-ws8.txt": ("schur", "3", True),
            "c-long.txt": ("ap", r.pick(["40", "3", "12"]), False),
        }.get(path, (r.pick(["ap", "schur", "none"]), r.pick(["3", "2,3", "4"]), r.below(2) == 0))
    elif r.below(3) == 0:
        p["lengths"] = r.pick(["\u0663", "0", "1001", "2,3", "", "3,", "x", " 3 ", "+3", "1_0", "3" * 300])
    top = max(max(c) for c in cols) + 1
    k = r.below(10)
    p["colors"] = 0 if k < 5 else top if k < 8 else r.pick([1, 2, top + 1, 64])
    k = r.below(10)
    p["length"] = 0 if k < 5 else len(cols[0]) if k < 8 else r.pick([1, len(cols[-1]), 5000])
    p["count"] = 0 if r.below(10) < 6 else len(cols) if r.below(4) else r.below(8)
    k = r.below(10)
    p["proof_sha256"] = "" if k < 6 else hashlib.sha256(bytes([k])).hexdigest() if k < 9 else r.pick(["A" * 64, "abc", "g" * 64])
    p["columns"] = 0 if r.below(10) < 6 else r.pick([1, 8, 13, 20, 50, 400, 5000])
    p["separate"] = r.below(3) != 0
    p["cell_gap"] = r.pick([0, 1, 1, 2, 3, 16])
    p["ramp"] = r.pick(["cyc", "cyc", "cat", "seq", "all", "grey"])
    if r.below(10):
        rec["size"] = r.pick([[416, 32], [640, 40], [256, 64], [512, 256], [2000, 200], [60 + r.below(600), 20 + r.below(200)]])
        rec["scale"] = 1
    inp = {"path": path, "sha256": shas[path]}
    if r.below(16):
        inp["format"] = "coloring"
    elif r.below(2):
        inp["format"] = r.pick(["csv", "triangles", "bfile", ""])
    if r.below(15) == 0:
        inp["sha256"] = shas[r.pick(COL_FILES)]
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_tricol():
    r = SplitMix(0x5EED_0010)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas, truth = {}, {}
        files = dict(tri_files(r))
        files.update(col_files(r))
        for name, raw in files.items():
            path = os.path.join(DATA_BASE, name)
            with open(path, "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            if name.startswith("t-"):
                truth[name] = [t[0] for t in dataio.read_triangles(path).triangles]
            else:
                truth[name] = dataio.read_coloring(path).colorings
        for name in SEQ_FILES:
            with open(os.path.join(DATA_BASE, name), "rb") as fh:
                shas[name] = hashlib.sha256(fh.read()).hexdigest()
        lines = []
        for _ in range(PER_TRICOL):
            rec = (tri_recipe if r.below(2) else col_recipe)(r, shas, truth)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_tricol.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


# ------------------------------------------------------------------------------------------------ b-files

SEQ_FILES = ["q-mixed.txt", "q-big.txt", "q-neg.txt", "q-zero.txt", "q-one.txt", "q-many.txt", "q-pow.txt"]
PER_SEQ = 400


def seq_files(r):
    """name -> (bytes, terms) of the b-files data.sequence and data.bits read: random terms, terms of thousands of
    digits, negative ones and negative indices, all zero, a single term, 3000 terms (several per pixel column), and
    integers whose ones are combs (2^n + 1, 2^n − 1, 2^3n + 2^n + 1)."""
    def text(terms):
        return ("# b-file for the Rust fixtures\n" + "".join(f"{n} {v}\n" for n, v in terms)).encode()

    files = {
        "q-mixed.txt": [(n, int("".join(str(r.below(10)) for _ in range(1 + r.below(30))))) for n in range(30)],
        "q-big.txt": [(n, 7 ** (300 * n) + n) for n in range(1, 14)],
        "q-neg.txt": [(n, (r.below(10 ** 6) - 5 * 10 ** 5) * r.pick([1, 10 ** 40])) for n in range(-5, 20)],
        "q-zero.txt": [(n, 0) for n in range(3, 12)],
        "q-one.txt": [(42, 123456789)],
        "q-many.txt": [(n, r.below(10 ** r.below(25))) for n in range(1, 3001)],
        "q-pow.txt": [(n, (1 << n) + 1 if n % 3 == 0 else (1 << n) - 1 if n % 3 == 1 else (1 << 3 * n) + (1 << n) + 1)
                      for n in range(1, 41)],
    }
    return {name: (text(t), t) for name, t in files.items()}


def comb_of(v):
    """(start, step, count) when the ones of v > 0 are a comb, else None."""
    u = [k for k, c in enumerate(reversed(bin(v)[2:])) if c == "1"]
    if len(u) == 1:
        return u[0], 1, 1
    d = u[1] - u[0]
    return (u[0], d, len(u)) if all(b - a == d for a, b in zip(u, u[1:])) else None


def seq_recipe(r, shas, truth):
    gname = r.pick(["data.sequence", "data.bits"])
    rec = recipe(r, gname)
    p = rec["params"]
    if r.below(10) == 0:
        path = r.pick(GRID_FILES + BOARD_FILES)
    elif gname == "data.bits":                      # mostly the files whose terms are all positive
        path = r.pick(["q-pow.txt"] * 3 + ["q-big.txt", "q-one.txt", "q-mixed.txt", "q-mixed.txt"] + SEQ_FILES)
    else:
        path = r.pick(SEQ_FILES)
    terms = truth.get(path, [(0, 1)])
    idx = [n for n, _ in terms]
    if r.below(10):
        rec["size"] = r.pick([[240 + r.below(300), 120 + r.below(300)], [480, 200], [480, 400], [160, 90]])
        rec["scale"] = 1 + (r.below(5) == 0)
    k = r.below(10)                                 # data.sequence states the file's ends, data.bits picks a window
    p["first"] = -1 if k < 6 else (r.pick(idx) if gname == "data.bits" else idx[0]) if k < 9 else r.pick([0, idx[0] - 1])
    k = r.below(10)
    p["last"] = -1 if k < 6 else (r.pick(idx) if gname == "data.bits" else idx[-1]) if k < 9 else r.pick([0, idx[-1] + 1])
    if gname == "data.bits":
        if p["first"] < 0 and p["last"] < 0 and len(terms) > 12 and r.below(4):
            a = r.below(len(terms) - 8)
            p["first"], p["last"] = idx[a], idx[a + r.below(8)]
        drawn = [(n, v) for n, v in terms
                 if (p["first"] < 0 or n >= p["first"]) and (p["last"] < 0 or n <= p["last"])]
        p["count"] = 0 if r.below(10) < 6 else len(drawn) if r.below(8) else r.below(9)
        p["text_size"] = r.pick([1, 1, 2, 2, 3])
        combs = [(n, comb_of(v)) for n, v in drawn if v > 0]
        k = r.below(10)
        if k < 4:
            p["combs"] = ""
        elif k < 8:
            got = [f"{n}:{c[0]},{c[1]},{c[2]}" for n, c in combs if c]
            if got and r.below(4) == 0:                 # one comb wrong
                i = r.below(len(got))
                n, rest = got[i].split(":")
                s, d, c = map(int, rest.split(","))
                got[i] = f"{n}:{r.pick([f'{s + 1},{d},{c}', f'{s},{d},{c + 1}', f'{s},{d + 1},{c}'])}"
            p["combs"] = r.pick([";", "; "]).join(got)
        else:
            p["combs"] = r.pick(["5:8,19,3", "x", "1:0,1", "1:-1,1,1", "1:0,0,1", "2:1,1,1;2:1,1,1", "1:0,1,1",
                                 "99999999999999999999:1,1,1", ";;", "1:0,1,1;" * 3])
        p["complete"] = r.below(3) != 0
        k = r.below(10)
        if k < 5:
            p["ones"] = ""
        elif k < 8:
            p["ones"] = ";".join(f"{n}:{bin(v).count('1') + (r.below(6) == 0)}" for n, v in drawn[:6] if v > 0)
        else:
            p["ones"] = r.pick(["1:1:1", "a:1", "1:", "3:-1", "4:2;4:2", "\u00e9:1" if r.below(3) == 0 else "1:1"])
    else:
        new = r.pick(idx) if r.below(3) else -1
        p["new_from"] = new
        k = r.below(10)
        if k < 8 or new < 0:
            p["terms"] = "" if new < 0 or k < 5 else ",".join(str(v) for n, v in terms if n >= new)[:4000]
        elif k < 9:
            got = [str(v) for n, v in terms if n >= new]
            if got:
                got[r.below(len(got))] = str(r.below(100))
            p["terms"] = r.pick([",", ", "]).join(got)[:4000]
        else:
            p["terms"] = r.pick(["6,10,18", "1, 2, x", "\u0663,\uff15", ",,", "1__0", " 7 "])
        p["count"] = 0 if r.below(10) < 6 else len(terms) if r.below(8) else r.below(40)
        p["nonneg"] = r.below(3) != 0
    inp = {"path": path, "sha256": shas[path]}
    if r.below(16):
        inp["format"] = "bfile"
    elif r.below(2):
        inp["format"] = r.pick(["csv", "json", "boards", ""])
    if r.below(15) == 0:
        inp["sha256"] = shas[r.pick(SEQ_FILES)]
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_sequences():
    r = SplitMix(0x5EED_000F)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas, truth = {}, {}
        for name, (raw, terms) in seq_files(r).items():
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            assert dataio.read_bfile(os.path.join(DATA_BASE, name)).terms == terms, name
            truth[name] = terms
        for name in GRID_FILES + BOARD_FILES:
            with open(os.path.join(DATA_BASE, name), "rb") as fh:
                shas[name] = hashlib.sha256(fh.read()).hexdigest()
        lines = []
        for _ in range(PER_SEQ):
            rec = seq_recipe(r, shas, truth)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_seq.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


# ------------------------------------------------------------------------------------------------ boxes of cubes

BOX_FILES = ["x-mixed.boards3d", "x-dup.boards3d", "x-small.boards3d", "x-empty.boards3d", "x-dense.boards3d",
             "x-tall.boards3d", "x-big.boards3d", "x-even.boards3d"]
PER_BOXES = 300


def box_files(r):
    """name -> bytes of the `boards3d` files the 3D generators read: random sets, a set and a moved copy, sides of 1 and
    2 (a neighbour counts twice on the torus), empty boxes, dense ones, a tall column (many frames), a box too large to
    tell apart or to paint within the budgets, and the even lattice of the gallery."""
    def rnd(w, h, d, dens):
        return tuple(sorted((x, y, z) for z in range(d) for y in range(h) for x in range(w) if r.unit() < dens))

    def text(boxes):
        out = ["# boxes for data.dependent3d"]
        for (w, h, d), cells in boxes:
            on = set(cells)
            layers = [" ".join("".join("O" if (x, y, z) in on else "." for x in range(w)) for y in range(h))
                      for z in range(d)]
            out.append(f"{w}x{h}x{d}: " + " | ".join(layers))
        return ("\n".join(out) + "\n").encode()

    base = ((3, 3, 3), rnd(3, 3, 3, 0.3))
    moved = ((3, 3, 3), tuple(sorted(((y + 1) % 3, x, (2 - z + 1) % 3) for x, y, z in base[1])))
    return {
        "x-mixed.boards3d": text([((w, h, d), rnd(w, h, d, 0.3)) for w, h, d in [(3, 3, 3), (4, 2, 3), (2, 4, 2),
                                                                                 (4, 4, 4), (1, 3, 2)]]),
        "x-dup.boards3d": text([base, ((2, 2, 2), rnd(2, 2, 2, 0.4)), moved]),
        "x-small.boards3d": text([((1, 1, 1), ((0, 0, 0),)), ((2, 1, 1), ((0, 0, 0), (1, 0, 0))),
                                  ((1, 2, 2), ((0, 0, 0), (0, 1, 1))), ((2, 2, 2), ((0, 0, 0), (1, 1, 1))),
                                  ((1, 1, 1), ())]),
        "x-empty.boards3d": text([((2, 2, 2), ()), ((3, 1, 2), ())]),
        "x-dense.boards3d": text([((3, 3, 3), rnd(3, 3, 3, 0.8)), ((4, 4, 2), rnd(4, 4, 2, 0.7))]),
        "x-tall.boards3d": text([((1, 1, 40), tuple((0, 0, z) for z in range(0, 40, 2))), ((2, 1, 12), rnd(2, 1, 12, 0.5))]),
        "x-big.boards3d": text([((16, 16, 16), tuple((x, y, z) for z in range(16) for y in range(16) for x in range(16)
                                                     if (x + y + z) % 2 == 0))]),
        "x-even.boards3d": text([((4, 4, 4), tuple((x, y, z) for z in range(0, 4, 2) for y in range(0, 4, 2)
                                                   for x in range(0, 4, 2)))]),
    }


def box_recipe(r, shas, truth):
    gname = r.pick(["data.dependent3d", "data.dependent3d", "anim.dependent3d"])
    anim = gname.startswith("anim.")
    rec = anim_recipe(r, gname, shas) if anim else recipe(r, gname)
    p = rec["params"]
    path = r.pick(BOX_FILES) if r.below(10) else r.pick(BOARD_FILES + GRID_FILES)
    if r.below(10):
        rec["size"] = r.pick([[96 + r.below(200), 96 + r.below(200)], [256, 256], [320, 320], [160, 120]])
        rec["scale"] = 1 + (r.below(5) == 0)
    if r.below(4):
        p["k"] = 26                                 # a random k fails on most random sets: draw them too
    pops, count = truth.get(path, ([], 0))
    k = r.below(10)
    if k < 6:
        p["count"] = 0
    elif k < 9:
        p["count"] = count
    if r.below(10):
        p["population"] = 0
    elif pops and r.below(2):
        p["population"] = pops[0]
    if r.below(10) < 9 and not anim:
        p["columns"] = r.pick([0, 0, 0, 1, 2, 5])
    if r.below(10) < 8:
        p["padding"] = r.below(4)
    if r.below(10) < 6:
        p["max_unit"] = r.pick([0, 0, 1, 2, 5])
    if anim:
        p["hold"] = 1 + r.below(4)
        if r.below(10) < 9:
            p["box"] = 1 + r.below(max(1, len(pops)) + (r.below(5) == 0))   # now and then one past the end
        if path == "x-tall.boards3d" and r.below(2):   # 4 turns × 160 layers of 320²: over the pixel budget
            p.update(repeat=4, build=True, turns=4, box=1)
            rec.update(size=[320, 320], scale=1)
        for key in ("frames",):
            p.pop(key, None)
    if r.below(10) < 9:                             # a recipe just under the budgets costs Python seconds
        p["repeat"] = r.pick([1, 1, 1, 2])
    if r.below(10) < 8:
        p["explode"] = r.pick([0, 0, 0, 1, 2])
    if path == "x-big.boards3d":                     # 2048 cubes: either small, or far over the budgets
        rec["scale"] = 1
        if r.below(2):
            rec["size"], p["repeat"] = [2048 if not anim else 1024] * 2, 4
        else:
            rec["size"], p["repeat"] = [256, 256], 1
    inp = {"path": path, "sha256": shas[path]}
    if r.below(8):
        inp["format"] = "boards3d"
    elif r.below(2):
        inp["format"] = r.pick(["boards", "json", "csv", ""])
    if r.below(15) == 0:
        inp["sha256"] = shas[r.pick(BOX_FILES)]
    rec["input"] = inp
    return rec


def write_boxes():
    r = SplitMix(0x5EED_000E)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        files = box_files(r)
        shas, truth = {}, {}
        for name, raw in files.items():
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            boxes = dataio.read_boards3d(os.path.join(DATA_BASE, name)).boxes
            truth[name] = ([len(c) for _, c in boxes], len(boxes))
        for name in BOARD_FILES + GRID_FILES + POINT_FILES + FRAME_FILES:
            with open(os.path.join(DATA_BASE, name), "rb") as fh:
                shas[name] = hashlib.sha256(fh.read()).hexdigest()
        lines = []
        for _ in range(PER_BOXES):
            rec = box_recipe(r, shas, truth)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = anim_outcome(rec, DATA_BASE) if rec["generator"].startswith("anim.") else outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_boxes.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


# ------------------------------------------------------------------------------------------------ animations

ANIMS = ["anim.life", "anim.wave", "anim.lorenz", "anim.diffuse", "anim.epicycles", "anim.frames"]
FRAME_FILES = ["seq.json", "seq-one.json", "seq-flat.json", "seq-holes.json", "seq-many.json", "seq-mixed.json"]
PER_ANIM = 60
PER_OUTPUT = 24
# small so the fixture is written in seconds; the budgets are reached by the defects below, refused before any work
ANIM_CAP = {"frames": 12, "every": 6, "trail": 400, "steps_per_frame": 30, "warmup": 300, "age_step": 8}
OUTPUTS = [None, None, "a.gif", "a.png", "b/c.apng", "A.GIF", "x.PnG", "a.webp", ".png", "d/.gif", "x.", "x.tar.gif",
           "noext", "", 3, [], ["a.gif"], True, "a.gif/b"]


def frame_files(r):
    """Sequences of grids for anim.frames, written next to the other data files."""
    def grid(w, h, holes=0.0):
        return [[None if r.unit() < holes else round((r.unit() - 0.3) * 50, 3) for _ in range(w)] for _ in range(h)]

    files = {
        "seq.json": {"frames": [grid(6, 4) for _ in range(5)], "source": "test"},
        "seq-one.json": {"frames": [[[1, 2], [3, 4]]], "theorem": "none", "n": 1},
        "seq-flat.json": {"frames": [[[2.5] * 3] * 3] * 3},
        "seq-holes.json": {"frames": [grid(5, 7, 0.3) for _ in range(4)]},
        "seq-many.json": {"frames": [[[0, 1]], [[1, 0]]] * 500},
        "seq-mixed.json": {"frames": [grid(3, 3), grid(3, 2)]},
    }
    return {name: json.dumps(obj, separators=(",", ":")).encode() for name, obj in files.items()}


def life_rule(r):
    if r.below(6) == 0:
        return r.pick(["B3/S23\n", "b3/s23", "B33/S2", "B9/S1", "B3S23", "", "B3/S23 ", "B/S", "B012345678/S012345678",
                       " B3/S23", "B3/S2/3", "B3//S23"])
    digits = lambda: "".join(c for c in "012345678" if r.below(3) == 0)
    return f"B{digits()}/S{digits()}"


def anim_params(r, gname):
    gen = registry.get(gname)
    params = {}
    for name, p in gen.params.items():
        if r.below(10) < 7:
            if name == "samples":                    # the DFT is samples² sines and cosines
                params[name] = r.pick([8, 9, 64]) + r.below(100)
            elif name in ANIM_CAP:
                params[name] = 1 + r.below(ANIM_CAP[name])
            elif name == "delay":
                params[name] = 10 * (2 + r.below(499))
            else:
                params[name] = value(r, name, p)
    for name, p in gen.params.items():               # the ramps of the sci palette, which these pictures use
        if p.kind == "str" and "seq" in p.choices and name in params and r.below(8):
            params[name] = r.pick(SCI_RAMPS + ("",) if "" in p.choices else SCI_RAMPS)
    if gname == "anim.life":
        params["rule"] = life_rule(r)
    if gname == "anim.wave" and r.below(2):
        params["separation"] = r.pick([1.0, 4.0, 9.5, 16.0, 20, 33.3])
    if gname == "anim.lorenz" and r.below(3) == 0:   # stiff: RK4 blows up when sigma * dt is beyond about 2.8
        params.update(sigma=r.pick([60.0, 100.0, 100]), dt=r.pick([0.05, 0.04, 0.03]))
    return params


def anim_recipe(r, gname, shas):
    params = anim_params(r, gname)
    size = [1 + r.below(40), 1 + r.below(40)] if r.below(4) else [8 + r.below(4), 8 + r.below(4)]
    seed = r.pick([f"s-{r.below(10 ** 6)}", r.below(10 ** 9) - 5 * 10 ** 8, "", "ñandú-🌲"])
    out = {"generator": gname, "seed": seed, "size": size, "scale": 1 + r.below(3), "params": params}
    if r.below(8):
        out["palette"] = "sci"
    elif r.below(2):
        out["palette"] = r.pick(["mf32", "mono4", {"colors": ["#000000", "#ffffff"]}])
    if gname == "anim.diffuse":
        path = r.pick(GRID_FILES) if r.below(10) else r.pick(POINT_FILES)
        out["input"] = {"path": path, "sha256": shas[path]}
    if gname == "anim.frames":
        path = r.pick(FRAME_FILES) if r.below(10) else r.pick(GRID_FILES)
        out["input"] = {"path": path, "sha256": shas[path]}
        if path == "seq-many.json":                  # 1000 frames: refused as soon as the file is read
            out.update(size=[256, 256], scale=1)
    out["output"] = r.pick(OUTPUTS)
    if out["output"] is None:
        del out["output"]
    k = r.below(14)
    if k == 0:                                          # over the animation budget: refused before drawing
        out.update(size=[1024, 1024], scale=r.pick([1, 3]))
        params["frames"] = r.pick([62, 1000])
    elif k == 1 and "every" in gen_params(gname):     # over the simulation budget
        out.update(size=[1024, 700], scale=1)
        params.update(frames=r.pick([80, 89]), every=r.pick([12, 64]))
    elif k == 2 and gname == "anim.lorenz":             # too many trail segments
        params.update(frames=1000, trail=r.pick([100000, 40000]), steps_per_frame=r.pick([100, 1000]))
    elif k == 3 and gname == "anim.life":
        params["pattern"] = r.pick(["acorn", "diehard", "glider"])
        out["size"] = [r.below(9) + 1, r.below(4) + 1]
    elif k == 4:
        params["delay"] = r.pick([25, 4995, 15, 5000, 20])
    elif k == 5:
        params[r.pick(list(gen_params(gname)))] = r.pick([None, "3", True, [1], -1])
    return out


def gen_params(gname):
    return registry.get(gname).params


def anim_outcome(rec, base):
    try:
        got = render.render(rec, base)
    except ValueError as ex:
        return "err:" + str(ex)
    file = "gif:" + hashlib.sha256(got.data).hexdigest() if got.data[:3] == b"GIF" else got.data[1:4].decode()
    return f"ok:{got.content_sha256}:{got.kind}:{got.width}x{got.height}:{got.frames}:{got.duration_ms}:{file}"


def write_anims():
    r = SplitMix(0x5EED_000B)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        files = data_files(SplitMix(0x5EED_0006))                 # the files of write_data(), already on disk
        shas = {name: hashlib.sha256(raw).hexdigest() for name, raw in files.items()}
        for name, raw in frame_files(SplitMix(0x5EED_000C)).items():
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
        lines = []
        recs = [anim_recipe(r, g, shas) for g in ANIMS for _ in range(PER_ANIM)]
        for _ in range(PER_OUTPUT):                                # images: what output may be
            rec = {"generator": "forge.tile.stone", "seed": r.below(100), "size": [8, 8], "output": r.pick(OUTPUTS)}
            if rec["output"] is None:
                del rec["output"]
            recs.append(rec)
        for rec in recs:
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = anim_outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_anim.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


# ------------------------------------------------------------------------------------------------ layers

SHAPE_TYPES = {"line": (2, 2), "polyline": (2, 64), "polygon": (3, 64), "rect": (2, 2), "circle": (1, 1),
               "marker": (1, 64), "arrow": (2, 2), "text": (1, 1), "scalebar": (1, 1)}
FONT_CHARS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz .,:-+/()=%'!?<>_*#"
LAYER_GENS = ["draw.annotate", "draw.annotate", "forge.tile.stone", "math.ulam", "math.modmult", "math.logistic",
              "data.field", "data.scatter"]
PER_ANNOTATE = 170
PER_COMPOSE = 150


def coord(r, extent, unit):
    """A coordinate: on the canvas or near it, a half, a float, or far away (up to the schema's 10⁴)."""
    k = r.below(10)
    if unit:
        if k == 0:
            return r.pick([-10000, 10000, -37.5, 5000.25])
        return round(-0.4 + 1.8 * r.unit(), r.pick([0, 1, 3, 6]))
    if k == 0:
        return r.pick([-10000, 10000, -9999.5, 7321])
    if k < 3:
        return r.below(extent + 40) - 20 + 0.5
    if k < 5:
        return round(-20 + (extent + 40) * r.unit(), 3)
    return r.below(extent + 40) - 20


def shape(r, w, h, ramps):
    t = r.pick(sorted(SHAPE_TYPES))
    lo, hi = SHAPE_TYPES[t]
    unit = r.below(5) == 0
    n = lo if lo == hi else lo + r.below(min(hi, lo + 8) - lo + 1)
    s = {"type": t, "points": [[coord(r, w, unit), coord(r, h, unit)] for _ in range(n)]}
    if unit:
        s["units"] = "unit"
    elif r.below(8) == 0:
        s["units"] = "pixel"
    if r.below(3):
        s["r"] = r.pick([0, 1, 2, 3, 5, 8, 13, 0.5, 2.5, 7.25, 30]) if r.below(12) else r.pick([10000, 9999.5, 400])
        if unit and t in ("circle", "scalebar") and r.below(2):
            s["r"] = round(r.unit(), 3)
    if t in ("text", "scalebar") or r.below(10) == 0:
        size = r.below(13) if r.below(10) else 48
        s["text"] = "".join(r.pick(FONT_CHARS) for _ in range(size))
    if r.below(3):
        s["ramp"] = r.pick(ramps)
    if r.below(3):
        s["fill"] = r.below(2) == 1
    return s


def bad_shapes(r, shapes):
    """One defect in a list of shapes."""
    k = r.below(16)
    if k == 0:
        return r.pick(["x", None, {"type": "line"}, 3])
    if k == 1:
        return shapes + [{"type": "line", "points": [[0, 0], [1, 1]]}] * 65
    if not shapes:
        shapes = [{"type": "circle", "points": [[3, 3]], "r": 2}]
    s = dict(shapes[r.below(len(shapes))])
    if k == 2:
        s["type"] = r.pick([[], "square", None, 3, "Line"])
    elif k == 3:
        s["colour"] = 1
    elif k == 4:
        lo, hi = SHAPE_TYPES[s["type"]]
        s["points"] = [[1, 1]] * r.pick([lo - 1, hi + 1, 0])
    elif k == 5:
        s["points"] = [r.pick([[10001, 0], [0, -10000.5], [True, 1], ["1", 2], [1], [1, 2, 3], 5, None])]
        s["points"] += [[0, 0]] * (SHAPE_TYPES[s["type"]][0] - 1)
    elif k == 6:
        s["points"] = r.pick([None, "0,0", {}])
    elif k == 7:
        s["r"] = r.pick([-1, 10000.5, True, "2", None, [1]])
    elif k == 8:
        s["text"] = r.pick(["\u0131", "\u017f", "caf\u00e9", "A" * 49, "TAB\t", 3, None, "~", "[x]"])
    elif k == 9:
        s["ramp"] = r.pick(["nope", "", None, 3, "seq "])
    elif k == 10:
        s["fill"] = r.pick([1, 0, "true", None])
    elif k == 11:
        s["units"] = r.pick(["cm", "Unit", None, 1])
    elif k == 12:
        s = r.pick([[], "circle", None, 7])
    elif k == 13:
        s["ramp"] = r.pick(["sea", "stone", "seq", "paper"])     # valid, but maybe not in this palette
    elif k == 14:
        s["points"] = [[float("nan"), 0]] + [[0, 0]] * (SHAPE_TYPES[s["type"]][0] - 1)
    else:
        s["r"] = float("inf")
    i = r.below(len(shapes))
    return shapes[:i] + [s] + shapes[i + 1:]


def annotate_recipe(r):
    size = [1 + r.below(64), 1 + r.below(64)] if r.below(8) else r.pick([[1, 1], [1, 40], [200, 3]])
    sci = r.below(4) != 0
    ramps = list(SCI_RAMPS) if sci else ["ink", "bone", "sea", "ember", "moss", "sun", "dusk", "grey"]
    shapes = [shape(r, size[0], size[1], ramps) for _ in range(r.below(9))]
    if r.below(5) == 0:
        shapes = bad_shapes(r, shapes)
    rec = {"generator": "draw.annotate", "seed": r.pick(["a", r.below(1000), "fig"]), "size": size,
           "params": {"shapes": shapes}}
    if sci:
        rec["palette"] = "sci"
    if r.below(3) == 0:
        rec["scale"] = 1 + r.below(3)
    return rec


def layer_params(r, gname):
    gen = registry.get(gname)
    params = {}
    for name, p in gen.params.items():
        if p.kind == "str" and "grey" in p.choices and "seq" not in p.choices:
            params[name] = r.pick(["grey", "ink", "all"])          # the ramps of mf32 that the sci palette also has
        elif p.kind != "shapes" and r.below(10) < 6:
            params[name] = value(r, name, p)
            if p.kind == "str" and "seq" in p.choices:
                params[name] = r.pick(SCI_RAMPS + ("",) if "" in p.choices else SCI_RAMPS)
    return params


def compose_recipe(r, shas):
    w, h = 1 + r.below(48), 1 + r.below(48)
    layers = []
    for _ in range(1 + r.below(4)):
        g = r.pick(LAYER_GENS)
        if g == "draw.annotate":
            layer = {"generator": g, "params": {"shapes": [shape(r, w, h, list(SCI_RAMPS)) for _ in range(1 + r.below(5))]}}
        elif g.startswith("data."):
            d = data_recipe(r, g, shas)
            layer = {"generator": g, "params": layer_params(r, g)}
            if r.below(20):
                layer["input"] = d["input"] if isinstance(d.get("input"), dict) else {"path": "field.csv"}
        else:
            layer = {"generator": g, "params": layer_params(r, g)}
        if r.below(3):
            layer["blend"] = r.pick(["over", "over", "under", "mask"])
        if r.below(4) == 0:
            layer["seed"] = r.pick([f"l-{r.below(100)}", r.below(10 ** 6), "ñ"])
        layers.append(layer)
    rec = {"generator": "compose", "seed": r.pick(["fig", r.below(10 ** 9), "ñandú"]), "palette": "sci",
           "size": [w, h], "layers": layers}
    if r.below(4) == 0:
        rec["scale"] = 1 + r.below(2)
    if r.below(5) == 0:                               # one defect, of one kind
        k = r.below(14)
        if k == 0:
            rec["layers"] = r.pick([[], None, "x", [{"generator": "draw.annotate"}] * 17])
        elif k == 1:
            del rec["layers"]
        elif k == 2:
            layers[r.below(len(layers))] = r.pick([[], "draw.annotate", None])
        elif k == 3:
            layers[r.below(len(layers))][r.pick(["palette", "size", "scale", "output", "colour"])] = 1
        elif k == 4:
            layers[r.below(len(layers))]["generator"] = r.pick(["anim.life", "music.piece", "compose", "anim.frames",
                                                                "anim.epicycles"])
        elif k == 5:
            layers[r.below(len(layers))]["blend"] = r.pick(["add", "", [], None, "Over"])
        elif k == 6:
            layers[r.below(len(layers))]["seed"] = r.pick(["x" * 65, 1.5, None, True])
        elif k == 7:
            layers[r.below(len(layers))]["params"] = r.pick([5, "ab", [["x"]], None, {"colour": 1}])
        elif k == 8:
            layers[r.below(len(layers))]["input"] = {"path": "field.csv"}
        elif k == 9:
            rec["input"] = r.pick([{"path": "field.csv"}, [], None])
        elif k == 10:
            rec["params"] = r.pick([{"x": 1}, {}, 5, None])
        elif k == 11:
            layers.append({"generator": r.pick(["forge.icon.gem", "forge.tile.stone"])})
            rec["size"] = r.pick([[513, 4], [4, 600], [512, 2]])
        elif k == 12:
            rec["size"] = r.pick([[2049, 4], [0, 4], [4]])
        else:
            del rec["seed"]
    return rec


def write_layers():
    r = SplitMix(0x5EED_0009)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        files = data_files(SplitMix(0x5EED_0006))                 # the files of write_data(), already on disk
        shas = {name: hashlib.sha256(raw).hexdigest() for name, raw in files.items()}
        lines = []
        for k in range(PER_ANNOTATE + PER_COMPOSE):
            rec = annotate_recipe(r) if k < PER_ANNOTATE else compose_recipe(r, shas)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_layers.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")

# ------------------------------------------------------------------------------------------------ Pratt certificates

PRATT_FILES = ["p-gal.txt", "p-small.txt", "p-mid.txt", "p-wide.txt", "p-deep.txt", "p-big.txt", "p-2e64.txt",
               "p-two.txt", "p-three.txt", "p-561.txt", "p-prod.txt", "p-over.txt", "p-order.txt", "p-fermat.txt",
               "p-miss.txt", "p-extra.txt", "p-dup.txt", "p-low.txt", "p-wit.txt", "p-one.txt", "p-zero.txt",
               "p-bad.txt"]
PRATT_FAKE = ["p-fib.txt", "p-fib-ok.txt", "p-unsorted.txt"]
PRATT_GOOD = PRATT_FILES[:9]
PER_PRATT = 300
PER_PRATT_PARTS = 240


def small_factors(n):
    """{q: e} of n by trial division (n is at most about 10^12 here)."""
    out, d = {}, 2
    while d * d <= n:
        while n % d == 0:
            out[d] = out.get(d, 0) + 1
            n //= d
        d += 1
    if n > 1:
        out[n] = out.get(n, 0) + 1
    return out


def probable_prime(n):
    """Miller-Rabin with the first 13 primes as bases (a certificate checks the result anyway)."""
    if n < 2:
        return False
    for p in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41):
        if n % p == 0:
            return n == p
    d, s = n - 1, 0
    while d % 2 == 0:
        d //= 2
        s += 1
    for a in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37, 41):
        x = pow(a, d, n)
        if x in (1, n - 1):
            continue
        for _ in range(s - 1):
            x = x * x % n
            if x == n - 1:
                break
        else:
            return False
    return True


def certificate(p, known):
    """The lines of a certificate of the prime p, root first, each prime once; known[n] = {q: e} of n - 1 where trial
    division would take too long."""
    lines, done = [], set()

    def go(n):
        if n in done:
            return
        done.add(n)
        if n == 2:
            lines.append("2")
            return
        fac = known.get(n) or small_factors(n - 1)
        g = next(g for g in range(2, n) if pow(g, n - 1, n) == 1 and all(pow(g, (n - 1) // q, n) != 1 for q in fac))
        lines.append(f"{n} {g} " + " ".join(f"{q}^{e}" if e > 1 else str(q) for q, e in sorted(fac.items())))
        for q in sorted(fac):
            go(q)

    go(p)
    return lines


def primorial_prime(r, top):
    """(p, {q: e} of p - 1) with p = c·(the primes up to top) + 1 prime, c even and small."""
    qs = [q for q in range(2, top + 1) if all(q % d for d in range(2, q))]
    prim = 1
    for q in qs:
        prim *= q
    c = 2 + 2 * r.below(50)
    while not probable_prime(c * prim + 1):
        c += 2
    fac = small_factors(c)
    for q in qs:
        fac[q] = fac.get(q, 0) + 1
    return c * prim + 1, fac


def pratt_files(r):
    """name -> bytes of the certificate files: the gallery's (2^127 - 1), certificates of primes found here (a random one
    below 10^6 and one near 10^11, a wide one whose p - 1 has the primes up to 113, a chain 30 deep where each prime
    divides the next one minus 1, one of about 150 digits, one just above 2^64), 2 and 3 alone, and broken ones: a
    Carmichael number, products that miss or overshoot p - 1, a witness of the wrong order, Fermat failing, a factor
    without its line, a line nobody uses, a repeated factor, a factor 1, a witness = p, p = 1, an exponent 0 and a
    line of 2 with a witness. PRATT_FAKE are trees for pratt.tree alone (they are no certificates): a DAG that shares
    each prime between two parents, past MAX_TREE and below it, and factors listed out of order."""
    def text(lines, head="# p g q1^e1 ..."):
        return (head + "\n" + "".join(t + "\n" for t in lines)).encode()

    with open(os.path.join(ROOT, "gallery", "data", "pratt-m127.txt"), "rb") as fh:
        gal = fh.read()
    small = r.pick([n for n in range(100000 + r.below(800000), 1000000) if probable_prime(n)][:50])
    mid = 10 ** 11 + r.below(10 ** 10)
    while not probable_prime(mid):
        mid += 1
    wide, wide_fac = primorial_prime(r, 113)
    big, big_fac = primorial_prime(r, 349)
    known = {wide: wide_fac, big: big_fac}
    deep = 3
    for _ in range(30):
        k = 2
        while not probable_prime(k * deep + 1):
            k += 2
        fac = small_factors(k)
        fac[deep] = fac.get(deep, 0) + 1
        deep = k * deep + 1
        known[deep] = fac
    k = 17
    while not probable_prime(k * (1 << 60) + 1):
        k += 2
    e64 = k * (1 << 60) + 1
    known[e64] = {2: 60, **small_factors(k)}
    fib = [f"{1000 + i} 1 {1000 + i - 1} {1000 + i - 2}" for i in range(2, 19)][::-1] + ["1001 1 2", "1000 1 2"]
    fib_ok = [f"{1000 + i} 1 {1000 + i - 1} {1000 + i - 2}" for i in range(2, 13)][::-1] + ["1001 1 2", "1000 1 2"]
    return {
        "p-gal.txt": gal, "p-small.txt": text(certificate(small, {})), "p-mid.txt": text(certificate(mid, {})),
        "p-wide.txt": text(certificate(wide, known)), "p-deep.txt": text(certificate(deep, known)),
        "p-big.txt": text(certificate(big, known)), "p-2e64.txt": text(certificate(e64, known)),
        "p-two.txt": text(["2"]), "p-three.txt": text(["3 2 2", "2"]),
        "p-561.txt": text(["561 2 2^4 5 7", "7 3 2 3", "5 2 2^2", "3 2 2", "2"]),
        "p-prod.txt": text(["23 5 2 7", "7 3 2 3", "3 2 2", "2"]),
        "p-over.txt": text(["23 5 2^5 11", "11 2 2 5", "5 2 2^2", "2"]),
        "p-order.txt": text(["7 2 2 3", "3 2 2", "2"]), "p-fermat.txt": text(["21 2 2^2 5", "5 2 2^2", "2"]),
        "p-miss.txt": text(["23 5 2 11", "2"]), "p-extra.txt": text(["7 3 2 3", "3 2 2", "2", "5 2 2^2"]),
        "p-dup.txt": text(["7 3 2 3 3", "3 2 2", "2"]), "p-low.txt": text(["7 3 1 2 3", "3 2 2", "2"]),
        "p-wit.txt": text(["7 7 2 3", "3 2 2", "2"]), "p-one.txt": text(["1 1 2", "2"]),
        "p-zero.txt": text(["7 3 2^0 2 3", "3 2 2", "2"]), "p-bad.txt": text(["7 3 2 3", "3 2 2", "2 1"]),
        "p-fib.txt": text(fib), "p-fib-ok.txt": text(fib_ok),
        "p-unsorted.txt": text(["1013 3 23 2^2 11", "23 5 11 2", "11 2 5 2", "5 2 2^2", "2"]),
    }


def pratt_recipe(r, shas, roots):
    rec = recipe(r, "data.pratt")
    p = rec["params"]
    if r.below(12) == 0:
        path = r.pick(TRI_FILES[:2] + ["e-small.ecpoints"])
    elif r.below(3):                                    # mostly the files that hold a certificate
        path = r.pick(PRATT_GOOD)
    else:
        path = r.pick(PRATT_FILES)
    root, count = roots.get(path, ("7", 3))
    k = r.below(12)
    p["prime"] = ("" if k < 7 else root if k < 9 else
                  r.pick([f" {root}\t", "0" + root, str(int(root) + 1), "x", "٣", "1\n2", "9" * 70, "-" + root]))
    k = r.below(10)
    p["primes"] = 0 if k < 7 else count if k < 9 else r.pick([1, 2, 100000])
    if r.below(10):
        rec["size"] = r.pick([[256, 160], [320, 200], [640, 400], [120, 80], [900, 300], [200, 700],
                              [100 + r.below(700), 60 + r.below(500)]])
        rec["scale"] = 1
    inp = {"path": path, "sha256": shas[path]}
    if r.below(16):
        inp["format"] = "pratt"
    elif r.below(2):
        inp["format"] = r.pick(["csv", "triangles", "ecpoints", ""])
    if r.below(15) == 0:
        inp["sha256"] = shas[r.pick(PRATT_FILES)]
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def pratt_part(r, truth, costs):
    """A line of fixtures/pratt_parts.txt: pratt.check of a file with a budget for the modular powers (near what the
    file costs, so the budget runs out at each power in turn), or pratt.tree of a file."""
    from exactfig.forge import pratt

    if r.below(3) == 0:
        name = r.pick(PRATT_GOOD + PRATT_FAKE)
        try:
            out, edges, leaves = pratt.tree(truth[name])
            text = ";".join(f"{n},{d},{x2}" for n, d, x2 in out) + "|" + ";".join(f"{a},{b}" for a, b in edges)
            res = "ok:" + hashlib.sha256(f"{text}|{leaves}".encode()).hexdigest()
        except ValueError as ex:
            res = "err:" + str(ex)
        return f"tree\t{name}\t{res}"
    name = r.pick(PRATT_GOOD + ["p-561.txt", "p-order.txt", "p-fermat.txt", "p-miss.txt", "p-extra.txt"])
    steps = costs[name]
    k = r.below(5)
    if k == 0 or not steps:
        budget = r.pick([0, 1, 5 * 10 ** 9, 10 ** 30])
    elif k == 1:
        budget = steps[-1] + r.below(3) - 1
    else:
        budget = r.pick(steps) + r.below(3) - 1
    keep = pratt.MAX_CHECK_WORK
    pratt.MAX_CHECK_WORK = budget
    try:
        pratt.check(truth[name], {"prime": "", "primes": 0})
        res = "ok"
    except ValueError as ex:
        res = "err:" + str(ex)
    finally:
        pratt.MAX_CHECK_WORK = keep
    return f"check\t{budget}\t{name}\t{res}"


def pratt_costs(nodes):
    """The budget spent after each modular power of pratt.check, in its order (lines in file order, Fermat then the
    factors by increasing value), up to the first refusal."""
    out, total = [], 0
    for n, g, fac in nodes:
        if n <= 2 or not 1 <= g < n:
            continue
        w = (n.bit_length() + 63) // 64
        for e in [n - 1] + [(n - 1) // q for q in sorted({q for q, _ in fac if q >= 2})]:
            total += e.bit_length() * w * w
            out.append(total)
    return out


def write_pratts():
    r = SplitMix(0x5EED_0012)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas, truth, roots = {}, {}, {}
        for name, raw in pratt_files(r).items():
            path = os.path.join(DATA_BASE, name)
            with open(path, "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            if name != "p-bad.txt":
                truth[name] = dataio.read_pratt(path).nodes
                roots[name] = (str(truth[name][0][0]), len(truth[name]))
        for name in TRI_FILES[:2] + ["e-small.ecpoints"]:
            with open(os.path.join(DATA_BASE, name), "rb") as fh:
                shas[name] = hashlib.sha256(fh.read()).hexdigest()
        lines = []
        for _ in range(PER_PRATT):
            rec = pratt_recipe(r, shas, roots)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
        costs = {name: pratt_costs(nodes) for name, nodes in truth.items()}
        parts = [pratt_part(r, truth, costs) for _ in range(PER_PRATT_PARTS)]
    finally:
        os.chdir(here)
    for fname, rows in (("render_pratt.txt", lines), ("pratt_parts.txt", parts)):
        path = os.path.join(ROOT, "rust", "tests", "fixtures", fname)
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write("\n".join(rows) + "\n")
        bad = sum(1 for x in rows if "\terr:" in x)
        print(f"{path}: {len(rows)} lines, {bad} refused")

# ------------------------------------------------------------------------------------------------ catalogues of patterns

PER_CATALOG = 400
PER_CATALOG_PARTS = 240
GLIDER = ".O. ..O OOO"
PULSAR = ("..OOO...OOO.. ............. O....O.O....O O....O.O....O O....O.O....O ..OOO...OOO.. ............. "
          "..OOO...OOO.. O....O.O....O O....O.O....O O....O.O....O ............. ..OOO...OOO..")
CONWAY_STILL = ["OO OO", ".OO. O..O .OO.", ".OO. O..O .O.O ..O.", "OO. O.O .O.", "OO. O.O .OO", ".O. O.O .O.",
                ".OO. O..O O..O .OO.", "OO.. O.O. .O.O ..O.", ".O.. O.O. .O.O ..O.", "OO.O O.OO", "OO.. O..O ..OO"]
STILL6 = [".OO. O..O .OO.", "OO. O.O .OO", "OO.O O.OO", "OO.. O..O ..OO", ".O.. O.O. .O.O ..O."]
# rules: the files' own, others, ones that grow without end (B1, B2), and refused ones (B0, bad text)
CATALOG_RULES = ["B3/S23", "B368/S245", "B36/S23", "B3/S0", "B2/S", "B1/S1", "B12345678/S012345678", "B03/S23",
                 "B0/S8", "B/S", "B3/S23\n", "life", "B33/S23", "B9/S23", "b3/s23", "B3/S23/", "B3/S238"]
GROWING = ("B2/S", "B1/S1", "B12345678/S012345678")
SHIFTS = ["1,1", "-2,0", "0,0", " -2 , 0 ", "+1,+1", "-1,1", "1_0,1", "٣,1", "\U00010d41,1", "1,1,1", "", "x",
          "1,\t1", "99999999999999999999,1", "-0,+0", "0,-2", "2,0", "007,7"]


def catalog_files(r):
    """name -> (bytes of a `catalog` file, what it holds: rule, check, period, shift, count, population): Conway's
    still lifes (of 4 to 7 cells, and the five of 6), pseudo still lifes, oscillators of period 2, 3 (the pulsar) and
    15 (the pentadecathlon), the gallery's ships and a glider (with a reflected one that moves the other way), the
    gallery's 49 still lifes under Move, two cells kept by S0, seeds for the rules that grow, a dense soup of 40 x 40,
    120 random small patterns, and rows of 9 and of 13 blocks (MAX_ISLANDS)."""
    def text(pats, head="# catalogue"):
        out = [head]
        for p in pats:
            rows = p.split()
            out.append((f"{len(rows[0])}x{len(rows)}: " if r.below(2) else "") + p)
        return ("\n".join(out) + "\n").encode()

    def soup(w, h, dens):
        rows = ["".join("O" if r.unit() < dens else "." for _ in range(w)) for _ in range(h)]
        if "O" not in "".join(rows):
            rows[0] = "O" + rows[0][1:]
        return " ".join(rows)

    with open(os.path.join(ROOT, "gallery", "data", "conway-ships.txt"), "rb") as fh:
        ships = fh.read()
    with open(os.path.join(ROOT, "gallery", "data", "A175001-n14.txt"), "rb") as fh:
        move = fh.read()
    blocks = lambda k: " ".join(["OO." * (k - 1) + "OO"] * 2)  # noqa: E731
    return {
        "k-still.txt": (text(CONWAY_STILL), ("B3/S23", "still", 1, "1,1", 11, 0)),
        "k-still6.txt": (text(STILL6), ("B3/S23", "still", 1, "1,1", 5, 6)),
        "k-pseudo.txt": (text(["OO.OO OO.OO", "OO..OO OO..OO", "OO..OO. OO..O.O .....O."]),
                         ("B3/S23", "still", 1, "1,1", 3, 0)),
        "k-osc2.txt": (text(["OOO", ".OOO OOO.", "OO.. OO.. ..OO ..OO"]), ("B3/S23", "oscillator", 2, "1,1", 3, 0)),
        "k-pulsar.txt": (text([PULSAR]), ("B3/S23", "oscillator", 3, "1,1", 1, 48)),
        "k-penta.txt": (text(["..O....O.. OO.OOOO.OO ..O....O.."]), ("B3/S23", "oscillator", 15, "1,1", 1, 12)),
        "k-ships.txt": (ships, ("B3/S23", "ship", 4, "-2,0", 3, 0)),
        "k-glider.txt": (text([GLIDER]), ("B3/S23", "ship", 4, "1,1", 1, 5)),
        "k-gliders.txt": (text([GLIDER, ".O. O.. OOO"]), ("B3/S23", "ship", 4, "1,1", 2, 5)),
        "k-move.txt": (move, ("B368/S245", "still", 1, "1,1", 49, 14)),
        "k-s0.txt": (text(["O", "O.O", "O..O"]), ("B3/S0", "still", 1, "1,1", 3, 0)),
        "k-grow.txt": (text(["O", "OO", "O.O .O."]), ("B1/S1", "none", 1, "1,1", 3, 0)),
        "k-big.txt": (text([soup(40, 40, 0.45)]), ("B3/S23", "none", 1, "1,1", 1, 0)),
        "k-many.txt": (text([soup(1 + r.below(6), 1 + r.below(6), 0.5) for _ in range(120)]),
                       ("B3/S23", "none", 1, "1,1", 120, 0)),
        "k-blocks9.txt": (text([blocks(9)]), ("B3/S23", "still", 1, "1,1", 1, 36)),
        "k-blocks13.txt": (text([blocks(13)]), ("B3/S23", "still", 1, "1,1", 1, 52)),
    }


def catalog_recipe(r, shas, truth):
    rec = recipe(r, "data.catalog")
    p = rec["params"]
    path = r.pick(list(truth)) if r.below(12) else r.pick(["b-mixed.boards", TRI_FILES[0]])
    rule, check, period, shift, count, pop = truth.get(path, ("B3/S23", "still", 1, "1,1", 1, 0))
    if r.below(10):
        p["rule"] = rule if r.below(8) else r.pick(CATALOG_RULES)
    if r.below(10):
        p["check"] = check if r.below(8) else r.pick(["still", "oscillator", "ship", "none"])
    if r.below(10):
        p["period"] = period if r.below(6) else r.pick([1, 2, 3, 4, 15, 1 + r.below(20), 1000])
    if p.get("rule") in GROWING and type(p.get("period", 2)) is int and p.get("period", 2) > 30:
        p["period"] = 1 + r.below(30)
    if r.below(10):
        p["shift"] = shift if r.below(4) else r.pick(SHIFTS)
    k = r.below(12)
    p["count"] = 0 if k < 7 else count if k < 11 else r.pick([count + 1, max(0, count - 1), 100000])
    k = r.below(12)
    p["population"] = 0 if k < 7 else pop if k < 11 else r.pick([pop + 1, 1, 4, 5])
    if r.below(4):
        p["columns"] = 0 if r.below(2) else r.pick([1, 2, 3, 7, 11, 1000])
    if r.below(2):
        p["padding"] = r.below(9)
    if r.below(10):
        p["strict"] = r.below(4) == 0
    if r.below(10):
        rec["size"] = r.pick([[256, 256], [384, 128], [448, 448], [512, 512], [640, 200], [64, 64], [30, 20],
                              [600, 90], [128, 512], [100 + r.below(500), 60 + r.below(500)]])
        rec["scale"] = 1
    inp = {"path": path, "sha256": shas[path]}
    if r.below(24):
        inp["format"] = "catalog"
    elif r.below(2):
        inp["format"] = r.pick(["boards", "csv", "triangles", ""])
    if r.below(15) == 0:
        inp["sha256"] = shas[r.pick(list(truth))]
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def catalog_costs(pats, st):
    """The budget spent after each generation catalog.check simulates (cumulative), up to its first refusal."""
    from exactfig.forge import catalog
    costs, total = [], [0]
    spend = catalog._spend

    def record(cells, left):
        if left is not None:
            total[0] += len(cells) + 1
            costs.append(total[0])
        spend(cells, left)

    catalog._spend = record
    try:
        catalog.check(pats, st)
    except ValueError:
        pass
    finally:
        catalog._spend = spend
    return costs


def catalog_part(r, truth, pats):
    """A line of fixtures/catalog_parts.txt: catalog.check of a file with a statement (mostly the file's own, now and
    then another rule, check, period or shift) and a budget near what the check costs, so that it runs out at each
    generation in turn."""
    from exactfig.forge import catalog
    name = r.pick([n for n in truth if n not in ("k-big.txt", "k-many.txt")])
    rule, check, period, shift, count, pop = truth[name]
    if name == "k-grow.txt":
        check, period = "oscillator", 1 + r.below(30)
    st = {"rule": rule, "check": check, "period": period, "shift": shift, "strict": r.below(2) == 1,
          "population": 0, "count": 0, "distinct": r.below(4) != 0}
    k = r.below(6)
    if k == 0:
        st["rule"] = r.pick(["B36/S23", "B3/S0", "B368/S245", "B03/S23", "B2/S"])
    elif k == 1:
        st["check"] = r.pick(["still", "oscillator", "ship"])
    elif k == 2:
        st["period"] = r.pick([1, 2, 3, 4, 5, 15, 30])
    elif k == 3:
        st["shift"] = r.pick([s for s in SHIFTS if "\t" not in s and "\n" not in s])
    steps = catalog_costs(pats[name], st)
    k = r.below(5)
    if k == 0 or not steps:
        budget = r.pick([0, 1, 2, catalog.MAX_SIM_WORK, 10 ** 15])
    elif k == 1:
        budget = steps[-1] + r.below(3) - 1
    else:
        budget = r.pick(steps) + r.below(3) - 1
    keep = catalog.MAX_SIM_WORK
    catalog.MAX_SIM_WORK = budget
    try:
        catalog.check(pats[name], st)
        res = "ok"
    except ValueError as ex:
        res = "err:" + str(ex)
    finally:
        catalog.MAX_SIM_WORK = keep
    fields = [str(budget), name, st["rule"], st["check"], str(st["period"]), st["shift"], str(int(st["strict"])),
              str(st["population"]), str(st["count"]), str(int(st["distinct"])), res]
    assert not any("\t" in f or "\n" in f for f in fields), fields
    return "check\t" + "\t".join(fields)


def write_catalogs():
    from exactfig.forge import catalog
    r = SplitMix(0x5EED_0013)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas, truth, pats = {}, {}, {}
        for name, (raw, what) in catalog_files(r).items():
            path = os.path.join(DATA_BASE, name)
            with open(path, "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            truth[name] = what
            pats[name] = dataio.read_catalog(path).patterns
        for name in ["b-mixed.boards", TRI_FILES[0]]:
            with open(os.path.join(DATA_BASE, name), "rb") as fh:
                shas[name] = hashlib.sha256(fh.read()).hexdigest()
        lines = []
        for _ in range(PER_CATALOG):
            rec = catalog_recipe(r, shas, truth)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
        parts = [f"const\t{catalog.MAX_SIM_WORK}\t{catalog.MAX_ISLANDS}"]
        parts += [catalog_part(r, truth, pats) for _ in range(PER_CATALOG_PARTS)]
    finally:
        os.chdir(here)
    for fname, rows in (("render_catalog.txt", lines), ("catalog_parts.txt", parts)):
        path = os.path.join(ROOT, "rust", "tests", "fixtures", fname)
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write("\n".join(rows) + "\n")
        bad = sum(1 for x in rows if "\terr:" in x)
        print(f"{path}: {len(rows)} lines, {bad} refused")


# ------------------------------------------------------------------------------------------------ pictures

IMAGE_FILES = ["i-grad.png", "i-alpha.png", "i-noise.ppm", "i-ascii.ppm", "i-one.png", "i-wide.png", "i-pal.png",
               "i-big.png"]
PER_IMAGE = 300


def image_files(r):
    """name -> bytes of the pictures data.image reads: a colour gradient, one with every alpha (transparent areas and
    half-covered pixels), noise in a binary and an ASCII PPM (maxval 100), one pixel, a wide strip, an indexed PNG with
    a transparent colour, and a larger one with hard edges for the outline."""
    from exactfig.pixel import png

    def rgba_png(w, h, f):
        return png.encode_rgba(w, h, bytes(v for y in range(h) for x in range(w) for v in f(x, y)))

    out = {}
    out["i-grad.png"] = rgba_png(37, 23, lambda x, y: (x * 7 % 256, y * 11 % 256, (x * y) % 256, 255))
    out["i-alpha.png"] = rgba_png(29, 31, lambda x, y: (200 - x * 3, 40 + y * 5, 128, (x * 37 + y * 23) % 256 if
                                                         (x + y) % 5 else 0))
    noise = [r.below(256) for _ in range(17 * 13 * 3)]
    out["i-noise.ppm"] = b"P6\n# noise\n17 13\n255\n" + bytes(noise)
    vals = [r.below(101) for _ in range(9 * 7 * 3)]
    out["i-ascii.ppm"] = ("P3 9 7 100\n" + " ".join(map(str, vals)) + "\n").encode()
    out["i-one.png"] = rgba_png(1, 1, lambda x, y: (12, 200, 99, 255))
    out["i-wide.png"] = rgba_png(64, 3, lambda x, y: (x * 4, 255 - x * 4, y * 120, 255))
    idx = [(x // 3 + y // 2) % 5 for y in range(11) for x in range(15)]
    out["i-pal.png"] = png.encode_indexed(15, 11, idx, [(250, 0, 0), (0, 250, 0), (0, 0, 250), (250, 250, 0),
                                                         (20, 20, 20)], 4)
    out["i-big.png"] = rgba_png(160, 120, lambda x, y: ((255, 255, 255, 255) if (x // 20 + y // 15) % 2 else
                                                        (x, y * 2, 255 - x, 255)))
    return out


def image_palette(r):
    n = 2 + r.below(18)
    cols = [f"#{r.below(256):02x}{r.below(256):02x}{r.below(256):02x}" for _ in range(n)]
    ramps = {"all": list(range(n)), "ink": [r.below(n)]}
    if r.below(2):
        ramps["seq"] = sorted({r.below(n) for _ in range(1 + r.below(4))})
    return {"name": "rand", "colors": cols, "ramps": ramps}


def image_recipe(r, shas):
    rec = recipe(r, "data.image")
    p = rec["params"]
    if r.below(3) == 0:
        p["edges"] = True
        p["edge_threshold"] = r.pick([0.01, 0.05, 0.1, 0.25, 0.4, 1.0])
    if r.below(2) and "ramp" in p and r.below(4):
        p["ramp"] = "all"
    if r.below(4) == 0:
        p["spread"] = r.pick([0.0, 16.0, 96.0, 255.0, 47.5])
    k = r.below(10)
    if k < 4 and "palette" not in rec or k == 0:
        rec["palette"] = image_palette(r)
    elif k == 1:
        rec["palette"] = r.pick(["mono4", "sci"])
    if r.below(5) == 0:
        rec["size"] = [1 + r.below(90), 1 + r.below(90)]
    name = r.pick(IMAGE_FILES)
    inp = {"path": name, "sha256": shas[name]}
    j = r.below(25)
    if j == 0:
        inp = {"path": "field.csv", "sha256": shas["field.csv"]}
    elif j == 1:
        inp["format"] = r.pick(["png", "ppm", "pgm", "csv"])
    elif j == 2:
        del inp["sha256"]
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_images():
    r = SplitMix(0x5EED_0021)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas = {}
        for name, raw in image_files(r).items():
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
        with open(os.path.join(DATA_BASE, "field.csv"), "rb") as fh:
            shas["field.csv"] = hashlib.sha256(fh.read()).hexdigest()
        lines = []
        for _ in range(PER_IMAGE):
            rec = image_recipe(r, shas)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_image.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


INSTANCE_FILES = ["n-scene.json", "n-truth.json", "n-overlap.json", "n-empty.json", "n-big.json", "n-null.json",
                  "n-zero.json", "n-half.json"]
PER_INSTANCES = 300


def blobs(r, w, h, k, taken=None):
    """k disjoint random blobs on a w×h grid, as sorted sets of (x, y); pixels in `taken` are left to their owner."""
    owner = {}
    for lab in range(k):
        x, y = r.below(w), r.below(h)
        for _ in range(3 + r.below(30)):
            if taken is None or (x, y) not in taken:
                owner.setdefault((x, y), lab)
            x = min(w - 1, max(0, x + r.below(3) - 1))
            y = min(h - 1, max(0, y + r.below(3) - 1))
    out = [set() for _ in range(k)]
    for c, lab in owner.items():
        out[lab].add(c)
    return [sorted(m) for m in out if m]


def coco(cells, w, h, how):
    """A mask in one of the three encodings."""
    if how == 0:
        return {"cells": [[x, y] for x, y in cells]}
    s = set(cells)
    counts, run, cur = [], 0, 0
    for x in range(w):
        for y in range(h):
            v = int((x, y) in s)
            if v != cur:
                counts.append(run)
                run, cur = 0, v
            run += 1
    counts.append(run)
    return {"size": [h, w], "counts": counts if how == 1 else dataio.rle_string_from_counts(counts)}


def near(r, m, w, h):
    """A prediction of m: most of its cells, and a few around."""
    out = {c for c in m if r.below(6)}
    for _ in range(r.below(4)):
        x, y = r.pick(m)
        out.add((min(w - 1, x + 1), y))
    return sorted(out) or m[:1]


def instance_files(r):
    """name -> JSON text of the scenes data.instances reads."""
    def scene(w, h, kt, extra, meta=None, pred=True):
        truth = blobs(r, w, h, kt)
        obj = {"width": w, "height": h, "truth": [coco(m, w, h, r.below(3)) for m in truth]}
        if pred:
            ps = [near(r, m, w, h) for m in truth if r.below(5)]
            taken = {c for m in ps for c in m}
            ps += blobs(r, w, h, extra, taken)
            seen, disjoint = set(), []
            for m in ps:
                m = [c for c in m if c not in seen]
                seen.update(m)
                if m:
                    disjoint.append(m)
            obj["prediction"] = [coco(m, w, h, r.below(3)) for m in disjoint]
        if meta is not None:
            obj["meta"] = meta
        return obj

    out = {}
    out["n-scene.json"] = scene(24, 18, 5, 2, {"panel": "left", "date": "2019-05-03", "n": 7, "x": 0.1,
                                               "big": 1e300, "neg": -0.0, "uni": "café‮", "tie": 1059438285926254.25})
    out["n-truth.json"] = scene(10, 10, 4, 0, {"panel": "single"}, pred=False)
    ov = scene(12, 9, 3, 1)
    ov["truth"].append({"cells": [[x, y] for x in range(3) for y in range(3)]})
    out["n-overlap.json"] = ov
    em = scene(8, 8, 2, 1)
    em["prediction"].insert(1, {"size": [8, 8], "counts": [64]})
    out["n-empty.json"] = em
    out["n-big.json"] = scene(300, 200, 40, 6, {"panel": "big"})
    out["n-null.json"] = {"width": 5, "height": 4, "truth": [{"cells": [[0, 0], [1, 0]]}], "prediction": None,
                          "meta": {}}
    out["n-zero.json"] = {"width": 3, "height": 3, "truth": [], "prediction": [], "meta": {"n": 0}}
    out["n-half.json"] = {"width": 4, "height": 2, "truth": [{"cells": [[0, 0], [1, 0]]}, {"cells": [[3, 1]]}],
                          "prediction": [{"cells": [[0, 0], [1, 0], [0, 1], [1, 1]]}, {"cells": [[3, 1], [2, 1]]}]}
    return {k: json.dumps(v, ensure_ascii=False).encode() for k, v in out.items()}


def instance_stats(name):
    """(TP, FP, FN, PQ) of a scene, or None where it cannot be compared."""
    from exactfig.forge import instances as I
    try:
        d = dataio.load(os.path.join(DATA_BASE, name), "instances", "instances")
        if d.prediction is None:
            return None
        s = I.panoptic_quality(I.match(d.truth, d.prediction), len(d.truth), len(d.prediction))
        return s["tp"], s["fp"], s["fn"], s["pq"]
    except Exception:
        return None


def pq_text(r, pq):
    """A statement of PQ: true (as a fraction or rounded to some digits), a little off, or not a number."""
    k = r.below(12)
    if pq is None or k == 0:
        return r.pick(["0.5", "1/2", "٠.٥", "1_0/30", "3/0", ".", "5.", " 0.4 ", "-1/2", "+0.5", "1e-1",
                       "0.٣", "1/2 ", "１/2", "0" * 39 + "1", "abc"])
    if k < 4:
        return f"{pq.numerator}/{pq.denominator}" if k < 3 else f"{pq.numerator * 3}/{pq.denominator * 3}"
    digits = 1 + r.below(9)
    q = Fraction(round(pq * 10 ** digits), 10 ** digits)
    if k == 10:
        q += Fraction(r.pick([1, -1]), 10 ** digits)
    if k == 11:
        q += Fraction(1, 10 ** (digits + 1))
    q = max(q, Fraction(0))
    whole, frac = divmod(q.numerator * 10 ** digits // q.denominator, 10 ** digits)
    return f"{whole}.{frac:0{digits}d}" if r.below(6) else f".{frac:0{digits}d}" if whole == 0 else f"{whole}."


INSTANCE_META = {"n-scene.json": "date=2019-05-03;panel=left", "n-truth.json": "panel=single",
                 "n-big.json": "panel=big", "n-zero.json": "n=0"}


def instances_recipe(r, shas, stats):
    """Mostly recipes that draw (true statements), else one false or malformed statement, or a scene that breaks a
    rule (an empty mask, an overlap, no prediction)."""
    rec = recipe(r, "data.instances")
    p = rec["params"]
    name = r.pick(INSTANCE_FILES + ["n-scene.json", "n-big.json", "n-half.json", "n-scene.json", "n-truth.json"])
    if r.below(4):
        p["mode"] = r.pick(["compare", "compare", "instances"])
    if isinstance(p.get("partition"), bool):
        p["partition"] = r.below(10) != 0
    s = stats.get(name)
    for i, key in enumerate(("tp", "fp", "fn")):
        if s is not None and r.below(3) == 0:
            p[key] = max(-1, s[i] + (r.pick([1, -1]) if r.below(8) == 0 else 0))
        elif isinstance(p.get(key), int):
            del p[key]
    if r.below(3) == 0:
        p["pq"] = pq_text(r, s[3] if s else None)
    elif isinstance(p.get("pq"), str):
        del p["pq"]
    j = r.below(10)
    if j < 2 and name in INSTANCE_META:
        p["expect"] = INSTANCE_META[name]
    elif j == 2:
        p["expect"] = r.pick(["panel=left", "n=7", "x=0.1", "big=1e+300", "neg=-0.0", "tie=1059438285926254.2",
                              "tie=1059438285926254.3", "uni=caf\u00e9\u202e", "panel=right", "side=left", "nonsense",
                              "a;\u2028", ";;", " panel = left ; ", "panel=left;=x", "d\x7f=1", "panel=left;date=2020"])
    elif isinstance(p.get("expect"), str):
        del p["expect"]
    if r.below(10) == 0:
        rec["palette"] = r.pick(["mono4", image_palette(r)])
    if r.below(4) == 0:
        p["background"] = r.pick(["", "ink", "paper", "seq", "cat"])
    if r.below(4) == 0:
        p["ramp"] = r.pick(["cyc", "cat", "seq", "all"])
    if r.below(5) == 0:
        rec["size"] = r.pick([[480, 360], [7, 5], [300, 200], [1, 1], [64, 48]])
    inp = {"path": name, "sha256": shas[name], "format": "instances"}
    k = r.below(30)
    if k == 0:
        del inp["format"]
    elif k == 1:
        inp["format"] = r.pick(["json", "png"])
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_instances():
    r = SplitMix(0x5EED_0022)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas = {}
        for name, raw in instance_files(r).items():
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
        stats = {name: instance_stats(name) for name in INSTANCE_FILES}
        lines = []
        for _ in range(PER_INSTANCES):
            rec = instances_recipe(r, shas, stats)
            # ASCII: one recipe holds DEL, which a fixture file should not carry raw
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_instances.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


CIRCUIT_FILES = ["g-mod3.circuit", "g-maj3.circuit", "g-par8.circuit", "g-dead.circuit", "g-input.circuit",
                 "g-rand6.circuit", "g-rand10.circuit", "g-par20.circuit", "g-over.circuit", "g-one.circuit"]
PER_CIRCUITS = 300


def circuit_files(r):
    """name -> text of the circuits data.circuit reads: the gallery's MOD_3, textbook ones, a dead gate, no gate at all,
    random ones (6 and 10 inputs, unused gates and repeated operations), parity on 20 inputs, and one whose truth tables
    are past MAX_CIRCUIT_BITS."""
    def chain(n):
        return "\n".join([f"inputs {n}", "g2 = xor x1 x2"] + [f"g{i} = xor g{i - 1} x{i}" for i in range(3, n + 1)]
                         + [f"output g{n}"]) + "\n"

    def rand(n, k):
        names = [f"x{i}" for i in range(1, n + 1)]
        lines = [f"inputs {n}"]
        ops = ["and", "or", "xor", "nand", "nor", "xnor", "andnot", "notand", "ornot", "notor", "t0000", "t1111"]
        for g in range(k):
            a, b = r.pick(names[-6:]), r.pick(names)
            lines.append(f"r{g} = {r.pick(ops)} {a} {b}")
            names.append(f"r{g}")
        return "\n".join(lines + [f"output {names[-1]}"]) + "\n"

    with open(os.path.join(ROOT, "gallery", "data", "mod3-1-n5.circuit"), encoding="utf-8") as fh:
        mod3 = fh.read()
    return {"g-mod3.circuit": mod3,
            "g-maj3.circuit": "inputs 3\na = and x1 x2\nx = xor x1 x2\nb = and x3 x\nm = or a b\noutput m\n",
            "g-par8.circuit": chain(8),
            "g-dead.circuit": "inputs 2\nd = and x1 x2\ng = xor x1 x2\noutput g\n",
            "g-input.circuit": "inputs 3\noutput x2\n",
            "g-rand6.circuit": rand(6, 30),
            "g-rand10.circuit": rand(10, 120),
            "g-par20.circuit": chain(20),
            "g-over.circuit": "inputs 20\n" + "".join(f"g{k} = xor x1 x2\n" for k in range(2100)) + "output g0\n",
            "g-one.circuit": "inputs 1\nn = nand x1 x1\noutput n\n"}


def circuit_truth(name):
    """(inputs, gates, hex truth table of the output) of a circuit, or None."""
    from exactfig.forge import circuit as CI
    try:
        c = dataio.load(os.path.join(DATA_BASE, name), "circuit", "circuit")
        if (c.inputs + len(c.gates)) << c.inputs > CI.MAX_CIRCUIT_BITS:
            return c.inputs, len(c.gates), None
        return c.inputs, len(c.gates), format(CI.evaluate(c)[c.output], "x")
    except Exception:
        return None


CIRCUIT_SPECS = {"g-mod3.circuit": "mod 3 1", "g-maj3.circuit": "threshold 2", "g-par8.circuit": "parity",
                 "g-dead.circuit": "parity", "g-par20.circuit": "parity", "g-one.circuit": "threshold 0"}
CIRCUIT_ODD_SPECS = ["", "  ", "mod 3 3", "mod 1 0", "mod 3", "mod 3 \u0661", "mod\u00a03 1", "mod 0003 01",
                     "threshold 1234567", "threshold 123456", "threshold", "parity 1", "majority", "f\u00e9 1",
                     "table", "table 0x", "table zz", "table \uff21\uff22", "table 0X1F", "table 0x" + "0" * 300 + "1",
                     "table " + "f" * 390, "table 1 2", "TABLE 1", "table \u00e9" * 30, "mod 3 1 " + "\u00e9" * 80,
                     "table 0x1ff", "table 100000000", "threshold 9", "mod 2 1", "table -1", "table +1", "table 1_0"]


def circuit_recipe(r, shas, facts):
    """Mostly recipes that draw (the true function, inputs and gates or 0), else a wrong or malformed function, a wrong
    count, a dead gate under strict, or a circuit too large to check."""
    rec = recipe(r, "data.circuit")
    p = rec["params"]
    name = r.pick(CIRCUIT_FILES + ["g-mod3.circuit", "g-rand6.circuit", "g-rand10.circuit", "g-maj3.circuit"])
    f = facts.get(name)
    k = r.below(12)
    if k < 9 and f is not None and f[2] is not None:
        p["function"] = CIRCUIT_SPECS[name] if name in CIRCUIT_SPECS and r.below(2) else \
            r.pick(["table ", "table 0x", "table 0X", "table 000"]) + (f[2] if r.below(4) else f[2].upper())
    elif k < 10:
        p["function"] = r.pick(CIRCUIT_ODD_SPECS)
    elif k < 11:
        p["function"] = r.pick(["parity", "mod 3 0", "mod 3 2", "threshold 3", "table 1", "table 0"])
    for i, key in enumerate(("inputs", "gates")):
        if f is not None and r.below(3) == 0:
            p[key] = max(0, f[i] + (r.pick([1, -1]) if r.below(10) == 0 else 0))
        elif r.below(30) and key in p:
            del p[key]
    if "strict" in p and name == "g-dead.circuit" and r.below(2):
        p["strict"] = False
    if name in ("g-rand6.circuit", "g-rand10.circuit") and r.below(8):
        p["strict"] = False
    if r.below(10) == 0:
        rec["palette"] = r.pick(["mono4", image_palette(r)])
    elif r.below(3):
        rec["palette"] = "sci"
    if r.below(4) == 0:
        p["background"] = r.pick(["", "ink", "paper", "seq", "cat"])
    for key in ("ramp", "input_ramp", "edge_ramp", "mark_ramp"):
        if r.below(6) == 0:
            p[key] = r.pick(["cyc", "cat", "seq", "grey", "paper", "all"])
    if r.below(4) == 0:
        rec["size"] = r.pick([[480, 320], [7, 5], [300, 200], [1, 1], [64, 48], [2048, 40], [33, 700], [900, 300]])
    elif name == "g-par20.circuit":
        rec["size"] = r.pick([[64, 48], [300, 60], [128, 128]])
    inp = {"path": name, "sha256": shas[name], "format": "circuit"}
    k = r.below(30)
    if k == 0:
        del inp["format"]
    elif k == 1:
        inp["format"] = r.pick(["json", "pratt"])
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_circuits():
    r = SplitMix(0x5EED_0023)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas = {}
        for name, text in circuit_files(r).items():
            raw = text.encode()
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
        facts = {name: circuit_truth(name) for name in CIRCUIT_FILES}
        lines = []
        for _ in range(PER_CIRCUITS):
            rec = circuit_recipe(r, shas, facts)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_circuit.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


REFUTATION_FILES = ["f-schur3.lrat", "f-w23.lrat", "f-w24.lrat", "f-flip.lrat", "f-short.lrat", "f-long.lrat",
                    "f-del.lrat", "f-rat.lrat"]
PER_REFUTATIONS = 300


def refutation_files():
    """name -> text of the proofs data.refutation reads: S(3) = 13 from the gallery, W(2;3) = 9 and W(2;4) = 35 from
    CaDiCaL, a flipped literal, one without its empty clause, one whose first added clause repeats a literal 20,000
    times (a short proof stretched over many columns), one that deletes every clause it can, and a RAT step."""
    def read(*parts):
        with open(os.path.join(ROOT, *parts), encoding="utf-8") as fh:
            return fh.read()
    w23 = read("tests", "data", "w2-3-n9.lrat")
    lines = [l.split() for l in w23.splitlines() if l.strip()]
    first = lines[0]                                    # '42 -16 -17 -18 0 32 7 21 … 0'
    z = first.index("0")
    flip = [" ".join([first[0], str(-int(first[1]))] + first[2:])] + [" ".join(t) for t in lines[1:]]
    rat = [" ".join(first[:z + 1] + ["-" + first[z + 1]] + first[z + 2:])] + [" ".join(t) for t in lines[1:]]

    def shift(t):                                      # make room for one more clause with id 42
        if t[1] == "d":
            return [str(int(t[0]) + 1), "d"] + [str(int(v) + (int(v) >= 42)) for v in t[2:-1]] + ["0"]
        nums = [int(v) for v in t]
        zz = nums.index(0)
        return ([str(nums[0] + 1)] + [str(v) for v in nums[1:zz + 1]]
                + [str(v + (v >= 42)) for v in nums[zz + 1:-1]] + ["0"])
    long = ["42 " + " ".join(["1"] * 20000) + " 2 0 1 0"] + [" ".join(shift(t)) for t in lines]
    dels = []
    for t in lines:
        dels.append(" ".join(t))
        if t[1] != "d":
            dels.append(f"{t[0]} d 1 2 3 0")
    return {"f-schur3.lrat": read("gallery", "data", "schur-3-n14.lrat"), "f-w23.lrat": w23,
            "f-w24.lrat": read("tests", "data", "w2-4-n35.lrat"), "f-flip.lrat": "\n".join(flip) + "\n",
            "f-short.lrat": "\n".join(" ".join(t) for t in lines[:-1]) + "\n", "f-long.lrat": "\n".join(long) + "\n",
            "f-del.lrat": "\n".join(dels) + "\n", "f-rat.lrat": "\n".join(rat) + "\n"}


REFUTATION_CLAIMS = {"f-schur3.lrat": ("schur", "3", 3, 14, False), "f-w23.lrat": ("ap", "3", 2, 9, False),
                     "f-w24.lrat": ("ap", "4", 2, 35, False), "f-flip.lrat": ("ap", "3", 2, 9, False),
                     "f-short.lrat": ("ap", "3", 2, 9, False), "f-long.lrat": ("ap", "3", 2, 9, False),
                     "f-del.lrat": ("ap", "3", 2, 9, False), "f-rat.lrat": ("ap", "3", 2, 9, False)}
REFUTATION_ODD = [("ap", "3,3", 2, 9, False), ("ap", "3", 3, 9, False), ("ap", "3", 2, 8, False),
                  ("ap", "2,3", 2, 9, False), ("ap", "1", 64, 5000, False), ("ap", "2", 64, 400, False),
                  ("schur", "3", 3, 13, False), ("schur", "3", 3, 14, True), ("schur", "", 64, 5000, False),
                  ("ap", "3,x", 2, 9, False), ("ap", "1001", 2, 9, False), ("ap", "", 0, 9, False),
                  ("ap", "3,3,3", 2, 9, False), ("ap", "3", 0, 9, False), ("ap", "3", 2, 0, False),
                  ("ap", "\u0663", 2, 9, False), ("ap", "3", 70, 9, False), ("ap", "1", 1, 3000, False)]


def refutation_recipe(r, shas):
    """Mostly the claim each proof proves (so it draws), else a nearby or malformed claim, a formula past MAX_FORMULA,
    a wrong step count, sizes that do not fit, other ramps and palettes."""
    rec = recipe(r, "data.refutation")
    p = rec["params"]
    name = r.pick(REFUTATION_FILES + ["f-schur3.lrat", "f-w23.lrat", "f-w24.lrat", "f-long.lrat"] * 3)
    chk, ks, cols, n, dist = REFUTATION_CLAIMS[name] if r.below(10) < 8 else r.pick(REFUTATION_ODD)
    p.update(check=chk, lengths=ks, colors=cols, length=n, distinct=dist)
    for key in ("lengths", "colors", "distinct"):
        if r.below(12) == 0:
            del p[key]
    if r.below(8) == 0:
        p["steps"] = r.pick([0, 1, 26, 27, 311, 312, 700])
    elif isinstance(p.get("steps"), int) and not isinstance(p.get("steps"), bool):
        p["steps"] = 0
    if r.below(10) == 0:
        rec["palette"] = r.pick(["mono4", "mf32"])
    elif r.below(3):
        rec["palette"] = "sci"
    if r.below(4) == 0:
        p["background"] = r.pick(["", "ink", "paper", "seq", "cat"])
    for key, usual in (("ramp", "cyc"), ("mark_ramp", "paper")):
        if isinstance(p.get(key), str):
            p[key] = r.pick(["cyc", "cat", "seq", "grey", "paper", "all", "div"]) if r.below(6) == 0 else usual
    rec["size"] = r.pick([[512, 112], [416, 112], [512, 112], [416, 112], [300, 90], [7, 5], [3, 40], [4, 9], [1, 1],
                          [64, 48], [2048, 40], [900, 300], [2048, 36], [130, 18]])
    inp = {"path": name, "sha256": shas[name], "format": "lrat"}
    k = r.below(30)
    if k == 0:
        del inp["format"]
    elif k == 1:
        inp["format"] = r.pick(["json", "circuit"])
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_refutations():
    r = SplitMix(0x5EED_0024)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas = {}
        for name, text in refutation_files().items():
            raw = text.encode()
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
        lines = []
        for _ in range(PER_REFUTATIONS):
            rec = refutation_recipe(r, shas)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_refutation.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


CIRCUIT_PROOFS = ["c-mod3.lrat", "c-par3.lrat", "c-par4.lrat", "c-maj3.lrat", "c-flip.lrat", "c-short.lrat",
                  "c-long.lrat", "c-rat.lrat"]
PER_CIRCUIT_REFUTATIONS = 300


def circuit_proof_files():
    """name -> text of the proofs data.circuit_refutation reads: four from CaDiCaL (MOD_3 of the gallery, parity of 3
    and 4 inputs, majority of 3), and three spoilt copies of the parity-of-4 one (a flipped literal, no empty clause, a
    RAT step) and one whose first added clause repeats a literal 20,000 times (stretched over many columns)."""
    def read(*parts):
        with open(os.path.join(ROOT, *parts), encoding="utf-8") as fh:
            return fh.read()
    par4 = read("tests", "data", "circuit-par4-s2.lrat")
    lines = [l.split() for l in par4.splitlines() if l.strip()]
    first = lines[0]
    z = first.index("0")
    rest = [" ".join(t) for t in lines[1:]]
    flip = [" ".join([first[0], str(-int(first[1]))] + first[2:])] + rest
    rat = [" ".join(first[:z + 1] + ["-" + first[z + 1]] + first[z + 2:])] + rest
    top = int(first[0])                                 # the first new id: the formula has top - 1 clauses

    def shift(t):
        if t[1] == "d":
            return [str(int(t[0]) + 1), "d"] + [str(int(v) + (int(v) >= top)) for v in t[2:-1]] + ["0"]
        nums = [int(v) for v in t]
        zz = nums.index(0)
        return ([str(nums[0] + 1)] + [str(v) for v in nums[1:zz + 1]]
                + [str(v + (v >= top)) for v in nums[zz + 1:-1]] + ["0"])
    long = [f"{top} " + " ".join(["1"] * 20000) + " 2 3 4 5 6 0 1 0"] + [" ".join(shift(t)) for t in lines]
    return {"c-mod3.lrat": read("gallery", "data", "circuit-mod3-1-n3-s3.lrat"),
            "c-par3.lrat": read("tests", "data", "circuit-par3-s1.lrat"), "c-par4.lrat": par4,
            "c-maj3.lrat": read("tests", "data", "circuit-maj3-s2.lrat"), "c-flip.lrat": "\n".join(flip) + "\n",
            "c-short.lrat": "\n".join(" ".join(t) for t in lines[:-1]) + "\n",
            "c-long.lrat": "\n".join(long) + "\n", "c-rat.lrat": "\n".join(rat) + "\n"}


CIRCUIT_CLAIMS = {"c-mod3.lrat": ("mod 3 1", 3, 3), "c-par3.lrat": ("parity", 3, 1), "c-par4.lrat": ("parity", 4, 2),
                  "c-maj3.lrat": ("threshold 2", 3, 2), "c-flip.lrat": ("parity", 4, 2),
                  "c-short.lrat": ("parity", 4, 2), "c-long.lrat": ("parity", 4, 2), "c-rat.lrat": ("parity", 4, 2)}
CIRCUIT_ODD_CLAIMS = [("mod 3 2", 3, 3), ("mod 3 1", 3, 2), ("mod 3 1", 4, 3), ("parity", 3, 2), ("parity", 4, 1),
                      ("table e8", 3, 2), ("table 96", 3, 1), ("table 69", 3, 1), ("threshold 2", 3, 3),
                      ("parity", 12, 64), ("parity", 12, 1), ("parity", 1, 1), ("parity", 0, 2), ("parity", 3, 0),
                      ("", 3, 1), ("majority", 3, 2), ("table 1ff", 3, 1), ("mod 3 \u0661", 3, 3),
                      ("threshold 9", 3, 2), ("table 0x96", 3, 1), ("parity", 10, 4), ("parity", 6, 9)]


def circuit_refutation_recipe(r, shas):
    """Mostly the claim each proof proves, else a neighbouring, malformed or oversized claim, a wrong step count, sizes
    that do not fit, other ramps and palettes."""
    rec = recipe(r, "data.circuit_refutation")
    p = rec["params"]
    name = r.pick(CIRCUIT_PROOFS + ["c-mod3.lrat", "c-par3.lrat", "c-par4.lrat", "c-maj3.lrat", "c-long.lrat"] * 2)
    spec, n, s = CIRCUIT_CLAIMS[name] if r.below(10) < 8 else r.pick(CIRCUIT_ODD_CLAIMS)
    p.update(function=spec, inputs=n, gates=s)
    for key in ("inputs", "gates"):
        if r.below(20) == 0:
            del p[key]
    if r.below(8) == 0:
        p["steps"] = r.pick([0, 1, 4, 5, 43, 44, 677, 78])
    elif isinstance(p.get("steps"), int) and not isinstance(p.get("steps"), bool):
        p["steps"] = 0
    if r.below(10) == 0:
        rec["palette"] = r.pick(["mono4", "mf32"])
    elif r.below(3):
        rec["palette"] = "sci"
    if r.below(4) == 0:
        p["background"] = r.pick(["", "ink", "paper", "seq", "cat"])
    for key, usual in (("ramp", "cyc"), ("mark_ramp", "paper")):
        if isinstance(p.get(key), str):
            p[key] = r.pick(["cyc", "cat", "seq", "grey", "paper", "all", "div"]) if r.below(6) == 0 else usual
    rec["size"] = r.pick([[512, 96], [512, 112], [512, 96], [300, 90], [7, 5], [3, 40], [4, 9], [1, 1], [64, 48],
                          [2048, 40], [900, 300], [2048, 6], [130, 18]])
    inp = {"path": name, "sha256": shas[name], "format": "lrat"}
    k = r.below(30)
    if k == 0:
        del inp["format"]
    elif k == 1:
        inp["format"] = r.pick(["json", "circuit"])
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_circuit_refutations():
    r = SplitMix(0x5EED_0025)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas = {}
        for name, text in circuit_proof_files().items():
            raw = text.encode()
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
        lines = []
        for _ in range(PER_CIRCUIT_REFUTATIONS):
            rec = circuit_refutation_recipe(r, shas)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_circuit_refutation.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


BOUNDS_FILES = ["v-vdw.bounds", "v-ramsey.bounds", "v-mixed.bounds", "v-big.bounds", "v-long.bounds", "v-down.bounds",
                "v-labels.bounds", "v-none.bounds", "v-wide.bounds", "v-sharp.bounds", "v-ctl.bounds", "v-bad.bounds"]
PER_BOUNDS = 300
# claims a recipe may state that no table holds, or that are not claims at all
BOUNDS_ODD_CLAIMS = ["4:9", "a,b", "3,2:", "3,2:-", "3,2:abc", ";;", " ; ", "3,2:9;;", "3\x01,2:9", "3,2: >170",
                     " 3 , 2 : 9 ", "3,,2:9", ",2:9", "3,2:1..0", "3,2:" + "9" * 4001, "3,2:" + "9" * 3990,
                     "3,2:≥9", "3,2:9:9", "3,2:? ", "3,2:> =3", "3,2:0x9", "7,9:9", "3,2:+9", "3,2:9.0",
                     "R,3:6", "A,1:3", "2\x7f,1:3", "3,2:" + "1" * 4004, "3,2:" + "1" * 4005]


def bounds_files():
    """name -> text of the tables data.bounds reads: the gallery's van der Waerden numbers, small Ramsey numbers
    (symmetric), every kind of cell with `≥`, `≤` and spaces, numbers of 300 and 4000 digits, a table that decreases, labels
    in every character the font has, a table of empty cells, 64 columns, and labels or cells refused."""
    with open(os.path.join(ROOT, "gallery", "data", "vdw-numbers.bounds"), encoding="utf-8") as fh:
        vdw = fh.read()
    big = "9" * 4000
    wide = ("C," + ",".join(str(k) for k in range(1, 65)) + "\n"
            + "".join(f"{x}," + ",".join(str(x * k) for k in range(1, 65)) + "\n" for x in (1, 2)))
    return {
        "v-vdw.bounds": vdw,
        "v-ramsey.bounds": "# small Ramsey numbers\nR,3,4,5\n3,6,9,14\n4,9,18,25\n5,14,25,43..46\n",
        "v-mixed.bounds": "N\tA\tB\tC\n1\t3\t>= 5\t?\n2\t≤ 7\t-\t8 .. 9\n3\t<10\t≥11\t12\n4\t-2\t\t?\n",
        "v-big.bounds": f"X,A,B\nP,{'1' + '0' * 300},>{'9' * 299}\nQ,{big},<{big}\n",
        "v-long.bounds": "X;A\nP;1" + "0" * 300 + "\nQ;>" + "9" * 300 + "\n",
        "v-down.bounds": "K;2;3\n3;9;8\n4;>50;49\n5;<60;?\n",
        "v-labels.bounds": "# comment\nn/k (x),a-b,c+d,e:f\nr=1%,1,2,3\nwhy?!,3,4,<5\n'_*<>,?,-,6\n",
        "v-none.bounds": "T,1,2\nA,-,-\nB,,\n",
        "v-wide.bounds": wide,
        "v-sharp.bounds": "T,ß,a\nA,1,2\n",
        "v-ctl.bounds": "T,a\x01b\nA,1\n",
        "v-bad.bounds": "T,1\nA,٣\n",
    }


def bounds_truth(name):
    """(rows, columns, exact, bounded, [(row, column, cell text)]) of a table Python reads, else None."""
    from exactfig.forge import bounds as B
    try:
        tab = dataio.read_bounds(os.path.join(DATA_BASE, name))
    except dataio.DataError:
        return None
    kinds = [B.kind(c) for _, cells in tab.rows for c in cells if c is not None]
    cells = [(lab, col, c[0]) for lab, row in tab.rows for col, c in zip(tab.cols, row) if c is not None]
    bounded = len([k for k in kinds if k in ("lower", "upper", "range")])
    return len(tab.rows), len(tab.cols), kinds.count("exact"), bounded, cells


def bounds_claim(r, t):
    """One claim on table t: a cell as the table states it, as the same integers written otherwise, or a wrong one."""
    row, col, text = r.pick(t[4])
    k = r.below(10)
    if k < 6 or not text.isascii():
        return f"{row},{col}:{text}"
    if k == 6:
        if text.startswith(">") and not text.startswith(">="):
            return f" {row} , {col} : >={int(text[1:]) + 1} "
        if text.startswith("<") and not text.startswith("<="):
            return f"{row},{col}:<= {int(text[1:]) - 1}"
        if text.lstrip("-").isdigit():
            return f"{row},{col}:{text} .. {text}"
        return f"{row},{col}:{text}"
    if k == 7:
        return f"{row},{col}:{r.pick(t[4])[2]}"
    if k == 8:
        return f"{row},{col}:{r.pick(['0', '?', '>0', '<0', '1..2', '-1'])}"
    return r.pick([f"{row}x,{col}:{text}", f"{row},{col}x:{text}", f"{col},{row}:{text}"])


def bounds_recipe(r, shas, truth):
    """Mostly the counts and cells of the table (so it draws), else counts off by one, claims wrong or malformed, a
    monotone or symmetric check the table fails, sizes that do not fit, other ramps and palettes."""
    rec = recipe(r, "data.bounds")
    p = rec["params"]
    name = r.pick(BOUNDS_FILES + ["v-vdw.bounds", "v-ramsey.bounds", "v-mixed.bounds", "v-labels.bounds",
                                  "v-long.bounds", "v-wide.bounds", "v-none.bounds"] * 3)
    t = truth[name]
    if t:
        for key, v in zip(("rows", "columns", "exact", "bounded"), t[:4]):
            k = r.below(20)
            if k < 16:
                p[key] = v
            elif k == 16:
                p[key] = v + r.pick([-1, 1])
            else:
                p.pop(key, None)
    k = r.below(20)
    if t and t[4] and k < 12:
        p["claims"] = "; ".join(bounds_claim(r, t) for _ in range(1 + r.below(3)))
    elif k < 15:
        p["claims"] = r.pick(BOUNDS_ODD_CLAIMS)
    else:
        p.pop("claims", None)
    if name in ("v-vdw.bounds", "v-ramsey.bounds") and r.below(2):
        p["monotone"] = "both"
    elif isinstance(p.get("monotone"), str) and r.below(2):
        p["monotone"] = "none"
    if isinstance(p.get("symmetric"), bool):
        p["symmetric"] = r.below(20) == 0 or (name == "v-ramsey.bounds" and r.below(2) == 0)
    if isinstance(p.get("text_size"), int) and not isinstance(p.get("text_size"), bool) and r.below(3):
        p["text_size"] = r.pick([1, 1, 2])
    if r.below(10) == 0:
        rec["palette"] = r.pick(["mono4", "mf32"])
    elif r.below(4):
        rec["palette"] = "sci"
    for key, usual in (("ramp", "cat"), ("grid_ramp", "grey"), ("text_ramp", "ink"), ("label_ramp", "paper")):
        if isinstance(p.get(key), str) and r.below(3):
            p[key] = usual
    rec["size"] = r.pick([[320, 104], [320, 200], [480, 300], [640, 240], [2048, 120], [900, 400], [512, 160],
                          [2048, 400]] * 3 + [[2048, 40], [170, 64], [100, 40], [8, 8], [1, 1]])
    if isinstance(rec.get("scale"), int) and rec["size"][0] * rec["scale"] > 4096 and r.below(6):
        rec["scale"] = 1
    inp = {"path": name, "sha256": shas[name], "format": "bounds"}
    k = r.below(30)
    if k == 0:
        del inp["format"]
    elif k == 1:
        inp["format"] = r.pick(["csv", "lrat"])
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_bounds():
    r = SplitMix(0x5EED_0026)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas, truth = {}, {}
        for name, text in bounds_files().items():
            raw = text.encode()
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            truth[name] = bounds_truth(name)
        lines = []
        for _ in range(PER_BOUNDS):
            rec = bounds_recipe(r, shas, truth)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_bounds.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


ENCL_FILES = ["w-hodge.enclosures", "w-small.enclosures", "w-huge.enclosures", "w-big.enclosures",
              "w-zero.enclosures", "w-touch.enclosures", "w-many.enclosures", "w-labels.enclosures",
              "w-one.enclosures", "w-sharp.enclosures", "w-ctl.enclosures", "w-bad.enclosures"]
PER_ENCL = 300
# claims and agreements a recipe may state that no file holds, or that are not claims at all
ENCL_ODD_CLAIMS = ["A", "A:", ":>=1", ";;", " ; ", "A:=5", "A:> =5", "A:>=", "A:>= ", "A:>=x", "A:>=\u0663",
                   "A:\u22655", "A:\u2264 5", "A:>=1e2000", "A:>=" + "9" * 4001, "Q:>=1", "A:>=1;Q:<=2",
                   "A:>=1\n2", "A\x01:>=1", "\u00df:>=1", "A:>=  5", "A:<=-1", "A:>=-1"]
ENCL_ODD_AGREES = ["A", "A:3,4", "A:3,4,5,6", "A:3,4,0", "A:3,4,-1e-3", "A:x,4,1", "Q:1,0,1", "A:3,4,1e2000",
                   "\u00df:1,0,1", "A:3 ,4 , 1", ";", "A:,,"]


def encl_files():
    """name -> text of the balls data.enclosures reads: the gallery's residues, small balls, the extremes of the
    exponent and of the digits, a ball that contains 0 and one that touches it, many rows, labels in every character
    the font has, a ball that misses 0 by exactly one digit, and labels or numbers refused."""
    with open(os.path.join(ROOT, "gallery", "data", "hodge-residues.enclosures"), encoding="utf-8") as fh:
        hodge = fh.read()
    many = "".join(f"M{k}, {(-1) ** k * (k + 1)}.{k * 7 % 10}e{k % 9 - 4}, {k % 5 - 2}e-{k % 3}, {1 + k % 9}e-{3 + k}\n"
                   for k in range(40))
    return {
        "w-hodge.enclosures": hodge,
        "w-small.enclosures": "A, 3, 4, 1e-6\nB, -2, 0, 1e-1\n",
        "w-huge.enclosures": "H, 1e1000, 0, 1e-1000\nT, 1e-998, -1e-998, 1e-1000\n",
        "w-big.enclosures": f"P, {'9' * 4000}e1000, -{'1' * 3999}, 1e-1000\nQ, 0.{'3' * 3999}, 0, 1e-999\n",
        "w-zero.enclosures": "A, 3, 4, 1e-6\nZ, 1e-3, 0, 2e-3\n",
        "w-touch.enclosures": "E, 3, 4, 5\n",
        "w-many.enclosures": many,
        "w-labels.enclosures": "n/k (x), 1, 0, 1e-3\nwhy?!, 0, -2, 1e-5\n'_*<>, 1e5, 1e5, 1\nA, 7, -24, 2.5e-8\n",
        "w-one.enclosures": "A, 10, 0, 1\nB, 0, -99, 1\n",
        "w-sharp.enclosures": "\u00df, 1, 0, 1e-3\n",
        "w-ctl.enclosures": "a\x01b, 1, 0, 1e-3\n",
        "w-bad.enclosures": "A, \u0663, 0, 1e-3\n",
    }


def encl_truth(name):
    """(rows, [(label, re text, im text, log10 |c|, log10 r, digits)]) of a file Python reads, else None."""
    from exactfig.forge import enclosures as E
    try:
        data = dataio.read_enclosures(os.path.join(DATA_BASE, name))
    except dataio.DataError:
        return None
    with open(os.path.join(DATA_BASE, name), encoding="utf-8") as fh:
        toks = {t[0]: t for _, t, _ in dataio._table_head(fh.read(), dataio.MAX_ENCLOSURES, 4)}
    out = []
    for lab, re_, im, r in data.rows:
        c2 = E.norm2(re_, im)
        d = E.digits_missed(c2, r) if c2 > r * r else None
        out.append((lab, toks[lab][1], toks[lab][2], E._log10(c2) / 2, E._log10(r), d))
    return len(data.rows), out


def encl_claim(r, t):
    """A claim on one ball: true (a power of ten below |c| − r or above |c| + r), false, in every spelling."""
    lab, _, _, lc, lr, d = r.pick(t[1])
    L = int(lc // 1)
    k = r.below(10)
    ge, le = r.pick([">=", ">=", ">=", ">= ", ">=", "\u2265"]), r.pick(["<=", "<=", "<=", "<= ", "<=", "\u2264"])
    if k < 4:
        return f"{lab}:{ge}1e{L - 1}"
    if k < 7:
        return f"{lab}:{le}1e{L + 2}"
    if k == 7:
        return f"{lab}:{ge}1e{L + 1}"
    if k == 8:
        return f" {lab} : {le}{r.pick(['1e' + str(L - 1), '0', '-1', '0.5'])} "
    return f"{lab}:{ge}{r.pick(['0', '-5', '1e-2000'.replace('2000', '999')])}"


def encl_agree(r, t):
    """An agreement with one ball: its own centre within a tolerance above the radius (holds) or below it (fails), or
    a centre moved by a power of ten."""
    lab, re_t, im_t, lc, lr, d = r.pick(t[1])
    R = int(lr // 1)
    k = r.below(10)
    if k < 5:
        return f"{lab}:{re_t},{im_t},1e{R + 1 + r.below(3)}"
    if k < 7:
        return f"{lab}:{re_t},{im_t},1e{R - 1}"
    if k < 9:
        return f"{lab}: {re_t} , {im_t} , 1e{int(lc // 1) + 2}"
    return f"{lab}:{r.pick(['0', '1e5'])},{im_t},1e{R + 2}"


def encl_recipe(r, shas, truth):
    """Mostly the count of the file and true claims (so it draws), else counts off by one, a digit floor too high,
    claims and agreements wrong or malformed, sizes that do not fit, other ramps and palettes."""
    rec = recipe(r, "data.enclosures")
    p = rec["params"]
    name = r.pick(ENCL_FILES + ["w-hodge.enclosures", "w-small.enclosures", "w-many.enclosures",
                                "w-labels.enclosures", "w-huge.enclosures", "w-one.enclosures"] * 3)
    t = truth[name]
    if t:
        k = r.below(20)
        if k < 14:
            p["rows"] = t[0]
        elif k < 16:
            p["rows"] = t[0] + r.pick([-1, 1])
        else:
            p.pop("rows", None)
        ds = [row[5] for row in t[1] if row[5] is not None]
        k = r.below(10)
        if ds and k < 5:
            p["min_digits"] = min(ds) - r.below(2)
        elif ds and k == 5:
            p["min_digits"] = min(ds) + 1
        elif k < 9:
            p.pop("min_digits", None)
    k = r.below(20)
    if t and k < 14:
        p["claims"] = "; ".join(encl_claim(r, t) for _ in range(1 + r.below(3)))
    elif k < 16:
        p["claims"] = r.pick(ENCL_ODD_CLAIMS)
    else:
        p.pop("claims", None)
    k = r.below(20)
    if t and k < 10:
        p["agrees"] = "; ".join(encl_agree(r, t) for _ in range(1 + r.below(2)))
    elif k < 13:
        p["agrees"] = r.pick(ENCL_ODD_AGREES)
    else:
        p.pop("agrees", None)
    if isinstance(p.get("text_size"), int) and not isinstance(p.get("text_size"), bool) and r.below(3):
        p["text_size"] = r.pick([1, 1, 2])
    if r.below(10) == 0:
        rec["palette"] = r.pick(["mono4", "mf32"])
    elif r.below(4):
        rec["palette"] = "sci"
    for key, usual in (("ramp", "seq"), ("grid_ramp", "grey"), ("label_ramp", "paper")):
        if isinstance(p.get(key), str) and r.below(3):
            p[key] = usual
    rec["size"] = r.pick([[400, 144], [480, 300], [640, 480], [900, 640], [2048, 600], [900, 400], [512, 320],
                          [1200, 800]] * 3 + [[360, 120], [2048, 120], [2048, 40], [170, 64], [100, 40], [8, 8], [1, 1]])
    if isinstance(rec.get("scale"), int) and rec["size"][0] * rec["scale"] > 4096 and r.below(6):
        rec["scale"] = 1
    inp = {"path": name, "sha256": shas[name], "format": "enclosures"}
    k = r.below(30)
    if k == 0:
        del inp["format"]
    elif k == 1:
        inp["format"] = r.pick(["csv", "bounds"])
    if "input" not in rec or r.below(12):
        rec["input"] = inp
    return rec


def write_enclosures():
    r = SplitMix(0x5EED_0027)
    here = os.getcwd()
    os.chdir(ROOT)
    try:
        shas, truth = {}, {}
        for name, text in encl_files().items():
            raw = text.encode()
            with open(os.path.join(DATA_BASE, name), "wb") as fh:
                fh.write(raw)
            shas[name] = hashlib.sha256(raw).hexdigest()
            truth[name] = encl_truth(name)
        lines = []
        for _ in range(PER_ENCL):
            rec = encl_recipe(r, shas, truth)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
            res = outcome(rec, DATA_BASE)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    finally:
        os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_enclosures.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


def names():
    """Names that repr() quotes in different ways on different Pythons (U+10D41, new in Unicode 16), or that need an
    escape (a quote, DEL, NEL), in every message of a recipe that quotes a key, path, format, palette or colour."""
    out = []
    for t in ["n" + chr(0xF1) + chr(0x10D41), "it's", "a" + chr(0x7F) + chr(0x85) + '"',
              # the edges of the characters a path may not hold (render._UNSHOWN): NUL, TAB, U+009F and U+00A0 (allowed),
              # U+2028 and U+202E (right-to-left override), U+2069 and U+206A (allowed)
              chr(0) + "a", "a" + chr(9), chr(0x9F), chr(0xA0), chr(0x2028), "x" + chr(0x202E) + "gpj",
              chr(0x2069), chr(0x206A)]:
        ulam = {"generator": "math.ulam", "seed": 1}
        field = {"generator": "data.field", "seed": 1}
        out += [
            {**ulam, t: 1},
            {**ulam, "params": {t: 1}},
            {**ulam, "palette": t},
            {**ulam, "palette": {"colors": ["#" + t * 2]}},
            {**ulam, "palette": {"colors": ["#000000"], t: 1}},
            {"generator": "forge.tile.cave", "seed": 1, "params": {"ramp": t}},
            {**field, "input": {"path": "../" + t}},
            {**field, "input": {"path": t + ".csv"}},
            {**field, "input": {"path": t + ".csv", "sha256": "0" * 64}},
            {**field, "input": {"path": "a.csv", "format": t}},
        ]
    return out


def write_names():
    """fixtures/render_names.txt: the recipes of names(), all refused, and Python's message for each. The recipes are
    written with JSON escapes (ensure_ascii) and the messages quote with ascii(), so the file holds no control
    character."""
    lines = []
    for rec in names():
        text = json.dumps(rec, sort_keys=True, separators=(",", ":"))
        res = outcome(rec)
        assert res.startswith("err:") and "\t" not in text and "\n" not in res, (text, res)
        lines.append(f"{text}\t{res}")
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_names.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    print(f"{path}: {len(lines)} recipes, all refused")


PER_MUSIC = 400
MUSIC_BARS = [8, 9, 12, 15, 16, 17, 23, 24, 25, 31, 32, 33, 40, 63, 64]
MUSIC_BPMS = [30, 31, 50, 70, 90, 96, 110, 150, 219, 220]          # 0.85·bpm a half for 30, 50, 70, 90: round to even
MUSIC_TEXTS = ["", "Pisano Period", "a" * 64, "tab\there", "(c) 2026", "quote's \"q\"", "\x7f~", "Glider (Night)"]
MUSIC_BAD_TEXTS = ["a" * 65, "x" * 201, "caf\u00e9", "\u00a9 2026", 7, None]


def music_args(r, source):
    """The `args` of a recipe for this source: none, in its schema (edges included), or wrong in one way (a name it
    does not take, out of range, a float for an int, a bool, NaN, too large for a numdict, too many names)."""
    from exactfig.music import sources as msources
    spec = msources.ARGS.get(source, {})
    roll = r.below(10)
    if roll < 3:
        return None
    if not spec:
        return {} if roll < 7 else {r.pick(["m", "alpha", "gens", "n"]): r.pick([1, 2.5])}
    out = {}
    for name, (kind, lo, hi) in spec.items():
        if r.below(3) == 0:
            continue
        if kind == "int":
            v = r.pick([lo, hi, lo + r.below(hi - lo + 1), lo + r.below(min(hi - lo, 9) + 1)])
            if name == "gens" and r.below(4):
                v = 1 + r.below(40)                       # packard with 128 generations takes a second in Python
        else:
            v = r.pick([lo, hi, lo + (hi - lo) * r.unit(), round(lo + (hi - lo) * r.unit(), 2), (lo + hi) // 2])
        u = r.below(16)
        if u == 0:
            v = hi + 1
        elif u == 1:
            v = lo - 1
        elif u == 2 and kind == "int":
            v = float(v)
        elif u == 3:
            v = True
        elif u == 4:
            v = float("nan")
        elif u == 5:
            v = r.pick([10 ** 7, -1e7, 10 ** 30])
        out[name] = v
    if r.below(10) == 0:
        out["zz"] = 1
    if r.below(14) == 0:
        out = {f"k{i}": 1 for i in range(5)}
    if r.below(20) == 0:
        out = {"k" * 17: 1}
    return out


def music_recipe(r):
    from exactfig.music import composer, sources as msources, theory
    p = {}
    source = r.pick(list(msources.SOURCES))
    if r.below(12):
        p["source"] = source
    else:
        source = "pisano"
    args = music_args(r, source)
    if args is not None:
        p["args"] = args
    choices = {
        "mode": list(theory.MODES), "meter": list(composer.METERS), "ensemble": list(composer.ENSEMBLES),
        "density": list(composer.DENSITY), "perc": ["", "hand"], "kind": ["day", "day", "night", "combat"],
        "bars": MUSIC_BARS, "bpm": MUSIC_BPMS, "tonic": [36, 84, 62, 57, 40 + r.below(40)], "lush": [True, False],
        "title": MUSIC_TEXTS, "text": MUSIC_TEXTS + ["x" * 200], "copyright": MUSIC_TEXTS + ["x" * 120],
    }
    bad = {"mode": ["Dorian", 3], "meter": ["5/4", ""], "ensemble": ["ocean"], "density": ["busy"], "perc": ["drums", None],
           "kind": ["dawn"], "bars": [7, 65, 16.0, "16", True], "bpm": [29, 221, 96.5], "tonic": [35, 85, 62.0],
           "lush": [1, "yes", None], "title": MUSIC_BAD_TEXTS, "text": MUSIC_BAD_TEXTS, "copyright": MUSIC_BAD_TEXTS}
    for k, vals in choices.items():
        if r.below(2):
            p[k] = r.pick(vals)
    if r.below(25) == 0:
        k = r.pick(sorted(bad))
        p[k] = r.pick(bad[k])
    rec = {"generator": "music.piece", "seed": r.pick([r.below(1000), "s%d" % r.below(10 ** 6), "", "x" * 64,
                                                       -r.below(50), "piece \u00f1"]), "params": p}
    extra = r.below(90)
    if extra == 0:
        rec["palette"] = r.pick(["mf32", "nope"])
    elif extra == 1:
        rec["size"] = r.pick([[8, 8], [600, 8]])
    elif extra == 2:
        rec["scale"] = r.pick([2, 17])
    elif extra == 3:
        rec["output"] = r.pick(["a.mid", "a.png", 5])
    elif extra == 4:
        rec["input"] = {"path": "a.csv"}
    elif extra == 5:
        rec["layers"] = []
    elif extra == 6:
        rec["seed"] = r.pick([1.5, None, "y" * 65])
    elif extra == 7:
        rec["params"] = r.pick([[], "x"])
    elif extra == 8:
        p["nope"] = 1
    return rec


def write_music():
    r = SplitMix(0x5EED_0028)
    lines = []
    for _ in range(PER_MUSIC):
        rec = music_recipe(r)
        text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
        res = outcome(json.loads(text))
        assert "\t" not in text and "\n" not in res, (text, res)
        lines.append(f"{text}\t{res}")
    # music.piece is a MIDI generator: a layer of compose refuses it
    rec = {"generator": "compose", "seed": 1, "size": [8, 8], "layers": [{"generator": "music.piece"}]}
    lines.append(json.dumps(rec, sort_keys=True, separators=(",", ":")) + "\t" + outcome(rec))
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render_music.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")


def main():
    r = SplitMix(0x5EED_0005)
    lines = []
    for gname in PORTED:
        for _ in range(PER_MATH if gname.startswith("math.") else PER_GENERATOR):
            rec = recipe(r, gname)
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            res = outcome(rec)
            assert "\t" not in text and "\n" not in res, (text, res)
            lines.append(f"{text}\t{res}")
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "render.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    bad = sum(1 for x in lines if "\terr:" in x)
    print(f"{path}: {len(lines)} recipes, {bad} refused")
    write_data()
    write_layers()
    write_anims()
    write_boards()
    write_boxes()
    write_sequences()
    write_tricol()
    write_ranks()
    write_pratts()
    write_catalogs()
    write_images()
    write_instances()
    write_circuits()
    write_refutations()
    write_circuit_refutations()
    write_bounds()
    write_enclosures()
    write_music()
    write_names()


if __name__ == "__main__":
    main()
