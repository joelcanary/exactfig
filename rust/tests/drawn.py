"""What the fixture writers that go over every drawn recipe share: the recipes of the render fixtures that Python drew
(render*.txt but render_alt.txt, which is made from them), and a pool that keeps their order. Paths are relative to the
repository root."""
import json
import os
from concurrent.futures import ProcessPoolExecutor

FIXTURES = os.path.join("rust", "tests", "fixtures")
DATA_BASE = "rust/tests/fixtures/data"


def drawn():
    """(fixture name, recipe as written there, content hash) of every recipe marked ok."""
    for name in sorted(n for n in os.listdir(FIXTURES) if n.startswith("render") and n.endswith(".txt") and n != "render_alt.txt"):
        with open(os.path.join(FIXTURES, name), encoding="utf-8") as fh:
            for line in fh.read().splitlines():
                rec, want = line.split("\t", 1)
                if want.startswith("ok:"):
                    yield name, rec, want.split(":")[1]          # render_anim.txt adds kind, size, frames, file


def same_picture(name, rec, want, out):
    """Stop when a rendered recipe is not what its fixture says."""
    if out.content_sha256 != want:
        raise SystemExit(f"{name}: the fixture is stale ({rec[:80]})")


def in_parallel(work, items):
    """[work(item) for item in items], on several processes; `work` is a function of a module."""
    items = list(items)
    with ProcessPoolExecutor(min(6, os.cpu_count() or 1)) as pool:
        return list(pool.map(work, items, chunksize=8))


def write_lines(name, lines):
    path = os.path.join(FIXTURES, name)
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    print(f"{path}: {len(lines)} lines")
