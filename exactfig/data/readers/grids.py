"""
Readers of numbers on a grid, of scattered points and of sequences of grids / rejillas, puntos y fotogramas.
"""
from __future__ import annotations

import math
import re
import struct
from dataclasses import dataclass

from .common import DataError, Grid, MAX_CELLS, Points, _check_grid, _check_points, _is_number, _json, _json_num, _num, _read, _table, read_text

MAX_FRAMES = 1000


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


_U64 = 2 ** 64 - 1


def _netpbm_number(digits: bytes) -> tuple[int, str]:
    """A number of a Netpbm header or ASCII raster (ASCII digits): its value, saturated at 2**64 - 1, and its exact text
    without leading zeros, for the messages. int() of the digits refused more than 4300 of them (or what
    PYTHONINTMAXSTRDIGITS says) with its own ValueError, naming neither the file nor the reason."""
    t = digits.lstrip(b"0").decode("ascii") or "0"
    return (min(int(t), _U64) if len(t) <= 20 else _U64), t


def _netpbm_head(data: bytes, kind: str, path: str) -> tuple[list[tuple[int, str]], int]:
    """Width, height and maxval of a PGM or PPM file, each as read by _netpbm_number, and where the header ends."""
    pos, head = 2, []
    while len(head) < 3:                         # comments run to the end of the line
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
            raise DataError(f"{path}: bad {kind} header")
        head.append(_netpbm_number(data[start:pos]))
    return head, pos


def _netpbm_samples(data: bytes, pos: int, n: int, path: str) -> list[int]:
    """The first n samples of an ASCII raster."""
    toks = data[pos:].split()
    if len(toks) < n:
        raise DataError(f"{path}: {len(toks)} samples, expected {n}")
    for t in toks[:n]:
        if not t.isdigit():                      # bytes: ASCII digits only (int() would also take a sign or "_")
            raise DataError(f"{path}: sample {ascii(t.decode('latin-1'))} is not a number")
    return [_netpbm_number(t)[0] for t in toks[:n]]


def read_pgm(path: str) -> Grid:
    """A grid from a Netpbm greymap, ASCII (P2) or binary (P5), 8 or 16 bits (big-endian)."""
    data = _read(path)
    magic = data[:2]
    if magic not in (b"P2", b"P5"):
        raise DataError(f"{path}: not a PGM file (P2 or P5)")
    ((w, wt), (h, ht), (maxval, _)), pos = _netpbm_head(data, "PGM", path)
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
        vals = _netpbm_samples(data, pos, w * h, path)
    if any(v > maxval for v in vals):
        raise DataError(f"{path}: a sample is larger than maxval {maxval}")
    rows = [[float(v) for v in vals[y * w:(y + 1) * w]] for y in range(h)]
    return Grid(w, h, rows)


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
