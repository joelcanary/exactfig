"""Write what the readers and generators added in 0.19.0 give in Python (the oracle), for the Rust port to match:

  rust/tests/fixtures/dataio_open.txt   random files in the formats that other programs write (Esri ASCII, Matrix Market, FITS,
                                        tables in CSV and JSON Lines, raw bytes), in the form of dataio.txt; read by
                                        rust/tests/dataio_oracle.rs
  rust/tests/fixtures/render_table.txt  random recipes of data.table, data.bytes, data.rank with `exact` and data.field on those
                                        formats, in the form of render_data.txt; read by rust/tests/render_table_oracle.rs
  rust/tests/fixtures/descent.txt       the 2-descent bound of every squarefree n below 3000 and of some large ones, one
                                        "n bound" per line, or "n err:message"; read by rust/tests/render_table_oracle.rs

Run from the repository root:  python rust/tests/make_open_fixture.py
"""
import datetime
import hashlib
import json
import os
import struct
import sys
import tempfile

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from exactfig import render  # noqa: E402
from exactfig.data import io  # noqa: E402
from exactfig.forge.descent import selmer_bound  # noqa: E402
from make_dataio_fixture import canonical, encode, mutate, number, odd_rate  # noqa: E402
from make_render_fixture import DATA_BASE  # noqa: E402
from splitmix import SplitMix  # noqa: E402

FIXTURES = os.path.join("rust", "tests", "fixtures")
PER = 170


def chance(r, n):
    return r.below(n) == 0


def shuffled(r, seq):
    seq = list(seq)
    for i in range(len(seq) - 1, 0, -1):
        j = r.below(i + 1)
        seq[i], seq[j] = seq[j], seq[i]
    return seq


# ------------------------------------------------------------------------------------------------ files

def asc_file(r):
    w, h, rate = 1 + r.below(6), 1 + r.below(6), odd_rate(r)
    head = [("ncols", str(w)), ("nrows", str(h)), (r.pick(["xllcorner", "xllcenter"]), number(r, rate)),
            (r.pick(["yllcorner", "yllcenter"]), number(r, rate)), ("cellsize", number(r, rate))]
    if r.below(2):
        head.append(("NODATA_value", r.pick(["-9999", "-9999.0", "0", "nan", "x"] if rate else ["-9999", "0"])))
    if chance(r, 6):
        head[r.below(len(head))] = (r.pick(["ncols", "nrows", "cellsize", "title"]), r.pick(["3", "0", "9999999999", "-2", "2.0"]))
    if chance(r, 12):
        head.pop(r.below(len(head)))
    if chance(r, 3):
        head = shuffled(r, head)
    out = [f"{r.pick([k, k.upper(), k.title()])}{r.pick([' ', chr(9), '     '])}{v}" for k, v in head]
    vals = [r.pick(["-9999", "0"]) if chance(r, 8) else number(r, rate) for _ in range(w * h + (r.below(3) - 1 if chance(r, 10) else 0))]
    per = w if r.below(3) else 1 + r.below(2 * w)
    out += [" ".join(vals[i:i + per]) for i in range(0, len(vals), per)]
    return encode(r, r.pick(["\n", "\n", "\r\n"]).join(out) + r.pick(["", "\n"]))


def mtx_file(r):
    layout, field = r.pick(["coordinate", "coordinate", "array"]), r.pick(["real", "real", "integer", "pattern"])
    sym = r.pick(["general", "general", "symmetric", "skew-symmetric"])
    h = 1 + r.below(6)
    w = h if sym != "general" and r.below(8) else 1 + r.below(6)
    rate = odd_rate(r)
    head = ["%%MatrixMarket", "matrix", layout, field, sym]
    if chance(r, 12):
        head[r.below(5)] = r.pick(["complex", "hermitian", "vector", "%MatrixMarket", "REAL", "Coordinate"])
    if chance(r, 20):
        head.pop()
    rows = []
    if layout == "coordinate":
        cells = [(i, j) for i in range(1, h + 1) for j in range(1, w + 1)
                 if sym == "general" or i > j or (i == j and sym == "symmetric")]
        cells = shuffled(r, cells)[:r.below(len(cells) + 1)]
        if cells and chance(r, 10):
            cells.append(r.pick([cells[0], (h + 1, 1), (0, 1), (1, w)]))
        rows = [f"{i} {j}" + ("" if field == "pattern" else " " + number(r, rate)) for i, j in cells]
        size = f"{h} {w} {len(rows) + (1 if chance(r, 20) else 0)}"
    else:
        low = {"general": lambda j: 1, "symmetric": lambda j: j, "skew-symmetric": lambda j: j + 1}[sym]
        rows = [number(r, rate) for j in range(1, w + 1) for _ in range(low(j), h + 1)]
        if chance(r, 12):
            rows.append("1")
        size = f"{h} {w}"
    if chance(r, 20):
        size = r.pick(["3", "0 0 0", "a b c", "5000 5000 0", "1 2 3 4", "-1 2 1"])
    body = [" ".join(head)] + (["% made for a test"] if r.below(2) else []) + ([""] if chance(r, 5) else []) + [size] + rows
    return encode(r, "\n".join(body) + "\n")


