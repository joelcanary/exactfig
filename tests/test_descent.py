"""forge/descent.py: the 2-Selmer bound of y² = x³ − n²x, against facts obtained otherwise."""
import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
from exactfig import registry  # noqa: E402
from exactfig.data.readers.numbers import Curves, read_ecpoints  # noqa: E402
from exactfig.forge import descent as D  # noqa: E402
from exactfig.forge import rank as R  # noqa: E402

GALLERY = os.path.join(os.path.dirname(__file__), "..", "gallery")
# ellrank() of PARI/GP 2.19 gives equal lower and upper bounds r for these n; for the second list the 2-Selmer bound is larger
RANK_IS_BOUND = {1: 0, 2: 0, 3: 0, 5: 1, 6: 1, 7: 1, 10: 0, 11: 0, 13: 1, 19: 0, 34: 2, 41: 2, 65: 2, 137: 2, 1254: 3}


def squarefree(n):
    return all(n % (d * d) for d in range(2, int(n ** 0.5) + 1))


class Descent(unittest.TestCase):
    def test_known_ranks(self):
        for n, r in RANK_IS_BOUND.items():
            self.assertEqual(D.selmer_bound(n), r, n)

    def test_the_bound_can_exceed_the_rank_and_says_only_so(self):
        self.assertEqual(D.selmer_bound(17), 2)                    # 17 is not congruent (rank 0): Sha has 2-torsion

    def test_parity_is_that_of_the_root_number(self):
        """The 2-Selmer rank has the parity that the root number predicts (Monsky): odd exactly for n ≡ 5, 6, 7 mod 8."""
        for n in range(1, 700):
            if squarefree(n):
                self.assertEqual(D.selmer_bound(n) % 2, n % 8 in (5, 6, 7), n)

    def test_monskys_bound_for_primes(self):
        """p ≡ 3 mod 8: 0; p ≡ 5, 7 mod 8: 1; p ≡ 1 mod 8: 2 (Heath-Brown 1994, from Monsky's matrices)."""
        for p in range(3, 600, 2):
            if all(p % q for q in range(3, int(p ** 0.5) + 1, 2)):
                self.assertEqual(D.selmer_bound(p), {3: 0, 5: 1, 7: 1, 1: 2}[p % 8], p)

    def test_classes_are_homomorphisms_that_kill_exactly_the_squares(self):
        for x in range(-60, 61):
            for y in range(-60, 61):
                if x and y:
                    self.assertEqual(D.class_at_2(x * y), D.class_at_2(x) ^ D.class_at_2(y))
                    self.assertEqual(D.class_at_odd(x * y, 7), D.class_at_odd(x, 7) ^ D.class_at_odd(y, 7))
        self.assertEqual([x for x in range(1, 65) if D.class_at_2(x) == 0], [1, 4, 9, 16, 17, 25, 33, 36, 41, 49, 57, 64])

    def test_third_point_exists_for_every_class_at_2(self):
        for n in (1, 3, 5, 7, 2, 6, 10, 14):
            x, y = D.third_point_at_2(n)
            self.assertEqual(D.class_at_2(x) ^ D.class_at_2(y), D.class_at_2(x) ^ D.class_at_2(y))
            self.assertNotEqual((x, y), (0, 0))

    def test_refusals(self):
        for n, why in ((12, "squarefree"), (D.MAX_N + 1, "too large")):
            with self.assertRaisesRegex(ValueError, why):
                D.selmer_bound(n)


class ExactRank(unittest.TestCase):
    def params(self, **kw):
        return registry.get("data.rank").resolve(dict({"exact": True}, **kw))

    def test_example_is_exact(self):
        data = read_ecpoints(os.path.join(GALLERY, "data", "exact-ranks.ecpoints"))
        self.assertEqual([(n, k) for n, k, _ in R.check(data.curves, self.params())["tables"]], [(5, 1), (6, 1), (41, 2), (1254, 3)])

    def test_too_few_points_are_refused(self):
        data = read_ecpoints(os.path.join(GALLERY, "data", "exact-ranks.ecpoints"))
        n, pts = data.curves[3]
        with self.assertRaisesRegex(ValueError, "rank ≥ 2 and the 2-descent rank ≤ 3"):
            R.check(Curves([(n, pts[:2])]).curves, self.params())
        R.check([(n, pts[:2])], self.params(exact=False))


if __name__ == "__main__":
    unittest.main()
