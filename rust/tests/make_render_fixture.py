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
import json
import os
import struct
import sys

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


if __name__ == "__main__":
    main()
