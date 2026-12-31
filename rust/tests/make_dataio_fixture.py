"""Write rust/tests/fixtures/dataio.txt: random data files for the grid and points readers (CSV, PGM, NPY, JSON) and what
exactfig.data.io.load (the Python oracle) gives for each: a hash of the values it read, or the message of the DataError
it raises. rust/tests/dataio_oracle.rs must give the same on every line.

Each line is  shape TAB format TAB file name TAB the file's bytes in hex TAB <ok:sha256 | err:message>.  An empty format
means "from the extension". The values are hashed as text: "grid W H" or "points N", then each double as the hex of its
eight big-endian bytes ("nan" for every NaN), joined by spaces; a grid row by row, points as all x, all y, all values.

The files come from a SplitMix stream, so the fixture is the same on every machine and every Python. About one in five
are mutated after they are written (a byte changed, inserted or deleted, the file cut short), so the readers' refusals
are compared as much as what they read. The oracle must raise nothing but DataError: anything else stops this script,
and is a bug in the reader.

Run from the repository root:  python rust/tests/make_dataio_fixture.py
"""
import hashlib
import json
import os
import struct
import zlib
import sys
import tempfile
from fractions import Fraction

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from exactfig.data import io  # noqa: E402
dataio = io
from splitmix import SplitMix  # noqa: E402

# tokens a number reader meets: what float() takes, what it takes only on some Pythons, and what it refuses
ODD_NUMS = ["0", "1", "-1", "2.5", "-0", "-0.0", "1e3", "1E-3", ".5", "5.", "+7", "1_000", "1__0", "_1", "1_", "0x10",
            "inf", "-Infinity", "infinity", "nan", "NaN", "+nan", "-nan", "NA", "na", "", "null", "None", "1e400",
            "-1e400", "1e-400", "4.9e-324", "2.5e-324", "1.7976931348623157e308", "1.7976931348623159e308",
            "١٢", "１", "1,5", "1;5", "abc", "  3  ", " 3", "3 ", "9" * 30, "0.1",
            "1.5e+300", "00012", "1.2.3", "e5", "1e", "-", "+", ".", "1 2", "0.30000000000000004", "1e-7", "½"]
LINE_ENDS = ["\n"] * 8 + ["\r\n", "\r\n", "\r", "\x0b", "\x0c", "\x1c", "\x1e", "\x85", " "]
COL_SEPS = [",", ",", ";", "\t", " ", ", ", " ; ", "  ", "\t\t", ", "]
EXT = {"csv": [".csv", ".csv", ".tsv", ".txt", ".CSV", ".Txt"], "pgm": [".pgm", ".pgm", ".PGM"], "npy": [".npy", ".NPY"],
       "json": [".json", ".json", ".JSON"]}
ODD_NAMES = ["data", "data.dat", ".csv", "..json", "a..csv", "a.b.npy", "tabla-ñ.csv", "x.json.bak", "x.", "dató.json"]
PER = {"grid-csv": 130, "points-csv": 110, "pgm": 110, "npy": 130, "grid-json": 100, "points-json": 100, "misc": 40,
       "frames-json": 90, "boards": 90, "boards3d": 90, "bfile": 90, "triangles": 90,
       "coloring": 90, "ecpoints": 90, "pratt": 90, "catalog": 90, "ppm": 110, "png": 90,
       "instances": 160, "circuit": 150, "lrat": 150, "bounds": 150, "enclosures": 150}
RATIONAL_ODD = ["--3", "-3/-4", "+3", "3/", "/3", "1_0", "3/4/5", "--", "1/0", "-0/0", "0/7", "-0", "1.5", "\u0663",
                "\uff15/2", "7" * 4001, "1/" + "3" * 3998, "6" * 4000, "3\u00b2", "\u22122"]
BFILE_ODD = ["--2", "+3", "1.0", "1e3", "0x5", "\u0663", "1_0", "-", "007", "-0", "9" * 19, "-" + "9" * 18, "9" * 4001,
             "-" + "9" * 4000, "\u22125", "\uff15", "2\u00b2"]
BOX_HEADS = ["3x3", "3x3x", "3X3X3", "2x2x2x2", "a", "", "0x1x1", "1x1x0", "65x1x1", "1x1x65", "002x1x1", "64x1x1",
             "0" * 4400 + "1x1x1", "1x1x" + "7" * 4400, "\u0663x1x1", "1 x1x1"]
# heads a `boards` line may start with: refused ones, and leading zeros or more than 4300 digits (int()'s own limit)
BOARD_HEADS = ["3x", "3X3", "x3", "3x3x3", "a", "", "0x3", "3x0", "257x1", "1x257", "0003x2", "9" * 30 + "x1",
               "0" * 4400 + "2x1", "1" * 4400 + "x1", "\u0663x1", "3 x1", "+3x1", "-3x1", "256x1"]

# heads a `catalog` line may start with: as for boards, and sides past MAX_PATTERN_SIDE written with leading zeros
CATALOG_HEADS = BOARD_HEADS + ["0" * 4400 + "257x1", "1x" + "0" * 30 + "300", "0x0", "00x01"]


def odd_rate(r):
    """How often a file's tokens are odd: never in most files, so that most are read; else one in 40 or one in 8."""
    return r.pick([0, 0, 0, 0, 40, 8])


def number(r, rate):
    """A number as a file would hold it: plain, or one of the odd tokens one time in `rate`."""
    if rate and r.below(rate) == 0:
        return r.pick(ODD_NUMS)
    k = r.below(10)
    if k < 2:
        return str(r.below(21) - 10)
    if k < 5:
        return f"{(r.unit() - 0.5) * 10 ** r.below(12):.{r.below(5) + 1}e}"
    return f"{(r.unit() - 0.5) * 200:.{r.below(7)}f}"


def encode(r, text):
    """The bytes of a text file, in the encodings people save them in, now and then the wrong one."""
    k = r.below(24)
    if k == 0:
        return b"\xef\xbb\xbf" + text.encode("utf-8")
    if k == 1:
        return b"\xff\xfe" + text.encode("utf-16-le", "surrogatepass")
    if k == 2:
        return b"\xfe\xff" + text.encode("utf-16-be", "surrogatepass")
    if k == 3:
        return text.encode("latin-1", "replace")
    if k == 4:
        return b"\xef\xbb\xbf\xef\xbb\xbf" + text.encode("utf-8")
    return text.encode("utf-8")


def mutate(r, raw):
    raw = bytearray(raw)
    for _ in range(1 + r.below(3)):
        k = r.below(5)
        at = r.below(len(raw) + 1)
        if k == 0 and raw:
            raw[min(at, len(raw) - 1)] = r.below(256)
        elif k == 1:
            raw[at:at] = bytes([r.pick([0, 9, 10, 13, 32, 35, 44, 45, 46, 48, 49, 59, 91, 93, 123, 125, 0x80, 0xC3,
                                        0xEF, 0xFF, r.below(256)])])
        elif k == 2 and raw:
            del raw[min(at, len(raw) - 1)]
        elif k == 3:
            del raw[at:]
        else:
            n = 1 + r.below(8)
            raw[at:at] = raw[at:at + n]
    return bytes(raw)


def lines(r, rows, sep_fn):
    end = r.pick(LINE_ENDS)
    out = []
    if r.below(6) == 0:
        out.append("# " + r.pick(["exported", "x,y,v", "ñandú", "1,2,3"]))
    for row in rows:
        ln = sep_fn().join(row)
        if r.below(12) == 0:
            ln += " # " + r.pick(["note", "1,2"])
        if r.below(10) == 0:
            ln = r.pick([" ", "\t", "　"]) + ln + r.pick(["", " ", "\x1f"])
        out.append(ln)
        if r.below(15) == 0:
            out.append(r.pick(["", "   ", "#"]))
    text = end.join(out)
    return text + (end if r.below(3) else "")


def grid_csv(r):
    h, w = 1 + r.below(6), 1 + r.below(6)
    rate = odd_rate(r)
    rows = [[number(r, rate) for _ in range(w)] for _ in range(h)]
    if r.below(8) == 0:
        rows[r.below(h)].append(number(r, rate))
    sep = r.pick(COL_SEPS)
    return encode(r, lines(r, rows, lambda: sep if r.below(20) else r.pick(COL_SEPS)))


