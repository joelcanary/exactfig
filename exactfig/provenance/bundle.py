"""
One file that redraws a figure / un solo fichero que redibuja una figura.

`exactfig bundle RECIPE.json --out FIGURE.pyz` writes a Python zip application with the recipe, the data files it pins and
the part of exactfig that draws it: the core and the recipe's own generators; every other generator is left out. Anyone with
Python 3.10 or later runs

    python FIGURE.pyz [FOLDER]

with nothing to install: the figure is drawn again, its pixels (frames, bytes) are compared with the hash recorded in the
bundle, and the file is written in FOLDER. The exit code is 0 when they are the same and 1 when they are not.

The archive is stored without compression, its names sorted and its dates fixed, so the same recipe gives the same bundle
byte for byte, whichever port of exactfig writes it.
"""
from __future__ import annotations

import json
import os
import struct
import zlib

from .. import __version__, registry
from ..render import canonical, container_of, image_container, normalize, output_name, render

EXTENSIONS = {"image": ".png", "animation": ".gif", "midi": ".mid"}
LEFT_OUT = '"""Left out of this bundle: its recipe does not use it."""\n\n\ndef __getattr__(name):\n    return ()\n'
# what no recipe needs: the command line, the manifests and the self-test
UNUSED = ("__main__.py", "cli.py", "selftest.py", "stream.py", "provenance/__init__.py", "provenance/bundle.py",
          "provenance/crate.py")
# generator modules that the registry, the renderer or the alternative texts read whatever the recipe is
SHARED = ("forge/__init__.py", "forge/annotate.py", "forge/circuit.py", "forge/coloring.py", "forge/describe.py",
          "music/__init__.py", "music/sources.py", "music/theory.py")
MAIN = '''"""Draws the figure again, compares it with the recorded hash and writes it: python FIGURE.pyz [FOLDER]"""
import json
import os
import sys
import tempfile
import zipfile


def main():
    here = os.path.dirname(os.path.abspath(__file__))
    folder = sys.argv[1] if len(sys.argv) > 1 else "."
    with tempfile.TemporaryDirectory() as tmp:
        with zipfile.ZipFile(here) as z:
            z.extractall(tmp)
        sys.path.insert(0, tmp)
        from exactfig.render import render
        with open(os.path.join(tmp, "figure.json"), encoding="utf-8") as fh:
            fig = json.load(fh)
        out = render(fig["recipe"], os.path.join(tmp, "data"), fig["container"])
    path = os.path.join(folder, fig["file"])
    os.makedirs(folder, exist_ok=True)
    with open(path, "wb") as fh:
        fh.write(out.data)
    same = out.content_sha256 == fig["content_sha256"]
    print(path + ": " + ("identical to the recorded figure" if same else "DIFFERENT from the recorded figure"))
    return 0 if same else 1


if __name__ == "__main__":
    sys.exit(main())
'''


def generators(recipe: dict) -> list[str]:
    """The names of the generators of a normal-form recipe, its layers' included."""
    return sorted({recipe["generator"]} | {layer["generator"] for layer in recipe.get("layers", [])})


def _sources(names: list[str]) -> dict[str, bytes]:
    """The package's modules by path: whole when these generators need them, a stub when they are of other generators."""
    keep = set(SHARED)
    for name in names:
        keep |= set(registry.get(name).modules)
    out = {}
    for dirpath, dirs, files in os.walk(registry.PKG):
        dirs[:] = [d for d in dirs if d != "__pycache__"]
        for f in files:
            rel = os.path.relpath(os.path.join(dirpath, f), registry.PKG).replace(os.sep, "/")
            if not f.endswith(".py") or rel in UNUSED:
                continue
            if rel.split("/")[0] in ("forge", "music") and not keep & {rel, rel.split("/")[0]}:
                out["exactfig/" + rel] = LEFT_OUT.encode()
                continue
            with open(os.path.join(dirpath, f), "rb") as fh:
                out["exactfig/" + rel] = fh.read().replace(b"\r\n", b"\n")
    return out


def _zip(files: dict[str, bytes]) -> bytes:
    """A zip archive of the files, sorted by name, stored, dated 1980-01-01 (the format's first day)."""
    body, index = b"", b""
    for name in sorted(files):
        data, raw = files[name], name.encode("utf-8")
        common = struct.pack("<HHHHHIIIHH", 20, 0x800, 0, 0, 0x21, zlib.crc32(data), len(data), len(data), len(raw), 0)
        index += (b"PK\x01\x02" + struct.pack("<H", 20) + common + struct.pack("<HHHII", 0, 0, 0, 0, len(body)) + raw)
        body += b"PK\x03\x04" + common + raw + data
    end = struct.pack("<HHHHIIH", 0, 0, len(files), len(files), len(index), len(body), 0)
    return body + index + b"PK\x05\x06" + end


def build(recipe: dict, base: str, stem: str) -> bytes:
    """The bundle of a recipe whose data files are under `base`; `stem` names the figure when the recipe has no output."""
    out = render(recipe, base)
    normal = normalize(recipe, base)
    if "output" in recipe:
        file = output_name(recipe["output"], out.kind).rsplit("/", 1)[-1]
    else:
        file = stem + EXTENSIONS[out.kind]
    container = {"image": image_container, "animation": container_of, "midi": lambda _: None}[out.kind](recipe.get("output"))
    figure = {"file": file, "container": container, "content_sha256": out.content_sha256, "exactfig": __version__,
              "alt": out.alt, "recipe": json.loads(canonical(normal))}
    files = _sources(generators(normal))
    files["__main__.py"] = MAIN.encode()
    files["figure.json"] = canonical(figure) + b"\n"
    for item in out.inputs or []:
        with open(os.path.join(base, item["path"]), "rb") as fh:
            files["data/" + item["path"]] = fh.read()
    return _zip(files)
