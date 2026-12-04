"""
Annotations: vector marks drawn on a transparent canvas, meant as the top layer of a `compose` figure.

Each shape is a small object (the schema caps their number, points and text, so annotations cannot carry a picture):

  {"type": "line",     "points": [[x0, y0], [x1, y1]]}
  {"type": "polyline", "points": [[x, y], …]}            open path
  {"type": "polygon",  "points": [[x, y], …], "fill": b}  closed path, optionally filled
  {"type": "rect",     "points": [[x0, y0], [x1, y1]], "fill": b}
  {"type": "circle",   "points": [[cx, cy]], "r": radius, "fill": b}
  {"type": "marker",   "points": [[x, y], …], "r": arm}    a cross at each point
  {"type": "arrow",    "points": [[x0, y0], [x1, y1]], "r": head length}
  {"type": "text",     "points": [[x, y]], "text": "T = 0.5", "r": size}   top-left corner; 3×5 font, size = pixel scale
  {"type": "scalebar", "points": [[x, y]], "r": length, "text": "10 KM"}  a bar of `r` pixels with ticks and a label

Every shape takes "ramp" (the palette ramp whose first colour it uses, default "ink"). Coordinates are pixels of the native
canvas, x to the right and y down, unless "units": "unit" is given on the shape, in which case (0, 0) is the top-left corner
and (1, 1) the bottom-right one.

Each shape costs at most about the canvas, whatever its coordinates: the primitives below give the pixels of the Canvas
methods of the same names, but compute only the part on the canvas (a shape of 10⁷ pixels, which the schema allows in
"unit" coordinates, would otherwise be 10⁷ points, or 10¹⁴ for a filled disc, before any was found to be off the canvas).
"""
from __future__ import annotations

import math

from .. import fmath as fm
from ..pixel.canvas import Canvas

# A 3×5 bitmap font designed for this project: five rows of three cells per glyph, '#' = ink, '.' = empty.
FONT = {
    '0': '### #.# #.# #.# ###', '1': '.#. ##. .#. .#. ###', '2': '### ..# ### #.. ###', '3': '### ..# ### ..# ###', '4': '#.# #.# ### ..# ..#',
    '5': '### #.. ### ..# ###', '6': '### #.. ### #.# ###', '7': '### ..# ..# ..# ..#', '8': '### #.# ### #.# ###', '9': '### #.# ### ..# ###',
    'A': '.#. #.# ### #.# #.#', 'B': '##. #.# ##. #.# ##.', 'C': '### #.. #.. #.. ###', 'D': '##. #.# #.# #.# ##.', 'E': '### #.. ### #.. ###',
    'F': '### #.. ### #.. #..', 'G': '### #.. #.# #.# ###', 'H': '#.# #.# ### #.# #.#', 'I': '### .#. .#. .#. ###', 'J': '..# ..# ..# #.# ###',
    'K': '#.# #.# ##. #.# #.#', 'L': '#.. #.. #.. #.. ###', 'M': '#.# ### ### #.# #.#', 'N': '##. #.# #.# #.# #.#', 'O': '### #.# #.# #.# ###',
    'P': '### #.# ### #.. #..', 'Q': '### #.# #.# ### ..#', 'R': '##. #.# ##. #.# #.#', 'S': '### #.. ### ..# ###', 'T': '### .#. .#. .#. .#.',
    'U': '#.# #.# #.# #.# ###', 'V': '#.# #.# #.# #.# .#.', 'W': '#.# #.# ### ### #.#', 'X': '#.# #.# .#. #.# #.#', 'Y': '#.# #.# .#. .#. .#.',
    'Z': '### ..# .#. #.. ###', ' ': '... ... ... ... ...', '.': '... ... ... ... .#.', ',': '... ... ... .#. #..', ':': '... .#. ... .#. ...',
    '-': '... ... ### ... ...', '+': '... .#. ### .#. ...', '/': '..# ..# .#. #.. #..', '(': '.#. #.. #.. #.. .#.', ')': '.#. ..# ..# ..# .#.',
    '=': '... ### ... ### ...', '%': '#.# ..# .#. #.. #.#', "'": '.#. .#. ... ... ...', '!': '.#. .#. .#. ... .#.', '?': '### ..# .#. ... .#.',
    '<': '..# .#. #.. .#. ..#', '>': '#.. .#. ..# .#. #..', '_': '... ... ... ... ###', '*': '... #.# .#. #.# ...', '#': '#.# ### #.# ### #.#',
}
FONT = {ch: glyph.replace(" ", "") for ch, glyph in FONT.items()}   # 15 cells, row by row


