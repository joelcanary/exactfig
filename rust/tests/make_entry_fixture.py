"""Write rust/tests/fixtures/entry.txt: the manifest entry (exactfig.provenance.entry_for) of every recipe that draws in
the render fixtures, as the Python oracle writes it, keys in its order. rust/tests/entry_oracle.rs must write the same
JSON, character for character, for every line.

The recipes are the lines of render_alt.txt (every "ok" recipe of the render fixtures and the extra ones it adds), read
from rust/tests/fixtures/data, so every generator, every input format and its description are covered. Run
make_alt_fixture.py first when those change.

Each line is  <fixture name> TAB <recipe> TAB <entry as json.dumps(ensure_ascii=False, separators=(",", ":"))>.

Run from the repository root:  python rust/tests/make_entry_fixture.py
"""
import json
import os
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from drawn import DATA_BASE, FIXTURES, in_parallel, write_lines  # noqa: E402
from exactfig import provenance, render  # noqa: E402


def entry_of(line):
    name, rec, _ = line.split("\t")
    recipe = json.loads(rec)
    e = provenance.entry_for(recipe, render.render(recipe, DATA_BASE), DATA_BASE)
    return f"{name}\t{rec}\t{json.dumps(e, ensure_ascii=False, separators=(',', ':'))}"


def main():
    os.chdir(ROOT)
    with open(os.path.join(FIXTURES, "render_alt.txt"), encoding="utf-8") as fh:
        write_lines("entry.txt", in_parallel(entry_of, fh.read().splitlines()))


if __name__ == "__main__":
    main()
