"""data.dependent on what it must refuse or do faster, found while porting it to Rust: telling the boards apart tried
every translation of the torus (a 256×256 board took hours), and a side of more than 4300 digits raised int()'s own
error, which differs between Python versions."""
import os
import random
import tempfile
import time
import unittest

from exactfig.data import io
from exactfig.forge import dependent


def every_translation(w, h, cells, torus):
    """The canonical form as it was: all w·h translations of the torus."""
    best = None
    shifts = [(a, b) for a in range(w) for b in range(h)] if torus else [(0, 0)]
    for f in dependent._maps(w, h):
        img = [f(x, y) for x, y in cells]
        for a, b in shifts:
            t = tuple(sorted(((x + a) % w, (y + b) % h) for x, y in img))
            if best is None or t < best:
                best = t
    return (w, h, best)


P = {"k": 8, "topology": "torus", "population": 0, "populations": "", "count": 0, "distinct": True}


class Dependent(unittest.TestCase):
    def test_canonical_tries_only_what_can_win(self):
        r = random.Random(20261205)
        for _ in range(400):
            w, h = r.randint(1, 7), r.randint(1, 7)
            if r.random() < 0.3:
                h = w
            cells = {(r.randrange(w), r.randrange(h)) for _ in range(r.randint(0, w * h))}
            for torus in (True, False):
                self.assertEqual(dependent.canonical(w, h, cells, torus), every_translation(w, h, cells, torus))

    def test_distinct_budget_before_the_work(self):
        side = 256
        cells = tuple(sorted((x, y) for x in range(side) for y in range(side) if (x + 2 * y) % 5 < 3))
        t = time.monotonic()
        with self.assertRaises(ValueError) as cm:
            dependent.check([(side, side, cells)], P)
        self.assertEqual(str(cm.exception), "boards: telling 1 boards apart up to symmetry takes 12369757472 steps, "
                                            "more than 100000000: set distinct to false, or give fewer or smaller boards")
        self.assertLess(time.monotonic() - t, 2)
        t = time.monotonic()
        self.assertEqual(dependent.check([(side, side, cells)], dict(P, distinct=False)),
                         {"boards": 1, "most_neighbours": 7})   # 256 is no multiple of 5: the seam
        self.assertLess(time.monotonic() - t, 5)
        # on the plane there is one translation: the same board is cheap to tell apart
        self.assertEqual(dependent.check([(side, side, cells)], dict(P, topology="plane"))["boards"], 1)

    def test_long_sides(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "b.boards")
            with open(path, "w", encoding="utf-8") as fh:
                fh.write("0" * 5000 + "2x1: O.\n")
            self.assertEqual(io.read_boards(path).boards, [(2, 1, ((0, 0),))])
            with open(path, "w", encoding="utf-8") as fh:
                fh.write("1" * 5000 + "x1: O\n")
            with self.assertRaises(io.DataError) as cm:
                io.read_boards(path)
            self.assertEqual(str(cm.exception), f"{path}, line 1: a board side must be between 1 and 256")
            with open(path, "w", encoding="utf-8") as fh:
                fh.write("1x1x" + "9" * 5000 + ": O\n")
            with self.assertRaises(io.DataError) as cm:
                io.read_boards3d(path)
            self.assertEqual(str(cm.exception), f"{path}, line 1: a box side must be between 1 and 64")


if __name__ == "__main__":
    unittest.main()
