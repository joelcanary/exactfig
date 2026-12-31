"""Write rust/tests/fixtures/cli.txt: what the Python command line (`python -m exactfig …`, the oracle) prints, and
with what exit code, for every sub-command except `video` (it needs ffmpeg and its MP4 is not verifiable). Each case
starts from its own folder of files; rust/tests/cli_oracle.rs writes the same files, runs the `exactfig` binary there
with the same arguments and must give the same stdout, the same stderr and the same exit code, and leave the same
bytes in the files the case names under "after" (an edited recipe, a palette, a manifest, an RO-Crate).

The folder holds a manifest recorded by Python (a PNG and an SVG image, a GIF and an APNG animation, a MIDI piece and
an image that reads a data file, as in verify.txt), the recipes behind it and a small picture to take palettes from.
Usage errors are argparse's (Python 3.12 wording). Cases whose message comes from the operating system ("no such
file or directory") are marked "posix": their wording differs on Windows.

The first line is {"pristine": {path: base64}}, the starting folder; each other line is a JSON object {"case",
"removed": [path], "put": {path: base64}, "argv", "in": base64 (when it reads
standard input), "out", "err", "code", "after": {path: base64}, "posix"}: the case's folder is the starting one without "removed" and with "put". The folder's absolute path is written <BASE>.

Run from the repository root (after make_entry_fixture.py):  python rust/tests/make_cli_fixture.py
"""
import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from make_verify_fixture import build, pick  # noqa: E402

FIXTURES = os.path.join(ROOT, "rust", "tests", "fixtures")
PIC = {"generator": "math.domain", "seed": "cli", "palette": "sci", "size": [24, 16]}


def snapshot(folder):
    out = {}
    for d, _, names in os.walk(folder):
        for n in sorted(names):
            p = os.path.join(d, n)
            rel = os.path.relpath(p, folder).replace(os.sep, "/")
            with open(p, "rb") as fh:
                out[rel] = base64.b64encode(fh.read()).decode()
    return dict(sorted(out.items()))


def pristine(root, recipes):
    """The starting folder: the recorded manifest, the recipes (r.json image, a.json animation, m.json piece, s.json an
    SVG image, d.json an image with input data) and pic.png."""
    folder = os.path.join(root, "pristine")
    build(folder, recipes)
    names = {"r.json": "img/one.png", "s.json": "img/one.svg", "a.json": "anim/a.gif", "m.json": "m.mid",
             "d.json": "data/d.png"}
    for fn, out in names.items():
        r = {k: v for k, v in recipes[out].items() if k != "output"}
        if fn == "s.json":
            r["output"] = "s.svg"
        with open(os.path.join(folder, fn), "w", encoding="utf-8") as fh:
            json.dump(r, fh)
    from exactfig.render import render
    with open(os.path.join(folder, "pic.png"), "wb") as fh:
        fh.write(render(PIC).data)
    return folder


def drop(*rels):
    def go(folder):
        for rel in rels:
            os.remove(os.path.join(folder, rel))
    return go


def put(rel, data):
    def go(folder):
        with open(os.path.join(folder, rel), "wb") as fh:
            fh.write(data)
    return go


def puts(files):
    def go(folder):
        for rel, data in files.items():
            put(rel, data)(folder)
    return go


def lines(*items):
    """JSON Lines, as `exactfig stream` reads them; a string goes in as it is."""
    return "".join((x if isinstance(x, str) else json.dumps(x, ensure_ascii=False)) + "\n" for x in items).encode()


M = ["--manifest", "manifest.json"]
ULAM = {"generator": "math.ulam", "seed": "s", "palette": "sci", "size": [9, 9]}
CLEAR = {"generator": "forge.gem", "seed": "s", "palette": "mf32", "size": [12, 12]}
FIELD = {"generator": "data.field", "seed": "s", "palette": "sci", "size": [8, 6], "input": {"format": "csv"}}
CHART = {"generator": "data.table", "seed": "s", "palette": "sci", "size": [200, 100], "input": {"path": "t.csv", "format": "csv"},
         "params": {"x": "t", "y": "ms", "where": "ms<100", "claims": "rows=3"}}
