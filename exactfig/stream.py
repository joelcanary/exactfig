"""
Recipes in, figures out, one line at a time / recetas por una tubería, figuras según llegan.

`exactfig stream` reads JSON Lines from its standard input and writes one JSON line per recipe to its standard output as soon
as that figure is on disk, so any program in any language can drive it: a simulation, a sensor, a proof assistant, a
procedural generator, a shell pipe. Each input line is a recipe, or an object

    {"name": "t0042", "recipe": {…}, "data": "1 2 3\\n4 5 6\\n"}

where `name` (optional) names the output file and `data` (optional) is the text of the recipe's input file: it is written
beside the figure as NAME.FORMAT and pinned by its SHA-256 like any other input, so every figure of a stream can be recorded
and verified later. The answer to line k is

    {"line": k, "name": …, "ok": true, "file": …, "content_sha256": …, "input": {…}, "alt": …}
    {"line": k, "name": …, "ok": false, "error": "why"}

A recipe that fails does not stop the stream; the exit code is 1 when any failed.
"""
from __future__ import annotations

import json
import os
import re

from .data import io as dataio
from .render import image_container, render

MAX_LINE = 64 * 1024 * 1024
BINARY = ("fits", "npy", "png")                        # formats whose bytes are not text
_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,63}")


def _job(text: str, k: int) -> tuple[str, dict, str | None]:
    """(name, recipe, data text or None) of input line k."""
    obj = dataio.parse_json(text, f"line {k}", ValueError)
    if not isinstance(obj, dict):
        raise ValueError(f"line {k}: a line is a recipe or {{\"name\", \"recipe\", \"data\"}}, a JSON object")
    if "recipe" not in obj:
        return f"{k:06d}", obj, None
    unknown = sorted(set(obj) - {"name", "recipe", "data"})
    if unknown:
        raise ValueError(f"line {k}: unknown keys {ascii(unknown)} (known: name, recipe, data)")
    name, recipe, data = obj.get("name", f"{k:06d}"), obj["recipe"], obj.get("data")
    if not isinstance(name, str) or not _NAME.fullmatch(name):
        raise ValueError(f"line {k}: a name has 1 to 64 letters, digits, '.', '-' or '_' and starts with a letter or digit")
    if not isinstance(recipe, dict):
        raise ValueError(f"line {k}: recipe must be a JSON object")
    if data is not None and not isinstance(data, str):
        raise ValueError(f"line {k}: data must be a string, the text of the input file")
    return name, recipe, data


def _with_data(recipe: dict, name: str, data: str, out_dir: str) -> dict:
    """Write `data` beside the figure and return the recipe reading it."""
    inp = recipe.get("input")
    fmt = inp.get("format") if isinstance(inp, dict) else None
    if not isinstance(fmt, str) or set(inp) != {"format"}:
        raise ValueError("a recipe with data needs \"input\": {\"format\": …} and no path (the stream writes the file)")
    if fmt in BINARY or not any(fmt in formats for formats in dataio.FORMATS.values()):
        raise ValueError(f"data cannot be given as text in the format {ascii(fmt)}: write the file and give its path")
    with open(os.path.join(out_dir, f"{name}.{fmt}"), "w", encoding="utf-8", newline="") as fh:
        fh.write(data)
    return dict(recipe, input={"path": f"{name}.{fmt}", "format": fmt})


def _answer(raw: bytes, k: int, out_dir: str, data_dir: str, seen: dict[str, int]) -> dict:
    name = None
    try:
        name, recipe, data = _job(dataio.decode_text(raw, f"line {k}"), k)
        first = seen.setdefault(name.lower(), k)               # a file system may not tell A from a
        if first != k:
            raise ValueError(f"line {k}: the name {name} is already that of line {first}")
        if data is not None:
            recipe = _with_data(recipe, name, data, out_dir)
        out = render(recipe, data_dir if data is None else out_dir)
        if out.kind == "image":
            ext = "." + image_container(recipe.get("output"))
        elif out.kind == "animation":
            ext = ".gif" if out.data[:3] == b"GIF" else ".png"
        else:
            ext = ".mid"
        with open(os.path.join(out_dir, name + ext), "wb") as fh:
            fh.write(out.data)
    except OSError as ex:
        why = f"{ex.filename}: {ex.strerror.lower()}" if ex.filename is not None and ex.strerror else str(ex)
        return {"line": k, "name": name, "ok": False, "error": why}
    except ValueError as ex:
        return {"line": k, "name": name, "ok": False, "error": str(ex)}
    done = {"line": k, "name": name, "ok": True, "file": name + ext, "content_sha256": out.content_sha256}
    if out.inputs:
        done["input"] = {key: out.inputs[0][key] for key in ("path", "format", "sha256")}
    done["alt"] = out.alt
    return done


def run(src, dst, out_dir: str, data_dir: str) -> int:
    """Answer every line of the binary stream `src` on the text stream `dst`, each flushed at once; blank lines are
    skipped. 0 when every recipe was drawn, 1 when one failed."""
    if os.path.exists(out_dir) and not os.path.isdir(out_dir):
        raise ValueError(f"--out-dir {ascii(out_dir)} is a file, not a folder")
    os.makedirs(out_dir, exist_ok=True)
    seen: dict[str, int] = {}
    k = failed = 0
    while raw := src.readline(MAX_LINE + 1):
        k += 1
        if len(raw) > MAX_LINE:
            raise ValueError(f"line {k} is longer than {MAX_LINE} bytes: write the data to a file and give its path")
        if not raw.strip():
            continue
        done = _answer(raw, k, out_dir, data_dir, seen)
        failed += not done["ok"]
        dst.write(json.dumps(done, ensure_ascii=False) + "\n")
        dst.flush()
    return 1 if failed else 0
