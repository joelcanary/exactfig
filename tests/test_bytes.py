"""data.bytes: statistics, the Hilbert curve and the picture of a file's bytes, against independent facts."""
import math
import os
import random
import sys
import unittest

sys.path[:0] = [os.path.join(os.path.dirname(__file__), ".."), os.path.join(os.path.dirname(__file__), "..", "examples", "data")]
import make_data  # noqa: E402
from exactfig import registry  # noqa: E402
from exactfig.data.readers.records import Raw  # noqa: E402
from exactfig.forge import rawbytes as B  # noqa: E402
from exactfig.pixel.palette import get as palette  # noqa: E402


def draw(data, w=64, h=64, **p):
    return B.rawbytes("s", palette("sci"), w, h, registry.get("data.bytes").resolve(p), Raw(data))


class Statistics(unittest.TestCase):
    def test_known_values(self):
        every = bytes(range(256))
        self.assertEqual(B.statistics(every, 16), {"size": 256, "distinct": 256, "blocks": 16, "repeats": 0, "entropy": 8.0,
                                                   "chi2": 0.0})
        self.assertEqual(B.statistics(b"\0" * 64, 16)["entropy"], 0.0)
        self.assertEqual(B.statistics(b"\0" * 64, 16)["repeats"], 3)
        self.assertEqual(B.statistics(b"ab" * 8, 4)["entropy"], 1.0)

    def test_against_the_definition(self):
        rng = random.Random(4)
        for _ in range(50):
            data = bytes(min(255, int(rng.expovariate(0.02))) for _ in range(rng.randrange(1, 2000)))
            ps = [data.count(b) / len(data) for b in set(data)]
            st = B.statistics(data, 16)
            self.assertAlmostEqual(st["entropy"], -sum(p * math.log2(p) for p in ps), places=10)
            e = len(data) / 256
            self.assertAlmostEqual(st["chi2"], sum((data.count(b) - e) ** 2 / e for b in range(256)), places=6)


class Picture(unittest.TestCase):
    def test_hilbert_visits_every_cell_once_in_unit_steps(self):
        for side in (1, 2, 4, 32):
            path = [B.hilbert(side, d) for d in range(side * side)]
            self.assertEqual(len(set(path)), side * side)
            self.assertTrue(all(abs(a - c) + abs(b - d) == 1 for (a, b), (c, d) in zip(path, path[1:])))

    def test_rows_put_byte_i_at_its_cell(self):
        data = bytes(range(0, 256, 4))
        cv, ramp = draw(data, order="rows"), palette("sci").ramp("seq")
        for i, b in enumerate(data):
            self.assertEqual(cv.get(i % 8 * 8 + 3, i // 8 * 8 + 3), ramp[b * len(ramp) // 256])

    def test_every_option_draws_every_byte(self):
        for order in ("rows", "hilbert"):
            for by in ("value", "class", "repeat"):
                self.assertEqual(len(draw(bytes(range(256)), order=order, color_by=by, cell=2).mask()), 1024)

    def test_refusals(self):
        for p, why in (({"offset": 9}, "beyond"), ({"claims": "entropy>7"}, "is false"), ({"claims": "colour=1"}, "not known"),
                       ({"cell": 64}, "larger size")):
            with self.assertRaisesRegex(ValueError, why):
                draw(b"12345", **p)


class Ciphers(unittest.TestCase):
    def test_aes_of_the_example_against_fips_197(self):
        enc = make_data.aes128(bytes(range(16)))                                                      # appendix C.1
        self.assertEqual(enc(bytes.fromhex("00112233445566778899aabbccddeeff")).hex(), "69c4e0d86a7b0430d8cdb78070b4c55a")
        enc = make_data.aes128(bytes.fromhex("2b7e151628aed2a6abf7158809cf4f3c"))                     # appendix B
        self.assertEqual(enc(bytes.fromhex("3243f6a8885a308d313198a2e0370734")).hex(), "3925841d02dc09fbdc118597196a0b32")

    def test_ecb_keeps_the_repetitions_and_ctr_does_not(self):
        ecb, ctr = make_data.ciphertexts()
        self.assertGreater(B.statistics(ecb, 16)["repeats"], 900)
        self.assertEqual(B.statistics(ctr, 16)["repeats"], 0)


if __name__ == "__main__":
    unittest.main()
