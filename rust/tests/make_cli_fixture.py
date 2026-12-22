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
"removed": [path], "put": {path: base64}, "argv", "out", "err", "code", "after": {path: base64}, "posix"}: the case's
folder is the starting one without "removed" and with "put". The folder's absolute path is written <BASE>.

Run from the repository root (after make_entry_fixture.py):  python rust/tests/make_cli_fixture.py
"""
import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile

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


M = ["--manifest", "manifest.json"]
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
    ("selftest", ["selftest"], [], False, None),
    ("selftest-gallery", ["selftest", "--gallery", "manifest.json"], [], False, None),
    ("selftest-gallery-bad", ["selftest", "--gallery", "manifest.json"], [], False, drop("m.mid")),
]


def run(folder, argv):
    p = subprocess.run([sys.executable, "-m", "exactfig"] + argv, cwd=folder, capture_output=True,
                       env=dict(os.environ, PYTHONPATH=ROOT, PYTHONIOENCODING="utf-8", COLUMNS="80"))
    base = os.path.realpath(folder)
    clean = lambda b: b.decode("utf-8").replace(base, "<BASE>")  # noqa: E731
    return clean(p.stdout), clean(p.stderr), p.returncode


def main():
    recipes = pick()
    lines = []
    with tempfile.TemporaryDirectory() as root:
        start = pristine(root, recipes)
        first = snapshot(start)
        lines.append(json.dumps({"pristine": first}))
        for name, argv, after, posix, prep in CASES:
            folder = os.path.join(root, "case-" + name)
            shutil.copytree(start, folder)
            if prep == "RECORD":
                for fn, src, out in (("ra.json", "anim/a.gif", "anim/ra.gif"), ("rm.json", "m.mid", "rm.mid")):
                    with open(os.path.join(folder, fn), "w", encoding="utf-8") as fh:
                        json.dump(dict(recipes[src], output=out), fh)
            elif prep:
                prep(folder)
            files = snapshot(folder)
            removed = sorted(set(first) - set(files))
            changed = {k: v for k, v in files.items() if first.get(k) != v}
            out, err, code = run(folder, argv)
            done = {}
            for rel in after:
                p = os.path.join(folder, rel)
                if os.path.exists(p):
                    with open(p, "rb") as fh:
                        done[rel] = base64.b64encode(fh.read()).decode()
            lines.append(json.dumps({"case": name, "removed": removed, "put": changed, "argv": argv, "out": out, "err": err, "code": code,
                                     "after": done, "posix": posix}, ensure_ascii=False))
            print(f"{name:24} {code}  {err.splitlines()[-1][:70] if err else ''}")
    with open(os.path.join(FIXTURES, "cli.txt"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    print(f"cli.txt: {len(lines) - 1} cases")


if __name__ == "__main__":
    main()
