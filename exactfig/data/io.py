"""
Data input in standard formats / entrada de datos en formatos estándar.

Two shapes of data, each from several standard formats, all read with the standard library only:

  grid    a regular 2-D field of numbers (rows from top to bottom)
            .csv / .tsv / .txt   numbers separated by commas, semicolons, tabs or spaces; `#` starts a comment; empty fields,
                                 `nan` and `NA` are missing values
            .pgm                 Netpbm greymap, ASCII (P2) or binary (P5), 8 or 16 bits (big-endian, as the format says)
            .npy                 NumPy array file, format 1.0–3.0, 2-D, C or Fortran order; float16/32/64, signed and
                                 unsigned integers of 1–8 bytes, either byte order, bool (no pickled objects)
            .json                {"values": [[…], …]} or a bare list of rows; `null` is a missing value
  points  scattered samples (x, y, value)
            .csv / .tsv / .txt   three columns, an optional header row of names
            .json                {"points": [[x, y, v], …]} or {"x": […], "y": […], "value": […]}
  image   a true-colour picture to convert to palette pixels (data.image)
            .png                 8-bit grey, grey + alpha, RGB, RGBA or indexed, non-interlaced
            .ppm                 Netpbm pixmap, ASCII (P3) or binary (P6), 8 bits
  frames  a sequence of grids of the same shape (a simulation computed elsewhere, e.g. by a Lean program)
            .json                {"frames": [[[…], …], …]}; any other keys (a "source", a "theorem") are kept as metadata
  patterns a catalogue of cell patterns (e.g. every still life of n cells of a Life-like rule, listed by a search program)
            catalog (any extension, `format` must say so)   one pattern per line, its rows separated by spaces, `O` or `*`
                                 alive and `.` dead, optionally preceded by `WxH:`, which is then checked; `#` or `!`
                                 starts a comment line
  instances instance masks of one image (segmentation): the ground truth and, optionally, a prediction
            instances (a .json file, `format` must say so)  {"width": W, "height": H, "truth": [mask, …],
                                 "prediction": [mask, …], "meta": {"date": "…", …}}; a mask is COCO run-length encoding
                                 {"size": [H, W], "counts": [ …] or "compressed string"} or {"cells": [[x, y], …]}
  triangles right triangles with rational sides (e.g. the triangles of congruent numbers)
            triangles (any extension, `format` must say so)  one per line: `n a b c`, each an integer or a fraction p/q
                                 (legs a, b, hypotenuse c, area n); `#` or `!` starts a comment line
  curves    rational points on the congruent-number curves y² = x³ − n²x (e.g. points that prove a lower bound for the rank)
            ecpoints (any extension, `format` must say so)  one curve per line: `n x1 y1 x2 y2 …`, each an integer or a
                                 fraction p/q, at most 8 points; `#` or `!` starts a comment line
  sequence  terms of an integer sequence
            bfile (any extension, `format` must say so)  the OEIS b-file format: one `n a(n)` per line, `#` comments
  primes    a Pratt certificate: a proof that a number is prime that anyone can check (Lucas's converse of Fermat)
            pratt (any extension, `format` must say so)  one prime per line, `p g q1^e1 q2^e2 …`: a witness g and the
                                 factorisation of p − 1 (`^e` may be left out when e = 1); the first line is the prime the
                                 certificate is for, and every factor q > 2 has a line of its own; `2` alone is allowed;
                                 `#` or `!` starts a comment line
  colorings colourings of 1..n (e.g. a SAT solver's witness that 1..n can be coloured without a monochromatic
            arithmetic progression, or split into sum-free sets)
            coloring (any extension, `format` must say so)  one colouring per line: either one digit per number
                                 (`0112…`, colours 0-9) or numbers separated by spaces or commas; `#` or `!` starts a
                                 comment line
  circuit   a Boolean circuit of two-input gates (a straight-line program), e.g. a smallest circuit found by a search
            circuit (any extension, `format` must say so)  `inputs n` first, then one gate per line `name = op a b`
                                 (a, b are x1..xn or earlier gates; op is and, or, xor, nand, nor, xnor, andnot = a ∧ ¬b,
                                 notand = ¬a ∧ b, ornot = a ∨ ¬b, notor = ¬a ∨ b, or a table t0110 giving op(0,0),
                                 op(0,1), op(1,0), op(1,1)), and `output name` last; `#` or `!` starts a comment line
  proof     a clausal proof that a formula has no solution (the "no" half of a SAT answer), e.g. that 1..n cannot be
            coloured without a monochromatic progression
            lrat (any extension, `format` must say so)  the textual LRAT format of SAT solvers and drat-trim: an added
                                 clause `id lit … 0 hint … 0`, a deletion `id d id … 0`; lines starting with `c` are
                                 comments; binary LRAT is not read
  bounds    a table of exact values and bounds (e.g. the known Ramsey or van der Waerden numbers)
            bounds (any extension, `format` must say so)  rows of cells separated by commas, semicolons or tabs; the
                                 first row is a corner label and the column labels, every other row a row label and its
                                 cells; a cell is an integer `9`, a bound `>170`, `>=171`, `<46`, `<=45` (`≥`, `≤` too), a
                                 range `43..46`, `?` (unknown) or `-` / empty (no such entry); `#` starts a comment
  enclosures  certified balls |z − c| ≤ r around values computed with interval arithmetic
            enclosures (any extension, `format` must say so)  one ball per line, `label, re, im, radius`, separated by
                                 commas, semicolons or tabs; the numbers are exact decimals (`-6.7688`, `3.88e-46`), read
                                 as fractions; the radius is positive; `#` starts a comment

The reader is chosen by `format` or else by the file extension. A file is data, never code: nothing is evaluated, object
arrays are refused, and sizes are capped (`MAX_CELLS`, `MAX_POINTS`, `MAX_BYTES`).

Every number is parsed by Python's `float`/`int`, which round correctly on every platform, so the same file gives the same
doubles everywhere. The recipe pins the file by its SHA-256.
"""
from __future__ import annotations

import hashlib
import json
import math
import os
import re
import struct
from dataclasses import dataclass

from ..forge import bounds as _bounds
from ..forge import enclosures as _enclosures

MAX_BYTES = 64 * 1024 * 1024
MAX_CELLS = 4096 * 4096
MAX_POINTS = 200_000

GRID_FORMATS = ("csv", "pgm", "npy", "json")
POINT_FORMATS = ("csv", "json")
FRAME_FORMATS = ("json",)
IMAGE_FORMATS = ("png", "ppm")
PATTERN_FORMATS = ("catalog",)
BOARD_FORMATS = ("boards",)
BOX_FORMATS = ("boards3d",)
MAX_BOX_SIDE = 64
COLORING_FORMATS = ("coloring",)
INSTANCE_FORMATS = ("instances",)
TRIANGLE_FORMATS = ("triangles",)
CURVE_FORMATS = ("ecpoints",)
MAX_CURVE_POINTS = 8
MAX_CURVES = 64
SEQUENCE_FORMATS = ("bfile",)
PRIME_FORMATS = ("pratt",)
PROOF_FORMATS = ("lrat",)
CIRCUIT_FORMATS = ("circuit",)
BOUNDS_FORMATS = ("bounds",)
ENCLOSURE_FORMATS = ("enclosures",)
MAX_ENCLOSURES = 256
MAX_TABLE_SIDE = 64
MAX_LABEL = 16
MAX_GATES = 100_000
MAX_CIRCUIT_INPUTS = 20      # the check evaluates all 2^n inputs, bit-parallel
GATE_OPS = {"and": "0001", "or": "0111", "xor": "0110", "nand": "1110", "nor": "1000", "xnor": "1001",
            "andnot": "0010", "notand": "0100", "ornot": "1011", "notor": "1101"}
MAX_TERMS = 100_000
MAX_PROOF_STEPS = 2_000_000
MAX_DIGITS = 4000            # below the 4300-digit limit Python 3.11+ (and 3.10.7+) puts on int(str)
MAX_JSON_DEPTH = 64
FORMATS = {"grid": GRID_FORMATS, "points": POINT_FORMATS, "frames": FRAME_FORMATS, "image": IMAGE_FORMATS,
           "patterns": PATTERN_FORMATS, "boards": BOARD_FORMATS, "boxes": BOX_FORMATS, "colorings": COLORING_FORMATS, "instances": INSTANCE_FORMATS,
           "triangles": TRIANGLE_FORMATS, "curves": CURVE_FORMATS, "sequence": SEQUENCE_FORMATS, "primes": PRIME_FORMATS,
           "proof": PROOF_FORMATS, "circuit": CIRCUIT_FORMATS,
           "bounds": BOUNDS_FORMATS, "enclosures": ENCLOSURE_FORMATS}
