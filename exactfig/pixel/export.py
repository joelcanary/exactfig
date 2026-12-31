"""
The pixels of an image as other programs read them / los píxeles de una imagen en formatos de otros programas.

Every form is exact: it holds the palette index of each pixel, or its colour, never a resampled or compressed copy.

  csv   one row of palette indices per line, a transparent pixel left empty; `#` lines name the colours (spreadsheets,
        R, Julia, gnuplot; exactfig reads it back as a grid)
  npy   NumPy array of the palette indices, int16, shape (height, width), −1 = transparent
  ppm   Netpbm P6, 8-bit RGB (ImageMagick, GIMP, OpenCV); it has no transparency, so a transparent pixel is refused
  txt   one character per pixel, 0-9 A-Z a-z for the colours in order of the palette and `.` for a transparent pixel, then
        the legend (a terminal, an e-mail, a braille display)
  tex   TikZ: one filled rectangle per run of equal pixels, 1 unit = 1 pixel (a LaTeX document, with no image file)
"""
from __future__ import annotations

import struct

FORMATS = ("csv", "npy", "ppm", "txt", "tex")
LETTERS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz"
MAX_RUNS = 100_000                  # rectangles of a TikZ picture


def indices(w: int, h: int, rgba: bytes, palette: list[str]) -> list[list[int]]:
    """The palette index of each pixel, row by row, −1 where it is transparent. Two equal colours of a palette count as the
    first of them."""
    known: dict[bytes, int] = {}
    for i, c in enumerate(palette):
        known.setdefault(bytes.fromhex(c[1:]), i)
    out = []
    for y in range(h):
        row = rgba[y * w * 4:(y + 1) * w * 4]
        out.append([known[row[x:x + 3]] if row[x + 3] else -1 for x in range(0, w * 4, 4)])
    return out


def _csv(rows, palette):
    used = sorted({c for r in rows for c in r if c >= 0})
    head = ["# palette index of each pixel, one row per line; empty = transparent"]
    head += [f"# {i} = {palette[i][1:]}" for i in used]
    return ("\n".join(head + [",".join("" if c < 0 else str(c) for c in r) for r in rows]) + "\n").encode("ascii")


def _npy(rows, palette):
    h, w = len(rows), len(rows[0])
    header = "{'descr': '<i2', 'fortran_order': False, 'shape': (%d, %d), }" % (h, w)
    header += " " * ((64 - (10 + len(header) + 1) % 64) % 64) + "\n"
    return (b"\x93NUMPY\x01\x00" + struct.pack("<H", len(header)) + header.encode("ascii")
            + b"".join(struct.pack(f"<{w}h", *r) for r in rows))


def _ppm(rows, palette):
    if any(c < 0 for r in rows for c in r):
        raise ValueError("a PPM file has no transparency and this image has transparent pixels: give the recipe a "
                         "background, or export csv, npy, txt or tex")
    rgb = [bytes.fromhex(c[1:]) for c in palette]
    return b"P6\n%d %d\n255\n" % (len(rows[0]), len(rows)) + b"".join(rgb[c] for r in rows for c in r)


def _txt(rows, palette):
    used = sorted({c for r in rows for c in r if c >= 0})
    if used and used[-1] >= len(LETTERS):
        raise ValueError(f"a text picture has {len(LETTERS)} characters for colours and this image uses colour "
                         f"{used[-1]} of its palette: export csv or npy")
    body = ["".join("." if c < 0 else LETTERS[c] for c in r) for r in rows]
    return ("\n".join(body + [""] + [f"{LETTERS[i]} = {palette[i]}" for i in used]) + "\n").encode("ascii")


def _tex(rows, palette):
    runs = []
    for y, r in enumerate(rows):
        x0 = 0
        for x in range(1, len(r) + 1):
            if x == len(r) or r[x] != r[x0]:
                if r[x0] >= 0:
                    runs.append((r[x0], x0, y, x))
                x0 = x
    if len(runs) > MAX_RUNS:
        raise ValueError(f"{len(runs)} runs of equal pixels is more than {MAX_RUNS} for a TikZ picture: include the "
                         f"PNG in the document instead")
    out = ["% needs \\usepackage{tikz}; one unit is one pixel", "\\begin{tikzpicture}[x=1bp,y=-1bp]"]
    out += [f"\\definecolor{{xf{i}}}{{HTML}}{{{palette[i][1:].upper()}}}" for i in sorted({c for c, *_ in runs})]
    out += [f"\\fill[xf{c}] ({a},{y}) rectangle ({b},{y + 1});" for c, a, y, b in runs]
    return ("\n".join(out + ["\\end{tikzpicture}"]) + "\n").encode("ascii")


def encode(fmt: str, w: int, h: int, rgba: bytes, palette: list[str]) -> bytes:
    """The file of the image in one of FORMATS; ValueError when the format cannot hold it exactly."""
    writers = {"csv": _csv, "npy": _npy, "ppm": _ppm, "txt": _txt, "tex": _tex}
    return writers[fmt](indices(w, h, rgba, palette), palette)
