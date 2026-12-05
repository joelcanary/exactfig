"""
Sets of cubes in which every cube has at most k neighbours, checked before they are drawn in isometric view.

The 3D version of data.dependent. The cells of a box are the vertices of the 3D kings graph: two cells are neighbours
when they differ by at most 1 in each coordinate, so a cell has 26 neighbours. A set is k-dependent when each of its
points has at most k neighbours in the set. A search program writes the sets it found (format `boards3d`); before a
single pixel is drawn the generator checks them against what the recipe states, and refuses to draw (ValueError naming
the first box that fails) if anything does not hold:

  k            every point has at most k of its 26 neighbours in the set
  topology     "torus": all three coordinates wrap around (on a side of 1 or 2 a neighbour may be the same cell twice
               and it counts twice, as in data.dependent); "plane": cells outside the box are empty
  population   every box has exactly this many points (0 = any)
  count        exactly this many boxes (0 = any)
  distinct     no two boxes are the same up to the symmetries of the box: the permutations of the axes that keep its
               sides (all 6 for a cube) with the 8 reflections, and on the torus the translations too

Drawing. Each point is a unit cube seen in isometric projection: x goes right and down, y left and down, z up. A cube
is a fixed sprite of three faces (top, the y face on the left, the x face on the right) computed with integer
inequalities only, and the cubes are painted in increasing x + y + z: of two cubes whose pictures overlap, the one with
the larger sum is in front, and two cubes with the same sum only touch along an edge. The faces are coloured by the
height of the cube (`color_by`), the top lightest; outlines are drawn where a face meets another face or the
background. `repeat` draws that many periods along each axis, so a torus shows how it tiles space. In isometric view the cubes
(x, y, z) and (x + 1, y + 1, z + 1) fall on the same place, so a sparse set can look packed; `explode` lifts each layer
by that many empty cube heights, so the layers read one by one.

Limits, checked before any work: telling the boxes apart costs, per box, its symmetries × the translations tried (one
per point on the torus) × its points, at most MAX_CANONICAL_WORK in all (as in data.dependent); the cubes painted, times
the pixels of a cube picture, at most MAX_DRAW_WORK; and an animation has turns × layers frames, within the pixel budget
of every animation (render checks it from spin_frames before the box is checked).

anim.dependent3d draws one box turning by quarter turns about the vertical axis; in each quarter it is built layer by
layer from the bottom (`build`), then held. A quarter turn maps the box onto a box with x and y swapped, which keeps the
picture the same size, so every frame has the same scale.
"""
from __future__ import annotations

from .. import fmath as fm
from ..pixel.canvas import Canvas
from .dependent import MAX_CANONICAL_WORK
from .motion import _check_delay

MAX_DRAW_WORK = 4 * 10 ** 7          # pixels of cube pictures painted, a cube hidden behind others counted too

OFFSETS = tuple((dx, dy, dz) for dz in (-1, 0, 1) for dy in (-1, 0, 1) for dx in (-1, 0, 1) if dx or dy or dz)


def neighbours(dims, cells: set, x, y, z, torus: bool) -> int:
    """Points of `cells` among the 26 neighbours of (x, y, z), with multiplicity on a small torus."""
    w, h, d = dims
    s = 0
    for dx, dy, dz in OFFSETS:
        u, v, t = x + dx, y + dy, z + dz
        if torus:
            s += ((u % w, v % h, t % d) in cells)
        elif 0 <= u < w and 0 <= v < h and 0 <= t < d:
            s += ((u, v, t) in cells)
    return s


def worst(dims, cells, torus: bool):
    """(largest number of neighbours of a point, a point that has it); (0, None) for the empty set."""
    best, at = 0, None
    for c in sorted(cells):
        n = neighbours(dims, cells, *c, torus)
        if at is None or n > best:
            best, at = n, c
    return best, at


def symmetries(dims) -> list:
    """The maps of the box onto itself: a permutation of the axes that keeps the sides, then a reflection of each axis.
    Each is a pair (perm, flips): the new coordinate i is the old coordinate perm[i], reflected if flips[i]."""
    perms = [(0, 1, 2), (0, 2, 1), (1, 0, 2), (1, 2, 0), (2, 0, 1), (2, 1, 0)]
    out = []
    for p in perms:
        if all(dims[p[i]] == dims[i] for i in range(3)):
            for f in range(8):
                out.append((p, tuple((f >> i) & 1 for i in range(3))))
    return out