def card(key, value):
    return f"{key:<8}= {value:>20}".ljust(80)[:80].encode()


def fits_unit(r, first, image):
    bitpix = r.pick([8, 16, 32, 64, -32, -64])
    axes = [1 + r.below(6), 1 + r.below(6)] if image else r.pick([[], [0], [3], [2, 3, 2], [4, 0]])
    if image and chance(r, 6):
        axes += r.pick([[1], [1, 1], [2]])
    cards = [card("SIMPLE", "T") if first else card("XTENSION", r.pick(["'IMAGE   '", "'BINTABLE'"]) if not image else "'IMAGE   '"),
             card("BITPIX", str(bitpix) if r.below(30) else r.pick(["12", "8.0", ""])), card("NAXIS", len(axes))]
    cards += [card(f"NAXIS{i}", a) for i, a in enumerate(axes, 1)]
    if not first:
        cards += [card("PCOUNT", r.pick([0, 0, 5])), card("GCOUNT", 1)]
    if chance(r, 3):
        cards.append(card("BSCALE", r.pick(["2.5", "1.0D-1 / scale", "-1", "nan", "x"])))
    if chance(r, 3):
        cards.append(card("BZERO", r.pick(["32768", "1.5E3", "-0.25 / offset"])))
    if chance(r, 3):
        cards.append(card("BLANK", r.pick(["0", "-1", "255", "7"])))
    cards.append(b"COMMENT  a synthetic image = 'x'".ljust(80))
    if chance(r, 4):
        cards.append(card("OBJECT", "'NGC 1 / x' / name"))
    if r.below(30):
        cards.append(b"END".ljust(80))
    head = b"".join(cards)
    head += b" " * (-len(head) % 2880)
    n = 1 if axes else 0
    for a in axes:
        n *= a
    code = {8: "B", 16: "h", 32: "i", 64: "q", -32: "f", -64: "d"}[bitpix]
    if bitpix > 0:
        top = 1 << (bitpix - 1)
        vals = [r.below(256) if bitpix == 8 else r.pick([0, -1, 7, top - 1, -top, r.below(top)]) for _ in range(n)]
    else:
        vals = [r.pick([0.0, -0.0, 1.5, float("nan"), (r.unit() - 0.5) * 10 ** r.below(20)]) for _ in range(n)]
        if vals and chance(r, 12):
            vals[0] = float("inf")
    data = struct.pack(f">{n}{code}", *vals)
    if r.below(20):
        data += b"\0" * (-len(data) % 2880)
    return head + data


def fits_file(r):
    if r.below(3):
        return fits_unit(r, True, True)
    return fits_unit(r, True, False) + b"".join(fits_unit(r, False, bool(r.below(2))) for _ in range(1 + r.below(2)))


WORDS = ["", "ok", "error", "a b", "x,y", 'say "hi"', "línea", "東京", "1.5", "NA", "true", "a;b", "t\tt", "two\nlines", " pad ",
         "#1", '"', "\u200e", "e\u0301"]


def cell(r):
    return number(r, 0) if r.below(2) else r.pick(WORDS)


