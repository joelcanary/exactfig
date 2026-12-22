"""Write rust/tests/fixtures/verify.txt: what `verify` reports (exactfig.provenance.main_verify, the Python oracle) on a
small manifest of every kind of file and on altered copies of it. rust/tests/verify_oracle.rs writes each case's files
to a folder, runs the crate's verify on it and must print the same report, character for character, with the same
exit status, or refuse with the same message.

The manifest records six assets drawn from the render fixtures (the smallest of each kind): a PNG image, the same
image as SVG, a GIF and an APNG animation, a MIDI piece and an image that reads a data file. Each case changes one
thing: a pixel, a colour outside the palette, partial alpha, the compression, a truncated or missing file, the size,
the recipe with or without its hash, the generator's version or source hash, the alternative text, the recorded
content hash, the SVG's embedded provenance, a GIF delay or frame, a MIDI byte, the input file, the manifest's digest,
or the manifest itself. Each case is verified four ways (text or JSON, with and without --strict), and some with
--only.

Each line is a JSON object {"case", "files": {path: base64}, "runs": [{"strict", "json", "only", "out", "err",
"code"}]}; the manifest is case/manifest.json and absolute paths in messages are written <BASE>.

It also writes fixtures/record.txt (see record_fixture), for rust/tests/record_oracle.rs.

Run from the repository root:  python rust/tests/make_verify_fixture.py
"""
import base64
import contextlib
import io
import json
import os
import shutil
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", ".."))
sys.path.insert(0, ROOT)
from exactfig import provenance  # noqa: E402
from exactfig.pixel import png  # noqa: E402

FIXTURES = os.path.join(ROOT, "rust", "tests", "fixtures")
DATA = os.path.join(FIXTURES, "data")


def pick():
    """The smallest recipe of each kind in entry.txt, with an output name."""
    best = {}
    with open(os.path.join(FIXTURES, "entry.txt"), encoding="utf-8") as fh:
        for line in fh.read().splitlines():
            _, rec, e = line.split("\t")
            e = json.loads(e)
            o = e["output"]
            if e["kind"] == "midi":
                key, cost = "midi", o["bytes"]
            elif e["kind"] == "animation":
                key, cost = "anim", o["width"] * o["height"] * o["frames"]
            elif "inputs" in e:
                key, cost = "data", o["width"] * o["height"]
            else:
                key, cost = "image", o["width"] * o["height"]
            if cost >= 4 and (key not in best or cost < best[key][0]):
                best[key] = (cost, json.loads(rec))
    out = {}
    for key, name in (("image", "img/one.png"), ("image", "img/one.svg"), ("anim", "anim/a.gif"),
                      ("anim", "anim/b.png"), ("midi", "m.mid"), ("data", "data/d.png")):
        r = dict(best[key][1], output=name)
        out[name] = r
    return out


def build(folder, recipes):
    """Record the recipes into folder/manifest.json (input files copied under the folder first)."""
    os.makedirs(folder)
    files = []
    for k, (name, r) in enumerate(sorted(recipes.items())):
        if "input" in r:
            src = os.path.join(DATA, r["input"]["path"])
            os.makedirs(os.path.dirname(os.path.join(folder, r["input"]["path"])) or folder, exist_ok=True)
            shutil.copyfile(src, os.path.join(folder, r["input"]["path"]))
        p = os.path.join(folder, f"recipe{k}.json")
        with open(p, "w", encoding="utf-8") as fh:
            json.dump(r, fh)
        files.append(p)
    provenance.record(files, os.path.join(folder, "manifest.json"), log=lambda *_: None)
    for p in files:
        os.remove(p)


def man_edit(f):
    """A case that edits the manifest's JSON with f(manifest) (no digest recomputed unless f does)."""
    def go(folder):
        p = os.path.join(folder, "manifest.json")
        with open(p, encoding="utf-8") as fh:
            m = json.load(fh)
        f(m)
        with open(p, "w", encoding="utf-8") as fh:
            json.dump(m, fh, ensure_ascii=False, indent=1)
    return go


def redigest(m):
    m["manifest_sha256"] = provenance.sha256(provenance.canonical(m["assets"]))


def file_edit(rel, f):
    def go(folder):
        p = os.path.join(folder, rel)
        with open(p, "rb") as fh:
            data = fh.read()
        data = f(data)
        if data is None:
            os.remove(p)
        else:
            with open(p, "wb") as fh:
                fh.write(data)
    return go


def png_pixels(f):
    def g(data):
        w, h, rgba = png.decode(data)
        rgba = bytearray(rgba)
        w2, h2, rgba = f(w, h, rgba)
        return png.encode_rgba(w2, h2, bytes(rgba))
    return g


