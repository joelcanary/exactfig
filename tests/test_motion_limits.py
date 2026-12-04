"""The animated generators on what they must refuse, found while porting them to Rust: each case below crashed with
IndexError, filled the memory, ran for hours, or was accepted when it should not be."""
import json
import os
import tempfile
import time
import unittest

from exactfig import render
from exactfig.forge import motion


def run(gen, size, **params):
    return render.render({"generator": gen, "seed": 1, "palette": "sci", "size": list(size), "params": params})


class Limits(unittest.TestCase):
    def refuses(self, words, gen, size, **params):
        t = time.monotonic()
        with self.assertRaises(ValueError) as cm:
            run(gen, size, **params)
        self.assertEqual(str(cm.exception), words)
        self.assertLess(time.monotonic() - t, 2)          # refused before the work, not after

    def test_lorenz_orbit_that_blows_up(self):
        # RK4 diverges when sigma * dt is beyond about 2.8: a line to 10^300 filled 8 GB in ten seconds
        self.refuses("anim.lorenz: the orbit leaves |x|, |y|, |z| ≤ 10⁶ at step 3: dt is too large for these sigma, "
                     "rho and beta", "anim.lorenz", (64, 64), sigma=100.0, dt=0.05, warmup=0, frames=5,
                     steps_per_frame=5, trail=20)

    def test_lorenz_trail_budget(self):
        # 1000 frames of a 100,000-step trail: 5·10^7 segments, hours in Python
        self.refuses("anim.lorenz: 49950000 trail segments in all is more than 20000000: use fewer frames, a shorter "
                     "trail or fewer steps per frame", "anim.lorenz", (64, 64), warmup=0, frames=1000,
                     steps_per_frame=100, trail=100000)

    def test_life_pattern_larger_than_the_board(self):
        self.refuses("pattern acorn is 7×3 cells, larger than the 3×3 board", "anim.life", (3, 3), pattern="acorn",
                     frames=2)
        self.assertEqual(run("anim.life", (7, 3), pattern="acorn", frames=2).frames, 2)    # exactly fits

    def test_life_rule_is_matched_whole(self):
        # re.match with $ accepted a final newline
        with self.assertRaises(ValueError):
            motion.parse_rule("B3/S23\n")
        self.assertEqual(motion.parse_rule("B36/S23"), (frozenset({3, 6}), frozenset({2, 3})))

    def test_wave_board_and_sources(self):
        self.refuses("anim.wave needs a board of at least 8×8 cells, not 1×20", "anim.wave", (1, 20), frames=2)
        self.refuses("anim.wave: sources 15 cells either side of the middle do not fit in a board 20 cells high",
                     "anim.wave", (40, 20), scene="two-sources", separation=30.0, frames=2, every=1)
        # on the border rows is still allowed, as before
        self.assertEqual(run("anim.wave", (40, 20), scene="two-sources", separation=19.0, frames=2, every=1).frames, 2)

    def test_frames_budget_before_drawing(self):
        # anim.frames takes its frame count from the file, so the pixel budget was only checked after every frame had
        # been drawn: 1000 frames of 1024×1024 took gigabytes before the refusal
        with tempfile.TemporaryDirectory() as d:
            with open(os.path.join(d, "many.json"), "w", encoding="utf-8") as fh:
                json.dump({"frames": [[[0, 1]], [[1, 0]]] * 500}, fh)
            t = time.monotonic()
            with self.assertRaises(ValueError) as cm:
                render.render({"generator": "anim.frames", "seed": 1, "palette": "sci", "size": [1024, 1024],
                               "input": {"path": "many.json"}}, d)
            self.assertEqual(str(cm.exception), "1000 frames of 1024×1024 is more than 64000000 pixels in all: use "
                                                "fewer frames, a smaller size or a smaller scale")
            self.assertLess(time.monotonic() - t, 2)
            out = render.render({"generator": "anim.frames", "seed": 1, "palette": "sci", "size": [8, 8],
                                 "input": {"path": "many.json"}}, d)
            self.assertEqual((out.frames, out.duration_ms), (1000, 100000))

    def test_output_must_be_a_file_name(self):
        for out in (3, [], ["a.gif"], True):
            for gen in ("anim.life", "forge.tile.stone"):
                with self.assertRaises(ValueError) as cm:
                    anim = gen == "anim.life"
                    render.render({"generator": gen, "seed": 1, "palette": "sci" if anim else "mf32", "size": [8, 8],
                                   "params": {"frames": 2} if anim else {}, "output": out})
                self.assertEqual(str(cm.exception), "output must be a file name")

    def test_container_is_the_same_on_every_system(self):
        # os.path.splitext is ntpath on Windows, where a backslash separates folders
        self.assertEqual(render.container_of("x.png"), "apng")
        self.assertEqual(render.container_of("d/.gif"), "gif")
        with self.assertRaises(ValueError) as cm:
            render.container_of("a.png\\b")
        self.assertEqual(str(cm.exception), "an animation is written as .gif or .png (APNG), not .png\\b")


if __name__ == "__main__":
    unittest.main()