def points_csv(r):
    n = 3 + r.below(10) if r.below(10) else r.below(3)
    span = r.pick([3, 10, 1000, 1000])
    rate = odd_rate(r)
    rows = [[str(r.below(span) - span // 2) if r.below(3) else number(r, rate) for _ in range(3)] for _ in range(n)]
    if rows and r.below(8) == 0:
        i = r.below(n)
        rows[i] = rows[i][:2] if r.below(2) else rows[i] + ["0"]
    if r.below(3) == 0:
        rows.insert(0, r.pick([["x", "y", "value"], ["lon", "lat", "t"], ["x", "y"], ["1x", "y", "v"]]))
    sep = r.pick(COL_SEPS)
    return encode(r, lines(r, rows, lambda: sep))


def pgm(r):
    w, h = 1 + r.below(5), 1 + r.below(5)
    maxval = r.pick([1, 7, 255, 255, 255, 256, 1000, 65535, 65535]) if r.below(8) else r.pick([0, 65536, 99999999999])
    binary = r.below(2) == 0
    ws = lambda: r.pick([" ", "\n", "\t", "  ", "\r\n", "\x0b", "\x0c", "\n# c\n", " #c\r"])  # noqa: E731
    dims = [str(w), str(h), str(maxval)]
    if r.below(12) == 0:
        dims[r.below(3)] = r.pick(["-3", "+3", "x", "3.0", "", "0"])
    head = (b"P5" if binary else b"P2") if r.below(20) else r.pick([b"P3", b"p5", b"P"])
    head += "".join(ws() + d for d in dims).encode()
    top = max(maxval, 1)
    vals = [r.below(top + 1) for _ in range(w * h)]
    if r.below(10) == 0:
        vals[r.below(w * h)] = top + 1
    if binary:
        head += r.pick([b"\n", b"\n", b" ", b"\r\n", b""])
        if top < 256:
            body = bytes(v & 0xFF for v in vals)
        else:
            body = b"".join(struct.pack(">H", v & 0xFFFF) for v in vals)
        if r.below(8) == 0:
            body = body[:r.below(len(body) + 1)] if r.below(2) else body + b"\x00"
    else:
        toks = [str(v) for v in vals]
        if r.below(8) == 0:
            toks[r.below(len(toks))] = r.pick(["-1", "+3", "1_0", "x", "٣", "3.0", "0x1", "07"])
        if r.below(10) == 0:
            toks = toks[:-1]
        body = ("".join(r.pick([" ", "\n", "\t", "  "]) + t for t in toks) + "\n").encode()
    return head + body


NPY_DESCRS = ["<f8", "<f8", "<f4", "<f2", ">f8", ">i2", "<i4", "|u1", "|i1", "<u2", ">u4", "|b1", "<i8", "<u8", "=f8",
              "<c16", "|O", "<f3", "<f²", "<f08", "f8", "<V8", "", "<f8 ", "<f+8"]


def npy(r):
    major = r.pick([1] * 8 + [2, 2, 3, 3, 0, 4])
    descr = r.pick(NPY_DESCRS) if r.below(3) == 0 else r.pick(NPY_DESCRS[:15])
    h, w = 1 + r.below(4), 1 + r.below(4)
    shape = r.pick([f"({h}, {w})"] * 30 + [f"({h * w},)", f"({h}, {w}, 1)", f"(0, {w})", f"(True, {w})", "()",
                                           f"({h},{w},)", f"[{h}, {w}]", f"({h}, -{w})", f"(0{h}, {w})",
                                           f"(({h}), {w})", "(" * 12 + "1" + ")" * 12, f"({h} {w})"])
    fortran = r.pick(["False"] * 5 + ["True"] * 3 + ["'no'", "1"])
    q = r.pick(["'", "'", '"'])
    items = [f"{q}descr{q}: {q}{descr}{q}", f"{q}fortran_order{q}: {fortran}", f"{q}shape{q}: {shape}"]
    if r.below(3):
        items = [items[i] for i in sorted(range(3), key=lambda _: r.below(100))]
    if r.below(12) == 0:
        items.append(r.pick(["'extra': 1", "'descr': '<f4'", "'ñ': True", "'shape': [1, 1]", "5: 1", "[]: 1"]))
    if r.below(12) == 0:
        del items[r.below(len(items))]
    header = "{" + ", ".join(items) + r.pick([", }", "}", ",}", " }"])
    if r.below(15) == 0:
        header = r.pick(["", "{", "{}", "[1]", header + " x", header.replace(":", "=", 1), "{'a': 1e3}"])
    pad = (64 - (len(header.encode("utf-8")) + 11 + (2 if major in (2, 3) else 0)) % 64) % 64
    header = header + " " * pad + "\n"
    hb = header.encode("utf-8" if major == 3 else "latin-1", "replace")
    hlen = len(hb) if r.below(15) else len(hb) + r.pick([1, -1, 1000])
    hlen = max(hlen, 0)
    prefix = b"\x93NUMPY" + bytes([major, 0])
    prefix += struct.pack("<H", hlen) if major == 1 else struct.pack("<I", hlen)
    code = io._NPY_KINDS.get(descr[1:2], {}).get(int(descr[2:]) if descr[2:].isascii() and descr[2:].isdigit() else -1)
    size = int(descr[2:]) if descr[2:].isascii() and descr[2:].isdigit() else 8
    n = h * w
    if code is not None and r.below(4):
        order = ">" if descr[0] == ">" else "<"
        if code in "efd":
            pool = [0.0, -0.0, 1.5, -2.25, 1e-310 if code == "d" else 1e-40 if code == "f" else 6e-8, float("nan")]
            vals = [r.pick(pool) if r.below(3) == 0 else round((r.unit() - 0.5) * 1000, 3) for _ in range(n)]
        elif code == "?":
            vals = [r.below(2) == 1 for _ in range(n)]
        else:
            lo, hi = (0, 2 ** (8 * size) - 1) if code.isupper() else (-2 ** (8 * size - 1), 2 ** (8 * size - 1) - 1)
            vals = [r.pick([lo, hi, 0, 1]) if r.below(3) == 0 else lo + r.below(hi - lo + 1) for _ in range(n)]
        body = struct.pack(f"{order}{n}{code}", *vals)
    else:
        body = bytes(r.below(256) for _ in range(n * size))   # random bits: NaNs, infinities, bools of 2…
    if r.below(10) == 0:
        body = body[:-1] if r.below(2) and body else body + b"\x00"
    return prefix + hb + body


def json_number(r, rate):
    k = r.below(12)
    if rate and r.below(rate) == 0:
        return r.pick(["NaN", "Infinity", "-Infinity", "null", "true", "\"3\"", "[1]", "{}", "1e400", "-0", "1.0E+2",
                       "01", "1.", ".5", "+1", "-", "1" * 320, "1" * 4001, "-" + "2" * 4000, "1" * 4000, "nan",
                       "4.9e-324", "1E-400", "0.5e", "\"ñ\"", "[]", "1_0"])
    if k < 4:
        return str(r.below(41) - 20)
    if k < 5:
        return repr((r.unit() - 0.5) * 10.0 ** (r.below(40) - 20))
    return f"{(r.unit() - 0.5) * 200:.{r.below(5)}f}"


def ws(r):
    return r.pick(["", "", " ", "\n", "\r\n  ", "\t"])


def json_list(r, items):
    return "[" + ws(r) + ("," + ws(r)).join(items) + ws(r) + "]"


def grid_json(r):
    h, w = 1 + r.below(5), 1 + r.below(5)
    rate = odd_rate(r)
    rows = [json_list(r, [json_number(r, rate) for _ in range(w)]) for _ in range(h)]
    if r.below(10) == 0:
        rows[r.below(h)] = json_list(r, [json_number(r, rate) for _ in range(w + 1)])
    body = json_list(r, rows)
    k = r.below(10)
    if k < 4:
        body = '{"values": ' + body + r.pick(["}", ', "name": "z"}', ', "values": [[1]]}', "}"])
    elif k == 4:
        body = r.pick(['{"rows": ' + body + "}", "3", '"x"', "[]", "[[]]", "[1, 2]", "{}", "[" * 70 + "]" * 70,
                       "[" * 40 + "1" + "]" * 40, body + ",", body[:-1], "// c\n" + body, body + " x",
                       '{"values": null}', "[[1], null]"])
    return encode(r, ws(r) + body + ws(r))


def points_json(r):
    n = 3 + r.below(8) if r.below(10) else r.below(3)
    span = r.pick([3, 10, 1000, 1000])
    rate = odd_rate(r)
    num = lambda: str(r.below(span) - span // 2) if r.below(4) else json_number(r, rate)  # noqa: E731
    k = r.below(10)
    if k < 5:
        pts = [json_list(r, [num() for _ in range(3)]) for _ in range(n)]
        if pts and r.below(10) == 0:
            pts[r.below(n)] = json_list(r, [num() for _ in range(r.pick([2, 4]))])
        if r.below(15) == 0:
            pts.append(r.pick(["3", "null", '"p"', "{}"]))
        body = '{"points": ' + json_list(r, pts) + r.pick(["}", ', "units": "m"}'])
    elif k < 9:
        cols = [json_list(r, [num() for _ in range(n + (r.below(12) == 0 and i == 2))]) for i in range(3)]
        if r.below(12) == 0:
            cols[r.below(3)] = r.pick(["3", "null", '"x"', "{}"])
        keys = ["x", "y", "value"] if r.below(12) else ["x", "y", "v"]
        body = "{" + ", ".join(f'"{key}": {c}' for key, c in zip(keys, cols)) + "}"
    else:
        body = r.pick(["[]", "{}", '{"points": 3}', '{"points": []}', '{"x": [], "y": [], "value": []}', "null",
                       '{"points": [[1, 2, 3], [1, 2, 3], [4, 5, 6]]}', '{"points": [[0, 0, 1], [-0.0, 0, 2], [1, 1, 3]]}',
                       '{"points": [[0, 0, 1], [1, 0, 2], [0, 1, null]]}'])
    return encode(r, ws(r) + body + ws(r))


def frames_json(r):
    n = 1 + r.below(4)
    h, w = 1 + r.below(4), 1 + r.below(4)
    rate = odd_rate(r)
    frames = []
    for _ in range(n):
        fh, fw = (h, w) if r.below(8) else (1 + r.below(4), 1 + r.below(4))
        rows = [json_list(r, [json_number(r, rate) for _ in range(fw)]) for _ in range(fh)]
        if r.below(15) == 0:
            rows[r.below(fh)] = json_list(r, [json_number(r, rate) for _ in range(fw + 1)])
        frames.append(json_list(r, rows))
    if r.below(15) == 0:
        frames[r.below(n)] = r.pick(["3", "null", "[1, 2]", "[]", "[[]]", "{}", "[[null]]"])
    body = '{"frames": ' + json_list(r, frames) + r.pick(["}", ', "source": "lean", "n": 3}', ', "frames": [[[1]]]}'])
    if r.below(12) == 0:
        body = r.pick(['{"frames": []}', '{"frames": 3}', "[]", '{"grids": [[[1]]]}', "null", "[[[1]]]",
                       '{"frames": [' + ",".join(["[[1]]"] * 1001) + "]}"])
    return encode(r, ws(r) + body + ws(r))


def boards_file(r):
    """A `boards` file: boards of random sizes and densities, comments and blank lines, now and then a broken line."""
    end = r.pick(LINE_ENDS)
    out = []
    if r.below(5) == 0:
        out.append(r.pick(["# found by search", "! kings", "#", "!x:3"]))
    for _ in range(1 + r.below(5) if r.below(12) else 0):
        w, h = 1 + r.below(7), 1 + r.below(5)
        dens = r.pick([0.0, 0.2, 0.5, 0.9])
        rows = ["".join(r.pick("OO*") if r.unit() < dens else "." for _ in range(w)) for _ in range(h)]
        head = f"{w}x{h}"
        k = r.below(14)
        if k == 0:
            head = r.pick(BOARD_HEADS)
        elif k == 1:
            rows = rows[:-1] if h > 1 else rows + ["." * w]
        elif k == 2:
            rows[r.below(h)] += r.pick([".", "O"])
        elif k == 3:
            y = r.below(h)
            rows[y] = r.pick(["o", "x", "#", "\u00e9", "0", ":"]) + rows[y][1:]
        line = head + r.pick([": ", ":", " : ", ":  "]) + r.pick([" ", " ", "  ", "\t", "\u3000", " \x1f "]).join(rows)
        if k == 4:
            line = " ".join(rows)
        if r.below(10) == 0:
            line = r.pick([" ", "\t", "\u3000"]) + line + r.pick(["", " ", "\x1f"])
        out.append(line)
        if r.below(8) == 0:
            out.append(r.pick(["", "   ", "# note", "!"]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


def boxes_file(r):
    """A `boards3d` file: boxes of random sides and densities, layers split by '|', now and then a broken line."""
    end = r.pick(LINE_ENDS)
    out = []
    if r.below(5) == 0:
        out.append(r.pick(["# found by search", "! cubes", "#"]))
    for _ in range(1 + r.below(4) if r.below(12) else 0):
        w, h, d = 1 + r.below(4), 1 + r.below(4), 1 + r.below(4)
        dens = r.pick([0.0, 0.2, 0.5, 0.9])
        layers = [["".join(r.pick("OO*") if r.unit() < dens else "." for _ in range(w)) for _ in range(h)]
                  for _ in range(d)]
        head = f"{w}x{h}x{d}"
        k = r.below(16)
        if k == 0:
            head = r.pick(BOX_HEADS)
        elif k == 1:
            layers = layers[:-1] if d > 1 else layers + [["." * w] * h]
        elif k == 2:
            layers[r.below(d)] = layers[r.below(d)][:-1] if h > 1 else [layers[0][0] + "."]
        elif k == 3:
            z, y = r.below(d), r.below(h)
            layers[z][y] = r.pick(["o", "x", "#", "|", "\u00e9"]) + layers[z][y][1:]
        sep = r.pick([" ", " ", "\t", "\u3000"])
        body = r.pick([" | ", "|", " |  ", "\t|\t"]).join(sep.join(rows) for rows in layers)
        line = head + r.pick([": ", ":", " : "]) + body
        if k == 4:
            line = body
        if r.below(10) == 0:
            line = r.pick([" ", "\u3000"]) + line + r.pick(["", "\x1f"])
        out.append(line)
        if r.below(8) == 0:
            out.append(r.pick(["", "  ", "# note"]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


def bfile_file(r):
    """An OEIS b-file: `n a(n)` lines, now and then a damaged token, a gap or repeat, a third token or a lone one."""
    end = r.pick(LINE_ENDS)
    out = []
    if r.below(3):
        out.append(r.pick(["# A000045", "#", "# b-file for A175001"]))
    n = r.pick([0, 1, -3, 10 ** 17, 5])
    for _ in range(1 + r.below(12) if r.below(12) else 0):
        v = r.pick([0, 1, 2, -1, 7, 10 ** 30, 2 ** 64 - 1, int("9" * r.below(60) or "0"), -(10 ** 20)])
        k = r.below(14)
        if k == 2:
            n += r.pick([1, 2, -1, -2])                   # a gap or a repeat
        a, b = str(n), str(v)
        if k == 0:
            a = r.pick(BFILE_ODD)
        elif k == 1:
            b = r.pick(BFILE_ODD)
        line = a + r.pick([" ", "\t", "  ", "\u3000"]) + b
        if k == 3:
            line += " 5"
        elif k == 4:
            line = a
        if r.below(10) == 0:
            line = r.pick([" ", "\u3000"]) + line + r.pick(["", "\x1f"])
        out.append(line)
        if r.below(8) == 0:
            out.append(r.pick(["", "  ", "# note"]))
        n += 1
    return encode(r, end.join(out) + (end if r.below(3) else ""))


def triangles_file(r):
    """`n a b c` lines: congruent triangles (scaled Pythagorean triples), now and then a damaged token, a wrong count."""
    end = r.pick(LINE_ENDS)
    out = []
    if r.below(3):
        out.append(r.pick(["# n a b c", "#", "! comment"]))
    for _ in range(1 + r.below(8) if r.below(12) else 0):
        p, q, s = 2 + r.below(40), 1 + r.below(20), 1 + r.below(30)
        t = [str(Fraction(v, s)) for v in (p * q * (p * p - q * q), p * p - q * q, 2 * p * q, p * p + q * q)]
        t[0] = str(Fraction(p * q * (p * p - q * q), s * s))
        if r.below(10) == 0:
            t[r.below(4)] = r.pick(RATIONAL_ODD)
        if r.below(12) == 0:
            t = t[:r.below(4)] if r.below(2) else t + ["5"]
        out.append(r.pick([" ", "\t", "  ", "\u3000"]).join(t))
        if r.below(8) == 0:
            out.append(r.pick(["", "  ", "# note"]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


def ecpoints_file(r):
    """`n x1 y1 x2 y2 …` lines: points of y² = x³ − n²x (n = 6, 5, 7), now and then a damaged token, an odd count, more
    than 8 points, or more than 64 curves."""
    end = r.pick(LINE_ENDS)
    pts = {6: ["-3 9", "-2 8", "12 36", "18 72", "25/4 35/8"], 5: ["-4 6", "45 300", "-5/4 75/8"],
           7: ["-63/16 735/64", "25 120", "-7/4 63/8"]}
    out = []
    if r.below(3):
        out.append(r.pick(["# n x1 y1 x2 y2", "#", "! curves"]))
    lines = 1 + r.below(5) if r.below(12) else r.pick([0, 65])
    for _ in range(lines):
        n = r.pick([6, 5, 7])
        k = r.pick([1, 1, 2, 3, 9]) if r.below(10) else 0
        t = [str(n)] + " ".join(r.pick(pts[n]) for _ in range(k)).split()
        if r.below(8) == 0:
            t[r.below(len(t))] = r.pick(RATIONAL_ODD)
        if r.below(12) == 0:
            t.append("5")
        out.append(r.pick([" ", "\t", "  ", "\u3000"]).join(t))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


PRATT_ODD = ["-3", "+3", "3.0", "٣", "５", "1_0", "3^", "^2", "3^^2", "3^2^1", "3^-1", "7" * 4001, "2²",
             "0", "0^1", "007", "3^0", "1" + "0" * 3999, "x", "^", "3^" + "9" * 4001]


def pratt_file(r):
    """Pratt certificates (of 7, 23, 127 and 1013): `p g q1^e1 …` lines and `2` alone; now and then a damaged token, a
    second line for a prime, a witness on the line of 2, a line without factors, or 4096 and 4097 factors."""
    end = r.pick(LINE_ENDS)
    certs = [["7 3 2 3", "3 2 2", "2"], ["23 5 2 11", "11 2 2 5", "5 2 2^2", "2"],
             ["1013 3 2^2 11 23", "23 5 2 11", "11 2 2 5", "5 2 2^2", "2"], ["127 3 2 3^2 7", "7 3 2 3", "3 2 2", "2"]]
    out = []
    if r.below(3):
        out.append(r.pick(["# p g q1^e1 ...", "#", "! pratt"]))
    lines = list(r.pick(certs)) if r.below(12) else []
    k = r.below(10)
    if k == 0 and lines:
        lines.append(r.pick(lines))
    elif k == 1:
        lines.append(r.pick(["2 1", "7", "7 3", "2 0 2", "0002"]))
    elif k == 2:
        lines.append("8193 5 " + " ".join(["2"] * r.pick([4096, 4097])))
    for line in lines:
        t = line.split()
        if r.below(8) == 0:
            t[r.below(len(t))] = r.pick(PRATT_ODD)
        out.append(r.pick([" ", "	", "  ", "　"]).join(t))
        if r.below(8) == 0:
            out.append(r.pick(["", "  ", "# note"]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


def catalog_file(r):
    """A `catalog` file: patterns with or without their WxH, comments and blank lines, now and then a broken line (an
    odd or wrong size, a short or long row, a bad mark, no live cell, a side past 256, a second colon)."""
    end = r.pick(LINE_ENDS)
    out = []
    if r.below(5) == 0:
        out.append(r.pick(["# still lifes", "! B3/S23", "#", "!x:3"]))
    for _ in range(1 + r.below(5) if r.below(12) else 0):
        w, h = 1 + r.below(7), 1 + r.below(5)
        dens = r.pick([0.5, 0.7, 0.9, 0.0 if r.below(4) == 0 else 0.5])
        rows = ["".join(r.pick("OO*") if r.unit() < dens else "." for _ in range(w)) for _ in range(h)]
        head = f"{w}x{h}" if r.below(3) else None
        k = r.below(16)
        if k == 0:
            head = r.pick(CATALOG_HEADS)
        elif k == 1:
            rows = rows[:-1] if h > 1 else rows + ["." * w]
        elif k == 2:
            rows[r.below(h)] += r.pick([".", "O"])
        elif k == 3:
            y = r.below(h)
            rows[y] = r.pick(["o", "x", "#", "\u00e9", "0", ":"]) + rows[y][1:]
        elif k == 4:
            rows = r.pick([["O" * 257], ["O"] * 257, ["." * 256 + "O"], ["O"] * 256])
            head = None if r.below(2) else head
        elif k == 5:
            rows = ["." * w] * h
        body = r.pick([" ", " ", "  ", "\t", "\u3000", " \x1f "]).join(rows)
        line = body if head is None else head + r.pick([": ", ":", " : ", ":  "]) + body
        if k == 6:
            line = r.pick(["3x1: OOO: O", "OOO:", ":OOO", "3x1:: OOO"])
        if r.below(10) == 0:
            line = r.pick([" ", "\t", "\u3000"]) + line + r.pick(["", " ", "\x1f"])
        out.append(line)
        if r.below(8) == 0:
            out.append(r.pick(["", "   ", "# note", "!"]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


def coloring_file(r):
    """Colourings: digits, or numbers separated by spaces or commas; now and then a bad token, a large colour, a line of
    commas, a long line or a long number."""
    end = r.pick(LINE_ENDS)
    out = []
    if r.below(3):
        out.append(r.pick(["# vdW(2;3,3,3)", "#", "! c"]))
    for _ in range(1 + r.below(6) if r.below(12) else 0):
        n, top = 1 + r.below(40), r.pick([2, 3, 4, 10, 64])
        cols = [r.below(top) for _ in range(n)]
        k = r.below(16)
        if k == 0:
            line = r.pick([",", ", ,", "0,1,x", "0 1 \u0663", "01\u0661", "0 -1", "0 1.0", "0;1"])
        elif k == 1:
            line = r.pick(["0 64", "0 " + "0" * 4001, "0 " + "0" * 3999 + "7", "1" * 5001, " ".join(["1"] * 5001),
                           "63", "0" * 5000, "0 000063", "0 100"])
        elif max(cols) < 10 and r.below(2):
            line = "".join(map(str, cols))
        else:
            line = r.pick([" ", ",", ", ", "\t", " , "]).join(map(str, cols))
        out.append(line)
        if r.below(8) == 0:
            out.append(r.pick(["", "  ", "# note"]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


PPM_ODD = ["-1", "+3", "1_0", "x", chr(0x663), "3.0", "0x1", "07", "9" * 5000, "0" * 30 + "5", "256"]


def ppm_file(r):
    """A Netpbm pixmap, ASCII (P3) or binary (P6), sometimes with a bad magic, header, sample or raster."""
    w, h = 1 + r.below(4), 1 + r.below(4)
    maxval = r.pick([1, 7, 255, 255, 255, 100]) if r.below(8) else r.pick([0, 256, 65535, 99999999999, int("9" * 50)])
    binary = r.below(2) == 0
    ws = lambda: r.pick([" ", "\n", "\t", "  ", "\r\n", "\x0b", "\x0c", "\n# c\n", " #c\r"])  # noqa: E731
    dims = [str(w), str(h), str(maxval)]
    if r.below(10) == 0:
        dims[r.below(3)] = r.pick(["-3", "+3", "x", "3.0", "", "0", "9" * 5000, "0" * 40 + "2", "4097"])
    if r.below(25) == 0:
        dims[0], dims[1] = "5000", "5000"
    head = (b"P6" if binary else b"P3") if r.below(20) else r.pick([b"P2", b"p6", b"P", b""])
    head += "".join(ws() + d for d in dims).encode()
    top = min(max(maxval, 1), 255)
    vals = [r.below(top + 1) for _ in range(3 * w * h)]
    if r.below(10) == 0:
        vals[r.below(len(vals))] = top + 1
    if binary:
        head += r.pick([b"\n", b"\n", b" ", b"\r\n", b""])
        body = bytes(v & 0xFF for v in vals)
        if r.below(8) == 0:
            body = body[:r.below(len(body) + 1)] if r.below(2) else body + b"\x00"
    else:
        toks = [str(v) for v in vals]
        if r.below(6) == 0:
            toks[r.below(len(toks))] = r.pick(PPM_ODD)
        if r.below(10) == 0:
            toks = toks[:-1]
        body = ("".join(r.pick([" ", "\n", "\t", "  "]) + t for t in toks) + "\n").encode()
    return head + body


def png_chunk(kind, body):
    return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)


def png_file(r):
    """A small PNG of every colour type, filtered rows, PLTE and tRNS, split IDAT; sometimes of a depth, type or
    interlace exactfig does not read, too large, damaged or cut off."""
    w, h = 1 + r.below(5), 1 + r.below(5)
    if r.below(15) == 0:
        w, h = r.pick([(0, 3), (3, 0), (5000, 5000), (4096, 4097)])
    ctype = r.pick([0, 2, 3, 4, 6, 6, 2]) if r.below(12) else r.pick([1, 5, 7])
    depth = 8 if r.below(12) else r.pick([1, 4, 16])
    interlace = 0 if r.below(15) else 1
    bpp = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}.get(ctype, 1)
    npal = 1 + r.below(6)
    rows = b""
    for _ in range(min(h, 6)):
        filt = 0 if r.below(3) else r.pick([1, 2, 3, 4, 5])
        n = min(w, 6) * bpp
        rows += bytes([filt]) + bytes((r.below(npal + 1) if ctype == 3 and filt == 0 else r.below(256)) for _ in range(n))
    if r.below(10) == 0:
        rows = rows[:r.below(len(rows) + 1)]
    idat = zlib.compress(rows, r.pick([0, 6, 9]))
    if r.below(15) == 0:
        idat = idat[:r.below(len(idat))]
    chunks = [(b"IHDR", struct.pack(">IIBBBBB", w, h, depth, ctype, 0, 0, interlace))]
    if r.below(10) == 0:
        chunks.append((b"tEXt", b"Comment\x00exactfig"))
    if ctype == 3 or r.below(6) == 0:
        chunks.append((b"PLTE", bytes(r.below(256) for _ in range(3 * npal - (1 if r.below(12) == 0 else 0)))))
    if r.below(4) == 0:
        chunks.append((b"tRNS", bytes(r.below(256) for _ in range(r.below(npal + 3)))))
    cut = sorted({0, len(idat)} | {r.below(len(idat) + 1) for _ in range(r.below(3))})
    chunks += [(b"IDAT", idat[a:b]) for a, b in zip(cut, cut[1:])] or [(b"IDAT", b"")]
    if r.below(8):
        chunks.append((b"IEND", b""))
    raw = b"\x89PNG\r\n\x1a\n" + b"".join(png_chunk(k, b) for k, b in chunks)
    if r.below(10) == 0:
        raw = raw[:r.below(len(raw) + 1)]
    return raw


class Raw(str):
    """A JSON token written as it is (a huge or odd number json.dumps would not write)."""


def dump(r, v):
    """JSON text of v, with Raw tokens kept and, now and then, non-ASCII written as it is."""
    if isinstance(v, Raw):
        return str(v)
    if isinstance(v, dict):
        return "{" + ", ".join(f"{json.dumps(k)}: {dump(r, x)}" for k, x in v.items()) + "}"
    if isinstance(v, list):
        return "[" + r.pick([",", ", "]).join(dump(r, x) for x in v) + "]"
    return json.dumps(v, ensure_ascii=bool(r.below(2)))


def rle_counts(cells, w, h):
    """Uncompressed COCO RLE counts of a set of (x, y): down the columns, starting with background."""
    counts, run, cur = [], 0, 0
    for x in range(w):
        for y in range(h):
            v = int((x, y) in cells)
            if v != cur:
                counts.append(run)
                run, cur = 0, v
            run += 1
    counts.append(run)
    return counts


def inst_mask(r, w, h):
    """One mask of a w×h image: cells, RLE counts or a compressed RLE string, now and then damaged."""
    cells = {(r.below(w), r.below(h)) for _ in range(r.below(6))}
    k = r.below(10)
    if k < 3:
        lst = [[x, y] for x, y in cells]
        if r.below(4) == 0 and lst:
            lst.append(list(lst[0]))                          # a repeated cell
        if r.below(7) == 0:
            lst.append(r.pick([[w, 0], [0, h], [-1, 0], [True, 0], [0.0, 1], [1], [1, 2, 3], "ab", None,
                               [Raw("9" * 40), 0], [0, Raw("-" + "9" * 30)], [Raw("-0"), 0], [Raw("1e0"), 0]]))
        m = {"cells": lst if r.below(30) else r.pick(["x", None, {}, 3])}
        if r.below(8) == 0:
            m["size"] = "junk"                                # cells win over size and counts
        return m
    counts = rle_counts(cells, w, h)
    size = [h, w]
    j = r.below(14)
    if j == 0:
        size = r.pick([[w, h], [h + 1, w], [True, w], [float(h), w], [h], [h, w, 1], "x", None,
                       [Raw("9" * 50), w], [Raw("-0"), w], [h, Raw(str(w) + ".0")]])
    elif j == 1:
        counts = counts + [r.below(3)]
    elif j == 2:
        counts[r.below(len(counts))] += r.pick([1, -1])
    if k < 7:
        m = {"size": size, "counts": counts}
        if j == 3:
            m["counts"][r.below(len(counts))] = r.pick([True, 1.0, -1, "3", None, Raw("9" * 45), Raw("-0"),
                                                        Raw(str(10 ** 31))])
        elif j == 4:
            m["counts"] = r.pick([None, "", {}, 5, []])
        elif j == 5:
            del m["size"]
        return m
    s = dataio.rle_string_from_counts(counts)
    if j == 3:
        at = r.below(len(s) + 1)
        s = s[:at] + r.pick(["/", "p", "\x7f", "é", "\U00010d41", " ", "‮"]) + s[at:]
    elif j == 4:
        s = s + r.pick(["P", "PP", "o"])                      # ends inside a number
    elif j == 5:
        s = "P" * r.pick([12, 13, 14, 40]) + "0" + s
    elif j == 6:
        s = dataio.rle_string_from_counts([1, -2, w * h + 1] if r.below(2) else [w * h, 0, 0, 5, -5])
    elif j == 7:
        s = dataio.rle_string_from_counts([0, 2 ** 64, 2 ** 64, 7])
    return {"size": size, "counts": s}


B = chr(92)
ESCAPES = [B + "x", B + "u12", B + "u0e9", B + "u00e9", B + "ud83d" + B + "ude00", B + "ud83d" + B + "u12",
           B + "u0041", B, B + "u", B + "uZZZZ", B + '"' + B + "u00e9", B + "u00" + chr(0xe9) + "1",
           B + "ud83d", B + "udc00x", B + "ud83d" + B + "u0041", B + "ud83d" + B + "u12ce"]


def instances_file(r):
    """An instances file: width, height, truth, maybe a prediction and meta, now and then a broken part."""
    w, h = 1 + r.below(7), 1 + r.below(6)
    obj = {"width": w, "height": h}
    k = r.below(16)
    if k == 0:
        obj[r.pick(["width", "height"])] = r.pick([0, -2, True, 2.0, "3", None, Raw("9" * 50), Raw("-0"),
                                                    Raw("1e1")])
    elif k == 1:
        obj["width"], obj["height"] = r.pick([(2049, 2048), (2048, 2048), (4194305, 1), (1, 4194304)])
        w, h = obj["width"], obj["height"]
    obj["truth"] = [inst_mask(r, w, h) for _ in range(r.below(4))] if w * h < 1000 else []
    if r.below(3):
        obj["prediction"] = [inst_mask(r, w, h) for _ in range(r.below(4))] if w * h < 1000 else []
    if r.below(3):
        meta = {}
        for _ in range(r.below(4)):
            key = r.pick(["date", "panel", "n", "x", "café", "", "a=b"])
            meta[key] = r.pick(["2019-05-03", "left", "", "‮abc", 7, -3, 0.1, 1e300, -0.0, 2.5e-7,
                                Raw("1e400"), Raw("NaN"), Raw("-Infinity"), Raw("9" * 60), Raw("1E5"),
                                Raw("1059438285926254.25")])
        if r.below(8) == 0:
            meta["bad"] = r.pick([True, None, [1], {"a": 1}])
        obj["meta"] = meta if r.below(15) else r.pick([None, [], "x"])
    if k == 2:
        obj["extra"] = 1
    elif k == 3:
        del obj["truth"]
    elif k == 4:
        obj[r.pick(["truth", "prediction"])] = r.pick([None, {}, "x", 3])
    elif k == 5 and r.below(3) == 0:
        obj["truth"] = [0] * r.pick([10000, 10001])           # the length is checked before the masks
    elif k == 6:
        obj["truth"] = obj.get("truth", []) + [r.pick([3, "x", None, [], [[0, 0]], True])]
    if k == 7:
        text = r.pick(["[]", "3", "null", '"x"', "{}", '{"truth": []}'])
    else:
        text = dump(r, obj)
    if k in (8, 9):
        # a broken escape inside a string, or one that ends the text (Python 3.12 and 3.14 differ there)
        esc = r.pick(ESCAPES)
        if k == 8:
            quotes = [i for i, c in enumerate(text) if c == '"']
            at = r.pick(quotes) + 1
            text = text[:at] + esc + text[at:]
        else:
            text = text[:r.below(len(text))] + r.pick(['"', '["', '{"a": 1, "']) + esc
    return text.encode()


CIRCUIT_ODD = {
    "name": ["9g", "g\u00e9", "\u00e9", "_", "_9", "a" * 64, "a" * 65, "x1", "x0", "x21", "g-1", "\u0661", "G", "output",
             "inputs", "\uff47"],
    "op": ["maj", "AND", "t0110", "t01100", "t011", "t0120", "T0110", "t01\u0661\u0660", "\uff54" + "0110", "xor\u200b",
           "t\u00e90110"[:5], "and"],
    "arg": ["x0", "x99", "h", "g\u00e9", "\u00e9", "x1", "X1", "x\u0661"],
    "head": ["inputs 0", "inputs 21", "inputs 20", "inputs 00003", "inputs " + "0" * 4400 + "3", "inputs 1" + "0" * 4400,
             "inputs \uff13", "inputs \u0663", "inputs -3", "inputs +3", "inputs 3 4", "Inputs 3", "inputs", "inputs 3.0",
             "inputs 1" + "0" * 6, "inputs 0000020", "output x1"],
}


def circuit_file(r):
    """A `circuit` file: `inputs n`, gates, `output`; comments and blank lines, separators of every kind, now and then a
    damaged head, name, operation or argument, a repeated name, a missing or doubled `output`, or text after it."""
    end = r.pick(LINE_ENDS)
    n = 1 + r.below(8)
    names = [f"x{i}" for i in range(1, n + 1)]
    out = []
    if r.below(3) == 0:
        out.append(r.pick(["# a circuit", "#", "! circuit", "  # indented"]))
    out.append(f"inputs {n}" if r.below(10) else r.pick(CIRCUIT_ODD["head"]))
    ops = ["and", "or", "xor", "nand", "nor", "xnor", "andnot", "notand", "ornot", "notor", "t0110", "t1000", "t0000",
           "t1111"]
    for g in range(r.below(14)):
        name = f"g{g}" if r.below(3) else r.pick(["a", "b_", "_c", "Z9", "gate_" + str(g), "g" + str(g) + "_x"])
        op, a, b = r.pick(ops), r.pick(names), r.pick(names)
        k = r.below(30)
        if k == 0:
            name = r.pick(CIRCUIT_ODD["name"])
        elif k == 1:
            op = r.pick(CIRCUIT_ODD["op"])
        elif k == 2:
            a = r.pick(CIRCUIT_ODD["arg"])
        elif k == 3:
            name = r.pick(names)
        sep = r.pick([" ", " ", "  ", "\t", "\u3000", "\u00a0", " \u2003"])
        toks = [name, "=", op, a, b]
        j = r.below(40)
        if j == 0:
            toks = toks[:-1]
        elif j == 1:
            toks = toks + ["x1"]
        elif j == 2:
            toks[1] = r.pick(["==", ":=", "-"])
        out.append(sep.join(toks))
        if name not in names:
            names.append(name)
        if r.below(10) == 0:
            out.append(r.pick(["", "   ", "# note", "!"]))
    k = r.below(16)
    if k == 0:
        pass
    elif k == 1:
        out.append(f"output {r.pick(['h', 'x0', 'g' + chr(0xE9), 'x1 x2'])}")
    else:
        out.append(f"output {names[-1]}")
        if k == 2:
            out.append(r.pick([f"output {names[0]}", "g99 = and x1 x1", "# fine", ""]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


LRAT_ODD = ["\u0663", "+5", "1_0", "-", "--3", "1.0", "0x5", "007", "-0", "9" * 18, "9" * 19, "0" * 30 + "7",
            "7" * 4400, "\uff15", "3\u00b2", "\u22123", "d", "c", "a", "-" + "1" * 19, "-0000000000000000000000012"]


def lrat_file(r):
    """Textual LRAT: added clauses `id lit … 0 hint … 0`, deletions `id d id … 0` and comments; now and then a damaged
    number, a token too many or too few, an extra zero, or the head of a binary proof."""
    end = r.pick(LINE_ENDS)
    out = []
    if r.below(3) == 0:
        out.append(r.pick(["c LRAT", "c", "c from a solver", "  c indented"]))
    cid = 20 + r.below(30)
    for _ in range(r.below(12)):
        cid += 1
        if r.below(5) == 0:
            toks = [str(cid), "d"] + [str(1 + r.below(cid)) for _ in range(r.below(4))] + ["0"]
        else:
            lits = [str(r.pick([-1, 1]) * (1 + r.below(40))) for _ in range(r.below(5))]
            hints = [str(r.pick([1, 1, 1, -1]) * (1 + r.below(cid - 1))) for _ in range(r.below(6))]
            toks = [str(cid)] + lits + ["0"] + hints + ["0"]
        k = r.below(12)
        if k == 0:
            toks[r.below(len(toks))] = r.pick(LRAT_ODD)
        elif k == 1:
            del toks[r.below(len(toks))]
        elif k == 2:
            toks.insert(r.below(len(toks) + 1), "0")
        elif k == 3:
            toks[0] = r.pick(["0", "-5", "x", "00", str(cid)])
        out.append(r.pick([" ", " ", "  ", "\t", "\u3000", "\u00a0"]).join(toks))
        if r.below(10) == 0:
            out.append(r.pick(["", "  ", "c note", "c"]))
    raw = encode(r, end.join(out) + (end if r.below(3) else ""))
    if r.below(25) == 0:
        raw = r.pick([b"a", b"d", b"\x00", b"1 2 0 0\x00"]) + raw
    return raw


# cells a bounds table may hold: integers, bounds and ranges in every spelling the grammar takes, and what it refuses
BOUNDS_ODD = ["٣", "５", "\U00010d41", "9.5", "> =3", ">  3", "1e3", "=9", "+9", "1_0", "0x9", "1..2..3", "3..2",
              "5 ..6", "5.. 6", "5 . . 6", "--1", "-", "", "?", "??", ">", "<=", "..", "9" * 4004, "-" + "9" * 4003,
              "9" * 4005, ">" + "9" * 4003, "1.." + "9" * 4002, "≥ 3", "≤-3", "≥3", "−" + "3",
              "3²", ">= 3", "4　3"]
BOUNDS_LABELS = ["R", "K/R", "n", "x" * 16, "x" * 17, "ß", "ı", "a\x01b", "#", "?", "(1)", "", "é" * 20]


def bounds_cell(r):
    k = r.below(12)
    v = str(r.below(2000) - 100)
    if k < 4:
        return v
    if k < 7:
        return r.pick([">", ">=", "<", "<=", "≥", "≤", "> ", ">= "]) + v
    if k < 9:
        lo = r.below(300)
        return f"{lo}{r.pick(['..', ' .. ', '.. '])}{lo + r.below(50) - 3}"
    if k == 9:
        return r.pick(["?", "-", ""])
    return r.pick(BOUNDS_ODD)


def bounds_file(r):
    """A table of exact values and bounds: a corner and column labels, rows of a label and cells; now and then a cell
    too many or too few, a duplicate or odd label, more than 64 rows or columns, comments and blank lines."""
    end = r.pick(LINE_ENDS)
    sep = r.pick([",", ",", ", ", ";", "\t", " ", "  "])
    nrows = r.pick([0, 1, 2, 3, 4, 5, 6, 65, 66]) if r.below(8) == 0 else 1 + r.below(6)
    ncols = r.pick([0, 1, 64, 65]) if r.below(10) == 0 else 1 + r.below(6)
    odd = r.below(4) == 0
    out = []
    if r.below(4) == 0:
        out.append(r.pick(["# a table", "#", "  # x,y", "# R,3,4"]))
    head = [r.pick(BOUNDS_LABELS) if odd and r.below(4) == 0 else r.pick(["R", "K/R", "N"])]
    head += [r.pick(BOUNDS_LABELS) if odd and r.below(8) == 0 else str(2 + j) for j in range(ncols)]
    out.append(sep.join(head))
    for i in range(nrows):
        row = [r.pick(BOUNDS_LABELS) if odd and r.below(8) == 0 else str(3 + i)]
        row += [bounds_cell(r) if (odd or r.below(6)) else str(r.below(99)) for _ in range(ncols)]
        if r.below(12) == 0:
            row.append(bounds_cell(r))
        elif r.below(12) == 0 and len(row) > 1:
            row.pop()
        ln = sep.join(row)
        if r.below(10) == 0:
            ln += " # " + r.pick(["note", "1,2", ">9"])
        out.append(ln)
        if r.below(12) == 0:
            out.append(r.pick(["", "   ", "#", "# 9"]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


# numbers an enclosures file may hold: plain decimals of every shape the grammar takes, extremes, and what it refuses
ENCL_ODD = ["٣", "1.٥", "1e٢", "\U00010d41", "1.", ".5", "1e", "1e2000", "1e1001", "1e1000", "1e-1000",
            "1e+000005", "1e000005", "1e-0000005", "0x9", "nan", "inf", "-", "", "1_0", "1,5", "--1", "+-1", "9" * 4001,
            "9" * 4000, "1." + "9" * 3999, "9" * 4000 + "e1000", "0", "-0", "+0.0", "1e-46", "3.88e-46", "1E2",
            "１", "1 .5", "1e 5", "−1"]
ENCL_LABELS = ["A", "D35 I34", "x" * 16, "x" * 17, "a:b", "ß", "ı", "a\x01b", "é", "?!", "(1)", "n/k", "1E5", "é" * 20]


def encl_num(r):
    k = r.below(10)
    if k < 7:
        s = r.pick(["", "-", "+"]) if r.below(4) == 0 else r.pick(["", "-"])
        ip = str(r.below(10 ** r.below(6)))
        fp = "" if r.below(3) == 0 else "." + "".join(str(r.below(10)) for _ in range(1 + r.below(12)))
        ex = "" if r.below(2) else r.pick(["e", "E"]) + r.pick(["", "-", "+"]) + str(r.below(60))
        return s + ip + fp + ex
    if k < 9:
        return r.pick(["1e-300", "1e300", "5e-1000", "2e1000", "1" + "0" * 300, "0.000001", "3.88e-46", "-7e-999"])
    return r.pick(ENCL_ODD)


def encl_radius(r):
    k = r.below(10)
    if k < 6:
        return f"{1 + r.below(999)}e-{r.below(80)}"
    if k < 8:
        return r.pick(["1e-3", "0.5", "1e-1000", "5e-12", "1e2", "1e1000"])
    return r.pick(["0", "-1e-3", "-0", "0.0"] + ENCL_ODD[:8])


def enclosures_file(r):
    """Certified balls, one per line: a label and three decimals; now and then a field too many or too few, an odd or
    duplicate label, more than 256 lines, numbers out of range or malformed, comments and blank lines."""
    end = r.pick(LINE_ENDS)
    sep = r.pick([",", ",", ", ", ";", "\t", " "])
    n = r.pick([0, 1, 256, 257, 300]) if r.below(10) == 0 else 1 + r.below(8)
    odd = r.below(4) == 0
    out = []
    if r.below(4) == 0:
        out.append(r.pick(["# balls", "#", "  # A, 1, 0, 1e-3"]))
    for i in range(n):
        lab = r.pick(ENCL_LABELS) if odd and r.below(4) == 0 else f"B{i}"
        if odd and r.below(10) == 0 and i:
            lab = "B0"
        row = [lab, encl_num(r), encl_num(r), encl_radius(r)]
        if r.below(15) == 0:
            row.append(encl_num(r))
        elif r.below(15) == 0:
            row.pop()
        ln = sep.join(row)
        if r.below(10) == 0:
            ln += " # " + r.pick(["note", "1,2", "x"])
        out.append(ln)
        if r.below(12) == 0:
            out.append(r.pick(["", "   ", "#", "# 9"]))
    return encode(r, end.join(out) + (end if r.below(3) else ""))


def case(r, kind, i):
    """(shape, format, name, bytes)."""
    if kind == "enclosures":
        raw = enclosures_file(r)
        if r.below(10) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["enclosures"] * 6 + ["", "csv", "bounds"])
        return "enclosures", fmt, f"w{i:03d}{r.pick(['.enclosures', '.txt', '.csv'])}", raw
    if kind == "bounds":
        raw = bounds_file(r)
        if r.below(10) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["bounds"] * 6 + ["", "csv", "lrat"])
        return "bounds", fmt, f"v{i:03d}{r.pick(['.bounds', '.txt', '.csv'])}", raw
    if kind == "lrat":
        raw = lrat_file(r)
        if r.below(10) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["lrat"] * 6 + ["", "csv", "circuit"])
        return "proof", fmt, f"l{i:03d}{r.pick(['.lrat', '.txt', '.proof'])}", raw
    if kind == "circuit":
        raw = circuit_file(r)
        if r.below(10) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["circuit"] * 6 + ["", "csv", "pratt"])
        return "circuit", fmt, f"g{i:03d}{r.pick(['.circuit', '.txt', '.c'])}", raw
    if kind == "instances":
        raw = instances_file(r)
        if r.below(10) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["instances"] * 6 + ["", "json", "csv"])
        return "instances", fmt, f"n{i:03d}{r.pick(['.json', '.inst'])}", raw
    if kind == "ppm":
        raw = ppm_file(r)
        fmt = r.pick(["ppm"] * 4 + [""] * 4 + ["png", "pgm"])
        return "image", fmt, f"i{i:03d}{r.pick(['.ppm', '.PPM', '.pnm'])}", raw
    if kind == "png":
        raw = png_file(r)
        if r.below(8) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["png"] * 4 + [""] * 4 + ["ppm", "csv"])
        return "image", fmt, f"i{i:03d}{r.pick(['.png', '.PNG', '.img'])}", raw
    if kind == "triangles":
        raw = triangles_file(r)
        if r.below(6) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["triangles"] * 6 + ["", "csv", "coloring"])
        return "triangles", fmt, f"t{i:03d}{r.pick(['.txt', '.tri'])}", raw
    if kind == "ecpoints":
        raw = ecpoints_file(r)
        if r.below(6) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["ecpoints"] * 6 + ["", "triangles", "csv"])
        return "curves", fmt, f"e{i:03d}{r.pick(['.ecpoints', '.txt'])}", raw
    if kind == "catalog":
        raw = catalog_file(r)
        if r.below(6) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["catalog"] * 12 + ["", "boards", "csv"])
        return "patterns", fmt, f"k{i:03d}{r.pick(['.txt', '.cat', '.catalog'])}", raw
    if kind == "pratt":
        raw = pratt_file(r)
        if r.below(6) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["pratt"] * 6 + ["", "csv", "triangles"])
        return "primes", fmt, f"p{i:03d}{r.pick(['.txt', '.pratt', '.cert'])}", raw
    if kind == "coloring":
        raw = coloring_file(r)
        if r.below(6) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["coloring"] * 6 + ["", "csv", "triangles"])
        return "colorings", fmt, f"c{i:03d}{r.pick(['.txt', '.col'])}", raw
    if kind == "bfile":
        raw = bfile_file(r)
        if r.below(6) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["bfile"] * 6 + ["", "csv", "json"])
        return "sequence", fmt, f"q{i:03d}{r.pick(['.txt', '.bfile', '.b'])}", raw
    if kind == "boards3d":
        raw = boxes_file(r)
        if r.below(6) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["boards3d"] * 6 + ["", "boards", "json"])
        return "boxes", fmt, f"d{i:03d}{r.pick(['.boards3d', '.txt', '.boards'])}", raw
    if kind == "boards":
        raw = boards_file(r)
        if r.below(6) == 0:
            raw = mutate(r, raw)
        fmt = r.pick(["boards"] * 6 + ["", "json", "csv"])
        return "boards", fmt, f"d{i:03d}{r.pick(['.boards', '.txt', '.BOARDS'])}", raw
    if kind == "misc":
        shape = r.pick(["grid", "points"])
        name = r.pick(ODD_NAMES)
        fmt = r.pick(["", "", "csv", "json", "png", "frames", "npy", "pgm", "CSV"])
        raw = (grid_csv if shape == "grid" else points_csv)(r) if r.below(2) else grid_json(r)
        return shape, fmt, f"m{i:03d}-{name}", raw
    shape = "points" if kind.startswith("points") else "frames" if kind.startswith("frames") else "grid"
    base = kind.split("-")[-1]
    make = {"grid-csv": grid_csv, "points-csv": points_csv, "pgm": pgm, "npy": npy, "grid-json": grid_json,
            "points-json": points_json, "frames-json": frames_json}[kind]
    raw = make(r)
    if r.below(5) == 0:
        raw = mutate(r, raw)
    fmt = "" if r.below(4) else base
    return shape, fmt, f"d{i:03d}{r.pick(EXT[base])}", raw


def canonical(d):
    def bits(v):
        return "nan" if v != v else struct.pack(">d", v).hex()

    if isinstance(d, io.Grid):
        parts = ["grid", str(d.width), str(d.height)] + [bits(v) for row in d.values for v in row]
    elif isinstance(d, io.Boards):
        parts = ["boards", str(len(d.boards))]
        for w, h, cells in d.boards:
            parts += [str(w), str(h), str(len(cells))] + [f"{x},{y}" for x, y in cells]
    elif isinstance(d, io.Sequence):
        parts = ["sequence", str(len(d.terms))] + [f"{n}:{v}" for n, v in d.terms]
    elif isinstance(d, io.Triangles):
        parts = ["triangles", str(len(d.triangles))] + [",".join(map(str, t)) for t in d.triangles]
    elif isinstance(d, io.Curves):
        parts = ["curves", str(len(d.curves))] + [f"{n}:" + ",".join(f"{x};{y}" for x, y in pts) for n, pts in d.curves]
    elif isinstance(d, io.Pratt):
        parts = ["primes", str(len(d.nodes))] + [f"{p}:{g}:" + ",".join(f"{q}^{e}" for q, e in fac) for p, g, fac in d.nodes]
    elif isinstance(d, io.Instances):
        def meta(k, v):
            kind = "s" if isinstance(v, str) else "i" if isinstance(v, int) else "f"
            return f"{ascii(k)}={kind}:" + (ascii(v) if kind == "s" else str(v) if kind == "i" else bits(v))

        def masks(ms):
            return ["none"] if ms is None else [str(len(ms))] + [",".join(map(str, m)) for m in ms]
        parts = (["instances", str(d.width), str(d.height)] + masks(d.truth) + masks(d.prediction)
                 + [meta(k, v) for k, v in d.meta.items()])
    elif isinstance(d, io.Enclosures):
        def hx(q):          # hexadecimal: str() refuses integers of more than 4300 digits, hex() has no limit
            return ("-" if q < 0 else "") + format(abs(q.numerator), "x") + "/" + format(q.denominator, "x")
        parts = ["enclosures", str(len(d.rows))] + [f"{lab}:{hx(re_)}|{hx(im)}|{hx(r)}" for lab, re_, im, r in d.rows]
    elif isinstance(d, io.Bounds):
        def cell(c):
            return "." if c is None else f"{c[0]}|{'' if c[1] is None else c[1]}|{'' if c[2] is None else c[2]}"
        parts = (["bounds", d.corner, str(len(d.cols))] + list(d.cols)
                 + [f"{lab}:" + ";".join(map(cell, cells)) for lab, cells in d.rows])
    elif isinstance(d, io.Proof):
        def j(v):
            return ",".join(map(str, v))
        parts = ["proof", str(len(d.steps))] + [f"a{s[1]}:{j(s[2])}:{j(s[3])}" if s[0] == "a" else f"d:{j(s[1])}"
                                               for s in d.steps]
    elif isinstance(d, io.Circuit):
        parts = ["circuit", str(d.inputs), d.output] + [f"{nm}={t}:{a},{b}" for nm, t, a, b in d.gates]
    elif isinstance(d, io.Image):
        parts = ["image", str(d.width), str(d.height), hashlib.sha256(d.rgba).hexdigest()]
    elif isinstance(d, io.Catalog):
        parts = ["patterns", str(len(d.patterns))] + [";".join(f"{x},{y}" for x, y in c) for c in d.patterns]
    elif isinstance(d, io.Colorings):
        parts = ["colorings", str(len(d.colorings))] + [".".join(map(str, c)) for c in d.colorings]
    elif isinstance(d, io.Boxes):
        parts = ["boxes", str(len(d.boxes))]
        for dims, cells in d.boxes:
            parts += ["x".join(map(str, dims)), str(len(cells))] + [f"{x},{y},{z}" for x, y, z in cells]
    elif isinstance(d, io.Table):
        parts = ["table", str(len(d.rows))] + [ascii(c) for row in [d.columns] + d.rows for c in row]
    elif isinstance(d, io.Raw):
        parts = ["raw", d.data.hex()]
    elif isinstance(d, io.Frames):
        parts = ["frames", str(len(d.grids))]
        for g in d.grids:
            parts += [str(g.width), str(g.height)] + [bits(v) for row in g.values for v in row]
    else:
        parts = ["points", str(len(d.xs))] + [bits(v) for v in d.xs + d.ys + d.vs]
    return hashlib.sha256(" ".join(parts).encode()).hexdigest()


def main():
    r = SplitMix(0x5EED_0008)
    out = []
    with tempfile.TemporaryDirectory() as tmp:
        here = os.getcwd()
        os.chdir(tmp)
        try:
            i = 0
            for kind, count in PER.items():
                for _ in range(count):
                    shape, fmt, name, raw = case(r, kind, i)
                    i += 1
                    with open(name, "wb") as fh:
                        fh.write(raw)
                    try:
                        res = "ok:" + canonical(io.load(name, shape, fmt or None))
                    except io.DataError as ex:
                        res = "err:" + str(ex)
                    os.remove(name)
                    assert "\t" not in res and "\n" not in res and "\r" not in res, (name, res)
                    out.append(f"{shape}\t{fmt}\t{name}\t{raw.hex()}\t{res}")
        finally:
            os.chdir(here)
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "dataio.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(out) + "\n")
    bad = sum(1 for x in out if "\terr:" in x)
    print(f"{path}: {len(out)} files, {bad} refused")


if __name__ == "__main__":
    main()
