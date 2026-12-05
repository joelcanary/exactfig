"""A message that names an input file joins the data folder and the recipe's path with '/' on every system: with
os.path.join the same recipe gave another message on Windows (found by the Rust port's fixtures on Windows)."""
import os
import tempfile
import unittest

from exactfig import render


class InputPath(unittest.TestCase):
    def test_the_message_is_the_same_on_every_system(self):
        with tempfile.TemporaryDirectory() as d:
            os.makedirs(os.path.join(d, "sub"))
            with open(os.path.join(d, "sub", "bad.json"), "w", encoding="utf-8") as fh:
                fh.write('{"x": 1}')
            with self.assertRaises(ValueError) as cm:
                render.render({"generator": "data.field", "seed": 1, "palette": "sci", "size": [16, 16],
                               "input": {"path": "sub/bad.json", "format": "json"}}, d)
            self.assertTrue(str(cm.exception).startswith(d + "/sub/bad.json: "), str(cm.exception))


class Unshown(unittest.TestCase):
    """A path may not hold control characters, line and paragraph separators or bidirectional formatting: they reached
    the messages that name the file (and the name of a written file) as they are. The list is fixed, so every Python
    refuses the same paths."""

    def test_refused(self):
        for c in [0, 9, 10, 0x1F, 0x7F, 0x85, 0x9F, 0x200E, 0x200F, 0x2028, 0x2029, 0x202E, 0x2066, 0x2069]:
            name = "a" + chr(c) + "b"
            with self.assertRaises(ValueError) as cm:
                render.normalize({"generator": "data.field", "seed": 1, "input": {"path": name + ".csv"}}, ".")
            self.assertIn(ascii(name + ".csv") + ": no control", str(cm.exception))
            with self.assertRaises(ValueError) as cm:
                render.output_name(name + ".png", "image")
            self.assertIn(ascii(name + ".png") + ": no control", str(cm.exception))

    def test_allowed(self):
        for c in [0x20, 0xA0, 0xF1, 0x200D, 0x2030, 0x206A, 0x10D41]:
            name = "a" + chr(c) + "b"
            with self.assertRaises(ValueError) as cm:      # it goes on to look for the file
                render.normalize({"generator": "data.field", "seed": 1, "input": {"path": name + ".csv"}}, ".")
            self.assertIn("not found", str(cm.exception))
            self.assertEqual(render.output_name(name + ".png", "image"), name + ".png")


if __name__ == "__main__":
    unittest.main()