def table_csv_file(r):
    sep = r.pick([",", ",", ";", "\t", "|", " "])
    cols = [r.pick(["t", "ms", "status", "año", "x y", 'q"q']) + (str(i) if r.below(12) else "") for i in range(1 + r.below(4))]
    rows = [cols] + [[cell(r) for _ in cols] for _ in range(r.below(7))]
    if len(rows) > 1 and chance(r, 10):
        rows[1 + r.below(len(rows) - 1)].append("x")

    def write(c):
        if sep == " ":
            return "".join(c.split()) or "-"
        if any(k in c for k in (sep, '"', "\n")) or chance(r, 6):
            q = '"' + c.replace('"', '""') + '"'
            return r.pick(["", "", " "]) + q + r.pick(["", "", " ", "x" if chance(r, 20) else ""])
        return c
    out = ["# a comment"] if chance(r, 5) else []
    for row in rows:
        out.append(sep.join(map(write, row)))
        if chance(r, 12):
            out.append(r.pick(["", "  ", "# note"]))
    return encode(r, r.pick(["\n", "\n", "\r\n"]).join(out) + r.pick(["", "\n"]))


def table_jsonl_file(r):
    keys = [r.pick(["t", "ms", "status", "año", "x y"]) + str(i) for i in range(1 + r.below(4))]
    out = []
    for _ in range(r.below(7)):
        rec = {k: r.pick([None, True, False, r.below(1000) - 500, r.unit(), 1e300, 10 ** 25, r.pick(WORDS), r.pick(WORDS)])
               for k in shuffled(r, keys) if r.below(6)}
        if chance(r, 25):
            rec["nested"] = r.pick([[1], {}])
        out.append(json.dumps(rec, ensure_ascii=bool(r.below(2))))
        if chance(r, 12):
            out.append(r.pick(["", "[1]", "-0", '{"a": -0, "b": -0.0, "c": 1E5}', '{"": 1}', '{"a": 1, "a": 2}', "{"]))
    return encode(r, "\n".join(out) + r.pick(["", "\n"]))


def raw_file(r):
    return bytes(r.below(256) for _ in range(r.below(60)))


FILES = {"asc": ("grid", asc_file, [".asc", ".ASC"]), "mtx": ("grid", mtx_file, [".mtx"]),
         "fits": ("grid", fits_file, [".fits", ".fit", ".fts"]), "csv": ("table", table_csv_file, [".csv", ".tsv", ".dat", ".txt"]),
         "jsonl": ("table", table_jsonl_file, [".jsonl", ".ndjson"]), "raw": ("bytes", raw_file, [".bin"])}


def write_files():
    r, out = SplitMix(0x5EED_1901), []
    with tempfile.TemporaryDirectory() as tmp:
        here = os.getcwd()
        os.chdir(tmp)
        try:
            for fmt, (shape, make, exts) in FILES.items():
                for i in range(PER if fmt != "raw" else 20):
                    raw = make(r)
                    if chance(r, 5):
                        raw = mutate(r, raw)
                    name = f"f{i}{r.pick(exts)}"
                    given = fmt if fmt == "raw" or r.below(2) else ""
                    with open(name, "wb") as fh:
                        fh.write(raw)
                    try:
                        res = "ok:" + canonical(io.load(name, shape, given or None))
                    except io.DataError as ex:
                        res = "err:" + str(ex)
                    os.remove(name)
                    assert not set("\t\n\r") & set(res), (name, res)
                    out.append(f"{shape}\t{given}\t{name}\t{raw.hex()}\t{res}")
        finally:
            os.chdir(here)
    save("dataio_open.txt", out)


