"""Two Python fixes found while porting data.image to Rust.

A Netpbm number (PGM, PPM: header or ASCII sample) was read with int(), which refused more than 4300 digits (or what
PYTHONINTMAXSTRDIGITS says) with its own ValueError, naming neither the file nor the reason; a P3 sample also took a
sign, "_" and the digits of other scripts, and a negative one raised bytes()'s ValueError.

Palette.nearest cached its answer under the colour rounded to 6 decimals: two colours closer than that on either side of
the line between two palette colours got the answer of the one asked first, so a pixel depended on the pixels before it.
"""
import os
import tempfile
import unittest

from exactfig.data import io
from exactfig.pixel import palette as P


class Netpbm(unittest.TestCase):
    def load(self, raw, ext, shape):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "f" + ext)
            with open(p, "wb") as fh:
                fh.write(raw)
            with self.assertRaises(io.DataError) as cm:
                io.load(p, shape)
            return str(cm.exception)[len(p) + 2:]

    def test_long_numbers(self):
        big = b"9" * 5000
        self.assertEqual(self.load(b"P2 " + big + b" 1 255\n1\n", ".pgm", "grid"),
                         f"{'9' * 5000}×1 cells is more than the limit of {io.MAX_CELLS}")
        self.assertEqual(self.load(b"P3 1 " + big + b" 255\n1 1 1\n", ".ppm", "image"),
                         f"1×{'9' * 5000} pixels is more than the limit of {io.MAX_IMAGE_PIXELS}")
        self.assertEqual(self.load(b"P2 1 1 255\n" + big + b"\n", ".pgm", "grid"), "a sample is larger than maxval 255")
        self.assertEqual(self.load(b"P3 1 1 255\n" + big + b" 1 1\n", ".ppm", "image"),
                         "a sample is larger than maxval 255")
        self.assertEqual(self.load(b"P3 1 1 " + b"0" * 5000 + b"9" * 3 + b"\n1 1 1\n", ".ppm", "image"),
                         "only 8-bit PPM (maxval \u2264 255) is read")

    def test_ascii_samples(self):
        for tok in [b"-1", b"+5", b"1_0", b"x", "\u0663".encode(), b"0x1"]:
            msg = self.load(b"P3 1 1 255\n" + tok + b" 1 1\n", ".ppm", "image")
            self.assertEqual(msg, f"sample {ascii(tok.decode('latin-1'))} is not a number")

    def test_leading_zeros(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "f.ppm")
            with open(p, "wb") as fh:
                fh.write(b"P3 0001 01 0255\n007 255 0000\n")
            self.assertEqual(io.load(p, "image").rgba, bytes([7, 255, 0, 255]))


class NearestIsExact(unittest.TestCase):
    def test_order_does_not_matter(self):
        spec = {"colors": ["#000000", "#ffffff"]}
        lo, hi = 0.0, 255.0                       # the grey where black stops being the nearest, to the last bit
        for _ in range(200):
            mid = (lo + hi) / 2
            if mid in (lo, hi):
                break
            if P.get(spec).nearest((mid, mid, mid)) == 0:
                lo = mid
            else:
                hi = mid
        self.assertEqual(round(lo, 6), round(hi, 6))
        a, b = P.get(spec), P.get(spec)
        self.assertEqual(a.nearest((lo, lo, lo)), 0)
        self.assertEqual(a.nearest((hi, hi, hi)), 1)       # the old cache answered 0, the answer for lo
        self.assertEqual(b.nearest((hi, hi, hi)), 1)


if __name__ == "__main__":
    unittest.main()