TABLE = b"t,ms\n1,20\n2,35.5\n3,28\n4,900\n"
# (name, what comes in on standard input, more arguments, files that must match, preparation)
STREAMS = [
    ("stream-empty", b"", [], [], None),
    ("stream", lines(ULAM, dict(ULAM, seed="t", output="named.svg"), {"name": "third", "recipe": ULAM}), [], ["000002.svg"], None),
    ("stream-data", lines({"name": "a", "recipe": FIELD, "data": "1 2 3\n4 5 6\n"},
                          {"name": "b", "recipe": dict(FIELD, output="b.svg"), "data": "7,8\n9,ñ\n"},
                          {"name": "c", "recipe": FIELD}, {"name": "d", "recipe": ULAM, "data": "1"},
                          {"name": "e", "recipe": dict(FIELD, input={"format": "npy"}), "data": "x"},
                          {"name": "f", "recipe": dict(FIELD, input={"format": "csv", "path": "t.csv"}), "data": "1"}),
     ["--out-dir", "out"], ["out/a.csv", "out/b.csv"], None),
    ("stream-errors", lines(ULAM, "not json", "", "[1]", "7", {"name": "../x", "recipe": ULAM}, {"name": "ok", "recipe": 3},
                            {"recipe": ULAM, "extra": 1}, {"name": "dup", "recipe": ULAM}, {"name": "dup", "recipe": ULAM},
                            dict(ULAM, size=[0, 0]), {"name": "n", "recipe": ULAM, "data": 5}, dict(ULAM, output="../up.png")),
     [], [], None),
    ("stream-no-newline", lines(ULAM)[:-1], [], [], None),
    ("stream-not-utf8", b"\xff\xfe\n" + lines(ULAM), [], [], None),
    ("stream-table", lines(CHART, dict(CHART, params=dict(CHART["params"], claims="rows=4"))), [], [], put("t.csv", TABLE)),
]
# (name, argv, files written that must match, posix only, preparation)
CASES = [
    ("version", ["--version"], [], False, None),
    ("no-args", [], [], False, None),
    ("bad-command", ["frobnicate"], [], False, None),
    ("bad-option", ["--frob"], [], False, None),
    ("list", ["list"], [], False, None),
    ("palettes", ["palettes"], [], False, None),
    ("list-extra", ["list", "x"], [], False, None),
    ("render", ["render", "r.json", "a.json", "m.json", "s.json", "d.json"], ["s.svg"], False, None),
    ("render-out-dir", ["render", "s.json", "--out-dir", "outs/deep"], ["outs/deep/s.svg"], False, None),
    ("render-out-dir=", ["render", "--out-dir=o2", "s.json"], ["o2/s.svg"], False, None),
    ("render-out-dir-file", ["render", "r.json", "--out-dir", "pic.png"], [], False, None),
    ("render-no-recipe", ["render"], [], False, None),
    ("render-missing", ["render", "nope.json"], [], True, None),
    ("render-bad-json", ["render", "bad.json"], [], False, put("bad.json", b"{\"generator\": ")),
    ("render-not-object", ["render", "list.json"], [], False, put("list.json", b"[1, 2]")),
    ("render-no-data-dir", ["render", "d.json", "--data-dir", "elsewhere"], [], True, None),
    ("record-no-manifest", ["record", "s.json"], [], False, None),
    ("record-no-output", ["record", "s.json", "a.json", "--manifest", "out/m.json"], [], False, None),
    ("record-input-elsewhere", ["record", "ra.json", "--manifest", "out/m.json"], [], False, "RECORD"),
    ("record", ["record", "s.json", "ra.json", "rm.json", "--manifest", "new.json"],
     ["new.json", "s.svg", "anim/ra.gif", "rm.mid"], False, "RECORD"),
    ("record-again", ["record", "s.json", "--manifest", "manifest.json"], ["manifest.json", "s.svg"], False, None),
    ("verify", ["verify"] + M, [], False, None),
    ("verify-strict-json", ["verify", "--strict", "--json"] + M, [], False, None),
    ("verify-only", ["verify", "img/one.svg", "nope.png"] + M, [], False, None),
    ("verify-default-missing", ["verify"], [], True, None),
    ("verify-changed", ["verify", "--strict"] + M, [], False, drop("m.mid")),
    ("alt", ["alt"] + M, [], False, None),
    ("alt-json", ["alt", "--json"] + M, [], False, None),
    ("cvd", ["cvd"] + M, [], False, None),
    ("cvd-json", ["cvd", "--json", "--min", "0.5", "--share", "0"] + M, [], False, None),
    ("cvd-bad-min", ["cvd", "--min", "2"] + M, [], False, None),
    ("cvd-min-not-float", ["cvd", "--min", "x"] + M, [], False, None),
    ("crate", ["crate", "--date", "2026-12-21", "--license", "CC-BY-4.0", "--author",
               "https://orcid.org/0000-0002-1825-0097", "--name", "Test crate"] + M, ["ro-crate-metadata.json"],
     False, None),
    ("crate-plain", ["crate", "--date", "2026-01-31", "--author", "A. N. Author"] + M, ["ro-crate-metadata.json"],
     False, None),
    ("crate-bad-date", ["crate", "--date", "2026-02-30"] + M, [], False, None),
    ("crate-basic-date", ["crate", "--date", "20260131"] + M, [], False, None),
    ("crate-week-date", ["crate", "--date=2026-W05-6"] + M, [], False, None),
    ("crate-bad-license", ["crate", "--date", "2026-02-03", "--license", "not a licence"] + M, [], False, None),
    ("crate-missing-file", ["crate", "--date", "2026-02-03"] + M, [], False, drop("img/one.png")),
    ("crate-changed-input", ["crate", "--date", "2026-02-03"] + M, [], False, put("g-mod3.circuit", b"x\n")),
    ("palette", ["palette", "pic.png", "--k", "4"], [], False, None),
    ("palette-median", ["palette", "pic.png", "--k", "5", "--method", "median-cut", "--size", "8", "--name", "mine",
                        "--out", "p.json"], ["p.json"], False, None),
    ("palette-k-range", ["palette", "pic.png", "--k", "1"], [], False, None),
    ("palette-k-not-int", ["palette", "pic.png", "--k", "x"], [], False, None),
    ("palette-no-k", ["palette", "pic.png"], [], False, None),
    ("palette-bad-method", ["palette", "pic.png", "--k", "3", "--method", "best"], [], False, None),
    ("palette-not-image", ["palette", "r.json", "--k", "3"], [], False, None),
    ("palette-missing", ["palette", "nope.png", "--k", "3"], [], True, None),
    ("edit", ["edit", "r.json", "--set", "seed=7", "--set", "size=[8, 6]"], ["r.json"], False, None),
    ("edit-out", ["edit", "s.json", "--set", "seed=new seed", "--out", "e.json"], ["e.json", "s.json"], False, None),
    ("edit-bad-pair", ["edit", "r.json", "--set", "seed"], [], False, None),
    ("edit-invalid", ["edit", "r.json", "--set", "size=[0, 0]"], ["r.json"], False, None),
    ("edit-index", ["edit", "r.json", "--set", "size.5=1"], [], False, None),
    ("edit-not-int", ["edit", "r.json", "--set", "size.x=1"], [], False, None),
    ("edit-into-string", ["edit", "r.json", "--set", "seed.x=1"], [], False, None),
    ("edit-no-set", ["edit", "r.json"], [], False, None),
    ("export-csv", ["export", "r.json", "--out", "o.csv"], ["o.csv"], False, None),
    ("export-npy", ["export", "s.json", "--out", "o.npy"], ["o.npy"], False, None),
    ("export-ppm", ["export", "r.json", "--out", "deep/o.ppm"], ["deep/o.ppm"], False, None),
    ("export-txt", ["export", "d.json", "--out", "o.txt"], ["o.txt"], False, None),
    ("export-tex", ["export", "r.json", "--out", "o.tex"], ["o.tex"], False, None),
    ("export-clear-ppm", ["export", "c.json", "--out", "o.ppm"], ["o.ppm"], False, put("c.json", lines(CLEAR))),
    ("export-clear-csv", ["export", "c.json", "--out", "o.csv"], ["o.csv"], False, put("c.json", lines(CLEAR))),
    ("export-clear-tex", ["export", "c.json", "--out", "o.tex"], ["o.tex"], False, put("c.json", lines(CLEAR))),
    ("export-odd", ["export", "r.json", "--out", "o.xlsx"], [], False, None),
    ("export-bare", ["export", "r.json", "--out", "o"], [], False, None),
    ("export-animation", ["export", "a.json", "--out", "o.csv"], [], False, None),
    ("export-music", ["export", "m.json", "--out", "o.csv"], [], False, None),
    ("export-no-out", ["export", "r.json"], [], False, None),
    ("bundle", ["bundle", "r.json", "--out", "f.pyz"], ["f.pyz"], False, None),
    ("bundle-data", ["bundle", "d.json", "--out", "f.pyz"], ["f.pyz"], False, None),
    ("bundle-music", ["bundle", "m.json", "--out", "deep/f.pyz"], ["deep/f.pyz"], False, None),
    ("bundle-invalid", ["bundle", "bad.json", "--out", "f.pyz"], [], False, put("bad.json", lines(dict(ULAM, size=[0, 1])))),
    ("bundle-no-out", ["bundle", "r.json"], [], False, None),
    ("table", ["render", "t.json"], ["t.svg"], False,
     puts({"t.json": lines(dict(CHART, output="t.svg")), "t.csv": TABLE})),
    ("table-false-claim", ["render", "t.json"], [], False,
     puts({"t.json": lines(dict(CHART, params={"x": "t", "y": "ms", "claims": "max(ms)<900"})), "t.csv": TABLE})),
    ("bytes", ["render", "b.json"], ["b.svg"], False,
     puts({"b.json": lines({"generator": "data.bytes", "seed": "s", "palette": "sci", "size": [16, 16], "output": "b.svg",
                            "input": {"path": "k.bin", "format": "raw"}, "params": {"claims": "size=64;repeats=0"}}),
           "k.bin": bytes(range(64))})),
    ("selftest", ["selftest"], [], False, None),
    ("selftest-gallery", ["selftest", "--gallery", "manifest.json"], [], False, None),
    ("selftest-gallery-bad", ["selftest", "--gallery", "manifest.json"], [], False, drop("m.mid")),
]


