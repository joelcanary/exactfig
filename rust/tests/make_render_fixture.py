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
          "forge.flora.tree", "forge.sky.gradient", "forge.fractal.julia"]
PER_GENERATOR = 40
# upper bounds kept small so the fixture is written in seconds; the full ranges are the schema's, checked on the edges
CAP = {"iterations": 6, "max_iter": 160, "count": 6, "cell": 24, "cols": 3, "steps": 8, "cells": 12}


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
        if r.below(2) == 0:
            return None
        return [round(p.lo + (p.hi - p.lo) * r.unit(), 4) for _ in range(2)]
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
        return r.pick([[0.0], [0.0, 9.0], 0.5, [True, 0.0]])
    raise AssertionError(p.kind)


def recipe(r, gname):
    gen = registry.get(gname)
    params = {}
    for name, p in gen.params.items():
        if r.below(10) < 7:
            params[name] = value(r, name, p)
    if gname == "forge.sprite.critters":
        cell, cols, count = (params.get(k, gen.params[k].default) for k in ("cell", "cols", "count"))
        size = [cell * cols, cell * (-(-count // cols))]
    else:
        size = [1 + r.below(40), 1 + r.below(40)]
    seed = r.pick([f"s-{r.below(10 ** 6)}", r.below(10 ** 9) - 5 * 10 ** 8, "", "ñandú-🌲"])
    out = {"generator": gname, "seed": seed, "size": size, "scale": 1 + r.below(3), "params": params}
    if r.below(3) == 0:
        out["palette"] = "mf32"
    elif r.below(8) == 0:                             # a palette of the recipe, every ramp one or two tones long
        out["palette"] = {"name": "short", "colors": ["#101820", "#f0e8d8", "#4a7a3a"],
                          "ramps": {k: [r.below(3) for _ in range(1 + r.below(2))] for k in registry.get(gname).params
                                    .get("ramp", registry.get("forge.tile.stone").params["ramp"]).choices}}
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
        for _ in range(PER_GENERATOR):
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
