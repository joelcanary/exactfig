"""data.dependent3d and anim.dependent3d against independent facts: the reader of the boards3d format, the 26 neighbours
of the 3D kings graph (counted on a full torus, at the corner of a block, and through the product with a 2D set, which
data.dependent counts on its own), the 48 symmetries of a cube, the even lattice as the densest 0-dependent set of the
4x4x4 torus (no point can be added), and two facts of the isometric drawing: a cube hidden behind others changes no
pixel, and a quarter turn keeps the size of the picture."""
import os
import tempfile
import unittest

from exactfig.data import io as dataio
from exactfig.forge import dependent as D2
from exactfig.forge import dependent3d as D3
from exactfig.pixel.palette import get as palette

P = {"k": 26, "topology": "torus", "population": 0, "count": 0, "distinct": True, "repeat": 1, "explode": 0, "padding": 2,
     "max_unit": 0, "color_by": "height", "ramp": "seq", "tone": 0.6, "edge_ramp": "ink", "floor": True,
     "frame_ramp": "grey", "background": "ink", "columns": 0}


def line(dims, cells):
    w, h, d = dims
    return f"{w}x{h}x{d}: " + " | ".join(
        " ".join("".join("O" if (x, y, z) in cells else "." for x in range(w)) for y in range(h)) for z in range(d))


class Boxes:
    def __init__(self, boxes):
        self.boxes = boxes


def full(dims):
    w, h, d = dims
    return {(x, y, z) for x in range(w) for y in range(h) for z in range(d)}


EVEN = {(x, y, z) for x in (0, 2) for y in (0, 2) for z in (0, 2)}


class Reader(unittest.TestCase):
    def read(self, text):
        with tempfile.TemporaryDirectory() as t:
            p = os.path.join(t, "b.boards3d")
            with open(p, "w", encoding="utf-8", newline="\n") as fh:
                fh.write(text)
            return dataio.load(p, "boxes", "boards3d")

    def test_round_trip(self):
        b = self.read(line((4, 4, 4), EVEN) + "\n# a comment\n" + line((2, 3, 1), {(1, 2, 0)}) + "\n")
        self.assertEqual(b.boxes[0], ((4, 4, 4), tuple(sorted(EVEN))))
        self.assertEqual(b.boxes[1], ((2, 3, 1), ((1, 2, 0),)))
        self.assertEqual(b.describe()["sizes"], ["2x3x1", "4x4x4"])

    def test_refusals(self):
        for bad in ("4x4: O... .... .... ....", "2x2x2: OO OO", "2x2x2: OO OO | OO O.O", "2x2x2: OO OX | OO OO",
                    "0x2x2: .. .. | .. ..", "65x1x1: " + "." * 65, "", "# only a comment"):
            with self.assertRaises(dataio.DataError, msg=bad):
                self.read(bad + "\n")


class Neighbours(unittest.TestCase):
    def test_full_torus_and_block(self):
        for dims in ((3, 3, 3), (3, 4, 5)):
            self.assertEqual(D3.worst(dims, full(dims), True)[0], 26)
        block = full((2, 2, 2))      # in the box (plane), each cube of a 2x2x2 block touches the 7 others
        self.assertTrue(all(D3.neighbours((2, 2, 2), block, *c, False) == 7 for c in block))
        self.assertEqual(D3.neighbours((1, 1, 1), {(0, 0, 0)}, 0, 0, 0, True), 26)   # a side of 1: with multiplicity

    def test_product_with_a_plane_set(self):
        """S × Z: a point sees, in the three layers, the 2D neighbours n of its column three times, and itself twice
        (above and below), so 3n + 2. n is counted by data.dependent, independently."""
        w, h, d = 5, 5, 4
        s2 = {(x, y) for x in range(w) for y in range(h) if (x + 2 * y) % 5 in (0, 1, 2)}   # the 3/5 set S4
        s3 = {(x, y, z) for x, y in s2 for z in range(d)}
        for x, y in s2:
            n = D2.neighbours(w, h, s2, x, y, True)
            self.assertEqual(D3.neighbours((w, h, d), s3, x, y, 0, True), 3 * n + 2)


class Symmetry(unittest.TestCase):
    def test_counts(self):
        self.assertEqual(len(D3.symmetries((3, 3, 3))), 48)
        self.assertEqual(len(D3.symmetries((3, 3, 4))), 16)
        self.assertEqual(len(D3.symmetries((2, 3, 4))), 8)

    def test_chiral_set_has_48_images(self):
        dims = (3, 3, 3)
        s = {(0, 0, 0), (1, 0, 0), (2, 0, 0), (2, 1, 0), (2, 1, 1), (0, 2, 2)}   # no symmetry of the cube keeps it
        imgs = {tuple(sorted(D3.apply(g, dims, c) for c in s)) for g in D3.symmetries(dims)}
        self.assertEqual(len(imgs), 48)
        canon = {D3.canonical(dims, list(i), False) for i in imgs}
        self.assertEqual(len(canon), 1)

    def test_distinct_refuses_a_translate_on_the_torus(self):
        a = ((4, 4, 4), tuple(sorted(EVEN)))
        b = ((4, 4, 4), tuple(sorted((x + 1, y, z + 1) for x, y, z in EVEN)))
        with self.assertRaises(ValueError):
            D3.check([a, b], dict(P, k=0))
        self.assertEqual(D3.check([a, b], dict(P, k=0, distinct=False))["most_neighbours"], 0)


