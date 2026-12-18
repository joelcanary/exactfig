"""Write two fixtures of what a manifest is made of, from the Python oracle:

rust/tests/fixtures/normal.txt   for every recipe that draws in the render fixtures (render*.txt, base folder
    rust/tests/fixtures/data), the dict render.normalize returns, written with its keys in their order (the manifest
    keeps that order), its recipe_sha256, and render.identity of it in canonical JSON:
    <fixture name> TAB <recipe> TAB <normal form, keys in order> TAB <recipe_sha256> TAB <canonical identity>
rust/tests/fixtures/json_dumps.txt   random JSON values (nested objects and lists, strings with control characters,
    quotes, backslashes, line separators and characters beyond the BMP, floats of every size, subnormals and -0.0,
    integers of hundreds of digits) and render.canonical of each:
    <the value as ASCII JSON> TAB <render.canonical of it, UTF-8>

The identities hash the Python sources (registry.Generator.code_sha256), so normal.txt changes whenever a generator's
Python module does: write it again then. rust/tests/normal_oracle.rs reads both.

Run from the repository root:  python rust/tests/make_normal_fixture.py
"""
import json
import os
import random
import struct
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig import render  # noqa: E402

FIXTURES = os.path.join("rust", "tests", "fixtures")
DATA_BASE = "rust/tests/fixtures/data"
SKIP = {"render_alt.txt"}


def normal_lines():
    names = sorted(n for n in os.listdir(FIXTURES) if n.startswith("render") and n.endswith(".txt") and n not in SKIP)
    lines = []
    for name in names:
        with open(os.path.join(FIXTURES, name), encoding="utf-8") as fh:
            for line in fh.read().splitlines():
                rec, want = line.split("\t", 1)
                if not want.startswith("ok:"):
                    continue
                r = render.normalize(json.loads(rec), DATA_BASE)
                ordered = json.dumps(r, ensure_ascii=False, separators=(",", ":"), allow_nan=False)
                ident = render.canonical(render.identity(r)).decode()
                for t in (ordered, ident):
                    if "\t" in t or "\n" in t or "\r" in t:
                        raise SystemExit(f"{name}: a raw separator in {t[:60]!r}")
                lines.append(f"{name}\t{rec}\t{ordered}\t{render.sha256(render.canonical(r))}\t{ident}")
    return lines


def rnd_string(r):
    pools = [range(0x20, 0x7f), range(0, 0x20), [0x22, 0x5c, 0x2f, 0x7f, 0x85, 0xa0, 0x2028, 0x2029, 0xfeff],
             range(0xa0, 0x800), range(0x800, 0xd800), range(0xe000, 0xfffe), range(0x10000, 0x110000, 97)]
    out = []
    for _ in range(r.randrange(0, 12)):
        pool = r.choice(pools)
        out.append(chr(r.choice(pool)))
    return "".join(out)


def rnd_float(r):
    k = r.randrange(9)
    if k == 0:
        return r.choice([0.0, -0.0, 1.0, -1.0, 0.1, 1e16, 1e-5, 1e-4, 9999999999999998.0, 1e22, 5e-324, 1.7976931348623157e308])
    if k <= 3:                                  # any finite double, by its bits
        while True:
            x = struct.unpack("<d", r.getrandbits(64).to_bytes(8, "little"))[0]
            if x == x and abs(x) != float("inf"):
                return x
    if k <= 5:
        return round(r.uniform(-1000, 1000), r.randrange(0, 8))
    return r.uniform(-1, 1) * 10.0 ** r.randrange(-30, 30)


def rnd_value(r, depth=0):
    k = r.randrange(10 if depth < 3 else 6)
    if k == 0:
        return r.choice([None, True, False])
    if k == 1:
        return r.choice([0, -1, 7, 2 ** 63, -(2 ** 64) - 1, r.getrandbits(r.randrange(1, 900)) * r.choice([1, -1])])
    if k in (2, 3):
        return rnd_float(r)
    if k in (4, 5):
        return rnd_string(r)
    if k in (6, 7):
        return [rnd_value(r, depth + 1) for _ in range(r.randrange(0, 5))]
    return {rnd_string(r): rnd_value(r, depth + 1) for _ in range(r.randrange(0, 5))}


def dumps_lines():
    r = random.Random(20261218)
    lines = []
    for _ in range(3000):
        v = rnd_value(r)
        src = json.dumps(v, ensure_ascii=True, allow_nan=False)
        out = render.canonical(v).decode("utf-8")
        if "\t" in out or "\n" in out or "\r" in out:
            raise SystemExit("a raw separator in canonical output")
        lines.append(f"{src}\t{out}")
    # a key given twice: json.loads keeps the last value where the key first appeared
    for src in ['{"b":1,"a":2,"b":3}', '{"x":{"k":1},"x":[2]}', '[-0, -0.0, 1E400, 0.0001, 1e-05]'.replace("1E400", "1E300")]:
        lines.append(f"{src}\t{render.canonical(json.loads(src)).decode()}")
    return lines


def main():
    os.chdir(ROOT)
    for path, lines in ((os.path.join(FIXTURES, "normal.txt"), normal_lines()),
                        (os.path.join(FIXTURES, "json_dumps.txt"), dumps_lines())):
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write("\n".join(lines) + "\n")
        print(f"{path}: {len(lines)} lines")


if __name__ == "__main__":
    main()
