"""draw.annotate and compose: the shapes are drawn on the canvas only (the pixels of the Canvas primitives, at a cost
bounded by the canvas whatever the coordinates), and the recipes that used to crash or be half-read are refused."""
import os
import random
import sys
import time
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from exactfig.forge import annotate as A  # noqa: E402
from exactfig.pixel import palette as palettes  # noqa: E402
from exactfig.pixel.canvas import Canvas  # noqa: E402
from exactfig.render import normalize, render  # noqa: E402

PAL = palettes.get("sci")


def pair(draw_a, draw_b, w, h):
    a, b = Canvas(w, h, PAL), Canvas(w, h, PAL)
    draw_a(a)
    draw_b(b)
    return a.px, b.px


class ClosedForms(unittest.TestCase):
    def test_bresenham_offset(self):
        """Point i of the line has minor offset floor((2·minor·i + major) / (2·major)): every line between the points
        of a 13×13 square, on a canvas that holds all of them."""
        pts = [(x, y) for x in range(-6, 7) for y in range(-6, 7)]
        for x0, y0 in pts:
            for x1, y1 in pts:
                a, b = pair(lambda cv: cv.line(x0 + 6, y0 + 6, x1 + 6, y1 + 6, 1),
                            lambda cv: A._line(cv, x0 + 6, y0 + 6, x1 + 6, y1 + 6, 1), 13, 13)
                self.assertEqual(a, b, (x0, y0, x1, y1))

    def test_midpoint_circle_rows(self):
        """x on each row of the octant is the largest x with x(x - 1) < r² - y², and the octant ends at the first row
        where that is below y: pxmath.circle's own loop, step by step, for every radius up to 1500."""
        for r in range(1, 1501):
            x, y, d = r, 0, 1 - r
            while x >= y:
                self.assertEqual(A._octant_x(r, y), x, (r, y))
                y += 1
                if d < 0:
                    d += 2 * y + 1
                else:
                    x -= 1
                    d += 2 * (y - x) + 1
            self.assertLess(A._octant_x(r, y), y, r)


class SamePixels(unittest.TestCase):
    def test_random_shapes(self):
        """Lines, circles, discs, rectangles and polygons partly or wholly off a small canvas give the Canvas pixels."""
        rnd = random.Random(9)
        coord = lambda: rnd.choice([rnd.randint(-30, 60), rnd.uniform(-30, 60), rnd.randint(-30, 60) + 0.5])
        for _ in range(3000):
            w, h = rnd.randint(1, 24), rnd.randint(1, 24)
            k = rnd.randrange(5)
            if k == 0:
                q = [coord() for _ in range(4)]
                a, b = pair(lambda cv: cv.line(*q, 2), lambda cv: A._line(cv, *q, 2), w, h)
            elif k in (1, 2):
                cx, cy, r = coord(), coord(), rnd.randint(0, 40)
                if k == 1:
                    a, b = pair(lambda cv: cv.circle(cx, cy, r, 2), lambda cv: A._circle(cv, cx, cy, r, 2), w, h)
                else:
                    a, b = pair(lambda cv: cv.disc(cx, cy, r, 2), lambda cv: A._disc(cv, cx, cy, r, 2), w, h)
            elif k == 3:
                q = [coord() for _ in range(4)]
                a, b = pair(lambda cv: cv.rect(*q, 2), lambda cv: A._rect(cv, *q, 2), w, h)
            else:
                poly = [(coord(), coord()) for _ in range(rnd.randint(3, 9))]
                a, b = pair(lambda cv: cv.polygon(poly, 2), lambda cv: A._polygon(cv, poly, 2), w, h)
            self.assertEqual(a, b, (k, w, h))

    def test_text_blocks(self):
        """The glyph blocks clipped to the canvas are the pixels set one by one."""
        rnd = random.Random(4)
        for _ in range(300):
            w, h, x, y, size = rnd.randint(1, 30), rnd.randint(1, 30), rnd.randint(-40, 30), rnd.randint(-20, 30), rnd.randint(1, 6)
            s = "".join(rnd.choice(sorted(A.FONT)) for _ in range(rnd.randint(0, 6)))

            def one_by_one(cv):
                for k, ch in enumerate(s.upper()):
                    glyph = A.FONT.get(ch, A.FONT["?"])
                    for j in range(5):
                        for i in range(3):
                            if glyph[j * 3 + i] == "#":
                                for dy in range(size):
                                    for dx in range(size):
                                        cv.set(x + (4 * k + i) * size + dx, y + j * size + dy, 3)
            a, b = pair(one_by_one, lambda cv: A._text(cv, x, y, s, size, 3), w, h)
            self.assertEqual(a, b, (w, h, x, y, size, s))


