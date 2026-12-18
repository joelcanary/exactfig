"""Write the fixtures of the SVG writer and reader, from the Python oracle:

rust/tests/fixtures/svg_render.txt   every image recipe that draws in the render fixtures (render*.txt, base folder
    rust/tests/fixtures/data), rendered as SVG: the file's SHA-256 and size. The file holds the generators' source
    hashes, so write it again whenever a Python module changes.
    <fixture name> TAB <recipe> TAB <sha256 of the SVG> TAB <bytes>
rust/tests/fixtures/svg_decode.txt   what svg.decode makes of small SVGs and of altered copies of them (random bytes
    changed, put in or taken out, lines dropped or doubled, numbers, rectangles and provenance rewritten): the size, the
    hash of the RGBA, the provenance and the alternative text, or the message of the refusal.
    <the file, hex> TAB ok <W> <H> <sha256 of RGBA> <provenance, JSON sorted, UTF-8> <alt, JSON, UTF-8>   or   <hex> TAB err <message>

svg.decode must refuse with ValueError and nothing else: any other exception stops this script.
Run from the repository root:  python rust/tests/make_svg_fixture.py
"""
import hashlib
import json
import os
import random
import sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig import registry, render  # noqa: E402
from exactfig.pixel import svg  # noqa: E402

FIXTURES = os.path.join("rust", "tests", "fixtures")
DATA_BASE = "rust/tests/fixtures/data"
SKIP = {"render_alt.txt"}


def render_lines():
    names = sorted(n for n in os.listdir(FIXTURES) if n.startswith("render") and n.endswith(".txt") and n not in SKIP)
    lines = []
    for name in names:
        with open(os.path.join(FIXTURES, name), encoding="utf-8") as fh:
            for line in fh.read().splitlines():
                rec, want = line.split("\t", 1)
                if not want.startswith("ok:"):
                    continue
                r = json.loads(rec)
                if registry.get(render.normalize(r, DATA_BASE)["generator"]).kind != "image":
                    continue
                out = render.render(r, DATA_BASE, container="svg")
                if out.content_sha256 != want.split(":")[1]:
                    raise SystemExit(f"{name}: the fixture is stale ({rec[:80]})")
                lines.append(f"{name}\t{rec}\t{hashlib.sha256(out.data).hexdigest()}\t{len(out.data)}")
    return lines


