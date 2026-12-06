"""Fixes found by porting the data readers and the data generators to Rust: each case crashed with an exception that is
not a DataError (so the CLI printed a traceback), or gave a different answer on different Python versions."""
import os
import shutil
import struct
import sys
import tempfile
import unittest

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
sys.path.insert(0, ROOT)
from exactfig.data import field, io, scatter  # noqa: E402


def npy(header: str, body: bytes = b"", major: int = 1) -> bytes:
    h = header.encode("latin-1" if major < 3 else "utf-8")
    size = struct.pack("<H", len(h)) if major == 1 else struct.pack("<I", len(h))
    return b"\x93NUMPY" + bytes((major, 0)) + size + h + body


class TestDataPort(unittest.TestCase):
    def setUp(self):
        self.d = tempfile.mkdtemp(prefix="exactfig-port-")

    def tearDown(self):
        shutil.rmtree(self.d, ignore_errors=True)

    def path(self, name, data):
        p = os.path.join(self.d, name)
        with open(p, "wb") as fh:
            fh.write(data if isinstance(data, bytes) else data.encode("utf-8"))
        return p

    def refuses(self, reader, name, data, why):
        with self.assertRaisesRegex(io.DataError, why, msg=name):
            reader(self.path(name, data))

    def test_numbers_are_ascii(self):
        # U+16D71 is a digit from Unicode 16: float() reads it as 1 on Python 3.14 and refuses it on 3.12
        self.refuses(io.read_grid_csv, "u.csv", "1,2\n3,\U00016d71\n", r"'\\U00016d71' is not a number")
        self.refuses(io.read_grid_csv, "a.csv", "1,2\n3,٤\n", r"'\\u0664' is not a number")
        g = io.read_grid_csv(self.path("ok.csv", " 1_0 ,2\n3,4\n"))      # NBSP around, underscore: float() reads it
        self.assertEqual(g.values, [[10.0, 2.0], [3.0, 4.0]])

    def test_deep_json_is_refused_the_same_everywhere(self):
        # Python 3.12 raised RecursionError, 3.14 accepted the file
        self.refuses(io.read_grid_json, "deep.json", "[" * 100 + "]" * 100, "nested more than 64 deep")
        g = io.read_grid_json(self.path("strings.json", '{"note": "[[[[", "values": [[1, 2], [3, 4]]}'))
        self.assertEqual(g.width, 2)

    def test_long_and_huge_integers(self):
        self.refuses(io.read_grid_json, "long.json", "[[" + "9" * 5000 + "]]", "an integer of 5000 digits")
        self.refuses(io.read_grid_json, "huge.json", "[[1" + "0" * 400 + "]]", "too large for a double")

    def test_bom_error_names_the_right_byte(self):
        self.refuses(io.read_grid_csv, "bom.csv", b"\xef\xbb\xbf1,2\xff", r"byte 6 is 0xff")

    def test_points_columns_must_be_lists(self):
        self.refuses(io.read_points_json, "cols.json", '{"x": 5, "y": [1], "value": [1]}', "must be lists")

    def test_pgm_samples_are_digits(self):
        self.refuses(io.read_pgm, "s.pgm", "P2\n2 1\n255\n1 x\n", "sample 'x' is not a number")
        self.refuses(io.read_pgm, "n.pgm", "P2\n2 1\n255\n1 -3\n", "sample '-3' is not a number")

    def test_npy_header_grammar(self):
        f8 = struct.pack("<d", 1.5)
        ok = npy("{'descr': '<f8', 'fortran_order': False, 'shape': (1, 1), }    \n", f8)
        self.assertEqual(io.read_npy(self.path("ok.npy", ok)).values, [[1.5]])
        self.refuses(io.read_npy, "short.npy", b"\x93NUMPY", "header is truncated")
        self.refuses(io.read_npy, "v9.npy", b"\x93NUMPY\x09\x00\x00\x00", "format 9 is not supported")
        self.refuses(io.read_npy, "short2.npy", b"\x93NUMPY\x01\x00\x05", "header is truncated")
        self.refuses(io.read_npy, "short3.npy", npy("{'descr'")[:-3], "header is truncated")
        self.refuses(io.read_npy, "key.npy", npy("{[]: 1}"), "bad .npy header")                 # TypeError before
        self.refuses(io.read_npy, "deep.npy", npy("{'descr': " + "(" * 200 + ")" * 200 + "}"), "bad .npy header")
        self.refuses(io.read_npy, "utf.npy", npy("{'descr': '<f8'}", major=3)[:-2] + b"\xff'}", "bad .npy header")
        self.refuses(io.read_npy, "sup.npy", npy("{'descr': '<f²', 'fortran_order': False, 'shape': (1, 1)}"),
                     r"unsupported dtype '<f\\xb2'")                                            # ValueError before
        self.refuses(io.read_npy, "fo.npy", npy("{'descr': '<f8', 'fortran_order': 'no', 'shape': (1, 1)}"),
                     "bad .npy header")
        self.refuses(io.read_npy, "bool.npy", npy("{'descr': '<f8', 'fortran_order': False, 'shape': (True, 1)}"),
                     r"the shape is \(True, 1\)")
        self.refuses(io.read_npy, "rec.npy",
                     npy("{'descr': [('x', '<f8')], 'fortran_order': False, 'shape': (1, 1)}"),
                     r"unsupported dtype \[\('x', '<f8'\)\]")

    def test_tiny_interval(self):
        with self.assertRaisesRegex(ValueError, "too small for the colour range"):
            field.levels(1.0, 2.0, 0, 1e-320)
        self.assertEqual(field.levels(0.0, 1.0, 0, 0.25), [0.25, 0.5, 0.75])

    def test_scatter_extent_that_cannot_be_divided(self):
        with self.assertRaisesRegex(scatter.ScatterError, "cannot be divided"):
            scatter.nearest([0.0, 5e-324, 0.0], [0.0, 0.0, 1.0], [1.0, 2.0, 3.0], 64, 64)
        with self.assertRaisesRegex(scatter.ScatterError, "cannot be divided"):
            scatter.linear([-1e308, 1e308, 0.0], [0.0, 0.0, 1.0], [1.0, 2.0, 3.0], 64, 64)


    def test_trailing_comma_has_one_message(self):
        # Python 3.13 names the trailing comma at the comma; 3.12 said "Expecting value" at the bracket after it
        for text, what, col in (("[1, 2,]", "array", 6), ('{"a": 1 ,\n}', "object", 9)):
            with self.assertRaises(io.DataError) as cm:
                io.parse_json(text, "t.json")
            self.assertEqual(str(cm.exception),
                             f"t.json: not valid JSON (Illegal trailing comma before end of {what}, line 1, column {col})")
        with self.assertRaisesRegex(io.DataError, r"\(Expecting value, line 1, column 2\)"):
            io.parse_json("[,]", "t.json")

    def test_an_escape_that_ends_the_text_has_one_message(self):
        # Python 3.12 calls a \uXXXX escape at the very end invalid; 3.14 reads it and finds the string unterminated
        b = chr(92)
        for text, msg in (('["' + b + "u0041", "Unterminated string starting at, line 1, column 2"),
                          ('{"a": 1, "b' + b + "ud83d" + b + "ude00", "Unterminated string starting at, line 1, column 10"),
                          ('["a' + b + '"' + b + "u00e9", "Unterminated string starting at, line 1, column 2"),
                          ('["' + b + "u004", "Invalid " + b + "uXXXX escape, line 1, column 4"),
                          ('["' + b + "u004g", "Invalid " + b + "uXXXX escape, line 1, column 4"),
                          ('["ab' + b + "x", "Invalid " + b + "escape, line 1, column 5")):
            with self.assertRaises(io.DataError, msg=text) as cm:
                io.parse_json(text, "t.json")
            self.assertEqual(str(cm.exception), f"t.json: not valid JSON ({msg})")

    def test_a_lone_surrogate_is_refused(self):
        # json.loads keeps one in the string, where UTF-8 cannot write it; even in a value a repeated key replaces
        b = chr(92)
        for text in ('["' + b + 'ud83d"]', '{"' + b + 'udc00": 1}', '["' + b + 'ud83d' + b + 'u0041"]',
                     '["' + b + 'ude00' + b + 'ud83d"]', '{"a": ["' + b + 'ud800"], "a": 1}', '["x' + b + 'ud83d"]'):
            with self.assertRaises(io.DataError, msg=text) as cm:
                io.parse_json(text, "t.json")
            self.assertEqual(str(cm.exception), f"t.json: not valid JSON ({io.LONE_SURROGATE})")
        for text in ('["' + b + 'ud83d' + b + 'ude00"]', '["' + b + b + 'ud800"]', '["' + b + 'u0041' + b + b + '"]'):
            io.parse_json(text, "t.json")
        with self.assertRaisesRegex(io.DataError, "Expecting value, line 1, column 12"):
            io.parse_json('["' + b + 'ud83d", x]', "t.json")         # an error after it is reported first

    def test_recipes_and_manifests_share_the_json_limits(self):
        from exactfig import render
        p = self.path("deep.json", "[" * 100 + "]" * 100)
        with self.assertRaisesRegex(ValueError, "nested more than 64 deep"):
            render.load_recipe(p)
        p = self.path("long.json", '{"seed": ' + "7" * 5000 + "}")
        with self.assertRaisesRegex(ValueError, "an integer of 5000 digits"):
            render.load_recipe(p)

    def test_shading_needs_a_pixel_size(self):
        # p["cell"] × a subnormal span ÷ the width rounds to 0: hillshade divided by it
        with self.assertRaisesRegex(ValueError, "too small to shade"):
            field.hillshade([1.0, 2.0, 3.0, 4.0], 2, 2, 0.0, 315.0, 45.0)


if __name__ == "__main__":
    unittest.main()