def annotate(shapes, size=(64, 48)):
    return {"generator": "draw.annotate", "seed": "a", "palette": "sci", "size": list(size), "params": {"shapes": shapes}}


class HugeShapes(unittest.TestCase):
    def test_cost_is_the_canvas(self):
        """Shapes the schema allows, 10⁷ pixels across in unit coordinates or with a 10⁴ text size, render at once (they
        were 10⁸ to 10¹⁴ points: hours, or all the memory)."""
        shapes = [{"type": "circle", "points": [[0.5, 0.5]], "r": 10000, "units": "unit", "fill": True, "ramp": "seq"},
                  {"type": "circle", "points": [[0.5, 0.5]], "r": 10000, "units": "unit", "ramp": "div"},
                  {"type": "polyline", "points": [[-10000, -10000], [10000, 10000], [-10000, 10000]] * 21, "units": "unit"},
                  {"type": "polygon", "points": [[-10000, -10000], [10000, -9000], [0, 10000]], "units": "unit",
                   "fill": True, "ramp": "paper"},
                  {"type": "rect", "points": [[-10000, -10000], [10000, 10000]], "fill": True, "ramp": "mark"},
                  {"type": "text", "points": [[-3, -2]], "text": "W" * 48, "r": 10000},
                  {"type": "scalebar", "points": [[0, 0.5]], "r": 10000, "units": "unit", "text": "1 KM"}]
        t = time.perf_counter()
        render(annotate(shapes, (512, 512)))
        self.assertLess(time.perf_counter() - t, 30)

    def test_a_disc_bigger_than_the_canvas_covers_it(self):
        big = render(annotate([{"type": "circle", "points": [[0.5, 0.5]], "r": 10000, "units": "unit", "fill": True}],
                              (9, 7)))
        full = render(annotate([{"type": "rect", "points": [[0, 0], [8, 6]], "fill": True}], (9, 7)))
        self.assertEqual(big.content_sha256, full.content_sha256)


class Refusals(unittest.TestCase):
    def refused(self, recipe, part):
        with self.assertRaises(ValueError) as ex:
            normalize(recipe)
        self.assertIn(part, str(ex.exception))

    def test_unhashable_values(self):
        """A list where a name goes raised TypeError (unhashable) instead of a message."""
        self.refused({"generator": [], "seed": "a"}, "unknown generator []")
        self.refused(annotate([{"type": []}]), "type one of")
        self.refused({"generator": "compose", "seed": "a", "layers": [{"generator": ["x"]}]}, "unknown generator")

    def test_params_must_be_an_object(self):
        """A number raised TypeError, a string had its letters taken for names, a list of lists raised TypeError."""
        for params in (5, "ab", [["x"]], None):
            self.refused({"generator": "forge.icon.gem", "seed": "a", "params": params}, "params must be an object")
            self.refused({"generator": "compose", "seed": "a", "layers": [{"generator": "forge.icon.gem",
                                                                           "params": params}]}, "params must be an object")

    def test_text_is_ascii(self):
        """'ı' and 'ſ' upper-case to I and S, so they passed the font check; text is ASCII, as everywhere else."""
        for t in ("ı", "ſ", "Iı"):
            self.refused(annotate([{"type": "text", "points": [[0, 0]], "text": t}]), "built-in font")
        normalize(annotate([{"type": "text", "points": [[0, 0]], "text": "abc xyz 0.5"}]))

    def test_compose_takes_no_input(self):
        """An input file given to compose itself was ignored without a word."""
        self.refused({"generator": "compose", "seed": "a", "input": {"path": "x.csv"},
                      "layers": [{"generator": "forge.icon.gem"}]}, "compose does not take an input file")

    def test_layers_keep_their_size_limit(self):
        """A layer drew at the figure's size, past its own generator's limit (forge.* stop at 512)."""
        rec = {"generator": "compose", "seed": "a", "size": [600, 64], "layers": [{"generator": "forge.tile.cave"}]}
        self.refused(rec, "layer 0: forge.tile.cave draws at most 512x512, the figure is 600x64")
        rec["size"] = [512, 64]
        normalize(rec)


if __name__ == "__main__":
    unittest.main()
