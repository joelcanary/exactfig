"""
What every reader shares: the error, the grid and points types, reading a file within its size limit, text, tables and JSON /
lo que comparten todos los lectores.
"""
from __future__ import annotations

import hashlib
import math
import os
import re
from dataclasses import dataclass

from .. import jsontext

MAX_BYTES = 64 * 1024 * 1024
MAX_CELLS = 4096 * 4096
MAX_POINTS = 200_000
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


def parse_json(text: str, path: str, error=DataError):
    """`jsontext.parse_json`, raising DataError unless told otherwise."""
    return jsontext.parse_json(text, path, error)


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