def apply(sym, dims, c):
    p, f = sym
    return tuple((dims[i] - 1 - c[p[i]]) if f[i] else c[p[i]] for i in range(3))


def canonical(dims, cells, torus: bool) -> tuple:
    """The smallest image of the set under the symmetries of its box (see the module). On the torus only the
    translations that bring a point to (0, 0, 0) are tried: only they can give the smallest image."""
    w, h, d = dims
    best = None
    for s in symmetries(dims):
        img = [apply(s, dims, c) for c in cells]
        shifts = sorted({(-x % w, -y % h, -z % d) for x, y, z in img}) if torus and img else [(0, 0, 0)]
        for a, b, e in shifts:
            t = tuple(sorted(((x + a) % w, (y + b) % h, (z + e) % d) for x, y, z in img))
            if best is None or t < best:
                best = t
    return (w, h, d, best)


def canonical_work(boxes, torus: bool) -> int:
    """What telling the boxes apart costs: per box, its symmetries × the translations tried × its points."""
    return sum(len(symmetries(dims)) * len(cells) * (len(cells) if torus else 1) for dims, cells in boxes)


def check(boxes, p) -> dict:
    """Check the boxes against the recipe; ValueError on the first box that fails. Returns what was checked."""
    torus = p["topology"] == "torus"
    if p["count"] and len(boxes) != p["count"]:
        raise ValueError(f"boxes: {len(boxes)} boxes, the recipe states {p['count']}")
    if p["distinct"]:
        work = canonical_work(boxes, torus)
        if work > MAX_CANONICAL_WORK:
            raise ValueError(f"boxes: telling {len(boxes)} boxes apart up to symmetry takes {work} steps, more than "
                             f"{MAX_CANONICAL_WORK}: set distinct to false, or give fewer or smaller boxes")
    seen, most = {}, 0
    for k, (dims, cells) in enumerate(boxes):
        where = f"box {k + 1} ({dims[0]}x{dims[1]}x{dims[2]})"
        cs = set(cells)
        if p["population"] and len(cs) != p["population"]:
            raise ValueError(f"{where}: {len(cs)} points, the recipe states {p['population']}")
        m, at = worst(dims, cs, torus)
        if m > p["k"]:
            raise ValueError(f"{where}: the point {at} has {m} neighbours "
                             f"({'on the torus' if torus else 'in the box'}), more than k = {p['k']}")
        most = max(most, m)
        if p["distinct"]:
            c = canonical(dims, cs, torus)
            if c in seen:
                raise ValueError(f"{where}: the same as box {seen[c] + 1} up to the symmetries of the "
                                 f"{'torus' if torus else 'box'}")
            seen[c] = k
    return {"boxes": len(boxes), "most_neighbours": most}


# -- drawing

TOP, LEFT, RIGHT, EDGE = 1, 2, 3, 4


def sprite(a: int) -> list:
    """The picture of one cube, 4a × 4a pixels, as classes 0 (empty), TOP, LEFT, RIGHT, EDGE. Pixel (u, v) is tested
    at its centre, in doubled coordinates U = 2u + 1, V = 2v + 1 so that every test is on integers. The top is the
    rhombus with corners (0, a), (2a, 0), (4a, a), (2a, 2a); the left face hangs 2a below its lower-left side and the
    right face below its lower-right side."""
    n = 4 * a
    cls = [[0] * n for _ in range(n)]
    for v in range(n):
        V = 2 * v + 1
        for u in range(n):
            U = 2 * u + 1
            if abs(U - 4 * a) + 2 * abs(V - 2 * a) <= 4 * a:
                cls[v][u] = TOP
            elif U < 4 * a and 4 * a + U <= 2 * V < 12 * a + U:
                cls[v][u] = LEFT
            elif U >= 4 * a and 12 * a - U <= 2 * V < 20 * a - U:
                cls[v][u] = RIGHT
    out = [row[:] for row in cls]
    for v in range(n):
        for u in range(n):
            c = cls[v][u]
            if not c:
                continue
            for du, dv in ((1, 0), (-1, 0), (0, 1), (0, -1)):
                uu, vv = u + du, v + dv
                if not (0 <= uu < n and 0 <= vv < n) or cls[vv][uu] != c:
                    out[v][u] = EDGE
                    break
    return out


