"""
Readers of the grids that scientific programs exchange / rejillas de programas científicos.

  asc    Esri ASCII grid (ArcGIS, QGIS, GDAL, GRASS): a header `ncols`, `nrows`, `xllcorner` or `xllcenter`, `yllcorner`
         or `yllcenter`, `cellsize`, and optionally `nodata_value`, one `name value` per line in any order and case; then
         nrows × ncols numbers, the northernmost row first. A value equal to `nodata_value` is missing.
  mtx    Matrix Market exchange format (SciPy, Julia, MATLAB, the SuiteSparse collection): `coordinate` (sparse; an entry
         that is not listed is 0) or `array` (dense, by columns); `real`, `integer` or `pattern` (each entry is 1);
         `general`, `symmetric` or `skew-symmetric`. Row 1 of the matrix is the top row of the grid.
  fits   FITS (astronomy, space missions): the first 2-D image of the file, in the primary data unit or in an IMAGE
         extension; BITPIX 8, 16, 32, 64, -32 or -64, big-endian; value = BZERO + BSCALE · stored; BLANK and NaN are
         missing. The first row stored is the bottom of the picture, as the standard recommends to display it.

What a file cannot say without a choice is refused, never guessed: complex matrices, an entry listed twice, a cube of
images, a compressed FITS image. Every number is parsed or unpacked exactly, so a file gives the same doubles everywhere.
"""
from __future__ import annotations

import math
import re
import struct

from .common import MAX_CELLS, DataError, Grid, _check_grid, _lines, _num, _read, read_text

_NATURAL = re.compile(r"[0-9]{1,9}")


def _count(tok: str, where: str, what: str) -> int:
    """A size or an index: one to nine ASCII digits."""
    if not _NATURAL.fullmatch(tok):
        raise DataError(f"{where}: {what} {ascii(tok)} is not a whole number of at most 9 digits")
    return int(tok)


def _cells(w: int, h: int, path: str) -> None:
    if w < 1 or h < 1:
        raise DataError(f"{path}: an empty grid, {w}×{h}")
    if w * h > MAX_CELLS:
        raise DataError(f"{path}: {w}×{h} cells is more than the limit of {MAX_CELLS}")


# ------------------------------------------------------------------------------------------------ Esri ASCII grid

_ASC_KEYS = ("ncols", "nrows", "xllcorner", "xllcenter", "yllcorner", "yllcenter", "cellsize", "nodata_value")


def read_asc(path: str) -> Grid:
    """A grid from an Esri ASCII raster (see the module)."""
    head: dict[str, str] = {}
    toks: list[tuple[int, str]] = []
    in_head = True
    w = h = 0
    for n, ln in enumerate(_lines(read_text(path)), 1):
        words = ln.split()
        if not words:
            continue
        key = words[0].lower()
        if in_head and key in _ASC_KEYS:
            if len(words) != 2:
                raise DataError(f"{path}:{n}: the header line {key} needs one value, found {len(words) - 1}")
            if key in head:
                raise DataError(f"{path}:{n}: {key} appears twice in the header")
            head[key] = words[1]
            continue
        if in_head:
            in_head = False
            missing = [k for k in ("ncols", "nrows", "cellsize") if k not in head]
            if missing:
                raise DataError(f"{path}:{n}: the header of an Esri ASCII grid has no {missing[0]}")
            w = _count(head["ncols"], path, "ncols")
            h = _count(head["nrows"], path, "nrows")
            _cells(w, h, path)
        if len(toks) + len(words) > w * h:
            raise DataError(f"{path}:{n}: more than the {w}×{h} values the header states")
        toks += [(n, t) for t in words]
    if in_head:
        raise DataError(f"{path}: no data")
    if len(toks) != w * h:
        raise DataError(f"{path}: {len(toks)} values, the header states {w}×{h}")
    nodata = _num(head["nodata_value"], f"{path}: nodata_value") if "nodata_value" in head else math.nan
    vals = [_num(t, f"{path}:{n}") for n, t in toks]
    vals = [math.nan if v == nodata else v for v in vals]
    return _check_grid([vals[y * w:(y + 1) * w] for y in range(h)], path)


# ------------------------------------------------------------------------------------------------ Matrix Market

_MTX = {"layout": ("coordinate", "array"), "field": ("real", "integer", "pattern"),
        "symmetry": ("general", "symmetric", "skew-symmetric")}


