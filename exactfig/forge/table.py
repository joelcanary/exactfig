"""
A chart of a table: filter, group in time, compare, check, draw / gráfica de una tabla.

From a table of records (measurements, a server's log, an experiment, a market, a survey) to a chart, in this order:

  where    keep the records that satisfy every condition: `status>=500; host=db1; time>=2026-03-01; path~login`
  x        a column of numbers or of ISO 8601 times (seconds since 1970, UTC); empty = the number of the record
  y, by    one series per column of `y`, or one per value of the column `by`; an empty cell is a gap
  bin      group the records in intervals of this width in x (seconds for times), aligned to its multiples, and
           aggregate each: count, sum, mean, min, max. An interval with no record counts 0 and is a gap for the others
  claims   facts about the values drawn, which must hold or nothing is drawn: `max(latency)<=250; count(errors)>=3;
           rows=1440`; the functions are count, sum, mean, min, max, first, last of a series, and `rows` the records kept
  limits   horizontal lines, e.g. a threshold or a specification

A chart that is drawn has therefore passed its own statement about the data; one whose statement is false is refused, with
the value that contradicts it. Sums and means add in the order of the records, in doubles; ticks are exact decimals.
"""
from __future__ import annotations

from .. import fmath as fm
from ..data.values import check_claims, conditions, date, matches, moment, number
from ..pixel.canvas import Canvas
from .annotate import FONT, _line, _text, text_width

MAX_SERIES = 8
MAX_BINS = 100_000
MAX_VALUE = 1e300
MISSING = ("", "nan", "NaN", "NAN", "NA", "na", "null", "None")
# seconds between the marks of a time axis: 1 s to 30 s, minutes, hours, then days
TIME_STEPS = (1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10800, 21600, 43200) + tuple(
    86400 * d for d in (1, 2, 7, 14, 28, 91, 182, 364, 728, 1820, 3640, 7280, 18200, 36400, 91000, 182000, 364000, 910000,
                        3640000))


def _column(table, name: str, what: str) -> int:
    if name not in table.columns:
        raise ValueError(f"{what}: no column {ascii(name)} (the table has {ascii(table.columns[:12])})")
    return table.columns.index(name)


def _x_values(table, kept, name: str) -> tuple[list[float], bool]:
    """The x of the kept records, and whether they are times."""
    if not name:
        return [float(k + 1) for k, _ in kept], False
    c = _column(table, name, "x")
    read = number if number(kept[0][1][c]) is not None else moment
    out = []
    for k, row in kept:
        v = read(row[c])
        if v is None or abs(v) > MAX_VALUE:
            raise ValueError(f"x: record {k + 1}, column {ascii(name)}: {ascii(row[c][:40])} is not "
                             f"{'a number' if read is number else 'a number or an ISO 8601 time'}")
        out.append(v)
    return out, read is moment


def _y_value(cell: str, k: int, name: str) -> float | None:
    if cell in MISSING:
        return None
    v = number(cell)
    if v is None or abs(v) > MAX_VALUE:
        raise ValueError(f"y: record {k + 1}, column {ascii(name)}: {ascii(cell[:40])} is not a number")
    return v


def _aggregate(vals: list[float], agg: str) -> float:
    if agg == "count":
        return float(len(vals))
    if agg in ("min", "max"):
        return min(vals) if agg == "min" else max(vals)
    total = 0.0
    for v in vals:
        total += v
    return total / len(vals) if agg == "mean" else total


def _binned(pts, width: float, agg: str) -> list[tuple[float, float]]:
    groups: dict[int, list[float]] = {}
    for x, v in pts:
        k = x / width
        if abs(k) > 1e15:
            raise ValueError(f"bin {width!r} is too narrow for x = {x!r}")
        groups.setdefault(int(fm.floor(k)), []).append(v)
    keys = sorted(groups)
    if agg == "count" and keys:
        if keys[-1] - keys[0] >= MAX_BINS:
            raise ValueError(f"more than {MAX_BINS} intervals of width {width!r}: give a larger bin")
        keys = list(range(keys[0], keys[-1] + 1))
    return [(k * width, _aggregate(groups.get(k, []), agg)) for k in keys]


