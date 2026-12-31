"""
Readers of cell patterns, boards, boxes and colourings / patrones de celdas, tableros, cajas y coloraciones.
"""
from __future__ import annotations

import re
from dataclasses import dataclass

from ..jsontext import MAX_DIGITS
from .common import DataError, read_text

MAX_BOX_SIDE = 64
MAX_COLORING = 5000
MAX_COLORS = 64
MAX_PATTERNS = 100_000
MAX_PATTERN_SIDE = 256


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
