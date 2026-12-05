"""data.dependent3d and anim.dependent3d on what they must refuse before the work, found while porting them to Rust:
the repeated boxes were built before checking that they fit (a gigabyte for a 64³ box repeated 4 times), the cubes to
paint had no limit (hours), the animation's frames (turns × layers) escaped the pixel budget, and telling the boxes apart
tried every translation of the torus."""
import os
import random
import tempfile
import time
import unittest

from exactfig import render
from exactfig.forge import dependent3d as d3


def every_translation(dims, cells):
    """The canonical form as it was on the torus: all w·h·d translations."""
    w, h, d = dims
    best = None
    for s in d3.symmetries(dims):
        img = [d3.apply(s, dims, c) for c in cells]
        for a in range(w):
            for b in range(h):
                for e in range(d):
                    t = tuple(sorted(((x + a) % w, (y + b) % h, (z + e) % d) for x, y, z in img))
                    if best is None or t < best:
                        best = t
    return (w, h, d, best)


def box_line(w, h, d, on):
    layers = [" ".join("".join("O" if on(x, y, z) else "." for x in range(w)) for y in range(h)) for z in range(d)]
    return f"{w}x{h}x{d}: " + " | ".join(layers)


class Dependent3d(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()

    def tearDown(self):
        self.dir.cleanup()

    def run_box(self, line, gen, size, **params):
        with open(os.path.join(self.dir.name, "b.boards3d"), "w", encoding="utf-8") as fh:
            fh.write(line + "\n")
        return render.render({"generator": gen, "seed": 1, "palette": "sci", "size": list(size),
                              "params": dict({"k": 26, "distinct": False}, **params),
                              "input": {"path": "b.boards3d", "format": "boards3d"}}, self.dir.name)

    def refuses(self, words, line, gen, size, **params):
        t = time.monotonic()
        with self.assertRaises(ValueError) as cm:
            self.run_box(line, gen, size, **params)
        self.assertEqual(str(cm.exception), words)
        self.assertLess(time.monotonic() - t, 3)

    def test_canonical_tries_only_what_can_win(self):
        r = random.Random(20261205)
        for _ in range(150):
            dims = tuple(r.randint(1, 3) for _ in range(3))
            if r.random() < 0.3:
                dims = (dims[0],) * 3
            cells = {tuple(r.randrange(v) for v in dims) for _ in range(r.randint(0, 6))}
            self.assertEqual(d3.canonical(dims, cells, True), every_translation(dims, cells))

    def test_distinct_budget(self):
        self.refuses("boxes: telling 1 boxes apart up to symmetry takes 201326592 steps, more than 100000000: set "
                     "distinct to false, or give fewer or smaller boxes",
                     box_line(16, 16, 16, lambda x, y, z: (x + y + z) % 2 == 0), "data.dependent3d", (512, 512),
                     distinct=True)

    def test_fit_before_repeating(self):
        self.refuses("data.dependent3d: 1 boxes do not fit in 64x64 (1 columns, tiles of 64x64 px); give a larger "
                     "size, fewer columns or a smaller repeat",
                     box_line(32, 32, 32, lambda x, y, z: True), "data.dependent3d", (64, 64), repeat=4)

    def test_cubes_to_paint(self):
        self.refuses("data.dependent3d: 262144 cubes of 28×28 pixels is more than 40000000 pixels to paint: give a "
                     "smaller size, a smaller repeat or a max_unit",
                     box_line(16, 16, 16, lambda x, y, z: True), "data.dependent3d", (2048, 2048), repeat=4)
        self.refuses("anim.dependent3d: 640 cubes of 252×252 pixels is more than 40000000 pixels to paint: give a "
                     "smaller size, a smaller repeat or a max_unit",
                     box_line(4, 4, 4, lambda x, y, z: True), "anim.dependent3d", (1024, 1024), hold=1)

    def test_frames_budget_before_drawing(self):
        self.refuses("1024 frames of 1024×1024 is more than 64000000 pixels in all: use fewer frames, a smaller size "
                     "or a smaller scale", box_line(1, 1, 64, lambda x, y, z: True), "anim.dependent3d", (1024, 1024),
                     repeat=4, hold=1)

    def test_counts_match_the_drawing(self):
        on = lambda x, y, z: (x + y + z) % 2 == 0  # noqa: E731
        orig = [(x, y, z) for x in range(2) for y in range(3) for z in range(2) if on(x, y, z)]
        for build in (True, False):
            for repeat in (1, 2):
                p = {"repeat": repeat, "build": build, "turns": 3, "box": 1}
                out = self.run_box(box_line(2, 3, 2, on), "anim.dependent3d", (96, 96), **p)
                self.assertEqual(out.frames, 3 * (2 * repeat if build else 1))
                dims, cells = d3.periodic((2, 3, 2), orig, repeat)
                levels = range(1, dims[2] + 1) if build else [dims[2]]
                painted = 3 * sum(sum(1 for c in cells if c[2] < lev) for lev in levels)
                self.assertEqual(d3.spun_cubes((2, 3, 2), orig, p), painted)


if __name__ == "__main__":
    unittest.main()