def text_width(s: str, size: int = 1) -> int:
    """Width in pixels of `s` in the 3×5 font at the given pixel size (4 columns per character, minus one)."""
    return max(0, 4 * len(s) - 1) * size


def _pt(p, w, h, unit):
    return (p[0] * (w - 1), p[1] * (h - 1)) if unit else (p[0], p[1])


def _steps(a, s, n, size):
    """The steps i in 0..n for which a + s·i (s = ±1) is in 0..size-1."""
    lo, hi = (-a, size - 1 - a) if s > 0 else (a - (size - 1), a)
    return range(max(0, lo), min(n, hi) + 1)


def _line(cv, x0, y0, x1, y1, c):
    """Canvas.line: Bresenham's line between the rounded ends. It steps one pixel along its major axis at a time, and
    point i is off the start by floor((2·minor·i + major) / (2·major)) along the minor axis (tests/test_annotate.py
    checks this against pxmath.line), so only the steps on the canvas are computed."""
    x0, y0, x1, y1 = (int(round(v)) for v in (x0, y0, x1, y1))
    dx, dy = abs(x1 - x0), abs(y1 - y0)
    sx, sy = (1 if x0 < x1 else -1), (1 if y0 < y1 else -1)
    if dx >= dy:
        for i in _steps(x0, sx, dx, cv.w):
            cv.set(x0 + sx * i, y0 + sy * ((2 * dy * i + dx) // (2 * dx) if dx else 0), c)
    else:
        for i in _steps(y0, sy, dy, cv.h):
            cv.set(x0 + sx * ((2 * dx * i + dy) // (2 * dy)), y0 + sy * i, c)


def _octant_x(r, y):
    """x of the midpoint circle of radius r on row y of its octant x ≥ y: the largest x with x(x - 1) < r² - y²
    (-1 when there is none), as pxmath.circle reaches it step by step."""
    n = 4 * (r * r - y * y) - 3
    return (math.isqrt(n) + 1) // 2 if n >= 0 else -1


def _circle(cv, cx, cy, r, c):
    """Canvas.circle: the midpoint circle, on the rows that can reach the canvas only."""
    cx, cy, r = int(round(cx)), int(round(cy)), int(round(r))
    if r < 0:
        return
    lo, hi = 0, r                                  # the octant ends at the last y with x(y) ≥ y
    while lo < hi:
        mid = (lo + hi + 1) // 2
        lo, hi = (mid, hi) if _octant_x(r, mid) >= mid else (lo, mid - 1)
    rows = set()
    for a, b in ((-cy, cv.h - 1 - cy), (cy - (cv.h - 1), cy), (-cx, cv.w - 1 - cx), (cx - (cv.w - 1), cx)):
        rows.update(range(max(a, 0), min(b, lo) + 1))
    for y in sorted(rows):
        x = _octant_x(r, y) if r else 0
        for a, b in ((x, y), (y, x), (-y, x), (-x, y), (-x, -y), (-y, -x), (y, -x), (x, -y)):
            cv.set(cx + a, cy + b, c)


def _disc(cv, cx, cy, r, c):
    """Canvas.disc: the pixel centres with (x - cx)² + (y - cy)² ≤ r² + 0.25, looked for on the canvas only."""
    for y in range(max(int(cy - r - 1), 0), min(int(cy + r + 2), cv.h)):
        for x in range(max(int(cx - r - 1), 0), min(int(cx + r + 2), cv.w)):
            if (x - cx) * (x - cx) + (y - cy) * (y - cy) <= r * r + 0.25:
                cv.set(x, y, c)


def _rect(cv, x0, y0, x1, y1, c):
    """Canvas.rect: the filled rectangle between two corners (truncated to integers), on the canvas only."""
    for y in range(max(int(y0), 0), min(int(y1) + 1, cv.h)):
        for x in range(max(int(x0), 0), min(int(x1) + 1, cv.w)):
            cv.set(x, y, c)


def _polygon(cv, pts, c):
    """Canvas.polygon: even-odd scan fill sampling each pixel centre, on the rows and spans of the canvas only."""
    ys = [p[1] for p in pts]
    for y in range(max(int(math.floor(min(ys))), 0), min(int(math.ceil(max(ys))), cv.h - 1) + 1):
        yc = y + 0.5
        xs = []
        for (x0, y0), (x1, y1) in zip(pts, pts[1:] + pts[:1]):
            if (y0 <= yc < y1) or (y1 <= yc < y0):
                xs.append(x0 + (yc - y0) * (x1 - x0) / (y1 - y0))
        xs.sort()
        for a, b in zip(xs[::2], xs[1::2]):
            for x in range(max(int(math.ceil(a - 0.5)), 0), min(int(math.floor(b - 0.5)), cv.w - 1) + 1):
                cv.set(x, y, c)


def _text(cv, x, y, s, size, c):
    """`s` in the 3×5 font with its top-left corner at the integers (x, y), each cell of a glyph a size×size block.
    The blocks never overlap and only their part on the canvas is painted, so a huge size costs the canvas."""
    for k, ch in enumerate(s.upper()):
        glyph = FONT.get(ch, FONT["?"])
        for j in range(5):
            for i in range(3):
                if glyph[j * 3 + i] == "#":
                    bx, by = x + (4 * k + i) * size, y + j * size
                    for py in range(max(by, 0), min(by + size, cv.h)):
                        for px in range(max(bx, 0), min(bx + size, cv.w)):
                            cv.set(px, py, c)


def annotate(seed, pal, w, h, p) -> Canvas:
    """Draw the recipe's shapes, in order, on a transparent canvas."""
    cv = Canvas(w, h, pal)
    for s in p["shapes"]:
        c = pal.ramp(s.get("ramp", "ink"))[0]
        unit = s.get("units") == "unit"
        pts = [_pt(q, w, h, unit) for q in s.get("points", [])]
        r = s.get("r", 1)
        r = r * min(w - 1, h - 1) if unit and s["type"] in ("circle", "scalebar") else r
        t = s["type"]
        if t in ("line", "polyline", "arrow"):
            for a, b in zip(pts, pts[1:]):
                _line(cv, a[0], a[1], b[0], b[1], c)
            if t == "arrow":
                (x0, y0), (x1, y1) = pts[0], pts[-1]
                ang = fm.atan2(y1 - y0, x1 - x0)
                for side in (-1.0, 1.0):
                    a = ang + fm.pi - side * 0.45
                    _line(cv, x1, y1, x1 + r * fm.cos(a), y1 + r * fm.sin(a), c)
        elif t == "polygon":
            if s.get("fill"):
                _polygon(cv, pts, c)
            for a, b in zip(pts, pts[1:] + pts[:1]):
                _line(cv, a[0], a[1], b[0], b[1], c)
        elif t == "rect":
            (x0, y0), (x1, y1) = pts
            if s.get("fill"):
                _rect(cv, x0, y0, x1, y1, c)
            for a, b in (((x0, y0), (x1, y0)), ((x1, y0), (x1, y1)), ((x1, y1), (x0, y1)), ((x0, y1), (x0, y0))):
                _line(cv, a[0], a[1], b[0], b[1], c)
        elif t == "circle":
            (cx, cy), = pts
            (_disc if s.get("fill") else _circle)(cv, cx, cy, int(fm.floor(r + 0.5)), c)
        elif t == "marker":
            arm = max(1, int(r))
            for x, y in pts:
                _line(cv, x - arm, y, x + arm, y, c)
                _line(cv, x, y - arm, x, y + arm, c)
        elif t == "text":
            (x, y), = pts
            _text(cv, int(fm.floor(x + 0.5)), int(fm.floor(y + 0.5)), s.get("text", ""), max(1, int(r)), c)
        elif t == "scalebar":
            (x, y), = pts
            length = int(fm.floor(r + 0.5))
            _line(cv, x, y, x + length, y, c)
            _line(cv, x, y - 2, x, y + 2, c)
            _line(cv, x + length, y - 2, x + length, y + 2, c)
            label = s.get("text", "")
            if label:
                _text(cv, int(x + (length - text_width(label)) / 2), int(y) - 8, label, 1, c)
    return cv