def set_px(i, rgba_px):
    def f(w, h, rgba):
        rgba[4 * i:4 * i + 4] = bytes(rgba_px)
        return w, h, rgba
    return f


def other_palette_colour(folder):
    with open(os.path.join(folder, "manifest.json"), encoding="utf-8") as fh:
        e = json.load(fh)["assets"]["img/one.png"]
    rgba = png.decode(open(os.path.join(folder, "img/one.png"), "rb").read())[2]
    here = rgba[0:3].hex()
    for c in e["palette"]:
        if c[1:] != here:
            return [int(c[k:k + 2], 16) for k in (1, 3, 5)] + [255]
    raise SystemExit("a one-colour palette")


def recolour(folder):
    file_edit("img/one.png", png_pixels(set_px(0, other_palette_colour(folder))))(folder)


def gif_delay(data):
    i = data.index(b"\x21\xf9\x04")
    return data[:i + 4] + bytes([(data[i + 4] + 7) % 256]) + data[i + 5:]


def svg_text(old, new):
    def f(data):
        t = data.decode()
        assert old in t, old
        return t.replace(old, new, 1).encode()
    return f


def CASES(recipes):
    d = recipes["data/d.png"]["input"]["path"]
    return {
        "clean": None,
        "png-pixel": recolour,
        "png-off-palette": file_edit("img/one.png", png_pixels(set_px(0, [1, 2, 3, 255]))),
        "png-alpha": file_edit("img/one.png", png_pixels(set_px(0, [1, 2, 3, 77]))),
        "png-recompressed": file_edit("img/one.png", lambda b: png.encode_rgba(*png.decode(b)) + b""),
        "png-truncated": file_edit("img/one.png", lambda b: b[:len(b) // 2]),
        "png-missing": file_edit("img/one.png", lambda b: None),
        "png-bigger": file_edit("img/one.png", png_pixels(lambda w, h, rgba: (w + 1, h, bytes(4 * (w + 1) * h)))),
        "png-garbage": file_edit("img/one.png", lambda b: b"not a png at all"),
        "recipe-edited": man_edit(lambda m: m["assets"]["img/one.png"]["recipe"].update(seed="other")),
        "recipe-edited-rehashed": man_edit(lambda m: (
            m["assets"]["img/one.png"]["recipe"].update(seed="other"),
            m["assets"]["img/one.png"].update(recipe_sha256=provenance.sha256(provenance.canonical(
                m["assets"]["img/one.png"]["recipe"]))), redigest(m))),
        "recipe-not-normal": man_edit(lambda m: (
            m["assets"]["img/one.png"]["recipe"].update(extra=1),
            m["assets"]["img/one.png"].update(recipe_sha256=provenance.sha256(provenance.canonical(
                m["assets"]["img/one.png"]["recipe"]))), redigest(m))),
        "generator-version": man_edit(lambda m: (m["assets"]["img/one.png"]["generator"].update(version="0.0.1"),
                                                 redigest(m))),
        "generator-code": man_edit(lambda m: (m["assets"]["anim/a.gif"]["generator"].update(code_sha256="0" * 64),
                                              redigest(m))),
        "alt-changed": man_edit(lambda m: (m["assets"]["m.mid"].update(alt="something else"), redigest(m))),
        "content-changed": man_edit(lambda m: (m["assets"]["img/one.png"]["output"].update(
            content_sha256="f" * 64), redigest(m))),
        "file-hash-changed": man_edit(lambda m: (m["assets"]["anim/b.png"]["output"].update(file_sha256="e" * 64),
                                                 redigest(m))),
        "digest-only": man_edit(lambda m: m.update(manifest_sha256="0" * 64)),
        "svg-provenance": file_edit("img/one.svg", svg_text('"recipe_sha256":"', '"recipe_sha256":"0')),
        "svg-content-hash": file_edit("img/one.svg", svg_text('"content_sha256":"', '"content_sha256":"1')),
        "svg-broken": file_edit("img/one.svg", lambda b: b[:len(b) // 3]),
        "gif-delay": file_edit("anim/a.gif", gif_delay),
        "gif-truncated": file_edit("anim/a.gif", lambda b: b[:len(b) - 5]),
        "apng-byte": file_edit("anim/b.png", lambda b: b[:60] + bytes([b[60] ^ 1]) + b[61:]),
        "midi-byte": file_edit("m.mid", lambda b: b[:30] + bytes([b[30] ^ 4]) + b[31:]),
        "midi-short": file_edit("m.mid", lambda b: b[:-3]),
        "input-changed": file_edit(d, lambda b: b + b"\n"),
        "input-missing": file_edit(d, lambda b: None),
        "manifest-damaged": man_edit(lambda m: m.update(assets=[1, 2])),
        "manifest-format": man_edit(lambda m: m.update(format="other/1")),
        "manifest-gone": lambda folder: os.remove(os.path.join(folder, "manifest.json")),
    }


def snapshot(folder):
    out = {}
    for dirpath, _, names in os.walk(folder):
        for n in names:
            p = os.path.join(dirpath, n)
            rel = os.path.relpath(p, os.path.dirname(folder)).replace(os.sep, "/")
            out[rel] = base64.b64encode(open(p, "rb").read()).decode()
    return dict(sorted(out.items()))


def run(tmp, folder, strict, as_json, only):
    buf = io.StringIO()
    cwd = os.getcwd()
    os.chdir(tmp)
    try:
        with contextlib.redirect_stdout(buf):
            code = provenance.main_verify("case/manifest.json", strict, as_json, only)
        err = None
    except ValueError as ex:
        code, err = None, str(ex)
    finally:
        os.chdir(cwd)
    clean = lambda t: None if t is None else t.replace(os.path.realpath(folder), "<BASE>")
    return {"strict": strict, "json": as_json, "only": only, "out": clean(buf.getvalue()) if err is None else None,
            "err": clean(err), "code": code}


def record_fixture(recipes):
    """fixtures/record.txt: a sequence of `record` calls and the manifest and log after each one. Step 1 records every
    recipe; then one recipe is recorded again changed (a new seed), unchanged, changed back, and 22 more times with new
    seeds so that its history fills to MAX_HISTORY; a final step records a recipe that fails."""
    steps = [sorted(recipes)]
    seeds = ["x", "x", None] + [f"s{k}" for k in range(22)]
    for sd in seeds:
        steps.append([("img/one.svg", sd)])
    out = {"recipes": recipes, "inputs": {}, "steps": [], "manifests": [], "logs": [], "errors": []}
    for r in recipes.values():
        if "input" in r:
            p = r["input"]["path"]
            out["inputs"][p] = base64.b64encode(open(os.path.join(DATA, p), "rb").read()).decode()
    with tempfile.TemporaryDirectory() as root:
        folder = os.path.join(root, "case")
        os.makedirs(folder)
        for p, b in out["inputs"].items():
            with open(os.path.join(folder, p), "wb") as fh:
                fh.write(base64.b64decode(b))
        for step in steps + [[("bad", None)]]:
            names = []
            for k, item in enumerate(step):
                name, seed = (item, None) if isinstance(item, str) else item
                r = dict(recipes.get(name, {"generator": "no.such", "output": "x.png"}))
                if seed is not None:
                    r["seed"] = seed
                p = os.path.join(root, f"r{k}.json")
                with open(p, "w", encoding="utf-8") as fh:
                    json.dump(r, fh)
                names.append([f"r{k}.json", r])
            log = []
            cwd = os.getcwd()
            os.chdir(root)
            try:
                provenance.record([n for n, _ in names], "case/manifest.json", log=log.append)
                err = None
            except ValueError as ex:
                err = str(ex)
            finally:
                os.chdir(cwd)
            out["steps"].append([r for _, r in names])
            out["logs"].append(log)
            out["errors"].append(err)
            out["manifests"].append(open(os.path.join(folder, "manifest.json"), encoding="utf-8").read())
    with open(os.path.join(FIXTURES, "record.txt"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write(json.dumps(out, ensure_ascii=False) + "\n")
    hist = json.loads(out["manifests"][-1])["assets"]["img/one.svg"].get("history", [])
    print(f"record.txt: {len(out['steps'])} steps, history {len(hist)}, last error {out['errors'][-1]!r}")


def main():
    recipes = pick()
    record_fixture(recipes)
    lines = []
    with tempfile.TemporaryDirectory() as root:
        pristine = os.path.join(root, "pristine")
        build(pristine, recipes)
        for name, f in CASES(recipes).items():
            tmp = os.path.join(root, name)
            folder = os.path.join(tmp, "case")
            shutil.copytree(pristine, folder)
            if f:
                f(folder)
            runs = [run(tmp, folder, s, j, None) for s in (False, True) for j in (False, True)]
            if name in ("clean", "png-pixel", "digest-only"):
                runs.append(run(tmp, folder, False, False, ["img/one.png", "m.mid"]))
                runs.append(run(tmp, folder, False, False, ["img/one.png", "nope.png", "a"]))
            lines.append(json.dumps({"case": name, "files": snapshot(folder), "runs": runs}, ensure_ascii=False))
            print(f"{name:24} {[r['code'] if r['err'] is None else 'err' for r in runs]}")
    with open(os.path.join(FIXTURES, "verify.txt"), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    print(f"verify.txt: {len(lines)} cases, recipes {sorted((n, r['generator']) for n, r in recipes.items())}")


if __name__ == "__main__":
    main()