def series(table, p) -> dict:
    """The checks and the numbers of the chart: {"rows": kept records, "time": x is a time, "series": [(label, [(x, y)])],
    "claims": the claims that held}."""
    tests = [(_column(table, left, f"where {ascii(item)}"), op, right) for item, left, op, right in
             conditions(p["where"], "where")]
    kept = [(k, row) for k, row in enumerate(table.rows) if all(matches(row[c], op, want) for c, op, want in tests)]
    if not kept:
        raise ValueError("no record satisfies `where`: there is nothing to draw")
    names = [t.strip() for t in p["y"].split(",") if t.strip()]
    counting = p["agg"] == "count" and p["bin"] > 0
    if not names and not counting:
        raise ValueError("y names no column: give one, or count records with agg \"count\" and a bin")
    if p["by"] and len(names) > 1:
        raise ValueError("by splits one column of y into series: give a single y")
    xs, is_time = _x_values(table, kept, p["x"])
    groups: dict[str, list[tuple[float, float]]] = {}
    if p["by"] or not names:
        b = _column(table, p["by"], "by") if p["by"] else None
        c = _column(table, names[0], "y") if names else None
        for (k, row), x in zip(kept, xs):
            v = 1.0 if c is None else _y_value(row[c], k, names[0])
            pts = groups.setdefault("records" if b is None else row[b], [])
            if v is not None:
                pts.append((x, v))
    else:
        for name in names:
            c = _column(table, name, "y")
            if name in groups:
                raise ValueError(f"y names the column {ascii(name)} twice")
            vals = [(x, _y_value(row[c], k, name)) for (k, row), x in zip(kept, xs)]
            groups[name] = [(x, v) for x, v in vals if v is not None]
    if len(groups) > MAX_SERIES:
        raise ValueError(f"{len(groups)} series is more than {MAX_SERIES}: filter with where, or choose another by")
    out, facts = [], {"rows": len(kept)}
    for label, pts in groups.items():
        pts = _binned(pts, p["bin"], p["agg"]) if p["bin"] > 0 else sorted(pts, key=lambda q: q[0])
        if not pts:
            raise ValueError(f"the series {ascii(label)} has no value")
        vals = [v for _, v in pts]
        if any(abs(v) > MAX_VALUE for v in vals):
            raise ValueError(f"the series {ascii(label)} has a value beyond {MAX_VALUE!r}")
        for f in ("count", "sum", "mean", "min", "max"):
            facts[f"{f}({label})"] = len(vals) if f == "count" else _aggregate(vals, f)
        facts[f"first({label})"], facts[f"last({label})"] = vals[0], vals[-1]
        out.append((label, pts))
    return {"rows": len(kept), "time": is_time, "series": out, "claims": check_claims(p["claims"], facts)}


# ------------------------------------------------------------------------------------------------ axes

def decimal(n: int, k: int) -> str:
    """n · 10^k written out, exactly: 1500, 0.25, and 3E12 or 3E-9 beyond six zeros."""
    if n == 0:
        return "0"
    while n % 10 == 0:
        n, k = n // 10, k + 1
    sign, ds = "-" if n < 0 else "", str(abs(n))
    if k > 6 or len(ds) + k < -5:
        return f"{sign}{ds}E{k}"
    if k >= 0:
        return sign + ds + "0" * k
    ds = ds.rjust(1 - k, "0")
    return f"{sign}{ds[:k]}.{ds[k:]}"


def nice_step(raw: float) -> tuple[int, int, float]:
    """(m, k, m·10^k), the smallest step ≥ raw with m = 1, 2 or 5."""
    for k in range(-323, 309):
        for m in (1, 2, 5):
            v = float(f"{m}e{k}")
            if v >= raw and v > 0:
                return m, k, v
    raise AssertionError(raw)


