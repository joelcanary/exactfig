"""The b-file reader and the integer lists of data.sequence and data.bits, on what they refused badly, found while
porting them to Rust: "--2" passed the reader's check and failed in int() with a message that named neither the file
nor the line, an index of 5000 digits gave Python's own digit-limit message, and the recipe's integers were read in the
digits of every script (which ones are digits depends on the Unicode version of the Python running it)."""
import os
import tempfile
import unittest

from exactfig.data import io
from exactfig.forge import bits, sequence


class BFile(unittest.TestCase):
    def read(self, text):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "b.txt")
            with open(path, "w", encoding="utf-8") as fh:
                fh.write(text)
            try:
                return io.read_bfile(path)
            except io.DataError as e:
                return str(e).replace(path, "b.txt")

    def test_two_minus_signs(self):
        self.assertEqual(self.read("1 5\n--2 7\n"), "b.txt, line 2: a b-file line is 'n a(n)', two integers")
        self.assertEqual(self.read("1 --5\n"), "b.txt, line 1: a b-file line is 'n a(n)', two integers")

    def test_long_index(self):
        self.assertEqual(self.read("1 5\n" + "9" * 5000 + " 7\n"), "b.txt, line 2: an index of more than 18 digits")
        self.assertEqual(self.read("-" + "9" * 18 + " 7\n").terms, [(-10 ** 18 + 1, 7)])

    def test_a_term_may_be_long(self):
        self.assertEqual(self.read("0 " + "7" * 4000 + "\n").terms, [(0, int("7" * 4000))])


class AsciiIntegers(unittest.TestCase):
    def test_terms(self):
        self.assertEqual(sequence.parse_terms("6, 10,18"), [6, 10, 18])
        with self.assertRaises(ValueError) as cm:
            sequence.parse_terms("٣,５")
        self.assertEqual(str(cm.exception), "terms '\\u0663,\\uff15': write integers separated by commas, e.g. 6,10,18")

    def test_combs_and_ones(self):
        self.assertEqual(bits.parse_combs("5:8,19,3"), [(5, 8, 19, 3)])
        with self.assertRaises(ValueError) as cm:
            bits.parse_combs("٥:8,19,3")
        self.assertEqual(str(cm.exception), "comb '\\u0665:8,19,3': write n:start,step,count, e.g. 5:8,19,3")
        with self.assertRaises(ValueError) as cm:
            bits.parse_ones("é:1")
        self.assertEqual(str(cm.exception), "ones '\\xe9:1': write n:k, e.g. 5:3")


if __name__ == "__main__":
    unittest.main()
