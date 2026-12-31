"""Write rust/tests/fixtures/render_alt.txt: the alternative text (exactfig/forge/describe.py) of every recipe that draws
in the other render fixtures, as exactfig.render (the Python oracle) gives it. rust/tests/render_alt_oracle.rs must give
the same text, character for character, for every line.

The recipes are not drawn again at random: they are the lines marked ok: in render*.txt, which already cover every
generator, its parameters and its data files (rust/tests/fixtures/data, the base folder for all of them; a generator
without data ignores it). Run make_render_fixture.py first when those change.

A few recipes are added here because no fixture reaches them: texts longer than MAX_ALT, cut to it after a prefix with
characters of more than one byte (data.rank on curves y² = x³ − n²x scaled by u = 1009^k: (u²x, u³y) lies on the curve of
u²n, and a witness prime below 1000 does not divide u). Their file is written to the data folder as alt-*.ecpoints.

Each line is  <fixture name> TAB <recipe as in that fixture> TAB <alternative text as a JSON string>  (the fixture name
of the added recipes is "extra").

Run from the repository root:  python rust/tests/make_alt_fixture.py
"""
import json
import os
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from drawn import DATA_BASE, drawn, in_parallel, same_picture, write_lines  # noqa: E402
from exactfig import render  # noqa: E402


def extra():
    """(name, recipe) of the added recipes, their files written first."""
    import hashlib
    out = []
    for name, ks in (("alt-long.ecpoints", range(30, 35)), ("alt-cut.ecpoints", range(28, 34)),
                     ("alt-edge.ecpoints", range(29, 33))):
        rows = ["# n x y"] + [f"{5 * u * u} {-4 * u * u} {6 * u ** 3}" for u in (1009 ** k for k in ks)]
        raw = ("\n".join(rows) + "\n").encode()
        with open(os.path.join(DATA_BASE, name), "wb") as fh:
            fh.write(raw)
        rec = {"generator": "data.rank", "input": {"format": "ecpoints", "path": name,
                                                    "sha256": hashlib.sha256(raw).hexdigest()},
               "palette": "sci", "params": {"squarefree": False, "max_prime": 1000, "text_size": 1}, "scale": 1, "seed": "alt",
               "size": [1800, 1800]}
        out.append(("extra", json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)))
    return out


def text_of(case):
    """The line of one recipe, with its alternative text."""
    name, rec, want = case
    got = render.render(json.loads(rec), DATA_BASE)
    if want:
        same_picture(name, rec, want, got)
    if not got.alt or "\n" in got.alt or "\t" in got.alt:
        raise SystemExit(f"{name}: unexpected alternative text {got.alt!r}")
    return f"{name}\t{rec}\t{json.dumps(got.alt, ensure_ascii=False)}"


def main():
    os.chdir(ROOT)                                       # DATA_BASE is relative to the repository root
    write_lines("render_alt.txt", in_parallel(text_of, list(drawn()) + [(name, rec, None) for name, rec in extra()]))


if __name__ == "__main__":
    main()