def number_ticks(lo: float, hi: float, n: int) -> list[tuple[float, str]]:
    """Marks at multiples of a nice step, about n of them, with their exact labels."""
    m, k, step = nice_step((hi - lo) / n)
    a, b = lo / step, hi / step
    if max(abs(a), abs(b)) > 1e15:
        return []
    return [(i * step, decimal(i * m, k)) for i in range(-int(fm.floor(-a)), int(fm.floor(b)) + 1)]


def time_ticks(lo: float, hi: float, n: int) -> list[tuple[float, str]]:
    step = next((s for s in TIME_STEPS if s * n >= hi - lo), TIME_STEPS[-1])
    out = []
    several = fm.floor(lo / 86400.0) != fm.floor(hi / 86400.0)
    for i in range(-int(fm.floor(-lo / step)), int(fm.floor(hi / step)) + 1):
        day, s = divmod(i * step, 86400)
        y, m, d = date(day)
        clock = f"{s // 3600:02d}:{s // 60 % 60:02d}" + (f":{s % 60:02d}" if step < 60 else "")
        out.append((float(i * step), f"{y:04d}-{m:02d}-{d:02d}" if step >= 86400 else
                    f"{m:02d}-{d:02d} {clock}" if several else clock))
    return out


def fitting_ticks(make, lo: float, hi: float, room: int, s: int) -> list[tuple[float, str]]:
    """The most marks (10 at most) whose labels fit side by side in `room` pixels; none when not even one does."""
    for n in range(10, 0, -1):
        ticks = make(lo, hi, n)
        if ticks and sum(text_width(t, s) + 4 * s for _, t in ticks) <= room:
            return ticks
    return []


def _widened(lo: float, hi: float) -> tuple[float, float]:
    if lo < hi:
        return lo, hi
    d = max(abs(lo), 1.0) * 0.5
    return lo - d, hi + d


def _shown(label: str) -> str:
    """A label in the characters of the font, at most 24 of them; `?` for one it lacks."""
    return "".join(ch if ch.isascii() and ch.upper() in FONT else "?" for ch in label[:24])