def read_mtx(path: str) -> Grid:
    """A matrix from a Matrix Market file, as a dense grid (see the module)."""
    rows = [(n, ln.split()) for n, ln in enumerate(_lines(read_text(path)), 1)]
    first = [t.lower() for t in rows[0][1]] if rows else []
    if len(first) != 5 or first[0] != "%%matrixmarket" or first[1] != "matrix":
        raise DataError(f"{path}: a Matrix Market file starts with '%%MatrixMarket matrix LAYOUT FIELD SYMMETRY'")
    for (what, known), got in zip(_MTX.items(), first[2:]):
        if got not in known:
            raise DataError(f"{path}: the {what} {ascii(got)} is not read (use one of {', '.join(known)})")
    layout, field, symmetry = first[2:]
    if layout == "array" and field == "pattern":
        raise DataError(f"{path}: an array has values, its field cannot be 'pattern'")
    if field == "pattern" and symmetry == "skew-symmetric":
        raise DataError(f"{path}: a pattern cannot be skew-symmetric")
    body = [(n, t) for n, t in rows[1:] if t and not t[0].startswith("%")]
    if not body:
        raise DataError(f"{path}: no size line")
    n, size = body[0]
    want = 3 if layout == "coordinate" else 2
    if len(size) != want:
        raise DataError(f"{path}:{n}: the size line of {layout} data has {want} numbers, found {len(size)}")
    h, w = _count(size[0], f"{path}:{n}", "size"), _count(size[1], f"{path}:{n}", "size")
    _cells(w, h, path)
    if symmetry != "general" and w != h:
        raise DataError(f"{path}: a {symmetry} matrix is square, this one is {h}×{w}")
    entries = _coordinates(body, field, w, h, path) if layout == "coordinate" else _array(body, symmetry, w, h, path)
    grid = [[0.0] * w for _ in range(h)]
    for n, i, j, v in entries:
        if symmetry != "general" and (i < j or (i == j and symmetry == "skew-symmetric")):
            part = "on or below" if symmetry == "symmetric" else "below"
            raise DataError(f"{path}:{n}: entry ({i}, {j}): a {symmetry} file lists only the entries {part} the diagonal")
        grid[i - 1][j - 1] = v
        if symmetry != "general" and i != j:
            grid[j - 1][i - 1] = v if symmetry == "symmetric" else 0.0 - v
    return _check_grid(grid, path)


def _coordinates(body, field: str, w: int, h: int, path: str):
    """The entries (line, row, column, value) of coordinate data, rows and columns from 1, none listed twice."""
    n, size = body[0]
    count = _count(size[2], f"{path}:{n}", "size")
    if len(body) - 1 != count:
        raise DataError(f"{path}: {len(body) - 1} entries, the size line states {count}")
    want, seen, out = 2 if field == "pattern" else 3, set(), []
    for n, toks in body[1:]:
        if len(toks) != want:
            raise DataError(f"{path}:{n}: an entry of a {field} matrix has {want} numbers, found {len(toks)}")
        i, j = _count(toks[0], f"{path}:{n}", "row"), _count(toks[1], f"{path}:{n}", "column")
        if not (1 <= i <= h and 1 <= j <= w):
            raise DataError(f"{path}:{n}: entry ({i}, {j}) is outside the {h}×{w} matrix")
        if (i, j) in seen:
            raise DataError(f"{path}:{n}: entry ({i}, {j}) is listed twice")
        seen.add((i, j))
        out.append((n, i, j, 1.0 if field == "pattern" else _num(toks[2], f"{path}:{n}")))
    return out


def _array(body, symmetry: str, w: int, h: int, path: str):
    """The entries of array data: one value per line, by columns; of a symmetric matrix only the lower triangle."""
    low = {"general": lambda j: 1, "symmetric": lambda j: j, "skew-symmetric": lambda j: j + 1}[symmetry]
    count = sum(h - low(j) + 1 for j in range(1, w + 1))
    if len(body) - 1 != count:
        raise DataError(f"{path}: {len(body) - 1} values, a {symmetry} {h}×{w} array has {count}")
    out, k = [], 1
    for j in range(1, w + 1):
        for i in range(low(j), h + 1):
            n, toks = body[k]
            k += 1
            if len(toks) != 1:
                raise DataError(f"{path}:{n}: an array has one value per line, found {len(toks)}")
            out.append((n, i, j, _num(toks[0], f"{path}:{n}")))
    return out


# ------------------------------------------------------------------------------------------------ FITS

_FITS_BLOCK = 2880
_FITS_CARDS = _FITS_BLOCK // 80
_BITPIX = {"8": "B", "16": "h", "32": "i", "64": "q", "-32": "f", "-64": "d"}
_FITS_INT = re.compile(r"-?[0-9]{1,18}")