def run(folder, argv, given=None):
    p = subprocess.run([sys.executable, "-m", "exactfig"] + argv, cwd=folder, capture_output=True, input=given or b"",
                       env=dict(os.environ, PYTHONPATH=ROOT, PYTHONIOENCODING="utf-8", COLUMNS="80"))
    base = os.path.realpath(folder)
    clean = lambda b: b.decode("utf-8").replace(base, "<BASE>")  # noqa: E731
    return clean(p.stdout), clean(p.stderr), p.returncode


def case(root, start, first, recipes, name, argv, after, posix, prep, given=None):
    """One line of the fixture."""
    folder = os.path.join(root, "case-" + name)
    shutil.copytree(start, folder)
    if prep == "RECORD":
        for fn, src, out in (("ra.json", "anim/a.gif", "anim/ra.gif"), ("rm.json", "m.mid", "rm.mid")):
            with open(os.path.join(folder, fn), "w", encoding="utf-8") as fh:
                json.dump(dict(recipes[src], output=out), fh)
    elif prep:
        prep(folder)
    files = snapshot(folder)
    line = {"case": name, "removed": sorted(set(first) - set(files)), "put": {k: v for k, v in files.items() if first.get(k) != v},
            "argv": argv}
    if given is not None:
        line["in"] = base64.b64encode(given).decode()
    line["out"], line["err"], line["code"] = run(folder, argv, given)
    line["after"] = {}
    for rel in after:
        p = os.path.join(folder, rel)
        if os.path.exists(p):
            with open(p, "rb") as fh:
                line["after"][rel] = base64.b64encode(fh.read()).decode()
        elif line["code"] == 0:
            raise SystemExit(f"{name}: {rel} was not written")
    line["posix"] = posix
    return json.dumps(line, ensure_ascii=False)


def main():
    recipes = pick()
    todo = [(*c, None) for c in CASES] + [(n, ["stream"] + more, after, False, prep, given) for n, given, more, after, prep in STREAMS]
    with tempfile.TemporaryDirectory() as root, ThreadPoolExecutor(4) as pool:
        start = pristine(root, recipes)
        first = snapshot(start)
        out = [json.dumps({"pristine": first})] + list(pool.map(lambda c: case(root, start, first, recipes, *c), todo))
    with open(os.path.join(FIXTURES, "cli.txt"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(out) + "\n")
    print(f"cli.txt: {len(out) - 1} cases")


if __name__ == "__main__":
    main()
