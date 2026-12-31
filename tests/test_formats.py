"""Esri ASCII grids, Matrix Market and FITS: files written here by hand from each format's definition."""
import math
import os
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
from exactfig.data import io  # noqa: E402


def fits(cards, data=b"", pad=True):
    head = "".join(c.ljust(80) for c in cards + ["END"]).encode()
    head += b" " * (-len(head) % 2880)
    return head + data + (b"\0" * (-len(data) % 2880) if pad else b"")


class Formats(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name

    def load(self, data, name):
        path = os.path.join(self.dir, name)
        with open(path, "wb") as fh:
            fh.write(data if isinstance(data, bytes) else data.encode())
        return io.load(path, "grid").values

    def same(self, a, b):
        self.assertEqual([[None if math.isnan(v) else v for v in r] for r in a], b)

    def test_asc(self):
        text = "ncols 3\nnrows 2\nxllcorner 0\nyllcorner 0\ncellsize 10\nNODATA_value -9999\n1 2 -9999\n4 5.5 6\n"
        self.same(self.load(text, "a.asc"), [[1.0, 2.0, None], [4.0, 5.5, 6.0]])
        for bad in (text.replace("ncols 3", "ncols 4"), text.replace("nrows 2\n", ""), text.replace("5.5", "x"), text + "7\n"):
            with self.assertRaises(io.DataError):
                self.load(bad, "a.asc")

    def test_mtx(self):
        head = "%%MatrixMarket matrix "
        self.same(self.load(head + "coordinate real general\n% note\n2 3 2\n1 3 2.5\n2 1 -1\n", "m.mtx"),
                  [[0.0, 0.0, 2.5], [-1.0, 0.0, 0.0]])
        self.same(self.load(head + "array integer general\n2 2\n1\n2\n3\n4\n", "m.mtx"), [[1.0, 3.0], [2.0, 4.0]])   # by columns
        self.same(self.load(head + "coordinate pattern symmetric\n2 2 2\n1 1\n2 1\n", "m.mtx"), [[1.0, 1.0], [1.0, 0.0]])
        self.same(self.load(head + "coordinate real skew-symmetric\n2 2 1\n2 1 3\n", "m.mtx"), [[0.0, -3.0], [3.0, 0.0]])
        for bad in ("2 2 1\n1 1 1\n", head + "coordinate real general\n2 2 2\n1 1 1\n", head + "coordinate real general\n2 2 1\n3 1 1\n",
                    head + "coordinate complex general\n1 1 1\n1 1 1 1\n"):
            with self.assertRaises(io.DataError):
                self.load(bad, "m.mtx")

    def test_fits(self):
        cards = ["SIMPLE  =                    T", "BITPIX  =                   16", "NAXIS   =                    2",
                 "NAXIS1  =                    3", "NAXIS2  =                    2"]
        data = struct.pack(">6h", 1, 2, 3, 4, 5, 6)
        # the first row of the file is the bottom of the image
        self.same(self.load(fits(cards, data), "f.fits"), [[4.0, 5.0, 6.0], [1.0, 2.0, 3.0]])
        scaled = cards + ["BSCALE  =                  0.5", "BZERO   =                 10.0", "BLANK   =                    6"]
        self.same(self.load(fits(scaled, data), "f.fit"), [[12.0, 12.5, None], [10.5, 11.0, 11.5]])
        floats = [cards[0], "BITPIX  =                  -32"] + cards[2:]
        self.same(self.load(fits(floats, struct.pack(">6f", 1, 2, 3, 4, 5, math.nan)), "f.fts"), [[4.0, 5.0, None], [1.0, 2.0, 3.0]])

    def test_fits_image_in_an_extension(self):
        first = fits(["SIMPLE  =                    T", "BITPIX  =                    8", "NAXIS   =                    0"])
        ext = fits(["XTENSION= 'IMAGE   '", "BITPIX  =                    8", "NAXIS   =                    2",
                    "NAXIS1  =                    2", "NAXIS2  =                    1", "PCOUNT  =                    0",
                    "GCOUNT  =                    1"], b"\x07\xff")
        self.same(self.load(first + ext, "f.fits"), [[7.0, 255.0]])

    def test_fits_refusals(self):
        cards = ["SIMPLE  =                    T", "BITPIX  =                   16", "NAXIS   =                    2",
                 "NAXIS1  =                    3", "NAXIS2  =                    2"]
        for bad in (b"no", fits(cards, b"\0" * 4, pad=False), fits(cards[:3] + cards[4:], b"\0" * 12), fits(cards[:1] + cards[2:], b""),
                    fits(cards[:2] + ["NAXIS   =                    0"])):
            with self.assertRaises(io.DataError):
                self.load(bad, "f.fits")


if __name__ == "__main__":
    unittest.main()
