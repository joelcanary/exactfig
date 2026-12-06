"""data.instances: what the port to Rust found (decimal and fraction grammar, long RLE numbers, the RLE size, messages
that quote recipe or file text in ASCII)."""
import json
import os
import shutil
import sys
import tempfile
import time
import unittest
from fractions import Fraction

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from exactfig.data import io  # noqa: E402
from exactfig.forge import instances as I  # noqa: E402

B = chr(92)                     # a backslash, as ascii() writes it


def params(**kw):
    p = {"mode": "compare", "show": "truth", "partition": True, "tp": -1, "fp": -1, "fn": -1, "pq": "", "expect": ""}
    p.update(kw)
    return p


class Stated(unittest.TestCase):
    def test_ascii_digits_only(self):
        self.assertEqual(I._stated(" 5. "), (Fraction(5), Fraction(1, 2)))
        self.assertEqual(I._stated(".25"), (Fraction(1, 4), Fraction(1, 200)))
        self.assertEqual(I._stated("06/08"), (Fraction(3, 4), 0))
        # other scripts' digits (Arabic-Indic, fullwidth), '_', signs, spaces around '/', exponents
        for bad in (chr(0x0660) + "." + chr(0x0665), chr(0xFF13) + "/7", "1_0/30", "0.1_0", "+0.5", "-3/7", "3 / 7",
                    "5e-1", "3/0", ".", "", "1/2/3"):
            with self.assertRaises(ValueError, msg=bad) as cm:
                I._stated(bad)
            self.assertTrue(str(cm.exception).isascii(), bad)


class Data(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.mkdtemp(prefix="exactfig-inst-")

    def tearDown(self):
        shutil.rmtree(self.dir, ignore_errors=True)

    def load(self, obj):
        path = os.path.join(self.dir, "i.json")
        with open(path, "w", encoding="utf-8") as fh:
            json.dump(obj, fh)
        return io.load(path, "instances", "instances")

    def test_a_long_rle_number_is_refused_at_once(self):
        t = time.perf_counter()
        with self.assertRaises(io.DataError) as cm:
            self.load({"width": 3, "height": 2, "truth": [{"size": [2, 3], "counts": "P" * 300000 + "0"}]})
        self.assertLess(time.perf_counter() - t, 2)
        self.assertIn("longer than 13 characters", str(cm.exception))
        self.assertEqual(io.rle_counts_from_string("P" * 12 + "0"), [0])

    def test_rle_size_is_two_integers(self):
        for size in ([True, 3], [2.0, 3], [2, 3.0], "2x3", [2], None):
            with self.assertRaises(io.DataError, msg=size) as cm:
                self.load({"width": 3, "height": 2, "truth": [{"size": size, "counts": [1, 5]}]})
            self.assertIn("two integers ([2, 3] for this image)", str(cm.exception))
        with self.assertRaises(io.DataError) as cm:
            self.load({"width": 3, "height": 2, "truth": [{"size": [3, 2], "counts": [1, 5]}]})
        self.assertIn("RLE size [3, 2] is not", str(cm.exception))

    def test_messages_quote_in_ascii(self):
        d = self.load({"width": 2, "height": 1, "meta": {"date": "2019" + chr(0x202E) + "x", "n": 1e300},
                       "truth": [{"cells": [[0, 0]]}], "prediction": [{"cells": [[0, 0]]}]})
        cases = [(params(expect="date=2019"), "the data says 'date=2019" + B + "u202ex'"),
                 (params(expect="d" + chr(0x7F) + "=1"), "no 'd" + B + "x7f' in its meta"),
                 (params(expect="a;" + chr(0x2028)), "expect 'a;" + B + "u2028'"),
                 (params(expect="n=1e300"), "the data says 'n=1e+300'"),
                 (params(pq="0." + chr(0x0663)), "pq '0." + B + "u0663'"),
                 (params(pq="1/2" + chr(0x2029)), "states '1/2" + B + "u2029'")]
        for p, words in cases:
            with self.assertRaises(ValueError, msg=p) as cm:
                I.check(d, p)
            self.assertTrue(str(cm.exception).isascii(), p)
            self.assertIn(words, str(cm.exception))
        with self.assertRaises(ValueError) as cm:
            I.check(d, params(pq=" 0.9 "))
        self.assertIn("the recipe states ' 0.9 '", str(cm.exception))

    def test_alt_text_names_the_set_drawn(self):
        # show: prediction on data with no prediction draws the truth; the alt text crashed on len(None)
        from exactfig.forge import describe
        d = self.load({"width": 2, "height": 1, "truth": [{"cells": [[0, 0]]}]})
        text = describe._instances(params(mode="instances", show="prediction"), d, 2, 1)
        self.assertTrue(text.startswith("1 instance masks (truth) of a 2 × 1 image"), text)


if __name__ == "__main__":
    unittest.main()