class Density(unittest.TestCase):
    def test_even_lattice_is_maximal_for_k0(self):
        dims = (4, 4, 4)
        self.assertEqual(D3.worst(dims, EVEN, True)[0], 0)
        for c in sorted(full(dims) - EVEN):
            self.assertGreater(D3.worst(dims, EVEN | {c}, True)[0], 0)

    def test_check_names_the_point(self):
        with self.assertRaisesRegex(ValueError, r"has 26 neighbours"):
            D3.check([((3, 3, 3), tuple(sorted(full((3, 3, 3)))))], dict(P, k=25))
        with self.assertRaisesRegex(ValueError, r"8 points, the recipe states 9"):
            D3.check([((4, 4, 4), tuple(sorted(EVEN)))], dict(P, k=0, population=9))


class Drawing(unittest.TestCase):
    pal = palette("sci")

    def draw(self, cells, dims=(2, 2, 2)):
        cv = D3.dependent3d("s", self.pal, 120, 100, dict(P, floor=False), Boxes([(dims, tuple(sorted(cells)))]))
        return cv.px

    def test_hidden_cube_changes_nothing(self):
        block = full((2, 2, 2))
        self.assertEqual(self.draw(block), self.draw(block - {(0, 0, 0)}))     # behind the other seven
        self.assertNotEqual(self.draw(block), self.draw(block - {(1, 1, 1)}))  # the front corner shows

    def test_against_exact_ray_casting(self):
        """Every pixel that is not an outline shows the face that an exact ray (fractions) through its centre meets
        first, or nothing: the painter's order is checked against geometry, not against itself."""
        from fractions import Fraction as Fr
        sets = [((3, 3, 3), {(x, y, z) for x in range(3) for y in range(3) for z in range(3) if (x * 7 + y * 3 + z * 5) % 4 < 2}),
                ((4, 3, 2), {(x, y, z) for x in range(4) for y in range(3) for z in range(2) if (x + 2 * y + 3 * z) % 3}),
                ((2, 2, 2), full((2, 2, 2)))]
        for dims, cells in sets:
            for e in (0, 1):
                a = 2
                w, h, d = dims
                W, H = D3.extent(dims, a, e)
                cv = D3.Canvas(W, H, self.pal)
                D3.draw_box(cv, 0, 0, dims, cells, a, D3.sprite(a), [(1, 2, 3)] * d, 4, None, e)
                x0, y0 = (h - 1) * 2 * a, (d - 1) * (1 + e) * 2 * a
                for py in range(H):
                    for px in range(W):
                        got = cv.px[py][px]
                        if got == 4:
                            continue
                        A, B = Fr(2 * px + 1 - 2 * (x0 + 2 * a), 4 * a), Fr(2 * py + 1 - 2 * (y0 + 2 * a), 2 * a)
                        cx, cy = (A + B) / 2, (B - A) / 2       # the ray: (Z + cx, Z + cy, Z), nearer as Z grows
                        best = None
                        for x, y, z in cells:
                            zl = z * (1 + e)
                            lo, hi = max(zl, x - cx, y - cy), min(zl + 1, x + 1 - cx, y + 1 - cy)
                            if hi > lo and (best is None or hi > best[0]):
                                best = (hi, D3.TOP if hi == zl + 1 else D3.RIGHT if hi == x + 1 - cx else D3.LEFT)
                        self.assertEqual(got, None if best is None else best[1], (dims, e, px, py))

    def test_sprite_faces(self):
        for a in (1, 2, 3, 5):
            s = D3.sprite(a)
            self.assertEqual(len(s), 4 * a)
            got = {c for row in s for c in row}
            self.assertTrue({D3.EDGE} <= got <= {0, D3.TOP, D3.LEFT, D3.RIGHT, D3.EDGE})
            # left and right faces are mirror images; the top is symmetric left to right
            for v in range(4 * a):
                for u in range(4 * a):
                    m = s[v][4 * a - 1 - u]
                    self.assertEqual(s[v][u], {D3.LEFT: D3.RIGHT, D3.RIGHT: D3.LEFT}.get(m, m))

    def test_animation_frames_and_size(self):
        data = Boxes([((3, 4, 2), ((0, 0, 0), (2, 3, 1), (1, 0, 1)))])
        p = dict(P, box=1, turns=4, build=True, hold=3, delay=100)
        fr = D3.spin3d("s", self.pal, 90, 80, p, data)
        self.assertEqual(len(fr), 4 * 2)
        self.assertEqual([d for d, _ in fr], [100, 300] * 4)
        self.assertEqual(D3.extent((3, 4, 2), 2), D3.extent((4, 3, 2), 2))
        # an exploded view adds 2a pixels of height per empty cube height between each pair of layers
        for e in range(4):
            self.assertEqual(D3.extent((3, 4, 5), 2, e)[1] - D3.extent((3, 4, 5), 2)[1], 4 * 2 * 2 * e)
        # four quarter turns bring the box back
        dims, cells = (3, 4, 2), [(0, 0, 0), (2, 3, 1)]
        for _ in range(4):
            dims, cells = D3.quarter(dims, cells)
        self.assertEqual((dims, sorted(cells)), ((3, 4, 2), [(0, 0, 0), (2, 3, 1)]))


if __name__ == "__main__":
    unittest.main()
