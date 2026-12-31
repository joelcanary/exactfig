"""export, bundle and stream: a figure's pixels in other formats, in one file, and one after another."""
import io as stdio
import json
import os
import subprocess
import sys
import tempfile
import unittest
import zipfile

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
from exactfig import stream  # noqa: E402
from exactfig.data import io  # noqa: E402
from exactfig.pixel import export, png  # noqa: E402
from exactfig.pixel.export import indices  # noqa: E402
from exactfig.provenance import bundle  # noqa: E402
from exactfig.render import load_recipe, render  # noqa: E402

ROOT = os.path.join(os.path.dirname(__file__), "..")
RECIPES, GALLERY = os.path.join(ROOT, "examples", "recipes"), os.path.join(ROOT, "gallery")
GRID = {"generator": "data.field", "seed": "s", "size": [32, 32], "palette": "sci"}


class Case(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name

    def path(self, name, data=None):
        p = os.path.join(self.dir, name)
        if data is not None:
            with open(p, "wb") as fh:
                fh.write(data)
        return p


class Export(Case):
    PAL = ["#000000", "#ff8000", "#0000ff"]
    RGBA = bytes([255, 128, 0, 255, 0, 0, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 0, 255, 255, 128, 0, 255])    # 3 × 2
    ROWS = [[1, -1, 2], [2, 0, 1]]

    def encode(self, fmt, rgba=None):
        return export.encode(fmt, 3, 2, rgba or self.RGBA, self.PAL)

    def test_indices(self):
        self.assertEqual(indices(3, 2, self.RGBA, self.PAL), self.ROWS)

    def test_csv_and_npy_read_back(self):
        got = io.load(self.path("a.csv", self.encode("csv")), "grid").values
        self.assertEqual([[-1 if v != v else int(v) for v in r] for r in got], self.ROWS)
        self.assertEqual(io.load(self.path("a.npy", self.encode("npy")), "grid").values, [[float(v) for v in r] for r in self.ROWS])
        self.assertEqual(self.encode("npy").index(b"\n") % 64, 63)

    def test_ppm_reads_back_and_refuses_transparency(self):
        with self.assertRaisesRegex(ValueError, "no transparency"):
            self.encode("ppm")
        opaque = bytes(255 if i % 4 == 3 else b for i, b in enumerate(self.RGBA))
        self.assertEqual(io.load(self.path("a.ppm", self.encode("ppm", opaque)), "image").rgba, opaque)

    def test_text_and_tikz(self):
        self.assertEqual(self.encode("txt").decode(), "1.2\n201\n\n0 = #000000\n1 = #ff8000\n2 = #0000ff\n")
        tex = self.encode("tex").decode()
        self.assertIn("\\definecolor{xf1}{HTML}{FF8000}", tex)
        self.assertEqual(tex.count("\\fill"), 5)

    def test_a_real_figure(self):
        out = render(load_recipe(os.path.join(RECIPES, "gem-hex.json")), GALLERY)
        w, h, rgba = png.decode(out.data)
        rows = indices(w, h, rgba, out.palette)
        for y in range(h):
            for x in range(w):
                px = rgba[(y * w + x) * 4:(y * w + x) * 4 + 4]
                self.assertEqual(rows[y][x] < 0, px[3] == 0)
                if px[3]:
                    self.assertEqual("#" + px[:3].hex(), out.palette[rows[y][x]])


class Bundle(Case):
    # one recipe of each generator family, compositions and music included
    NAMES = ("gem-hex", "figure-plate", "music-pisano", "life-conway", "aes-ecb", "exact-ranks", "requests-latency",
             "mod3-n3-refutation", "lean-glider")

    def run_bundle(self, path, out):
        return subprocess.run([sys.executable, "-I", path, out], capture_output=True, text=True, encoding="utf-8")

    def test_each_bundle_redraws_its_figure_alone(self):
        for name in self.NAMES:
            recipe = load_recipe(os.path.join(RECIPES, name + ".json"))
            data = bundle.build(recipe, GALLERY, name)
            run = self.run_bundle(self.path(name + ".pyz", data), self.path("out"))
            self.assertEqual(run.returncode, 0, run.stderr)
            self.assertIn("identical", run.stdout)
        self.assertEqual(len(os.listdir(self.path("out"))), len(self.NAMES))

    def test_the_same_recipe_gives_the_same_bytes(self):
        recipe = load_recipe(os.path.join(RECIPES, "aes-ecb.json"))
        self.assertEqual(bundle.build(recipe, GALLERY, "a"), bundle.build(recipe, GALLERY, "a"))

    def test_a_changed_bundle_says_so(self):
        recipe = load_recipe(os.path.join(RECIPES, "cave.json"))
        src = self.path("a.pyz", bundle.build(recipe, GALLERY, "a"))
        with zipfile.ZipFile(src) as z, zipfile.ZipFile(self.path("b.pyz"), "w") as out:
            self.assertIsNone(z.testzip())
            for n in z.namelist():
                body = z.read(n)
                if n == "figure.json":
                    fig = json.loads(body)
                    fig["recipe"]["seed"] = "another"
                    body = json.dumps(fig).encode()
                out.writestr(n, body)
        run = self.run_bundle(self.path("b.pyz"), self.dir)
        self.assertEqual((run.returncode, "DIFFERENT" in run.stdout), (1, True))

    def test_only_the_generators_it_needs(self):
        with zipfile.ZipFile(self.path("a.pyz", bundle.build(load_recipe(os.path.join(RECIPES, "gem-hex.json")), GALLERY, "a"))) as z:
            stub = bundle.LEFT_OUT.encode()
            self.assertNotEqual(z.read("exactfig/forge/icons.py"), stub)
            for m in ("forge/tiles.py", "forge/motion.py", "music/composer.py"):
                self.assertEqual(z.read("exactfig/" + m), stub, m)
            self.assertNotIn("exactfig/cli.py", z.namelist())


class Stream(Case):
    def run_stream(self, *lines):
        src = stdio.BytesIO(b"".join((ln if isinstance(ln, bytes) else json.dumps(ln).encode()) + b"\n" for ln in lines))
        dst = stdio.StringIO()
        code = stream.run(src, dst, self.path("out"), GALLERY)
        return code, [json.loads(t) for t in dst.getvalue().splitlines()]

    def test_recipes_and_data(self):
        gem = load_recipe(os.path.join(RECIPES, "gem-hex.json"))
        job = {"name": "t1", "recipe": dict(GRID, input={"format": "csv"}), "data": "1 2\n3 4\n"}
        code, got = self.run_stream(gem, b"", job)
        self.assertEqual((code, [g["ok"] for g in got]), (0, [True, True]))
        self.assertEqual([(g["line"], g["file"]) for g in got], [(1, "000001.png"), (3, "t1.png")])
        self.assertEqual(got[0]["content_sha256"], render(gem, GALLERY).content_sha256)
        # the figure of a stream can be drawn again from what the stream left on disk
        again = render(dict(GRID, input={k: got[1]["input"][k] for k in ("path", "format", "sha256")}), self.path("out"))
        self.assertEqual(again.content_sha256, got[1]["content_sha256"])

    def test_a_failure_does_not_stop_the_stream(self):
        gem = load_recipe(os.path.join(RECIPES, "gem-hex.json"))
        csv = dict(GRID, input={"format": "csv"})
        bad = [(b"{", "line 1"), ([1], "a JSON object"), ({"recipe": gem, "x": 1}, "unknown keys"), ({"recipe": gem, "name": "../x"}, "a name has"),
               ({"recipe": gem, "data": "1"}, "needs \"input\""), ({"recipe": dict(GRID, input={"format": "npy"}), "data": "1"}, "as text"),
               ({"recipe": csv, "data": 3}, "must be a string"), ({"recipe": dict(GRID, input={"path": "no.csv"})}, "not found")]
        code, got = self.run_stream(*[b for b, _ in bad], {"name": "a", "recipe": gem}, {"name": "A", "recipe": gem}, gem)
        self.assertEqual(code, 1)
        for g, (_, why) in zip(got, bad):
            self.assertFalse(g["ok"])
            self.assertIn(why, g["error"])
        self.assertEqual([g["ok"] for g in got[len(bad):]], [True, False, True])
        self.assertIn("already that of line 9", got[-2]["error"])

    def test_answers_come_as_the_recipes_arrive(self):
        """Through the command line: the answer to a line is read before the next line is written."""
        with subprocess.Popen([sys.executable, "-m", "exactfig", "stream", "--out-dir", self.dir], cwd=ROOT, stdin=subprocess.PIPE,
                              stdout=subprocess.PIPE) as p:
            for k in (1, 2):
                p.stdin.write(json.dumps({"generator": "forge.icon.gem", "seed": str(k)}).encode() + b"\n")
                p.stdin.flush()
                self.assertEqual(json.loads(p.stdout.readline())["line"], k)
            p.stdin.close()
            self.assertEqual(p.wait(), 0)


if __name__ == "__main__":
    unittest.main()