MAX_INSTANCE_PIXELS = 2048 * 2048
MAX_INSTANCES = 10_000
MAX_COLORING = 5000
MAX_COLORS = 64
MAX_PATTERNS = 100_000
MAX_PATTERN_SIDE = 256
MAX_IMAGE_PIXELS = 4096 * 4096
MAX_FRAMES = 1000
_EXT = {".csv": "csv", ".tsv": "csv", ".txt": "csv", ".pgm": "pgm", ".npy": "npy", ".json": "json", ".png": "png",
        ".ppm": "ppm"}
_MISSING = {"", "nan", "NaN", "NAN", "NA", "na", "null", "None"}


class DataError(ValueError):
    """A data file that cannot be read as asked; the message names the file and the reason."""
    pass


@dataclass
class Grid:
    """`values[y][x]`, y = 0 at the top. Missing values are NaN."""
    width: int
    height: int
    values: list[list[float]]

    def finite(self):
        """The values that are not missing, row by row."""
        for row in self.values:
            for v in row:
                if v == v:
                    yield v

    def describe(self) -> dict:
        vals = list(self.finite())
        return {"shape": [self.height, self.width], "missing": self.width * self.height - len(vals),
                "min": min(vals) if vals else None, "max": max(vals) if vals else None}


@dataclass
class Points:
    """Scattered samples: parallel lists of x, y and value."""
    xs: list[float]
    ys: list[float]
    vs: list[float]

    def __len__(self):
        return len(self.xs)

    def describe(self) -> dict:
        return {"points": len(self.xs), "min": min(self.vs), "max": max(self.vs),
                "x": [min(self.xs), max(self.xs)], "y": [min(self.ys), max(self.ys)]}