def save(name, out):
    with open(os.path.join(FIXTURES, name), "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(out) + "\n")
    print(f"{name}: {len(out)} lines, {sum('err:' in x for x in out)} refused")


# ------------------------------------------------------------------------------------------------ recipes

def data_files(r):
    """The files the recipes read: {name: (format, bytes)}."""
    start = datetime.datetime(2026, 2, 27, 22, 0)
    log = ["time,status,ms,bytes"]
    for i in range(300):
        t = start + datetime.timedelta(seconds=i * 97 + r.below(60))
        ms = "" if chance(r, 20) else f"{20 + r.below(400) * r.unit():.2f}"
        log.append(f"{t.isoformat()}Z,{r.pick(['200', '200', '404', '500'])},{ms},{r.below(10 ** 6)}")
    sweep = ["n;rate;error;name"] + [f"{2 ** k};{1 / 3 ** k!r};{-k * 0.1!r};{'par' if k % 2 == 0 else 'ñandú'}" for k in range(20)]
    days = [json.dumps({"day": f"20{10 + 5 * k}-0{1 + k % 9}-15", "count": k * k, "note": "x" * k}) for k in range(12)]
    one = ["a,b", "3,7"]
    grid = [[(x - 4) * (y - 3) + r.below(5) for x in range(9)] for y in range(7)]
    asc = ["ncols 9", "nrows 7", "xllcorner 0", "yllcorner 0", "cellsize 1", "NODATA_value -9999"] + [
        " ".join("-9999" if chance(r, 15) else str(v) for v in row) for row in grid]
    mtx = ["%%MatrixMarket matrix coordinate real general", "7 9 63"] + [
        f"{y + 1} {x + 1} {v}" for y, row in enumerate(grid) for x, v in enumerate(row)]
    fits = b"".join([card("SIMPLE", "T"), card("BITPIX", 16), card("NAXIS", 2), card("NAXIS1", 9), card("NAXIS2", 7),
                     b"END".ljust(80)]).ljust(2880) + struct.pack(">63h", *(v for row in grid for v in row)).ljust(2880, b"\0")
    with open(os.path.join("gallery", "data", "exact-ranks.ecpoints"), encoding="utf-8") as fh:
        ranks = fh.read()
    curves = [ln for ln in ranks.splitlines() if ln.strip() and not ln.startswith("#")]
    low = [" ".join(c.split()[:3]) for c in curves]
    text = lambda rows: ("\n".join(rows) + "\n").encode()  # noqa: E731
    return {"o-log.csv": ("csv", text(log)), "o-sweep.csv": ("csv", text(sweep)), "o-days.jsonl": ("jsonl", text(days)),
            "o-one.csv": ("csv", text(one)), "o-grid.asc": ("asc", text(asc)), "o-grid.mtx": ("mtx", text(mtx)),
            "o-grid.fits": ("fits", fits), "o-ranks.ecpoints": ("ecpoints", ranks.encode()),
            "o-low.ecpoints": ("ecpoints", text(low)), "o-square.ecpoints": ("ecpoints", b"20 -16 48\n"),
            "o-noise.bin": ("raw", bytes(r.below(256) for _ in range(5000))),
            "o-text.bin": ("raw", b"The quick brown fox. \n" * 40 + b"\0" * 300 + b"\xff" * 100),
            "o-byte.bin": ("raw", b"A")}


COLUMNS = {"o-log.csv": ("time", ["ms", "bytes"], ["status"]), "o-sweep.csv": ("n", ["rate", "error"], ["name"]),
           "o-days.jsonl": ("day", ["count"], ["note"]), "o-one.csv": ("a", ["b"], ["a"])}
WHERE = {"o-log.csv": ["status=200", "status~0", "time>=2026-02-28", "time<2026-02-28T03:00:00+01:00"],
         "o-sweep.csv": ["name=par", "name~ñ", "n>1000", "rate != 1.0"], "o-days.jsonl": ["day > 2030-01-01", "note~xx"],
         "o-one.csv": ["a=3", "b>=7.0"]}
RAMPS = ("cat", "seq", "div", "grey", "ink", "paper", "mark", "cyc") * 6 + ("stone",)


def table_recipe(r):
    name = r.pick(["o-log.csv"] * 4 + ["o-sweep.csv"] * 3 + ["o-days.jsonl"] * 2 + ["o-one.csv"])
    x, ys, bys = COLUMNS[name]
    p = {"y": r.pick([ys[0], ys[-1], ", ".join(ys)]), "x": x if r.below(6) else r.pick(["", ys[0], ys[-1], "nope"])}
    if r.below(2):
        p["bin"] = r.pick([600.0, 3600, 1800, 1e6, 0.5, 1e-9] if name == "o-log.csv" else [1, 10.0, 1e8, 0.25])
        p["agg"] = r.pick(["count", "sum", "mean", "min", "max"])
        if p["agg"] == "count" and r.below(2):
            p["y"] = ""
    if chance(r, 3):
        p["by"] = r.pick(bys)
        p["y"] = p["y"].split(",")[0]
    if chance(r, 3):
        p["where"] = r.pick([f"{bys[0]}!=200; {ys[0]}>0", f"{ys[0]} < 100", f"{bys[0]}!=200", f"{ys[-1]}<=1e5"] * 2 + WHERE[name]
                            + ["nope=1", "x", f"{ys[0]}>1e9"])
    if chance(r, 3):
        s = p["y"].split(",")[0] or "records"
        p["claims"] = r.pick(["rows>0", "rows=300", f"max({s})<=1e9; rows>=1", f"min({s})>5", f"count({s})!=0", f"mean({s})~3",
                              f"last({s})>=first({s})", "x", f"sum({s})<1e12;"])
    if chance(r, 3):
        p["limits"] = r.pick(["100", "0.5, 200", "-1", "1e3,", "x", "1e301"])
    p["mark"] = r.pick(["line", "steps", "bars", "points"])
    if chance(r, 4):
        p["scale"] = "log"
    for k, vals in (("marker", [0, 2, 3]), ("legend", [False]), ("grid", [False]), ("text_size", [2, 3]), ("ramp", RAMPS),
                    ("axis_ramp", RAMPS), ("text_ramp", RAMPS), ("limit_ramp", RAMPS), ("background", RAMPS)):
        if chance(r, 4):
            p[k] = r.pick(vals)
    return "data.table", name, p, r.pick([[480, 240], [300, 160], [200, 120], [640, 200], [480, 240], [60, 30]])


def bytes_recipe(r):
    name = r.pick(["o-noise.bin", "o-text.bin", "o-text.bin", "o-byte.bin"])
    p = {"color_by": r.pick(["value", "class", "repeat"]), "order": r.pick(["hilbert", "rows"])}
    for k, vals in (("offset", [0, 1, 100, 1200, 6000]), ("length", [1, 77, 1024]), ("block", [1, 7, 22, 4096]),
                    ("columns", [22, 64, 100]), ("cell", [1, 1, 2, 5]), ("ramp", RAMPS), ("plain_ramp", RAMPS), ("background", RAMPS),
                    ("claims", ["entropy>7.9", "entropy<8.1; size>=1", "repeats=0", "distinct<=256; chi2>=0", "size=1", "bad", "x=1"])):
        if chance(r, 4):
            p[k] = r.pick(vals)
    return "data.bytes", name, p, r.pick([[256, 256], [256, 256], [128, 128], [40, 20]])


def rank_recipe(r):
    name = r.pick(["o-ranks.ecpoints", "o-low.ecpoints", "o-low.ecpoints", "o-square.ecpoints"])
    p = {"exact": bool(r.below(5)), "text_size": 1, "squarefree": bool(r.below(3))}
    return "data.rank", name, p, r.pick([[420, 560], [300, 700]])


def field_recipe(r):
    name = r.pick(["o-grid.asc", "o-grid.mtx", "o-grid.fits"])
    return "data.field", name, {}, r.pick([[36, 28], [90, 70]])


def write_recipes():
    r = SplitMix(0x5EED_1902)
    files, shas = data_files(r), {}
    for name, (_, raw) in files.items():
        with open(os.path.join(DATA_BASE, name), "wb") as fh:
            fh.write(raw)
        shas[name] = hashlib.sha256(raw).hexdigest()
    out = []
    for make, count in ((table_recipe, 260), (bytes_recipe, 110), (rank_recipe, 24), (field_recipe, 12)):
        for _ in range(count):
            gen, name, p, size = make(r)
            rec = {"generator": gen, "seed": "o", "palette": "sci", "size": size, "scale": r.pick([1, 1, 2]), "params": p,
                   "input": {"path": name, "format": files[name][0], "sha256": shas[name]}}
            text = json.dumps(rec, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
            try:
                res = "ok:" + render.render(json.loads(text), DATA_BASE).content_sha256
            except ValueError as ex:
                res = "err:" + str(ex)
            assert not set("\t\n\r") & set(res), (text, res)
            out.append(f"{text}\t{res}")
    save("render_table.txt", out)


def write_descents():
    r, out = SplitMix(0x5EED_1903), []
    for n in list(range(1, 3000)) + [r.below(10 ** r.pick([6, 9, 10, 12])) + 1 for _ in range(60)] + [10 ** 12 + 1, 2 * 3 * 5 * 7 * 11 * 13 * 17 * 19]:
        try:
            out.append(f"{n} {selmer_bound(n)}")
        except ValueError as ex:
            out.append(f"{n} err:{ex}")
    save("descent.txt", out)


if __name__ == "__main__":
    os.chdir(ROOT)
    parts = {"files": write_files, "recipes": write_recipes, "descents": write_descents}
    for part in sys.argv[1:] or parts:
        parts[part]()