def outcome(data: bytes) -> str:
    try:
        W, H, rgba, meta, alt = svg.decode(data)
    except ValueError as ex:
        msg = str(ex)
        if any(c in msg for c in "\t\n\r"):
            msg = json.dumps(msg)                 # never: the test compares the raw text
            raise SystemExit(f"a separator in a message: {msg}")
        return f"err {msg}"
    blob = json.dumps(meta, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return f"ok {W} {H} {hashlib.sha256(rgba).hexdigest()} {blob} {json.dumps(alt, ensure_ascii=False)}"


def bases():
    """Small SVGs: pictures of a few generators, and hand-made grids with every character the text has to escape."""
    out = []
    for rec in ({"generator": "forge.icon.gem", "seed": 1, "size": [12, 10], "palette": "mf32"},
                {"generator": "math.ulam", "seed": "u", "size": [9, 9], "scale": 2, "palette": "sci"},
                {"generator": "forge.tile.stone", "seed": 3, "size": [8, 8], "scale": 3}):
        out.append(render.render(rec, ".", container="svg").data)
    hexes = ["#000000", "#ffffff", "#ff8800", "#0a0b0c"]
    grid = [[None, 0, 0, 1], [2, 0, 0, None], [2, 3, 3, 3]]
    meta = {"a]]>b": "x]]>y", "n": [1, 2.5, -0.0, 10 ** 30], "t": "é\u2028\U0001f600\"\\"}
    out.append(svg.encode(4, 3, grid, hexes, 1, 'A & B < C > "D". Second sentence.', meta))
    out.append(svg.encode(4, 3, grid, hexes, 5, "", {}))
    out.append(svg.encode(2, 1, [[0, 1]], hexes, 1, "Two squares.", {"x": 1}))
    return out


NUMBERS = ["0", "1", "2", "7", "9", "10", "007", "999999999", "1000000000", "4294967297", "\u0663", "\uff11", "-1", "+1",
           "1.0", "", " 1", "12345678901234567890"]
METAS = ["[]", "1", '"s"', "null", '{"format":"exactfig.svg/1"', '{"format":"exactfig.svg/2"}', '{"format":1}',
         '{"x":1}', '{"format":"exactfig.svg/1","k":' + "[" * 70 + "]" * 70 + "}",
         '{"format":"exactfig.svg/1","k":' + "[" * 64 + "]" * 64 + "}",
         '{"format":"exactfig.svg/1","k":' + "[" * 63 + "]" * 63 + "}",
         '{"format":"exactfig.svg/1","k":"\\ud800"}', '{"format":"exactfig.svg/1","k":"\\ud83d\\ude00"}',
         '{"format":"exactfig.svg/1","k":' + "7" * 4001 + "}", '{"format":"exactfig.svg/1","k":' + "7" * 4000 + "}",
         '{"format":"exactfig.svg/1","k":NaN,"j":-Infinity}', '\ufeff{"format":"exactfig.svg/1"}',
         '{"format":"exactfig.svg/1","format":"no"}', '{"format":"no","format":"exactfig.svg/1"}',
         '{"format":"exactfig.svg/1",}', '{"format":"exactfig.svg/1"} x', '{"format":"exactfig.svg/1","k":"\\u12"}',
         '{"format":"exactfig.svg/1","k":"a]]]]><![CDATA[>b"}', ' {"format":"exactfig.svg/1"} ']


def mutate(r, data: bytes) -> bytes:
    text = data.decode("utf-8")
    lines = text.split("\n")
    k = r.randrange(14)
    if k == 0:                                    # bytes changed, put in or taken out
        b = bytearray(data)
        for _ in range(r.randrange(1, 4)):
            i = r.randrange(len(b))
            op = r.randrange(3)
            if op == 0:
                b[i] = r.randrange(256)
            elif op == 1:
                b.insert(i, r.choice(b"<>\"&#0123456789 \n\rMhvz-;]\xff\xc3"))
            else:
                del b[i]
        return bytes(b)
    if k == 1:                                    # a line dropped, doubled or swapped
        i = r.randrange(len(lines))
        op = r.randrange(3)
        if op == 0:
            del lines[i]
        elif op == 1:
            lines.insert(i, lines[i])
        else:
            j = r.randrange(len(lines))
            lines[i], lines[j] = lines[j], lines[i]
        return "\n".join(lines).encode()
    if k in (2, 3):                               # a number of the <svg> element
        import re
        spans = [m.span() for m in re.finditer(r"[0-9]+", lines[1])][1:]   # not the 2000 of the namespace
        a, b = r.choice(spans)
        lines[1] = lines[1][:a] + r.choice(NUMBERS) + lines[1][b:]
        return "\n".join(lines).encode()
    if k in (4, 5):                               # a number of a path
        import re
        paths = [i for i in range(5, len(lines)) if lines[i].startswith("<path")]
        if not paths:
            return data
        i = r.choice(paths)
        spans = [m.span() for m in re.finditer(r"[0-9]+", lines[i])]
        spans = [s for s in spans if lines[i][s[0] - 1] in "M hv-"]
        a, b = r.choice(spans)
        lines[i] = lines[i][:a] + r.choice(NUMBERS) + lines[i][b:]
        return "\n".join(lines).encode()
    if k in (6, 7):                               # the provenance
        blob = r.choice(METAS)
        lines[4] = ('<metadata><exactfig:provenance xmlns:exactfig="https://github.com/joelcanary/exactfig"><![CDATA['
                    + blob + "]]></exactfig:provenance></metadata>")
        return "\n".join(lines).encode()
    if k == 8:                                    # a rectangle added to a path (often overlapping)
        paths = [i for i in range(5, len(lines)) if lines[i].startswith("<path")]
        if not paths:
            return data
        i = r.choice(paths)
        x, y, w, h = (r.randrange(0, 13) for _ in range(4))
        lines[i] = lines[i].replace('"/>', f'M{x} {y}h{w}v{h}h-{w if r.random() < .8 else w + 1}z"/>')
        return "\n".join(lines).encode()
    if k == 9:                                    # line ends
        return r.choice([text.replace("\n", "\r\n"), text.rstrip("\n"), text + "\n\n\n", "\ufeff" + text,
                         text.replace("\n", "\n ", 1)]).encode()
    if k == 10:                                   # title and desc
        tag = r.choice([2, 3])
        lines[tag] = lines[tag].replace(">", r.choice([">x<", "> <", ">&amp;lt;", ">\u2028", ">\t"]), 1)
        return "\n".join(lines).encode()
    if k == 11:                                   # the colour
        paths = [i for i in range(5, len(lines)) if lines[i].startswith("<path")]
        if not paths:
            return data
        i = r.choice(paths)
        lines[i] = lines[i].replace('fill="#', 'fill="#' + r.choice(["A", "g", "\u0663", "", "00"]), 1)[:len(lines[i]) + 2]
        return "\n".join(lines).encode()
    if k == 12:                                   # a foreign element
        lines.insert(r.randrange(5, len(lines)), r.choice(['<rect x="0" y="0" width="1" height="1"/>', "",
                                                            '<path fill="#000000" d=""/>', "<!-- -->"]))
        return "\n".join(lines).encode()
    big = r.choice([(9000, 9000, 9, 9), (8192, 8192, 8, 8), (8192, 8193, 8, 8), (0, 0, 4, 3), (0, 3, 4, 3),
                    (8, 6, 4, 3), (12, 6, 4, 3), (5, 3, 4, 3), (4, 3, 0, 3), (65536, 1024, 64, 1)])
    lines[1] = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{big[0]}" height="{big[1]}" viewBox="0 0 {big[2]} '
                f'{big[3]}" shape-rendering="crispEdges" role="img" aria-labelledby="t d">')
    return "\n".join(lines).encode()


def decode_lines():
    r = random.Random(20261218)
    cases = []
    for data in bases():
        cases.append(data)
        for _ in range(250):
            m = data
            for _ in range(1 + r.randrange(2)):
                try:
                    m = mutate(r, m)
                except (IndexError, ValueError):    # nothing left to alter that way, or no longer UTF-8
                    break
            cases.append(m)
    lines, seen = [], set()
    for data in cases:
        if data in seen:
            continue
        seen.add(data)
        lines.append(f"{data.hex()}\t{outcome(data)}")
    return lines


def main():
    os.chdir(ROOT)
    for path, lines in ((os.path.join(FIXTURES, "svg_render.txt"), render_lines()),
                        (os.path.join(FIXTURES, "svg_decode.txt"), decode_lines())):
        with open(path, "w", encoding="utf-8", newline="\n") as fh:
            fh.write("\n".join(lines) + "\n")
        ok = sum("\tok " in l for l in lines)
        print(f"{path}: {len(lines)} lines" + (f" ({ok} decoded)" if path.endswith("decode.txt") else ""))


if __name__ == "__main__":
    main()
