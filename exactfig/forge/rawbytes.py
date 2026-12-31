"""
The bytes of a file as a picture, with exact statistics / los bytes de un fichero como imagen.

Each byte is a cell, in rows or along a Hilbert curve (neighbours in the file stay neighbours in the picture). A cipher, a
compressed file, a firmware image or a protocol capture shows its structure, or its lack of any:

  value    the byte, 0..255, along the ramp
  class    0x00, 0xff, printable ASCII, other control characters, and 0x80..0xfe
  repeat   blocks of `block` bytes that occur more than once, each in a colour of its own; the others plain. Encrypting block
           by block with no chaining (ECB) keeps the repeated blocks of the text: they show here, and `repeats` counts them

Computed exactly before drawing, and compared with what the recipe `claims`:

  size      bytes drawn                         distinct  different byte values
  blocks    whole blocks of `block` bytes       repeats   blocks equal to an earlier one
  entropy   −Σ p log2 p, bits per byte (0..8)   chi2      Pearson's statistic against 256 equally likely values, 255 degrees
                                                          of freedom (for random bytes about 255, standard deviation 22.6)

These describe the bytes; they prove nothing about a cipher's strength. High entropy is common to encrypted and to
compressed data.
"""
from __future__ import annotations

from math import isqrt

from .. import fmath as fm
from ..data.values import check_claims
from ..pixel.canvas import Canvas

CLASSES = 5


def statistics(data: bytes, block: int) -> dict[str, float]:
    """The facts of the module about `data`."""
    n = len(data)
    counts = [0] * 256
    for b in data:
        counts[b] += 1
    entropy = 0.0
    for c in counts:
        if c:
            entropy -= c / n * fm.log2(c / n)
    whole = n // block
    different = len({data[i * block:(i + 1) * block] for i in range(whole)})
    return {"size": n, "distinct": sum(1 for c in counts if c), "blocks": whole, "repeats": whole - different,
            "entropy": entropy, "chi2": (256 * sum(c * c for c in counts) - n * n) / n}


def hilbert(side: int, d: int) -> tuple[int, int]:
    """The cell (x, y) at distance d along the Hilbert curve that fills a side × side square, side a power of 2."""
    x = y = 0
    s = 1
    while s < side:
        rx = d // 2 & 1
        ry = (d ^ rx) & 1
        if ry == 0:
            if rx == 1:
                x, y = s - 1 - x, s - 1 - y
            x, y = y, x
        x, y = x + s * rx, y + s * ry
        d //= 4
        s *= 2
    return x, y


def byte_class(b: int) -> int:
    """0: 0x00 · 1: control · 2: printable ASCII · 3: 0x80..0xfe · 4: 0xff."""
    return 0 if b == 0 else 4 if b == 255 else 3 if b >= 128 else 2 if 32 <= b < 127 else 1


def selected(raw, p) -> bytes:
    """The part of the file that is drawn."""
    n = len(raw.data)
    if p["offset"] >= n:
        raise ValueError(f"offset {p['offset']} is beyond the {n} bytes of the file")
    return raw.data[p["offset"]:p["offset"] + p["length"]] if p["length"] else raw.data[p["offset"]:]


def layout(n: int, w: int, h: int, p) -> tuple[int, int, int]:
    """(columns, rows, cell size) of n bytes on a w × h canvas."""
    if p["order"] == "hilbert":
        side = 1
        while side * side < n:
            side *= 2
        cols, rows = side, side
    else:
        cols = p["columns"] or isqrt(n - 1) + 1
        rows = (n + cols - 1) // cols
    cell = p["cell"] or max(1, min(w // cols, h // rows))
    if cols * cell > w or rows * cell > h:
        raise ValueError(f"{n} bytes need {cols * cell} × {rows * cell} pixels; give a larger size, or draw a part with "
                         f"offset and length")
    return cols, rows, cell


def rawbytes(seed, pal, w, h, p, raw) -> Canvas:
    """Generator data.bytes: check the claims (see the module), then one cell per byte."""
    data = selected(raw, p)
    check_claims(p["claims"], statistics(data, p["block"]))
    cols, rows, cell = layout(len(data), w, h, p)
    ramp = pal.ramp(p["ramp"])
    if p["color_by"] == "value":
        colour = [ramp[b * len(ramp) // 256] for b in data]
    elif p["color_by"] == "class":
        colour = [ramp[byte_class(b) * (len(ramp) - 1) // (CLASSES - 1)] for b in data]
    else:
        size = p["block"]
        plain = pal.ramp(p["plain_ramp"])
        times: dict[bytes, int] = {}
        for i in range(len(data) // size):
            piece = data[i * size:(i + 1) * size]
            times[piece] = times.get(piece, 0) + 1
        order = {piece: k for k, piece in enumerate(q for q, t in times.items() if t > 1)}
        colour = []
        for i in range(0, len(data), size):
            piece = data[i:i + size]
            c = ramp[order[piece] % len(ramp)] if piece in order else plain[len(plain) // 2]
            colour += [c] * len(piece)
    cv = Canvas(w, h, pal)
    if p["background"]:
        cv.rect(0, 0, w - 1, h - 1, pal.ramp(p["background"])[0])
    ox, oy = (w - cols * cell) // 2, (h - rows * cell) // 2
    for i, c in enumerate(colour):
        x, y = hilbert(cols, i) if p["order"] == "hilbert" else (i % cols, i // cols)
        cv.rect(ox + x * cell, oy + y * cell, ox + (x + 1) * cell - 1, oy + (y + 1) * cell - 1, c)
    return cv
