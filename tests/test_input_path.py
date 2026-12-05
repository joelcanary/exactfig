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


if __name__ == "__main__":
    unittest.main()
