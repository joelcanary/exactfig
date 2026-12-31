"""The outlines of forge.icon.gem at every size: whole, inside the canvas and of the shape their name says."""
import unittest

from exactfig.forge.icons import _sdf
from exactfig.registry import get

SHAPES = get("forge.icon.gem").params["shape"].choices


def rows(shape, size):
    """The silhouette as gem() samples it: the painted x of each row."""
    r, c = size / 2 - 1.5, (size - 1) / 2
    return [[x for x in range(size) if _sdf(shape, x - c, y - c, r) < 0] for y in range(size)]


class TestSilhouettes(unittest.TestCase):
    def test_room_for_the_outline(self):
        for shape in SHAPES:
            for size in range(8, 129):
                g = rows(shape, size)
                self.assertFalse(g[0] or g[-1], (shape, size))
                self.assertTrue(all(x not in row for row in g for x in (0, size - 1)), (shape, size))

    def test_convex_and_symmetric(self):
        """No waist and no gap: rows are runs, centred, and their widths grow to a maximum and then shrink."""
        for shape in SHAPES:
            for size in range(8, 129):
                g = [row for row in rows(shape, size) if row]
                widths = [len(row) for row in g]
                top = widths.index(max(widths))
                self.assertTrue(all(row[-1] - row[0] == len(row) - 1 and row[0] + row[-1] == size - 1 for row in g), (shape, size))
                self.assertEqual(widths[:top], sorted(widths[:top]), (shape, size))
                self.assertEqual(widths[top:], sorted(widths[top:], reverse=True), (shape, size))

    def test_a_drop_ends_in_a_point_above(self):
        for size in range(16, 129):
            widths = [len(row) for row in rows("drop", size) if row]
            self.assertLessEqual(widths[0], 2, size)
            widest = [i for i, n in enumerate(widths) if n == max(widths)]
            self.assertGreater(sum(widest) / len(widest), (len(widths) - 1) / 2, size)       # the belly is in the lower half

    def test_a_diamond_ends_in_four_points(self):
        for size in range(16, 129):
            g = [row for row in rows("diamond", size) if row]
            self.assertLessEqual(max(len(g[0]), len(g[-1])), 2, size)
            self.assertEqual(len(g), max(len(row) for row in g), size)


if __name__ == "__main__":
    unittest.main()