def extent(dims, a: int, e: int = 0) -> tuple:
    """Width and height in pixels of the isometric picture of a full box of these sides with cubes of unit a, its
    layers e cube heights apart."""
    w, h, d = dims
    return (w + h) * 2 * a, (w + h) * a + 2 * a * ((d - 1) * (1 + e) + 1)


def unit_for(dims, room_w: int, room_h: int, e: int = 0) -> int:
    """The largest cube unit a (pixels) whose picture of the box fits in room_w × room_h; 0 if none."""
    w, h, d = dims
    return max(0, min(room_w // (2 * (w + h)), room_h // (w + h + 2 * ((d - 1) * (1 + e) + 1))))


def shades(pal, p, d: int) -> list:
    """For each height z < d the (top, left, right) palette indices."""
    ramp = pal.ramp(p["ramp"])
    n = len(ramp) - 1
    out = []
    for z in range(d):
        t = p["tone"] if p["color_by"] == "one" or d == 1 else 0.35 + 0.6 * z / (d - 1)
        i = int(t * n + 0.5)
        out.append((ramp[min(n, i + 2)], ramp[i], ramp[max(0, i - 2)]))
    return out


def draw_box(cv: Canvas, ox: int, oy: int, dims, cells, a: int, spr, sh, edge, floor, e: int = 0) -> None:
    """Paint the cubes of `cells` (inside a box of sides `dims`) with the picture's top-left corner at (ox, oy). With
    e > 0 the layer z is lifted to the height z(1 + e): an exploded view, still a set of unit cubes on the integer
    grid, so painting in increasing x + y + height stays correct."""
    w, h, d = dims
    x0 = ox + (h - 1) * 2 * a                    # screen x of the cube (0, 0, ·)
    y0 = oy + (d - 1) * (1 + e) * 2 * a          # screen y of the cube (0, 0, 0)
    if floor is not None:                        # the outline of the floor (z = 0), behind every cube
        ew, eh = extent(dims, a, e)
        def fp(x, y):                            # the point (x, y, 0) of space; a corner on the far edge of the
            return (min(ox + ew - 1, x0 + 2 * a + (x - y) * 2 * a),   # picture is moved onto its last pixel
                    min(oy + eh - 1, y0 + 2 * a + (x + y) * a))
        pts = [fp(0, 0), fp(w, 0), fp(w, h), fp(0, h)]
        for i in range(4):
            (xa, ya), (xb, yb) = pts[i], pts[(i + 1) % 4]
            cv.line(xa, ya, xb, yb, floor)
    for x, y, z in sorted(cells, key=lambda c: (c[0] + c[1] + c[2] * (1 + e), c[2], c[1], c[0])):
        sx = x0 + (x - y) * 2 * a
        sy = y0 + (x + y) * a - z * (1 + e) * 2 * a
        top, left, right = sh[z]
        col = (None, top, left, right, edge)
        for v, row in enumerate(spr):
            for u, c in enumerate(row):
                if c:
                    cv.set(sx + u, sy + v, col[c])


def periodic(dims, cells, r: int):
    """The cells repeated r times along each axis: a box of sides r·dims."""
    w, h, d = dims
    big = (w * r, h * r, d * r)
    return big, [(x + i * w, y + j * h, z + k * d) for i in range(r) for j in range(r) for k in range(r)
                 for x, y, z in cells]


def _draw_budget(name: str, cubes: int, a: int) -> None:
    """Refuse a picture whose cubes would take more than MAX_DRAW_WORK pixels to paint, before painting any."""
    if cubes * (4 * a) * (4 * a) > MAX_DRAW_WORK:
        raise ValueError(f"{name}: {cubes} cubes of {4 * a}×{4 * a} pixels is more than {MAX_DRAW_WORK} pixels to "
                         "paint: give a smaller size, a smaller repeat or a max_unit")


def _colours(pal, p):
    edge = pal.ramp(p["edge_ramp"])[0]
    bg = pal.ramp(p["background"])[0] if p["background"] else None
    fr = pal.ramp(p["frame_ramp"])
    floor = fr[len(fr) // 2] if p["floor"] else None
    return edge, bg, floor


def dependent3d(seed, pal, w, h, p, data) -> Canvas:
    """Generator data.dependent3d: check the boxes (see the module), then draw each in isometric view, in file order."""
    boxes = data.boxes
    check(boxes, p)
    n = len(boxes)
    cols = p["columns"] or max(1, min(n, int(fm.floor(fm.sqrt(n * w / h) + 0.5))))
    rows = -(-n // cols)
    tw, th = w // cols, h // rows
    pad = p["padding"]
    r, e = p["repeat"], p["explode"]
    # the fit and the work come from the sides alone: the repeated boxes were built first, a 64³ box repeated 4 times
    # took a gigabyte before being refused
    a = min(unit_for(tuple(v * r for v in dims), tw - 2 * pad, th - 2 * pad, e) for dims, _ in boxes)
    if a < 1:
        raise ValueError(f"data.dependent3d: {n} boxes do not fit in {w}x{h} ({cols} columns, tiles of {tw}x{th} px); "
                         f"give a larger size, fewer columns or a smaller repeat")
    a = min(a, p["max_unit"]) if p["max_unit"] else a
    _draw_budget("data.dependent3d", sum(len(cells) for _, cells in boxes) * r * r * r, a)
    spr = sprite(a)
    edge, bg, floor = _colours(pal, p)
    cv = Canvas(w, h, pal)
    if bg is not None:
        cv.rect(0, 0, w - 1, h - 1, bg)
    ox, oy = (w - cols * tw) // 2, (h - rows * th) // 2
    for k, box in enumerate(boxes):
        dims, cells = periodic(*box, r)
        ew, eh = extent(dims, a, e)
        tx = ox + (k % cols) * tw + (tw - ew) // 2
        ty = oy + (k // cols) * th + (th - eh) // 2
        draw_box(cv, tx, ty, dims, cells, a, spr, shades(pal, p, dims[2]), edge, floor, e)
    return cv


def quarter(dims, cells):
    """A quarter turn about the vertical axis: (x, y, z) → (h − 1 − y, x, z), onto the box of sides (h, w, d)."""
    w, h, d = dims
    return (h, w, d), [(h - 1 - y, x, z) for x, y, z in cells]


def spin_frames(p, data):
    """The frames spin3d draws: per quarter turn, one for each layer of the (repeated) box if it is built, else one;
    None if the file has no box `box` (spin3d says so)."""
    if p["box"] > len(data.boxes):
        return None
    return p["turns"] * (data.boxes[p["box"] - 1][0][2] * p["repeat"] if p["build"] else 1)


def spun_cubes(dims, cells, p) -> int:
    """Cubes painted over all the frames of spin3d: built layer by layer, a cube at height z of a box D layers high is
    painted in D − z frames of each quarter turn; not built, once."""
    r, d = p["repeat"], dims[2]
    if p["build"]:
        per = r * r * sum(d * r - (z + k * d) for _, _, z in cells for k in range(r))
    else:
        per = len(cells) * r * r * r
    return p["turns"] * per


def spin3d(seed, pal, w, h, p, data) -> list:
    """Generator anim.dependent3d: check the boxes, then turn box `box` by quarter turns, building it layer by layer."""
    _check_delay(p["delay"])
    boxes = data.boxes
    check(boxes, p)
    if p["box"] > len(boxes):
        raise ValueError(f"anim.dependent3d: box {p['box']} asked, the file has {len(boxes)}")
    box = boxes[p["box"] - 1]
    pad = p["padding"]
    e = p["explode"]
    a = unit_for(tuple(v * p["repeat"] for v in box[0]), w - 2 * pad, h - 2 * pad, e)
    if a < 1:
        raise ValueError(f"anim.dependent3d: the box does not fit in {w}x{h}; give a larger size or a smaller repeat")
    a = min(a, p["max_unit"]) if p["max_unit"] else a
    _draw_budget("anim.dependent3d", spun_cubes(*box, p), a)
    dims, cells = periodic(*box, p["repeat"])
    spr = sprite(a)
    edge, bg, floor = _colours(pal, p)
    sh = shades(pal, p, dims[2])
    frames = []
    for t in range(p["turns"]):
        ew, eh = extent(dims, a, e)
        ox, oy = (w - ew) // 2, (h - eh) // 2
        levels = list(range(1, dims[2] + 1)) if p["build"] else [dims[2]]
        for lev in levels:
            cv = Canvas(w, h, pal)
            if bg is not None:
                cv.rect(0, 0, w - 1, h - 1, bg)
            draw_box(cv, ox, oy, dims, [c for c in cells if c[2] < lev], a, spr, sh, edge, floor, e)
            frames.append((p["delay"] * (p["hold"] if lev == dims[2] else 1), cv))
        dims, cells = quarter(dims, cells)
    return frames