def _fits_header(raw: bytes, pos: int, path: str) -> tuple[dict[str, str], int]:
    """The cards `KEYWORD = value` of the header at `pos` (the first of each keyword, text without quotes, no
    comment), and where its data start."""
    cards: dict[str, str] = {}
    while True:
        block = raw[pos:pos + _FITS_BLOCK]
        if len(block) < _FITS_BLOCK:
            raise DataError(f"{path}: the FITS header at byte {pos} is cut short (no END card)")
        pos += _FITS_BLOCK
        for k in range(_FITS_CARDS):
            card = block[k * 80:(k + 1) * 80]
            if any(b < 32 or b > 126 for b in card):
                raise DataError(f"{path}: a FITS header card holds a byte that is not printable ASCII")
            text = card.decode("ascii")
            key = text[:8].rstrip(" ")
            if key == "END":
                return cards, pos
            if text[8:10] != "= " or key in cards:
                continue
            value = text[10:].strip(" ")
            cards[key] = value[1:].split("'", 1)[0].rstrip(" ") if value.startswith("'") else value.split("/", 1)[0].strip(" ")


def _fits_int(cards: dict[str, str], key: str, default: int | None, path: str) -> int:
    if key not in cards and default is not None:
        return default
    text = cards.get(key, "")
    if not _FITS_INT.fullmatch(text):
        raise DataError(f"{path}: the FITS keyword {key} is {ascii(text)}, not a whole number")
    return int(text)


def read_fits(path: str) -> Grid:
    """The first 2-D image of a FITS file (see the module)."""
    raw = _read(path)
    if not raw.startswith(b"SIMPLE  ="):
        raise DataError(f"{path}: not a FITS file (it starts with 'SIMPLE  =')")
    pos, unit = 0, 0
    while pos < len(raw):
        cards, data = _fits_header(raw, pos, path)
        naxis = _fits_int(cards, "NAXIS", None, path)
        if not 0 <= naxis <= 999:
            raise DataError(f"{path}: NAXIS = {naxis} is not in 0..999")
        axes = [_fits_int(cards, f"NAXIS{i}", None, path) for i in range(1, naxis + 1)]
        if any(a < 0 for a in axes):
            raise DataError(f"{path}: a negative axis in FITS unit {unit}")
        bitpix = cards.get("BITPIX", "")
        if bitpix not in _BITPIX:
            raise DataError(f"{path}: BITPIX {ascii(bitpix)} is not one of {', '.join(_BITPIX)}")
        cells = 1 if axes else 0
        for a in axes:
            cells = min(cells * a, 2 ** 62)
        image = unit == 0 or cards.get("XTENSION") == "IMAGE"
        if image and cells:
            while len(axes) > 2 and axes[-1] == 1:
                axes.pop()
            if len(axes) != 2:
                raise DataError(f"{path}: the image of FITS unit {unit} has {len(axes)} axes ({'×'.join(map(str, axes))}): "
                                f"a grid has two; save the plane to draw as an image of its own")
            return _fits_image(raw, data, cards, bitpix, axes[0], axes[1], path)
        extra, groups = _fits_int(cards, "PCOUNT", 0, path), _fits_int(cards, "GCOUNT", 1, path)
        size = abs(int(bitpix)) // 8 * groups * (extra + cells)
        if size < 0 or data + size > len(raw):
            raise DataError(f"{path}: the data of FITS unit {unit} are cut short")
        pos = data + (size + _FITS_BLOCK - 1) // _FITS_BLOCK * _FITS_BLOCK
        unit += 1
    raise DataError(f"{path}: no 2-D image in the FITS file (tables and compressed images are not read)")


def _fits_image(raw: bytes, pos: int, cards, bitpix: str, w: int, h: int, path: str) -> Grid:
    _cells(w, h, path)
    code, width = _BITPIX[bitpix], abs(int(bitpix)) // 8
    if pos + w * h * width > len(raw):
        raise DataError(f"{path}: {len(raw) - pos} bytes of data, a {w}×{h} image of BITPIX {bitpix} has {w * h * width}")
    scale = _fits_float(cards, "BSCALE", 1.0, path)
    zero = _fits_float(cards, "BZERO", 0.0, path)
    blank = _fits_int(cards, "BLANK", None, path) if "BLANK" in cards and not bitpix.startswith("-") else None
    rows = []
    for y in range(h - 1, -1, -1):                               # the first row stored is the bottom one
        row = []
        for v in struct.unpack_from(f">{w}{code}", raw, pos + y * w * width):
            x = math.nan if v == blank else float(v)
            x = zero + scale * x
            if math.isinf(x):
                raise DataError(f"{path}: infinite value")
            row.append(x)
        rows.append(row)
    return _check_grid(rows, path)


def _fits_float(cards, key: str, default: float, path: str) -> float:
    if key not in cards:
        return default
    v = _num(cards[key].replace("D", "E").replace("d", "e"), f"{path}: {key}")
    if v != v:
        raise DataError(f"{path}: {key} has no value")
    return v
