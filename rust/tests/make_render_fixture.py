"""Write rust/tests/fixtures/render.txt: random recipes for the generators ported to Rust, and what exactfig.render (the
Python oracle) gives for each: the content hash of the canonical pixels, or the message of the ValueError it raises.
rust/tests/render_oracle.rs must give the same on every line.

Each line is  <recipe as canonical JSON> TAB <ok:sha256 | err:message>.  The recipes come from a SplitMix stream, so the
file is the same on every machine and every Python; about one in six is invalid on purpose (a value out of its range,
a wrong type, an unknown key, a bad size or scale, a palette without the ramp), so the messages are compared too.

Run from the repository root:  python rust/tests/make_render_fixture.py
"""
import json
import os
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig import registry, render  # noqa: E402

PORTED = ["forge.tile.stone", "forge.tile.terrain", "forge.tile.cave", "forge.sprite.critters", "forge.icon.gem",
          "forge.flora.tree", "forge.sky.gradient", "forge.fractal.julia",
          "math.domain", "math.logistic", "math.ulam", "math.modmult", "math.fourier", "math.sandpile"]
PER_GENERATOR = 40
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
    if gname.startswith("math."):                     # mostly the ramps of the sci palette, which these pictures use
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
    if gname.startswith("math.") and r.below(6) != 0:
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


def outcome(rec):
    try:
        got = render.render(rec)
    except ValueError as ex:
        return "err:" + str(ex)
    return "ok:" + got.content_sha256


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


if __name__ == "__main__":
    main()
