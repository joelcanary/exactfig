"""
data.rank: lower bounds for the rank of y² = x³ − n²x, checked against independent facts.

- the witnesses: −1 by its sign, 2 by the prime 3 (2 is not a square mod 3), 9/4 a square;
- rank ≥ 1 for 5 and 6 from their classical points (−4, 6) and (−3, 9);
- the points of the Lean theorems three_le_rank for n = 1254 and n = 2774 (the second with denominators 9 and 49) pass;
- a set that is NOT independent is refused, whichever way it fails: a point and its double (a combination in 2E), a point
  and its translate by (0, 0), a point and its opposite (a combination that is the point O), and a third point P1 + P2
  on n = 34, whose rank is 2;
- a point off the curve, a torsion point, a non-squarefree n, a wrong count, too small a max_prime: refused;
- the gallery file passes with the stated ranks; the reader refuses malformed lines.
"""
from __future__ import annotations

import os
import sys
import tempfile
import unittest
from fractions import Fraction as F

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, ROOT)
GALLERY = os.path.join(ROOT, "gallery")

from exactfig.data import io  # noqa: E402
from exactfig.forge import rank as R  # noqa: E402


def params(**kw):
    p = {"curves": 0, "rank": 0, "squarefree": True, "exact": False, "max_prime": 1000}
    p.update(kw)
    return p


def pts(*xy):
    return [(F(x), F(y)) for x, y in xy]


class Witnesses(unittest.TestCase):
    def test_sign_prime_and_square(self):
        primes = R.odd_primes(100)
        self.assertEqual(R.witness(F(-1), primes), ("sign", None))
        self.assertEqual(R.witness(F(2), primes), ("prime", 3))
        self.assertEqual(R.witness(F(9, 4), primes), ("square", None))
        self.assertEqual(R.witness(F(6, 1), primes), ("prime", 7))      # 3 divides 6, 6 ≡ 1 = 1² mod 5, 6 ≡ −1 mod 7
        self.assertEqual(R.witness(F(2, 9), primes), ("prime", 5))      # u·v = 18: 3 divides it, 18 ≡ 3 mod 5, not a square
        self.assertEqual(primes[:5], [3, 5, 7, 11, 13])

    def test_group_law(self):
        n = 6
        P = (F(-3), F(9))
        self.assertTrue(R.on_curve(P, n))
        Q = R.add(P, P, n)
        self.assertTrue(R.on_curve(Q, n))
        self.assertIsNone(R.add(P, (P[0], -P[1]), n))
        self.assertEqual(R.add(R.add(P, (F(0), F(0)), n), (F(0), F(0)), n), P)   # (0, 0) has order 2


class Bounds(unittest.TestCase):
    def test_rank_one_for_5_and_6(self):
        out = R.check([(F(5), pts((-4, 6))), (F(6), pts((-3, 9)))], params(rank=1))
        self.assertEqual(out["combinations"], 8)

    def test_the_lean_points_of_1254_and_2774(self):
        c = [(F(1254), pts((-98, 12376), (-171, 16245), (-198, 17424))),
             (F(2774), [(F(-475), F(59565)), (F(-3650, 9), F(1492120, 27)), (F(-31958, 49), F(23618064, 343))])]
        out = R.check(c, params(rank=3, curves=2))
        self.assertEqual(out["combinations"], 2 * 7 * 4)

    def test_dependent_points_are_refused(self):
        n = 34
        P, Q = (F(-2), F(48)), (F(-16), F(120))
        R.check([(F(n), [P, Q])], params(rank=2))
        cases = [[P, R.add(P, P, n)], [P, R.add(P, (F(0), F(0)), n)], [P, (P[0], -P[1])], [P, Q, R.add(P, Q, n)]]
        for c in cases:
            with self.assertRaises(ValueError, msg=str(c)):
                R.check([(F(n), c)], params())

    def test_refusals(self):
        bad = [([(F(6), pts((-3, 8)))], params(), "not on"),
               ([(F(6), pts((6, 0)))], params(), "torsion"),
               ([(F(24), pts((-6, 72)))], params(), "squarefree"),
               ([(F(6), pts((-3, 9)))], params(rank=2), "rank"),
               ([(F(6), pts((-3, 9)))], params(curves=2), "curves"),
               ([(F(6), pts((-3, 9))), (F(6), pts((12, 36)))], params(), "already")]
        for c, p, word in bad:
            with self.assertRaises(ValueError) as e:
                R.check(c, p)
            self.assertIn(word, str(e.exception))

    def test_small_max_prime_is_refused_not_trusted(self):
        c = [(F(1254), pts((-98, 12376), (-171, 16245), (-198, 17424)))]
        with self.assertRaises(ValueError) as e:
            R.check(c, params(max_prime=3))
        self.assertIn("max_prime", str(e.exception))


class Data(unittest.TestCase):
    def file(self, text):
        fd, path = tempfile.mkstemp(suffix=".ecpoints")
        with os.fdopen(fd, "w", encoding="utf-8") as fh:
            fh.write(text)
        self.addCleanup(os.remove, path)
        return path

    def test_the_gallery_file(self):
        cs = io.load(os.path.join(GALLERY, "data", "congruent-ranks.ecpoints"), "curves", "ecpoints").curves
        self.assertEqual([(int(n), len(p)) for n, p in cs], [(34, 2), (41, 2), (1254, 3)])
        R.check(cs, params(curves=3))

    def test_reader_refusals(self):
        for text in ("6 -3\n", "6 -3 9 12\n", "6 -3 9.0\n", "# nothing\n", "6 1/0 2\n"):
            with self.assertRaises(io.DataError, msg=text):
                io.load(self.file(text), "curves", "ecpoints")


if __name__ == "__main__":
    unittest.main()
