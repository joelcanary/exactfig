"""data.triangle, data.rank and data.coloring on what they handled badly, found while porting them to Rust: the
squarefree check divided by every d up to the square root of n (a 40-digit n would take longer than the age of the
universe), the progression and sum checks had no limit on their work, the fraction reader let "--3" through to int(),
a colouring line of commas reached max() of nothing, and the lengths were read in the digits of every script."""
import os
import random
import tempfile
import unittest
from unittest import mock

from exactfig.data import io
from exactfig.forge import coloring, triangle


def old_squarefree(n):
    if n < 1:
        return False
    d = 2
    while d * d <= n:
        if n % (d * d) == 0:
            return False
        d += 1
    return True


def old_progression(cells, k):
    if k <= 1:
        return [cells[0]] if cells else None
    s = set(cells)
    for i, a in enumerate(cells):
        for b in cells[i + 1:]:
            d = b - a
            if a + (k - 1) * d > cells[-1]:
                break
            if all(a + j * d in s for j in range(2, k)):
                return [a + j * d for j in range(k)]
    return None


class Squarefree(unittest.TestCase):
    def test_same_answer_as_before(self):
        for n in range(-2, 30000):
            self.assertEqual(triangle.squarefree(n), old_squarefree(n), n)
        r = random.Random(15)
        for _ in range(300):
            n = r.randrange(1, 10 ** 9) * r.choice([1, 1, 4, 9, 49, 121, 10007 * 10007])
            self.assertEqual(triangle.squarefree(n), old_squarefree(n), n)

    def test_squares_of_large_primes(self):
        p, q = 999_983, 1_000_003                       # primes above the cube root of their products
        self.assertEqual(triangle.squarefree(p * p), False)
        self.assertEqual(triangle.squarefree(p * q), True)
        self.assertEqual(triangle.squarefree(2 * p * p), False)

    def refusal(self, n, spent=None):
        with self.assertRaises(ValueError) as cm:
            triangle.check_squarefree(n, "triangle 1 (n = N)", spent or [0])
        return str(cm.exception)

    def test_long_n_refused_at_once(self):
        self.assertEqual(self.refusal(10 ** 40 + 1), "triangle 1 (n = N): more than 18 digits, too many to check that n "
                                                     "is squarefree (set squarefree: false)")
        self.assertLessEqual(triangle.squarefree_steps(10 ** 18 - 11)[1], 10 ** 6)     # 18 digits: at most 10^6 steps

    def test_work_is_shared_by_the_file(self):
        with mock.patch.object(triangle, "MAX_SQUAREFREE_WORK", 50):
            spent = [0]
            triangle.check_squarefree(7919, "w", spent)       # 18 steps
            triangle.check_squarefree(7907, "w", spent)
            self.assertEqual(self.refusal(7901, spent), "triangle 1 (n = N): checking that every n is squarefree takes "
                                                            "more than 50 trial divisions (set squarefree: false)")


class Readers(unittest.TestCase):
    def read(self, reader, text):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "f.txt")
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(text)
            try:
                return reader(path)
            except io.DataError as e:
                return str(e).replace(path, "f.txt")

    def test_fractions(self):
        bad = "f.txt, line 1: {} is not an integer or a fraction p/q"
        for tok in ["--3", "-3/-4", "+3", "3/", "/3", "1_0", "3/4/5", "--"]:
            self.assertEqual(self.read(io.read_triangles, f"6 3 4 {tok}\n"), bad.format(ascii(tok)), tok)
        t = self.read(io.read_triangles, "-0 007 4/2 -5/10\n").triangles[0]
        self.assertEqual([str(v) for v in t], ["0", "7", "2", "-1/2"])

    def test_colouring_of_commas(self):
        self.assertEqual(self.read(io.read_coloring, "0101\n, ,\n"),
                         "f.txt, line 2: a colouring is digits, or numbers separated by spaces or commas")

    def test_colouring_numbers(self):
        self.assertEqual(self.read(io.read_coloring, "0 " + "0" * 4001 + "\n"),
                         "f.txt, line 1: a number of more than 4000 digits")
        self.assertEqual(self.read(io.read_coloring, "0 " + "0" * 3999 + "7\n").colorings, [(0, 7)])
        self.assertEqual(self.read(io.read_coloring, "1" * 5001 + "x\n"), "f.txt, line 1: 5002 numbers, more than 5000")


class Coloring(unittest.TestCase):
    P = {"count": 0, "lengths": "3", "colors": 0, "proof_sha256": "", "length": 0, "check": "ap", "distinct": False}

    def test_lengths_in_ascii_digits(self):
        self.assertEqual(coloring.parse_lengths("2, 3,3"), [2, 3, 3])
        with self.assertRaises(ValueError) as cm:
            coloring.parse_lengths("٣")
        self.assertEqual(str(cm.exception), "lengths '\\u0663': give one number or one per colour, e.g. 3 or 2,3,3,3")

    def test_same_progressions_as_before(self):
        r = random.Random(16)
        for _ in range(400):
            cells = sorted(r.sample(range(1, 200), r.randrange(1, 60)))
            k = r.randrange(1, 7)
            self.assertEqual(coloring.progression(cells, k, coloring._Budget()), old_progression(cells, k))

    def test_work_has_a_limit(self):
        col = (0, 0, 1, 1, 0, 0, 1, 1)                          # no 3-term progression in a colour: 2 pairs tried
        coloring.check([col], self.P)
        with mock.patch.object(coloring, "MAX_CHECK_WORK", 1):
            with self.assertRaises(ValueError) as cm:
                coloring.check([col], self.P)
        self.assertEqual(str(cm.exception), "checking the colourings takes more than 1 steps; split the file")

if __name__ == "__main__":
    unittest.main()