def table(seed, pal, w, h, p, data) -> Canvas:
    """Generator data.table: the chart of the module."""
    got = series(data, p)
    rows, s = got["series"], p["text_size"]
    log = p["scale"] == "log"
    limits = []
    for t in p["limits"].split(","):
        if t.strip():
            v = number(t.strip())
            if v is None or abs(v) > MAX_VALUE:
                raise ValueError(f"limits: {ascii(t.strip())} is not a number")
            limits.append(v)
    if log and any(v <= 0 for v in limits + [v for _, pts in rows for _, v in pts]):
        raise ValueError("a logarithmic scale needs values above 0")
    up = (lambda v: fm.log(v) / fm.log(10.0)) if log else (lambda v: v)
    ys = [up(v) for v in limits + [v for _, pts in rows for _, v in pts]]
    if p["mark"] == "bars" and not log:
        ys.append(0.0)
    y_lo, y_hi = _widened(min(ys), max(ys))
    width = p["bin"]
    xs = [x for _, pts in rows for x, _ in pts]
    x_lo, x_hi = _widened(min(xs), max(xs) + width if width > 0 and p["mark"] in ("bars", "steps") else max(xs))

    line = 5 * s + 2 * s                                                # a line of text and the space under it
    names = [_shown(label) for label, _ in rows]
    legend: list[tuple[int, int]] = []                                  # where each name of the legend goes
    top = 0
    if p["legend"]:
        x = 0
        for t in names:
            need = 7 * s + text_width(t, s) + 4 * s
            if x and x + need > w:
                x, top = 0, top + line
            legend.append((x, top))
            x += need
        top += line
    room = h - top - line - 2 * s
    n = max(2, min(10, room // (3 * line)))
    if log:
        ks = range(-int(fm.floor(-y_lo)), int(fm.floor(y_hi)) + 1)
        every = max(1, (len(ks) + n - 1) // n)
        y_ticks = [(float(k), decimal(1, k)) for k in ks if k % every == 0]
    else:
        y_ticks = number_ticks(y_lo, y_hi, n)
    left = max([text_width(t, s) for _, t in y_ticks] + [0]) + 3 * s
    x0, x1, y0, y1 = left, w - 1 - s, top + 2 * s, h - 1 - line - 2 * s
    if x1 - x0 < 15 or y1 - y0 < 15:
        raise ValueError(f"no room for the chart in {w} × {h} pixels at text_size {s}: give a larger size")
    px = lambda v: x0 + int(fm.floor((v - x_lo) / (x_hi - x_lo) * (x1 - x0) + 0.5))   # noqa: E731
    py = lambda v: y1 - int(fm.floor((up(v) - y_lo) / (y_hi - y_lo) * (y1 - y0) + 0.5))   # noqa: E731

    cv = Canvas(w, h, pal)
    if p["background"]:
        cv.rect(0, 0, w - 1, h - 1, pal.ramp(p["background"])[0])
    axis_ramp, ink = pal.ramp(p["axis_ramp"]), pal.ramp(p["text_ramp"])[0]
    dark = p["background"] == "ink"                                     # the grid stays close to what is behind it
    grid, axis = axis_ramp[min(1, len(axis_ramp) - 1) if dark else max(0, len(axis_ramp) - 2)], axis_ramp[len(axis_ramp) // 2]
    for v, t in y_ticks:
        y = y1 - int(fm.floor((v - y_lo) / (y_hi - y_lo) * (y1 - y0) + 0.5))
        if p["grid"]:
            cv.rect(x0, y, x1, y, grid)
        _text(cv, x0 - 2 * s - text_width(t, s), min(max(y - 2 * s, 0), h - 5 * s), t, s, ink)
    for v, t in fitting_ticks(time_ticks if got["time"] else number_ticks, x_lo, x_hi, x1 - x0 + 1, s):
        x = px(v)
        if p["grid"]:
            cv.rect(x, y0, x, y1, grid)
        cv.rect(x, y1, x, y1 + s, axis)
        tw = text_width(t, s)
        _text(cv, min(max(x - tw // 2, 0), w - tw), y1 + 2 * s + 1, t, s, ink)
    ramp = pal.ramp(p["ramp"])
    colours = [ramp[i * len(ramp) // len(rows)] for i in range(len(rows))]
    for i, (label, pts) in enumerate(rows):
        _draw(cv, p["mark"], [(px(x), py(v), px(x + width)) for x, v in pts], colours[i], i, len(rows),
              min(max(py(0.0), y0), y1) if not log else y1, p["marker"], width > 0)
    cv.rect(x0, y0, x0, y1, axis)
    cv.rect(x0, y1, x1, y1, axis)
    mark = pal.ramp(p["limit_ramp"])[0]
    for v in limits:
        y = py(v)
        for x in range(x0 + 1, x1 + 1, 6):
            cv.rect(x, y, min(x + 3, x1), y, mark)
    for (x, y), t, c in zip(legend, names, colours):
        cv.rect(x, y, x + 5 * s - 1, y + 5 * s - 1, c)
        _text(cv, x + 7 * s, y, t, s, ink)
    return cv


def _draw(cv, mark: str, pts, c: int, i: int, n: int, base: int, r: int, binned: bool) -> None:
    """One series: pts are (x, y, x of the end of the interval) in pixels; series i of n, bars from the row `base`."""
    if mark == "bars":
        for x, y, end in pts:
            span = max(1, end - x) if binned else 1
            a, b = x + span * i // n, x + span * (i + 1) // n - 1
            b = b - 1 if span >= 4 * n and i == n - 1 else b                # a gap between intervals
            cv.rect(a, min(y, base), max(a, b), max(y, base), c)
        return
    if mark == "points":
        for x, y, _ in pts:
            cv.rect(x - r, y - r, x + r, y + r, c)
        return
    before = None
    for x, y, end in pts:
        if before is None:
            cv.rect(x, y, x, y, c)
        elif mark == "line":
            _line(cv, before[0], before[1], x, y, c)
        else:
            _line(cv, before[0], before[1], x, before[1], c)
            _line(cv, x, before[1], x, y, c)
        if mark == "steps" and binned:
            _line(cv, x, y, end, y, c)
        before = (end if mark == "steps" and binned else x, y)