def sha256_file(path: str) -> str:
    """Hex SHA-256 of a file's bytes, read in 1 MiB chunks."""
    h = hashlib.sha256()
    with open(path, "rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def format_of(path: str, fmt: str | None = None) -> str:
    """The reader to use: `fmt` if given, else the one for the file's extension."""
    if fmt:
        return fmt
    ext = os.path.splitext(path)[1].lower()
    if ext not in _EXT:
        raise DataError(f"{path}: unknown data format (give 'format', or use one of {', '.join(sorted(_EXT))})")
    return _EXT[ext]


def decode_text(raw: bytes, path: str) -> str:
    """Text of a file: UTF-8 with or without a BOM (Notepad writes one), or UTF-16 with its BOM (what `>` writes in
    Windows PowerShell 5). Anything else is refused with a message that says how to fix it."""
    if raw.startswith((b"\xff\xfe", b"\xfe\xff")):
        try:
            return raw.decode("utf-16")
        except UnicodeDecodeError:
            raise DataError(f"{path}: damaged UTF-16 text; save it as UTF-8") from None
    bom = 3 if raw.startswith(b"\xef\xbb\xbf") else 0
    try:
        return raw[bom:].decode("utf-8")
    except UnicodeDecodeError as ex:
        at = bom + ex.start                        # the position in the file, the BOM counted
        raise DataError(f"{path}: not UTF-8 text (byte {at} is 0x{raw[at]:02x}); save it as UTF-8") from None


def read_text(path: str) -> str:
    """`decode_text` of a file, within the size limit."""
    return decode_text(_read(path), path)


def _json_depth(text: str) -> int:
    """The deepest nesting of [ and { outside strings (scanned before parsing, so that a deep file is refused the same
    way on every Python: json.loads raises RecursionError on some versions and accepts the file on others)."""
    depth = deepest = 0
    in_str = esc = False
    for ch in text:
        if in_str:
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == '"':
                in_str = False
        elif ch == '"':
            in_str = True
        elif ch in "[{":
            depth += 1
            deepest = max(deepest, depth)
        elif ch in "]}":
            depth -= 1
    return deepest


def _open_string(text: str, end: int) -> int:
    """The opening quote of the JSON string still open at `end` (the text before `end` is valid JSON so far)."""
    start, i = -1, 0
    while i < end:
        c = text[i]
        if start < 0:
            if c == '"':
                start = i
        elif c == "\\":
            i += 1
        elif c == '"':
            start = -1
        i += 1
    return start


_ESCAPE = re.compile(r"\\(?:u([0-9a-fA-F]{4})|.)", re.S)
LONE_SURROGATE = "a \\uXXXX escape gives a lone surrogate, which is not a character"


def _lone_surrogate(text: str) -> bool:
    """Whether a \\uXXXX escape of a valid JSON text gives a lone surrogate: a high one not followed at once by a low
    one, or a low one on its own. json.loads keeps it in the string; UTF-8 cannot write it, and Rust cannot hold it."""
    pending = -1                                         # where a high surrogate's escape ends, waiting for its low one
    for m in _ESCAPE.finditer(text):
        u = int(m[1], 16) if m[1] else -1
        if pending >= 0:
            if m.start() == pending and 0xDC00 <= u < 0xE000:
                pending = -1
                continue
            return True
        if 0xD800 <= u < 0xDC00:
            pending = m.end()
        elif 0xDC00 <= u < 0xE000:
            return True
    return pending >= 0


def parse_json(text: str, path: str, error=DataError):
    """json.loads(text), the same on every Python: a file nested more than MAX_JSON_DEPTH deep or with an integer of more
    than MAX_DIGITS digits is refused (json.loads raises RecursionError for the first on some versions, int() refuses
    the second on 3.11+ and takes it before), and a syntax error has the same message everywhere. Raises `error`."""
    if _json_depth(text) > MAX_JSON_DEPTH:
        raise error(f"{path}: JSON nested more than {MAX_JSON_DEPTH} deep")

    def integer(s):
        n = len(s) - s.startswith("-")
        if n > MAX_DIGITS:
            raise error(f"{path}: an integer of {n} digits (at most {MAX_DIGITS})")
        return int(s)

    try:
        obj = json.loads(text, parse_int=integer)
    except json.JSONDecodeError as ex:
        msg, pos = ex.msg, ex.pos
        # Python 3.13 names a trailing comma at the comma ("Illegal trailing comma before end of array"); 3.12 reports
        # the bracket after it ("Expecting value"). The newer message, on every Python.
        closing = {"Expecting value": "]", "Expecting property name enclosed in double quotes": "}"}.get(msg)
        if closing and text[pos:pos + 1] == closing:
            before = text[:pos].rstrip(" \t\n\r")
            if before.endswith(","):
                pos = len(before) - 1
                msg = "Illegal trailing comma before end of " + ("array" if closing == "]" else "object")
        # A \uXXXX escape that ends the text: Python 3.12 calls it invalid (it wants something after the four digits),
        # 3.14 reads it and finds the string unterminated. The newer message, on every Python.
        if (msg == "Invalid \\uXXXX escape" and pos + 5 == len(text) and text[pos] == "u"
                and all(c in "0123456789abcdefABCDEF" for c in text[pos + 1:])):
            msg, pos = "Unterminated string starting at", _open_string(text, pos)
        line = text.count("\n", 0, pos) + 1
        col = pos - text.rfind("\n", 0, pos)
        raise error(f"{path}: not valid JSON ({msg}, line {line}, column {col})") from None
    if "\\u" in text and _lone_surrogate(text):
        raise error(f"{path}: not valid JSON ({LONE_SURROGATE})")
    return obj


def _json(path: str):
    return parse_json(read_text(path), path)


def _read(path: str) -> bytes:
    size = os.path.getsize(path)
    if size > MAX_BYTES:
        raise DataError(f"{path}: {size} bytes is more than the {MAX_BYTES}-byte limit")
    with open(path, "rb") as fh:
        return fh.read()


def _float(t: str):
    """float(t) for ASCII text, else None. float() also reads the decimal digits of every script, and which characters
    are digits depends on the Unicode version of the Python running it (3.14 reads digits that 3.12 refuses), so
    a number is written in ASCII digits, the same for every reader."""
    if not t.isascii():
        return None
    try:
        return float(t)
    except ValueError:
        return None


def _num(tok: str, where: str) -> float:
    t = tok.strip()
    if t in _MISSING:
        return math.nan
    v = _float(t)
    if v is None:
        hint = (" (decimal commas are not read: write 1.5, not 1,5, and separate columns with ';' or tabs only if "
                "the decimals use a point)") if re.search(r"[0-9],[0-9]", t) or re.search(r"[0-9];[0-9]", t) else ""
        raise DataError(f"{where}: {ascii(tok)} is not a number{hint}") from None
    if math.isinf(v):
        raise DataError(f"{where}: infinite value")
    return v


def _check_grid(rows: list[list[float]], path: str) -> Grid:
    if not rows or not rows[0]:
        raise DataError(f"{path}: no data")
    w = len(rows[0])
    for i, r in enumerate(rows):
        if len(r) != w:
            raise DataError(f"{path}: row {i + 1} has {len(r)} values, the first row has {w}")
    if w * len(rows) > MAX_CELLS:
        raise DataError(f"{path}: {w}×{len(rows)} cells is more than the limit of {MAX_CELLS}")
    if not any(v == v for r in rows for v in r):
        raise DataError(f"{path}: every value is missing")
    return Grid(w, len(rows), rows)


# ------------------------------------------------------------------------------------------------ text tables

_SPLIT = re.compile(r"\s*[,;\t]\s*|\s+")


def _table(text: str):
    """Rows of tokens; the separator is the first of `,` `;` tab found in the first data line, else whitespace."""
    lines = [ln.split("#", 1)[0].strip() for ln in text.splitlines()]
    lines = [(i + 1, ln) for i, ln in enumerate(lines) if ln]
    if not lines:
        return []
    first = lines[0][1]
    sep = next((s for s in (",", ";", "\t") if s in first), None)
    out = []
    for n, ln in lines:
        toks = [t.strip() for t in ln.split(sep)] if sep else ln.split()
        out.append((n, toks))
    return out


_LINE_END = re.compile("\r\n|[\n\r\x0b\x0c\x1c\x1d\x1e\x85\u2028\u2029]")    # where str.splitlines() ends a line
_WORD = re.compile(r"\S+")                                                        # a token of str.split()


def _lines(text: str):
    """text.splitlines(), one line at a time."""
    i = 0
    for m in _LINE_END.finditer(text):
        yield text[i:m.start()]
        i = m.end()
    if i < len(text):
        yield text[i:]


def _table_head(text: str, rows: int, cells: int):
    """The first `rows` rows of `_table(text)` as (line number, tokens, number of tokens), read one line at a time; the
    tokens are None when there are more than `cells` of them. A file of millions of short lines is not listed whole,
    nor a line of millions of cells split whole."""
    out, sep = [], None
    for i, ln in enumerate(_lines(text)):
        ln = ln.split("#", 1)[0].strip()
        if not ln:
            continue
        if not out:
            sep = next((s for s in (",", ";", "\t") if s in ln), None)
        if sep:
            k = ln.count(sep) + 1
            toks = [t.strip() for t in ln.split(sep)] if k <= cells else None
        else:
            k = sum(1 for _ in _WORD.finditer(ln))
            toks = ln.split() if k <= cells else None
        out.append((i + 1, toks, k))
        if len(out) == rows:
            break
    return out


def read_grid_csv(path: str) -> Grid:
    """A grid from a delimited text file (comma, semicolon, tab or spaces; '#' comments; empty/nan/NA missing)."""
    text = read_text(path)
    rows = [[_num(t, f"{path}:{n}") for t in toks] for n, toks in _table(text)]
    return _check_grid(rows, path)


def read_points_csv(path: str) -> Points:
    """Scattered points from three delimited columns x, y, value, with an optional header row."""
    text = read_text(path)
    table = _table(text)
    if table and not _is_number(table[0][1][0]):
        table = table[1:]                       # header row of names
    xs, ys, vs = [], [], []
    for n, toks in table:
        if len(toks) != 3:
            raise DataError(f"{path}:{n}: a point needs three columns (x, y, value), found {len(toks)}")
        x, y, v = (_num(t, f"{path}:{n}") for t in toks)
        if x != x or y != y or v != v:
            raise DataError(f"{path}:{n}: a scattered sample cannot have a missing coordinate or value")
        xs.append(x); ys.append(y); vs.append(v)
    return _check_points(xs, ys, vs, path)


def _is_number(tok: str) -> bool:
    t = tok.strip()
    return t in _MISSING or _float(t) is not None


def _check_points(xs, ys, vs, path) -> Points:
    if len(xs) < 3:
        raise DataError(f"{path}: at least 3 points are needed, found {len(xs)}")
    if len(xs) > MAX_POINTS:
        raise DataError(f"{path}: {len(xs)} points is more than the limit of {MAX_POINTS}")
    seen = set()
    for x, y in zip(xs, ys):
        if (x, y) in seen:
            raise DataError(f"{path}: duplicate point ({x!r}, {y!r})")
        seen.add((x, y))
    return Points(xs, ys, vs)


# ------------------------------------------------------------------------------------------------ Netpbm (PGM)

_U64 = 2 ** 64 - 1


def _netpbm_number(digits: bytes) -> tuple[int, str]:
    """A number of a Netpbm header or ASCII raster (ASCII digits): its value, saturated at 2**64 - 1, and its exact text
    without leading zeros, for the messages. int() of the digits refused more than 4300 of them (or what
    PYTHONINTMAXSTRDIGITS says) with its own ValueError, naming neither the file nor the reason."""
    t = digits.lstrip(b"0").decode("ascii") or "0"
    return (min(int(t), _U64) if len(t) <= 20 else _U64), t


def read_pgm(path: str) -> Grid:
    """A grid from a Netpbm greymap, ASCII (P2) or binary (P5), 8 or 16 bits (big-endian)."""
    data = _read(path)
    magic = data[:2]
    if magic not in (b"P2", b"P5"):
        raise DataError(f"{path}: not a PGM file (P2 or P5)")
    pos, head = 2, []
    while len(head) < 3:                         # width, height, maxval; comments run to the end of the line
        while pos < len(data) and data[pos:pos + 1].isspace():
            pos += 1
        if data[pos:pos + 1] == b"#":
            while pos < len(data) and data[pos:pos + 1] not in (b"\n", b"\r"):
                pos += 1
            continue
        start = pos
        while pos < len(data) and data[pos:pos + 1].isdigit():
            pos += 1
        if start == pos:
            raise DataError(f"{path}: bad PGM header")
        head.append(_netpbm_number(data[start:pos]))
    (w, wt), (h, ht), (maxval, _) = head
    if not (w > 0 and h > 0 and 0 < maxval < 65536):
        raise DataError(f"{path}: bad PGM size or maxval")
    if w * h > MAX_CELLS:
        raise DataError(f"{path}: {wt}×{ht} cells is more than the limit of {MAX_CELLS}")
    if magic == b"P5":
        pos += 1                                 # exactly one whitespace byte before the raster
        nb = 1 if maxval < 256 else 2
        raw = data[pos:pos + w * h * nb]
        if len(raw) != w * h * nb:
            raise DataError(f"{path}: the raster is truncated")
        vals = list(raw) if nb == 1 else list(struct.unpack(f">{w * h}H", raw))
    else:
        toks = data[pos:].split()
        if len(toks) < w * h:
            raise DataError(f"{path}: {len(toks)} samples, expected {w * h}")
        for t in toks[:w * h]:
            if not t.isdigit():                  # bytes: ASCII digits only (int() would also take a sign or "_")
                raise DataError(f"{path}: sample {ascii(t.decode('latin-1'))} is not a number")
        vals = [_netpbm_number(t)[0] for t in toks[:w * h]]
    if any(v > maxval for v in vals):
        raise DataError(f"{path}: a sample is larger than maxval {maxval}")
    rows = [[float(v) for v in vals[y * w:(y + 1) * w]] for y in range(h)]
    return Grid(w, h, rows)


# ------------------------------------------------------------------------------------------------ NumPy .npy

_NPY_KINDS = {"f": {2: "e", 4: "f", 8: "d"}, "i": {1: "b", 2: "h", 4: "i", 8: "q"}, "u": {1: "B", 2: "H", 4: "I", 8: "Q"},
              "b": {1: "?"}}


_NPY_TOKEN = re.compile(r"[ \t\r\n]*(?:([{}()\[\]:,])|'([^'\\\r\n]*)'|\"([^\"\\\r\n]*)\"|(True|False)\b|(-?[0-9]+)\b)")


def _npy_header(text: str):
    """The header of a .npy file: a dict literal of strings, True/False, integers, tuples and lists, which is all NumPy
    writes. Read by this small grammar, not by ast.literal_eval, whose errors (TypeError for {[]: 1}, RecursionError
    for deep tuples, the limit on long integers) differ between Python versions. Returns None if it is not that."""
    toks, pos = [], 0
    while True:
        m = _NPY_TOKEN.match(text, pos)
        if not m:
            if text[pos:].strip(" \t\r\n"):
                return None
            break
        pos = m.end()
        punct, s1, s2, b, n = m.groups()
        if punct:
            toks.append(punct)
        elif s1 is not None or s2 is not None:
            toks.append(("s", s1 if s1 is not None else s2))
        elif b:
            toks.append(("b", b == "True"))
        else:
            digits = n.lstrip("-")
            if len(digits) > 40 or (len(digits) > 1 and digits[0] == "0" and digits.strip("0")):
                return None                     # Python refuses leading zeros (07); 00 is 0
            toks.append(("i", int(n)))
    i = 0

    def value(depth):
        nonlocal i
        if i >= len(toks) or depth > 8:
            raise ValueError
        t = toks[i]
        i += 1
        if isinstance(t, tuple):
            return t[1]
        if t not in ("(", "["):
            raise ValueError
        close = ")" if t == "(" else "]"
        items, comma = [], False
        while True:
            if i < len(toks) and toks[i] == close:
                i += 1
                if close == "]":
                    return items
                return tuple(items) if (len(items) != 1 or comma) else items[0]   # (5) is 5, (5,) a tuple
            items.append(value(depth + 1))
            if i < len(toks) and toks[i] == ",":
                i += 1
                comma = True
            elif not (i < len(toks) and toks[i] == close):
                raise ValueError

    try:
        if not toks or toks[0] != "{":
            return None
        i, meta = 1, {}
        while True:
            if i < len(toks) and toks[i] == "}":
                i += 1
                break
            k = toks[i] if i < len(toks) else None
            if not (isinstance(k, tuple) and k[0] == "s") or i + 1 >= len(toks) or toks[i + 1] != ":":
                return None
            i += 2
            meta[k[1]] = value(0)
            if i < len(toks) and toks[i] == ",":
                i += 1
            elif not (i < len(toks) and toks[i] == "}"):
                return None
        return meta if i == len(toks) else None
    except ValueError:
        return None


def read_npy(path: str) -> Grid:
    """A grid from a NumPy .npy file (format 1–3, 2-D, C or Fortran order, numeric or bool dtype, either byte
    order). The header is read by a small grammar, never evaluated; object and structured arrays are refused."""
    data = _read(path)
    if data[:6] != b"\x93NUMPY":
        raise DataError(f"{path}: not a .npy file")
    if len(data) < 8:
        raise DataError(f"{path}: the .npy header is truncated")
    major = data[6]
    if major not in (1, 2, 3):
        raise DataError(f"{path}: .npy format {major} is not supported")
    start = 10 if major == 1 else 12
    if len(data) < start:
        raise DataError(f"{path}: the .npy header is truncated")
    hlen = struct.unpack("<H", data[8:10])[0] if major == 1 else struct.unpack("<I", data[8:12])[0]
    if len(data) < start + hlen:
        raise DataError(f"{path}: the .npy header is truncated")
    try:
        header = data[start:start + hlen].decode("latin-1" if major < 3 else "utf-8")
    except UnicodeDecodeError:
        raise DataError(f"{path}: bad .npy header") from None
    meta = _npy_header(header)
    if meta is None or set(meta) != {"descr", "fortran_order", "shape"} or not isinstance(meta["fortran_order"], bool):
        raise DataError(f"{path}: bad .npy header")
    descr, fortran, shape = meta["descr"], meta["fortran_order"], meta["shape"]
    if not isinstance(descr, str) or len(descr) < 3 or descr[0] not in "<>|=":
        raise DataError(f"{path}: unsupported dtype {ascii(descr)} (structured and object arrays are refused)")
    digits = descr[2:]
    kind, size = descr[1], int(digits) if digits.isascii() and digits.isdigit() else -1
    code = _NPY_KINDS.get(kind, {}).get(size)
    if code is None:
        raise DataError(f"{path}: unsupported dtype {ascii(descr)}")
    order = ">" if descr[0] == ">" else "<"
    if not (isinstance(shape, tuple) and len(shape) == 2
            and all(isinstance(n, int) and not isinstance(n, bool) and n > 0 for n in shape)):
        raise DataError(f"{path}: a grid must be a 2-D array, the shape is {ascii(shape)}")
    h, w = shape
    if w * h > MAX_CELLS:
        raise DataError(f"{path}: {w}×{h} cells is more than the limit of {MAX_CELLS}")
    body = data[start + hlen:]
    if len(body) != w * h * size:
        raise DataError(f"{path}: {len(body)} data bytes, expected {w * h * size}")
    flat = struct.unpack(f"{order}{w * h}{code}", body)
    if fortran:
        rows = [[float(flat[x * h + y]) for x in range(w)] for y in range(h)]
    else:
        rows = [[float(v) for v in flat[y * w:(y + 1) * w]] for y in range(h)]
    if any(math.isinf(v) for r in rows for v in r):
        raise DataError(f"{path}: infinite value")
    return _check_grid(rows, path)


def write_npy(path: str, rows: list[list[float]]):
    """Little-endian float64, C order, format 1.0 (what numpy.save writes for such an array)."""
    h, w = len(rows), len(rows[0])
    header = "{'descr': '<f8', 'fortran_order': False, 'shape': (%d, %d), }" % (h, w)
    pad = 64 - (10 + len(header) + 1) % 64
    header = header + " " * (pad % 64) + "\n"
    with open(path, "wb") as fh:
        fh.write(b"\x93NUMPY\x01\x00" + struct.pack("<H", len(header)) + header.encode("latin-1"))
        fh.write(struct.pack(f"<{w * h}d", *(v for r in rows for v in r)))


def write_pgm(path: str, rows: list[list[int]], maxval: int):
    """Write a binary (P5) greymap; 16-bit big-endian when maxval > 255."""
    h, w = len(rows), len(rows[0])
    fmt = ">%dH" % w if maxval > 255 else "%dB" % w
    with open(path, "wb") as fh:
        fh.write(b"P5\n%d %d\n%d\n" % (w, h, maxval))
        for r in rows:
            fh.write(struct.pack(fmt, *r))


# ------------------------------------------------------------------------------------------------ JSON

def _json_num(v, where):
    if v is None:
        return math.nan
    if isinstance(v, bool) or not isinstance(v, (int, float)):
        raise DataError(f"{where}: {ascii(v)} is not a number")
    try:
        x = float(v)
    except OverflowError:                        # an integer beyond the largest double
        raise DataError(f"{where}: an integer too large for a double") from None
    return _num(repr(x), where)


def read_grid_json(path: str) -> Grid:
    """A grid from {"values": [[…], …]} or a bare list of rows; null is a missing value."""
    obj = _json(path)
    rows = obj.get("values") if isinstance(obj, dict) else obj
    if not isinstance(rows, list) or not all(isinstance(r, list) for r in rows):
        raise DataError(f"{path}: expected {{\"values\": [[…], …]}} or a list of rows")
    return _check_grid([[_json_num(v, path) for v in r] for r in rows], path)


def read_points_json(path: str) -> Points:
    """Points from {"points": [[x, y, v], …]} or {"x": […], "y": […], "value": […]}."""
    obj = _json(path)
    if isinstance(obj, dict) and "points" in obj:
        pts = obj["points"]
        if not isinstance(pts, list) or any(not isinstance(p, list) or len(p) != 3 for p in pts):
            raise DataError(f"{path}: 'points' must be a list of [x, y, value]")
        cols = list(zip(*pts)) if pts else ([], [], [])
    elif isinstance(obj, dict) and {"x", "y", "value"} <= set(obj):
        cols = (obj["x"], obj["y"], obj["value"])
        if not all(isinstance(c, list) for c in cols):
            raise DataError(f"{path}: x, y and value must be lists")
        if len({len(c) for c in cols}) != 1:
            raise DataError(f"{path}: x, y and value have different lengths")
    else:
        raise DataError(f"{path}: expected {{\"points\": [[x, y, v], …]}} or {{\"x\": […], \"y\": […], \"value\": […]}}")
    xs, ys, vs = ([_json_num(v, path) for v in c] for c in cols)
    if any(v != v for v in xs + ys + vs):
        raise DataError(f"{path}: a scattered sample cannot have a missing coordinate or value")
    return _check_points(xs, ys, vs, path)


@dataclass
class Frames:
    """A sequence of grids of one shape, plus the file's other top-level keys (text metadata such as its source)."""
    grids: list[Grid]
    meta: dict

    def describe(self) -> dict:
        g = self.grids[0]
        vals = [v for grid in self.grids for v in grid.finite()]
        return {"frames": len(self.grids), "shape": [g.height, g.width], "min": min(vals), "max": max(vals)}


def read_frames_json(path: str) -> Frames:
    """A sequence of equal-shaped grids from {"frames": [[[…], …], …]}, keeping the file's other scalar keys."""
    obj = _json(path)
    if not isinstance(obj, dict) or not isinstance(obj.get("frames"), list) or not obj["frames"]:
        raise DataError(f"{path}: expected {{\"frames\": [[[…], …], …]}}")
    if len(obj["frames"]) > MAX_FRAMES:
        raise DataError(f"{path}: {len(obj['frames'])} frames is more than the limit of {MAX_FRAMES}")
    grids = []
    for k, rows in enumerate(obj["frames"]):
        if not isinstance(rows, list) or not all(isinstance(r, list) for r in rows):
            raise DataError(f"{path}: frame {k} is not a list of rows")
        g = _check_grid([[_json_num(v, f"{path} frame {k}") for v in r] for r in rows], f"{path} frame {k}")
        if grids and (g.width, g.height) != (grids[0].width, grids[0].height):
            raise DataError(f"{path}: frame {k} is {g.width}×{g.height}, frame 0 is {grids[0].width}×{grids[0].height}")
        grids.append(g)
    if sum(g.width * g.height for g in grids) > MAX_CELLS:
        raise DataError(f"{path}: more than {MAX_CELLS} cells in all")
    meta = {k: v for k, v in obj.items() if k != "frames" and isinstance(v, (str, int, float, bool))}
    return Frames(grids, meta)


@dataclass
class Image:
    """A decoded picture: width, height and RGBA8 bytes, row 0 at the top."""
    width: int
    height: int
    rgba: bytes

    def describe(self) -> dict:
        opaque = sum(1 for i in range(3, len(self.rgba), 4) if self.rgba[i] >= 128)
        return {"shape": [self.height, self.width], "opaque": opaque}


def _check_image(w, h, rgba, path) -> Image:
    if w * h > MAX_IMAGE_PIXELS:
        raise DataError(f"{path}: {w}×{h} pixels is more than the limit of {MAX_IMAGE_PIXELS}")
    return Image(w, h, rgba)


def read_png(path: str) -> Image:
    """An 8-bit, non-interlaced PNG of any colour type (decoded by exactfig's own reader)."""
    from ..pixel import png
    data = _read(path)
    try:
        w, h, rgba = png.decode(data, MAX_IMAGE_PIXELS)
    except (ValueError, KeyError, IndexError) as ex:
        raise DataError(f"{path}: {ex}") from None
    return _check_image(w, h, rgba, path)


def read_ppm(path: str) -> Image:
    """A Netpbm pixmap, ASCII (P3) or binary (P6), with maxval up to 255 (scaled to 0..255)."""
    data = _read(path)
    magic = data[:2]
    if magic not in (b"P3", b"P6"):
        raise DataError(f"{path}: not a PPM file (P3 or P6)")
    pos, head = 2, []
    while len(head) < 3:
        while pos < len(data) and data[pos:pos + 1].isspace():
            pos += 1
        if data[pos:pos + 1] == b"#":
            while pos < len(data) and data[pos:pos + 1] not in (b"\n", b"\r"):
                pos += 1
            continue
        start = pos
        while pos < len(data) and data[pos:pos + 1].isdigit():
            pos += 1
        if start == pos:
            raise DataError(f"{path}: bad PPM header")
        head.append(_netpbm_number(data[start:pos]))
    (w, wt), (h, ht), (maxval, _) = head
    if not (w > 0 and h > 0 and 0 < maxval < 256):
        raise DataError(f"{path}: only 8-bit PPM (maxval ≤ 255) is read")
    if w * h > MAX_IMAGE_PIXELS:
        raise DataError(f"{path}: {wt}×{ht} pixels is more than the limit of {MAX_IMAGE_PIXELS}")
    if magic == b"P6":
        raw = data[pos + 1:pos + 1 + 3 * w * h]
        if len(raw) != 3 * w * h:
            raise DataError(f"{path}: the raster is truncated")
        vals = list(raw)
    else:
        toks = data[pos:].split()
        if len(toks) < 3 * w * h:
            raise DataError(f"{path}: {len(toks)} samples, expected {3 * w * h}")
        for t in toks[:3 * w * h]:
            if not t.isdigit():                  # bytes: ASCII digits only (int() took a sign, "_" and other scripts)
                raise DataError(f"{path}: sample {ascii(t.decode('latin-1'))} is not a number")
        vals = [_netpbm_number(t)[0] for t in toks[:3 * w * h]]
    if any(v > maxval for v in vals):
        raise DataError(f"{path}: a sample is larger than maxval {maxval}")
    out = bytearray()
    for i in range(0, len(vals), 3):
        out += bytes(v * 255 // maxval for v in vals[i:i + 3]) + b"\xff"
    return Image(w, h, bytes(out))


# ------------------------------------------------------------------------------------------------ entry point

@dataclass
class Catalog:
    """Cell patterns in file order, each a sorted tuple of live (x, y) cells, its box moved to start at (0, 0)."""
    patterns: list

    def __len__(self):
        return len(self.patterns)

    def describe(self) -> dict:
        pops = [len(c) for c in self.patterns]
        side = max(max(max(x for x, _ in c), max(y for _, y in c)) + 1 for c in self.patterns)
        return {"patterns": len(pops), "population": [min(pops), max(pops)], "largest_side": side}


_SIZE = re.compile(r"^([0-9]+)x([0-9]+)$")


def read_catalog(path: str) -> Catalog:
    """One pattern per line: `[WxH:] row row …`, `O`/`*` alive, `.` dead. A declared WxH must match the rows."""
    text = read_text(path)
    out = []
    for k, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        where = f"{path}, line {k}"
        head = None
        if ":" in line:
            head, line = (t.strip() for t in line.split(":", 1))
            m = _SIZE.match(head)
            if not m:
                raise DataError(f"{where}: {ascii(head)} before ':' must be WxH")
            head = (_side(m.group(1)), _side(m.group(2)))     # int() refuses more than 4300 digits, as ValueError
        rows = line.split()
        if not rows or any(set(r) - set("O*.") for r in rows):
            raise DataError(f"{where}: rows must be made of 'O', '*' and '.' only")
        if (len(rows) > MAX_PATTERN_SIDE or any(len(r) > MAX_PATTERN_SIDE for r in rows)
                or (head and max(head) > MAX_PATTERN_SIDE)):
            raise DataError(f"{where}: a pattern side is longer than {MAX_PATTERN_SIDE}")
        if head and (len(rows) != head[1] or any(len(r) != head[0] for r in rows)):
            raise DataError(f"{where}: the rows do not form the declared {head[0]}x{head[1]} box")
        cells = [(x, y) for y, r in enumerate(rows) for x, ch in enumerate(r) if ch != "."]
        if not cells:
            raise DataError(f"{where}: a pattern with no live cell")
        x0, y0 = min(x for x, _ in cells), min(y for _, y in cells)
        out.append(tuple(sorted((x - x0, y - y0) for x, y in cells)))
        if len(out) > MAX_PATTERNS:
            raise DataError(f"{path}: more than {MAX_PATTERNS} patterns")
    if not out:
        raise DataError(f"{path}: no pattern")
    return Catalog(out)


@dataclass
class Boards:
    """Boards in file order, each (W, H, cells): its declared size and its points (x, y), 0 <= x < W, 0 <= y < H."""
    boards: list

    def __len__(self):
        return len(self.boards)

    def describe(self) -> dict:
        pops = [len(c) for _, _, c in self.boards]
        return {"boards": len(pops), "population": [min(pops), max(pops)],
                "sizes": sorted({f"{w}x{h}" for w, h, _ in self.boards})}


def _side(digits: str) -> int:
    """A side as a file writes it: the number its digits make, or 10**6 for one of more than six digits (refused as too
    long anyway). int() refuses more than 4300 digits since Python 3.11 and 3.10.7, with its own message."""
    digits = digits.lstrip("0") or "0"
    return int(digits) if len(digits) <= 6 else 10 ** 6


def read_boards(path: str) -> Boards:
    """One board per line: `WxH: row row …` (the size is required: empty rows and columns belong to the board),
    `O`/`*` a point, `.` empty. An empty board is allowed."""
    text = read_text(path)
    out = []
    for k, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        where = f"{path}, line {k}"
        if ":" not in line:
            raise DataError(f"{where}: a board starts with its size, WxH:")
        head, line = (t.strip() for t in line.split(":", 1))
        m = _SIZE.match(head)
        if not m:
            raise DataError(f"{where}: {ascii(head)} before ':' must be WxH")
        w, h = _side(m.group(1)), _side(m.group(2))
        if not (1 <= w <= MAX_PATTERN_SIDE and 1 <= h <= MAX_PATTERN_SIDE):
            raise DataError(f"{where}: a board side must be between 1 and {MAX_PATTERN_SIDE}")
        rows = line.split()
        if any(set(r) - set("O*.") for r in rows):
            raise DataError(f"{where}: rows must be made of 'O', '*' and '.' only")
        if len(rows) != h or any(len(r) != w for r in rows):
            raise DataError(f"{where}: the rows do not form the declared {w}x{h} board")
        cells = tuple(sorted((x, y) for y, r in enumerate(rows) for x, ch in enumerate(r) if ch != "."))
        out.append((w, h, cells))
        if len(out) > MAX_PATTERNS:
            raise DataError(f"{path}: more than {MAX_PATTERNS} boards")
    if not out:
        raise DataError(f"{path}: no board")
    return Boards(out)


@dataclass
class Boxes:
    """Boxes in file order, each ((W, H, D), cells): its declared sides and its points (x, y, z), 0 <= x < W, …"""
    boxes: list

    def __len__(self):
        return len(self.boxes)

    def describe(self) -> dict:
        pops = [len(c) for _, c in self.boxes]
        return {"boxes": len(pops), "population": [min(pops), max(pops)],
                "sizes": sorted({"x".join(map(str, d)) for d, _ in self.boxes})}


_SIZE3 = re.compile(r"^([0-9]+)x([0-9]+)x([0-9]+)$")


def read_boards3d(path: str) -> Boxes:
    """One box per line: `WxHxD: layer | layer | …` with D layers from the bottom (z = 0) up, each layer H rows of W
    cells separated by spaces, `O`/`*` a point, `.` empty. The sides are required: empty layers belong to the box."""
    text = read_text(path)
    out = []
    for k, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        where = f"{path}, line {k}"
        if ":" not in line:
            raise DataError(f"{where}: a box starts with its sides, WxHxD:")
        head, line = (t.strip() for t in line.split(":", 1))
        m = _SIZE3.match(head)
        if not m:
            raise DataError(f"{where}: {ascii(head)} before ':' must be WxHxD")
        w, h, d = (_side(g) for g in m.groups())
        if not all(1 <= v <= MAX_BOX_SIDE for v in (w, h, d)):
            raise DataError(f"{where}: a box side must be between 1 and {MAX_BOX_SIDE}")
        layers = [t.split() for t in line.split("|")]
        if len(layers) != d:
            raise DataError(f"{where}: {len(layers)} layers for a box of height {d}")
        cells = []
        for z, rows in enumerate(layers):
            if any(set(r) - set("O*.") for r in rows):
                raise DataError(f"{where}: rows must be made of 'O', '*' and '.' only")
            if len(rows) != h or any(len(r) != w for r in rows):
                raise DataError(f"{where}: layer {z} does not form the declared {w}x{h} rows")
            cells += [(x, y, z) for y, r in enumerate(rows) for x, ch in enumerate(r) if ch != "."]
        out.append(((w, h, d), tuple(sorted(cells))))
        if len(out) > MAX_PATTERNS:
            raise DataError(f"{path}: more than {MAX_PATTERNS} boxes")
    if not out:
        raise DataError(f"{path}: no box")
    return Boxes(out)


@dataclass
class Colorings:
    """Colourings of 1..n in file order, each a tuple of colours (the colour of 1, of 2, …)."""
    colorings: list

    def __len__(self):
        return len(self.colorings)

    def describe(self) -> dict:
        return {"colorings": len(self.colorings), "n": sorted({len(c) for c in self.colorings}),
                "colors": max(max(c) for c in self.colorings) + 1}


def read_coloring(path: str) -> Colorings:
    """One colouring per line: digits (`0112…`) or numbers separated by spaces or commas."""
    text = read_text(path)
    out = []
    for k, raw in enumerate(text.splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        where = f"{path}, line {k}"
        toks = line.replace(",", " ").split()
        if len(toks) == 1:
            toks = toks[0]                              # one digit per number
        if len(toks) > MAX_COLORING:
            raise DataError(f"{where}: {len(toks)} numbers, more than {MAX_COLORING}")
        if not toks or not all(t.isdigit() and t.isascii() for t in toks):
            raise DataError(f"{where}: a colouring is digits, or numbers separated by spaces or commas")
        if any(len(t) > MAX_DIGITS for t in toks):
            raise DataError(f"{where}: a number of more than {MAX_DIGITS} digits")
        cols = tuple(int(t) for t in toks)
        if max(cols) >= MAX_COLORS:
            raise DataError(f"{where}: colour {max(cols)}; at most {MAX_COLORS} colours (0..{MAX_COLORS - 1})")
        out.append(cols)
        if len(out) > MAX_PATTERNS:
            raise DataError(f"{path}: more than {MAX_PATTERNS} colourings")
    if not out:
        raise DataError(f"{path}: no colouring")
    return Colorings(out)


def rle_counts_from_string(s: str) -> list[int]:
    """The run lengths of a compressed COCO RLE string (the encoding of pycocotools' rleToString: 5 bits per character
    plus a continuation bit, signed, and from the third count on a difference from the count two places before). A
    number takes at most 13 characters (65 bits; pycocotools reads it into 64): longer ones are refused, as they would
    otherwise make the decoding quadratic in their length."""
    counts, p = [], 0
    while p < len(s):
        x, k, more = 0, 0, True
        while more:
            if p >= len(s):
                raise ValueError("a compressed RLE string ends in the middle of a number")
            if k == 13:
                raise ValueError("a number of a compressed RLE string is longer than 13 characters")
            c = ord(s[p]) - 48
            if not 0 <= c < 64:
                raise ValueError(f"character {ascii(s[p])} cannot appear in a compressed RLE string")
            x |= (c & 0x1F) << (5 * k)
            more = bool(c & 0x20)
            p += 1
            k += 1
            if not more and c & 0x10:
                x |= -1 << (5 * k)
        if len(counts) > 2:
            x += counts[-2]
        counts.append(x)
    return counts


def rle_string_from_counts(counts: list[int]) -> str:
    """The inverse of rle_counts_from_string (pycocotools' rleToString), for writing COCO data."""
    out = []
    for i, c in enumerate(counts):
        x = c - counts[i - 2] if i > 2 else c
        more = True
        while more:
            ch = x & 0x1F
            x >>= 5
            more = not ((ch & 0x10 and x == -1) or (not ch & 0x10 and x == 0))
            if more:
                ch |= 0x20
            out.append(chr(ch + 48))
    return "".join(out)


def _mask_pixels(m, w: int, h: int, where: str) -> list[int]:
    """Row-major pixel indices (y·W + x) of one mask: COCO RLE (column-major, runs starting with background) or cells."""
    if not isinstance(m, dict):
        raise DataError(f"{where}: a mask is {{\"size\": [H, W], \"counts\": …}} or {{\"cells\": [[x, y], …]}}")
    if "cells" in m:
        cells = m["cells"]
        if not isinstance(cells, list) or any(not isinstance(c, list) or len(c) != 2 or
                                              any(isinstance(v, bool) or not isinstance(v, int) for v in c) for c in cells):
            raise DataError(f"{where}: cells must be [[x, y], …] with integer coordinates")
        out = set()
        for x, y in cells:
            if not (0 <= x < w and 0 <= y < h):
                raise DataError(f"{where}: cell ({x}, {y}) outside the {w}x{h} image")
            out.add(y * w + x)
        return sorted(out)
    size, counts = m.get("size"), m.get("counts")
    if not (isinstance(size, list) and len(size) == 2 and all(type(v) is int for v in size)):
        raise DataError(f"{where}: an RLE mask has \"size\": [H, W], two integers ([{h}, {w}] for this image)")
    if size != [h, w]:
        raise DataError(f"{where}: RLE size {size} is not the image's [H, W] = [{h}, {w}]")
    if isinstance(counts, str):
        try:
            counts = rle_counts_from_string(counts)
        except ValueError as ex:
            raise DataError(f"{where}: {ex}") from None
    if not isinstance(counts, list) or any(isinstance(c, bool) or not isinstance(c, int) or c < 0 for c in counts):
        raise DataError(f"{where}: RLE counts must be non-negative integers")
    if sum(counts) != w * h:
        raise DataError(f"{where}: RLE counts add up to {sum(counts)}, the image has {w * h} pixels")
    out, i = [], 0
    for k, run in enumerate(counts):
        if k % 2:                                     # odd runs are the mask (COCO starts with background)
            for j in range(i, i + run):
                out.append((j % h) * w + j // h)      # COCO runs go down the columns
        i += run
    out.sort()
    return out


@dataclass
class Instances:
    """Instance masks of one image: `truth` and `prediction` are lists of sorted row-major pixel indices."""
    width: int
    height: int
    truth: list
    prediction: list | None
    meta: dict

    def describe(self) -> dict:
        d = {"size": [self.width, self.height], "truth": len(self.truth)}
        if self.prediction is not None:
            d["prediction"] = len(self.prediction)
        return d


def read_instances(path: str) -> Instances:
    """{"width", "height", "truth": [mask…], "prediction": [mask…] (optional), "meta": {str: str|number} (optional)}."""
    obj = _json(path)
    if not isinstance(obj, dict) or set(obj) - {"width", "height", "truth", "prediction", "meta"}:
        raise DataError(f"{path}: expected {{\"width\", \"height\", \"truth\", \"prediction\", \"meta\"}}")
    w, h = obj.get("width"), obj.get("height")
    if any(isinstance(v, bool) or not isinstance(v, int) or v < 1 for v in (w, h)) or w * h > MAX_INSTANCE_PIXELS:
        raise DataError(f"{path}: width and height must be positive integers, at most {MAX_INSTANCE_PIXELS} pixels in all")
    meta = obj.get("meta", {})
    if not isinstance(meta, dict) or any(not isinstance(v, (str, int, float)) or isinstance(v, bool) for v in meta.values()):
        raise DataError(f"{path}: meta must map names to strings or numbers")
    sets = {}
    for role in ("truth", "prediction"):
        masks = obj.get(role)
        if masks is None:
            if role == "truth":
                raise DataError(f"{path}: no \"truth\" list")
            sets[role] = None
            continue
        if not isinstance(masks, list) or len(masks) > MAX_INSTANCES:
            raise DataError(f"{path}: \"{role}\" must be a list of at most {MAX_INSTANCES} masks")
        sets[role] = [_mask_pixels(m, w, h, f"{path}, {role} {k + 1}") for k, m in enumerate(masks)]
    return Instances(w, h, sets["truth"], sets["prediction"], meta)


_RATIONAL = re.compile(r"-?[0-9]+(/[0-9]+)?")


def _rational(tok: str, where: str):
    """An exact rational from '12', '-3' or 'p/q' (no decimals: they would not be exact)."""
    from fractions import Fraction
    t = tok.strip()
    num, sep, den = t.partition("/")
    if not _RATIONAL.fullmatch(t) or len(t) > MAX_DIGITS:
        raise DataError(f"{where}: {ascii(tok)} is not an integer or a fraction p/q")
    if sep and int(den) == 0:
        raise DataError(f"{where}: {ascii(tok)} has a zero denominator")
    return Fraction(int(num), int(den) if sep else 1)


@dataclass
class Triangles:
    """Right triangles in file order: (n, a, b, c) with exact fractions (legs a, b, hypotenuse c, stated area n)."""
    triangles: list

    def __len__(self):
        return len(self.triangles)

    def describe(self) -> dict:
        return {"triangles": len(self.triangles), "n": [str(t[0]) for t in self.triangles[:8]]}


def read_triangles(path: str) -> Triangles:
    """One triangle per line: `n a b c` (integers or fractions p/q)."""
    out = []
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        toks = line.split()
        where = f"{path}, line {k}"
        if len(toks) != 4:
            raise DataError(f"{where}: a triangle is 'n a b c' (4 numbers), found {len(toks)}")
        out.append(tuple(_rational(t, where) for t in toks))
        if len(out) > MAX_TERMS:
            raise DataError(f"{path}: more than {MAX_TERMS} triangles")
    if not out:
        raise DataError(f"{path}: no triangle")
    return Triangles(out)


@dataclass
class Curves:
    """Congruent-number curves in file order: (n, [(x, y), …]) with exact fractions."""
    curves: list

    def __len__(self):
        return len(self.curves)

    def describe(self) -> dict:
        return {"curves": len(self.curves), "n": [str(c[0]) for c in self.curves[:8]],
                "points": [len(c[1]) for c in self.curves[:8]]}


def read_ecpoints(path: str) -> Curves:
    """One curve per line: `n x1 y1 x2 y2 …` (integers or fractions p/q), 1 to MAX_CURVE_POINTS points."""
    out = []
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        toks = line.split()
        where = f"{path}, line {k}"
        if len(toks) < 3 or len(toks) % 2 == 0:
            raise DataError(f"{where}: a curve is 'n x1 y1 x2 y2 …' (n and then pairs), found {len(toks)} numbers")
        if (len(toks) - 1) // 2 > MAX_CURVE_POINTS:
            raise DataError(f"{where}: more than {MAX_CURVE_POINTS} points on one curve")
        v = [_rational(t, where) for t in toks]
        out.append((v[0], [(v[i], v[i + 1]) for i in range(1, len(v), 2)]))
        if len(out) > MAX_CURVES:
            raise DataError(f"{path}: more than {MAX_CURVES} curves")
    if not out:
        raise DataError(f"{path}: no curve")
    return Curves(out)


@dataclass
class Sequence:
    """Terms (n, a(n)) of an integer sequence, n consecutive."""
    terms: list

    def __len__(self):
        return len(self.terms)

    def describe(self) -> dict:
        return {"terms": len(self.terms), "n": [self.terms[0][0], self.terms[-1][0]]}


_BFILE_INT = re.compile(r"-?[0-9]+")
MAX_INDEX_DIGITS = 18          # an index fits in 64 bits


def read_bfile(path: str) -> Sequence:
    """An OEIS b-file: `n a(n)` per line, consecutive n; `#` lines and blank lines are skipped."""
    out = []
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] == "#":
            continue
        toks = line.split()
        where = f"{path}, line {k}"
        if len(toks) != 2 or not all(_BFILE_INT.fullmatch(t) for t in toks):   # lstrip("-") let "--2" through
            raise DataError(f"{where}: a b-file line is 'n a(n)', two integers")
        if len(toks[1]) > MAX_DIGITS:
            raise DataError(f"{where}: a term of more than {MAX_DIGITS} digits")
        if len(toks[0].lstrip("-")) > MAX_INDEX_DIGITS:
            raise DataError(f"{where}: an index of more than {MAX_INDEX_DIGITS} digits")
        n, v = int(toks[0]), int(toks[1])
        if out and n != out[-1][0] + 1:
            raise DataError(f"{where}: index {n} after {out[-1][0]}; a b-file lists consecutive indices")
        out.append((n, v))
        if len(out) > MAX_TERMS:
            raise DataError(f"{path}: more than {MAX_TERMS} terms")
    if not out:
        raise DataError(f"{path}: no terms")
    return Sequence(out)


@dataclass
class Pratt:
    """A Pratt certificate in file order: (p, g, [(q, e), ...]) per line; g is 0 on the line of the prime 2."""
    nodes: list

    def __len__(self):
        return len(self.nodes)

    def describe(self) -> dict:
        root = str(self.nodes[0][0])
        return {"primes": len(self.nodes), "root": root if len(root) <= 40 else root[:18] + "…" + root[-18:],
                "digits": len(root)}


def _natural(tok: str, where: str, what: str) -> int:
    if not (tok.isdigit() and tok.isascii()) or len(tok) > MAX_DIGITS:
        raise DataError(f"{where}: {what} {ascii(tok[:40])} is not a natural number of at most {MAX_DIGITS} digits")
    return int(tok)


def read_pratt(path: str) -> Pratt:
    """One prime per line: `p g q1^e1 q2^e2 …` (the factorisation of p − 1); `2` alone; the first line is the root."""
    out, seen = [], {}
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        where = f"{path}, line {k}"
        toks = line.split()
        p = _natural(toks[0], where, "the prime")
        if p in seen:
            raise DataError(f"{where}: {p} already has a line (line {seen[p]})")
        seen[p] = k
        if p == 2:
            if len(toks) != 1:
                raise DataError(f"{where}: the line of 2 is just '2' (2 needs no witness)")
            out.append((2, 0, []))
            continue
        if len(toks) < 3:
            raise DataError(f"{where}: a line is 'p g q1^e1 …': the prime, a witness and the factors of p − 1")
        g = _natural(toks[1], where, "the witness")
        fac = []
        for t in toks[2:]:
            q, hat, e = t.partition("^")
            fac.append((_natural(q, where, "the factor"), _natural(e, where, "the exponent") if hat else 1))
        if len(fac) > 4096:
            raise DataError(f"{where}: more than 4096 factors")
        out.append((p, g, fac))
        if len(out) > MAX_TERMS:
            raise DataError(f"{path}: more than {MAX_TERMS} lines")
    if not out:
        raise DataError(f"{path}: no prime")
    return Pratt(out)


@dataclass
class Proof:
    """An LRAT proof in file order: ("a", id, lits, hints) for an added clause, ("d", ids) for a deletion."""
    steps: list

    def __len__(self):
        return len(self.steps)

    def describe(self) -> dict:
        added = sum(1 for s in self.steps if s[0] == "a")
        return {"steps": len(self.steps), "added": added, "deletions": len(self.steps) - added}


def _lrat_int(t: str, where: str):
    """An LRAT number: ASCII digits after an optional minus (leading zeros skipped), at most 18 digits; None if `t` is
    not one."""
    d = t[1:] if t[:1] == "-" else t
    if not d or not d.isascii() or not d.isdigit():
        return None
    d = d.lstrip("0") or "0"
    if len(d) > 18:
        raise DataError(f"{where}: a number of more than 18 digits")
    return -int(d) if t[:1] == "-" else int(d)


def read_lrat(path: str) -> Proof:
    """Textual LRAT: `id lit … 0 hint … 0` adds a clause, `id d id … 0` deletes clauses; `c …` is a comment. Numbers
    are ASCII digits after an optional minus."""
    raw = _read(path)
    if b"\x00" in raw[:4096] or raw[:1] in (b"a", b"d"):      # binary LRAT starts each step with the byte 'a' or 'd'
        raise DataError(f"{path}: binary LRAT; write the proof as text (e.g. CaDiCaL --lrat --binary=false)")
    out = []
    for k, line in enumerate(decode_text(raw, path).splitlines(), 1):
        toks = line.split()
        if not toks or toks[0] == "c":
            continue
        where = f"{path}, line {k}"
        if len(toks) >= 2 and toks[1] == "d":
            nums = [_lrat_int(t, where) for t in toks[:1] + toks[2:]]
            if None in nums or len(nums) < 2 or nums[-1] != 0 or min(nums[:-1]) < 1:
                raise DataError(f"{where}: a deletion is 'id d id … 0'")
            out.append(("d", tuple(nums[1:-1])))
        else:
            nums = [_lrat_int(t, where) for t in toks]
            if None in nums:
                raise DataError(f"{where}: an LRAT line is integers, 'id lit … 0 hint … 0'")
            if len(nums) < 3 or nums[0] < 1 or nums[-1] != 0 or nums.count(0) != 2:
                raise DataError(f"{where}: an added clause is 'id lit … 0 hint … 0' (two zeros)")
            z = nums.index(0)
            out.append(("a", nums[0], tuple(nums[1:z]), tuple(nums[z + 1:-1])))
        if len(out) > MAX_PROOF_STEPS:
            raise DataError(f"{path}: more than {MAX_PROOF_STEPS} proof steps")
    if not out:
        raise DataError(f"{path}: no proof step")
    return Proof(out)


@dataclass
class Circuit:
    """A circuit in file order: `inputs` = n, `gates` = [(name, table, a, b)] with table the 4 characters op(0,0),
    op(0,1), op(1,0), op(1,1) and a, b names of inputs (x1..xn) or earlier gates, `output` = a gate name."""
    inputs: int
    gates: list
    output: str

    def __len__(self):
        return len(self.gates)

    def describe(self) -> dict:
        return {"inputs": self.inputs, "gates": len(self.gates), "output": self.output}


_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]{0,63}\Z")


def read_circuit(path: str) -> Circuit:
    """`inputs n`, then `name = op a b` per gate, then `output name`; names are checked to be defined before use."""
    n, gates, output, known = None, [], None, {}
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        where = f"{path}, line {k}"
        toks = line.split()
        if output is not None:
            raise DataError(f"{where}: nothing may follow the `output` line")
        if n is None:
            if len(toks) != 2 or toks[0] != "inputs" or not (toks[1].isdigit() and toks[1].isascii()):
                raise DataError(f"{where}: the first line is `inputs n`")
            digits = toks[1].lstrip("0")         # int() refuses more than 4300 digits with its own error
            n = int(digits or "0") if len(digits) <= 6 else MAX_CIRCUIT_INPUTS + 1
            if not 1 <= n <= MAX_CIRCUIT_INPUTS:
                raise DataError(f"{where}: between 1 and {MAX_CIRCUIT_INPUTS} inputs")
            known = {f"x{i}": f"line {k}" for i in range(1, n + 1)}
            continue
        if toks[0] == "output":
            if len(toks) != 2 or toks[1] not in known:
                raise DataError(f"{where}: `output name`, with a gate or input defined above")
            output = toks[1]
            continue
        if len(toks) != 5 or toks[1] != "=":
            raise DataError(f"{where}: a gate is `name = op a b`")
        name, op, a, b = toks[0], toks[2], toks[3], toks[4]
        if not _NAME.match(name):
            raise DataError(f"{where}: {ascii(name[:40])} is not a name (a letter, then letters, digits or _)")
        if name in known:
            raise DataError(f"{where}: {name} is already defined ({known[name]})")
        if op in GATE_OPS:
            table = GATE_OPS[op]
        elif len(op) == 5 and op[0] == "t" and set(op[1:]) <= {"0", "1"}:
            table = op[1:]
        else:
            raise DataError(f"{where}: unknown gate {ascii(op[:20])} (use {', '.join(GATE_OPS)} or a table such as t0110)")
        for arg in (a, b):
            if arg not in known:
                raise DataError(f"{where}: {ascii(arg[:40])} is used before it is defined (a circuit has no cycles)")
        known[name] = f"line {k}"
        gates.append((name, table, a, b))
        if len(gates) > MAX_GATES:
            raise DataError(f"{path}: more than {MAX_GATES} gates")
    if n is None:
        raise DataError(f"{path}: no `inputs` line")
    if output is None:
        raise DataError(f"{path}: no `output` line")
    return Circuit(n, gates, output)


@dataclass
class Bounds:
    """A table of exact values and bounds: `corner` label, column labels, and rows (label, cells). A cell is None (no
    entry) or (text, lo, hi): the integers it allows are lo ≤ x ≤ hi, with None for an open end; lo == hi is an exact
    value, (None, None) is unknown."""
    corner: str
    cols: list
    rows: list

    def __len__(self):
        return len(self.rows)

    def describe(self) -> dict:
        return {"rows": len(self.rows), "columns": len(self.cols),
                "cells": sum(1 for _, cells in self.rows for c in cells if c is not None)}


def read_bounds(path: str) -> Bounds:
    """A table of exact values and bounds (see the module): first row the corner and the column labels, then one row
    per label, every row with as many cells as there are columns."""
    rows = _table_head(read_text(path), MAX_TABLE_SIDE + 2, MAX_TABLE_SIDE + 1)   # enough to see a table too large
    if len(rows) < 2:
        raise DataError(f"{path}: a bounds table needs a row of column labels and at least one row")
    (_, head, k), body = rows[0], rows[1:]
    if k < 2:
        raise DataError(f"{path}, line {rows[0][0]}: the first row is the corner label and at least one column label")
    if k - 1 > MAX_TABLE_SIDE or len(body) > MAX_TABLE_SIDE:
        raise DataError(f"{path}: more than {MAX_TABLE_SIDE} rows or columns")
    corner, cols = head[0], head[1:]
    out = []
    for n, toks, k in body:
        where = f"{path}, line {n}"
        if k != len(cols) + 1:
            raise DataError(f"{where}: {k - 1} cells, the first row has {len(cols)} column labels")
        cells = []
        for k, t in enumerate(toks[1:]):
            try:
                cells.append(_bounds.parse_cell(t))
            except ValueError as e:
                raise DataError(f"{where}, column {k + 1}: {e}") from None
        out.append((toks[0], cells))
    for lab in [corner] + cols + [r[0] for r in out]:
        if len(lab) > MAX_LABEL:
            raise DataError(f"{path}: label {ascii(lab[:20])} is longer than {MAX_LABEL} characters")
    labels = [r[0] for r in out]
    if len(set(labels)) != len(labels) or len(set(cols)) != len(cols):
        raise DataError(f"{path}: two rows or two columns have the same label")
    return Bounds(corner, cols, out)


@dataclass
class Enclosures:
    """Certified balls: rows (label, re, im, radius) of exact fractions; the true value lies within radius of re + im·i."""
    rows: list

    def __len__(self):
        return len(self.rows)

    def describe(self) -> dict:
        return {"enclosures": len(self.rows)}


def read_enclosures(path: str) -> Enclosures:
    """Certified balls (see the module): `label, re, im, radius` per line, exact decimals, a positive radius."""
    rows = _table_head(read_text(path), MAX_ENCLOSURES + 1, 4)    # enough to see a file too long
    if not rows:
        raise DataError(f"{path}: no enclosures")
    if len(rows) > MAX_ENCLOSURES:
        raise DataError(f"{path}: more than {MAX_ENCLOSURES} enclosures")
    out = []
    for n, toks, k in rows:
        where = f"{path}, line {n}"
        if k != 4:
            raise DataError(f"{where}: {k} fields; write label, re, im, radius")
        lab = toks[0]
        if not lab or len(lab) > MAX_LABEL or ":" in lab:
            raise DataError(f"{where}: the label must have 1 to {MAX_LABEL} characters and no ':'")
        try:
            re_, im, r = (_enclosures.parse_decimal(t) for t in toks[1:])
        except ValueError as e:
            raise DataError(f"{where}: {e}") from None
        if r <= 0:
            raise DataError(f"{where}: the radius must be positive (an exact value is a ball of positive radius too)")
        out.append((lab, re_, im, r))
    labels = [r[0] for r in out]
    if len(set(labels)) != len(labels):
        raise DataError(f"{path}: two enclosures have the same label")
    return Enclosures(out)


def load(path: str, shape: str, fmt: str | None = None):
    """Read `path` as a `grid`, `points`, `frames`, an `image` or `patterns`."""
    f = format_of(path, fmt)
    if shape == "grid":
        readers = {"csv": read_grid_csv, "pgm": read_pgm, "npy": read_npy, "json": read_grid_json}
    elif shape == "points":
        readers = {"csv": read_points_csv, "json": read_points_json}
    elif shape == "frames":
        readers = {"json": read_frames_json}
    elif shape == "image":
        readers = {"png": read_png, "ppm": read_ppm}
    elif shape == "patterns":
        readers = {"catalog": read_catalog}
    elif shape == "boards":
        readers = {"boards": read_boards}
    elif shape == "boxes":
        readers = {"boards3d": read_boards3d}
    elif shape == "colorings":
        readers = {"coloring": read_coloring}
    elif shape == "instances":
        readers = {"instances": read_instances}
    elif shape == "triangles":
        readers = {"triangles": read_triangles}
    elif shape == "curves":
        readers = {"ecpoints": read_ecpoints}
    elif shape == "sequence":
        readers = {"bfile": read_bfile}
    elif shape == "primes":
        readers = {"pratt": read_pratt}
    elif shape == "proof":
        readers = {"lrat": read_lrat}
    elif shape == "circuit":
        readers = {"circuit": read_circuit}
    elif shape == "bounds":
        readers = {"bounds": read_bounds}
    elif shape == "enclosures":
        readers = {"enclosures": read_enclosures}
    else:
        raise AssertionError(shape)
    if f not in readers:
        raise DataError(f"{path}: {ascii(f)} cannot hold {shape} data (use one of {', '.join(readers)})")
    return readers[f](path)
