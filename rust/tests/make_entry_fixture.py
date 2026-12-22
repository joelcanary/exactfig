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
from exactfig import provenance, render  # noqa: E402

FIXTURES = os.path.join("rust", "tests", "fixtures")
DATA_BASE = "rust/tests/fixtures/data"


def main():
    os.chdir(ROOT)
    lines, kinds, inputs = [], {}, 0
    with open(os.path.join(FIXTURES, "render_alt.txt"), encoding="utf-8") as fh:
        for line in fh.read().splitlines():
            name, rec, _ = line.split("\t")
            recipe = json.loads(rec)
            out = render.render(recipe, DATA_BASE)
            e = provenance.entry_for(recipe, out, DATA_BASE)
            kinds[e["kind"]] = kinds.get(e["kind"], 0) + 1
            inputs += len(e.get("inputs", []))
            lines.append(f"{name}\t{rec}\t{json.dumps(e, ensure_ascii=False, separators=(',', ':'))}")
    path = os.path.join(FIXTURES, "entry.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    print(f"{path}: {len(lines)} entries {kinds}, {inputs} input files described")


if __name__ == "__main__":
    main()
