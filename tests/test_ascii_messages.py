"""A message that quotes text from a recipe, a file name or the command line quotes it with ascii(), not repr(): repr()
escapes a character or prints it as it is depending on the Unicode version of the Python that runs (U+10D41, a Garay
digit new in Unicode 16, is escaped by 3.12 and printed by 3.14), so the same recipe gave two messages. The Rust port
writes the same messages."""
import os
import tempfile
import unittest

from exactfig import registry, render
from exactfig.cli import main
from exactfig.data import io as dataio
from exactfig.pixel import palette
from exactfig.provenance import crate

GARAY = chr(0x10D41)
TEXT = "n" + chr(0xF1) + GARAY          # 'ñ' is escaped by every repr(); U+10D41 only by some


class Quoted(unittest.TestCase):
    def refused(self, fn, *args, text=TEXT, exc=ValueError):
        with self.assertRaises(exc) as cm:
            fn(*args)
        msg = str(cm.exception)
        self.assertIn(ascii(text), msg)
        self.assertNotIn(GARAY, msg)
        self.assertNotIn(chr(0xF1), msg)
        return msg

    def test_recipe_keys_and_generator(self):
        self.refused(render.normalize, {"generator": "math.ulam", TEXT: 1}, text=[TEXT])
        self.refused(registry.get, TEXT)
        gen = registry.get("math.ulam")
        self.refused(gen.resolve, {TEXT: 1}, text=[TEXT])

    def test_input_and_output_names(self):
        self.refused(render.normalize, {"generator": "data.field", "seed": 1, "input": {"path": "../" + TEXT}},
                     text="../" + TEXT)
        with tempfile.TemporaryDirectory() as d:
            self.refused(render.normalize, {"generator": "data.field", "seed": 1, "input": {"path": TEXT + ".csv"}}, d,
                         text=TEXT + ".csv")
        self.refused(render.output_name, "../" + TEXT + ".png", "image", text="../" + TEXT + ".png")
        self.refused(render.output_name, "a.png" + TEXT, "image", text="a.png" + TEXT)

    def test_palettes(self):
        self.refused(palette.from_hex, "#" + TEXT * 2, text=TEXT * 2)
        self.refused(palette.builtin, TEXT)
        self.refused(palette.get, {"colors": ["#000000"], TEXT: 1}, text=[TEXT])
        self.refused(palette.builtin("sci").ramp, TEXT)

    def test_data_format(self):
        with tempfile.TemporaryDirectory() as d:
            p = os.path.join(d, "a.csv")
            with open(p, "w", encoding="utf-8") as fh:
                fh.write("1\n")
            self.refused(dataio.load, p, "grid", TEXT, exc=dataio.DataError)

    def test_command_line(self):
        man = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "gallery", "manifest.json")
        self.refused(crate.build, man, TEXT)
        self.refused(crate.build, man, "2026-01-01", TEXT)
        with tempfile.TemporaryDirectory() as d:
            out = os.path.join(d, TEXT)
            open(out, "w").close()
            with _Captured() as cap:
                code = main(["render", "--out-dir", out, "x.json"])
            self.assertNotEqual(code, 0)
            self.assertIn(ascii(out), cap.text)
            self.assertNotIn(GARAY, cap.text)


class _Captured:
    """stderr of main(), which prints a refusal instead of raising it."""

    def __enter__(self):
        import contextlib
        import io
        self._buf = io.StringIO()
        self._cm = contextlib.redirect_stderr(self._buf)
        self._cm.__enter__()
        return self

    def __exit__(self, *exc):
        self._cm.__exit__(*exc)
        self.text = self._buf.getvalue()
        return False


if __name__ == "__main__":
    unittest.main()
