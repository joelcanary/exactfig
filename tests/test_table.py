"""Tables: reading records, conditions, times, the chart data.table, against independent facts."""
import datetime
import os
import random
import sys
import tempfile
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(__file__), ".."))
from exactfig import registry  # noqa: E402
from exactfig.data import io, values as V  # noqa: E402
from exactfig.forge import table as T  # noqa: E402
from exactfig.pixel.palette import get as palette  # noqa: E402


class Case(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dir = tmp.name

    def load(self, text, name="t.csv", shape="table", fmt=None):
        path = os.path.join(self.dir, name)
        with open(path, "wb") as fh:
            fh.write(text if isinstance(text, bytes) else text.encode())
        return io.load(path, shape, fmt)


class Values(unittest.TestCase):
    def test_moments_agree_with_datetime(self):
        rng = random.Random(1)
        for _ in range(3000):
            zone = datetime.timezone(datetime.timedelta(minutes=rng.randrange(-1439, 1440)))
            t = datetime.datetime(rng.randrange(1, 9999), rng.randrange(1, 13), rng.randrange(1, 29), rng.randrange(24),
                                  rng.randrange(60), rng.randrange(60), tzinfo=zone)
            self.assertEqual(V.moment(t.isoformat()), t.timestamp(), t)
        epoch = datetime.date(1970, 1, 1).toordinal()
        for n in range(-700_000, 2_900_000, 997):
            d = datetime.date.fromordinal(n + epoch)
            self.assertEqual((V.date(n), V.days(d.year, d.month, d.day)), ((d.year, d.month, d.day), n))

    def test_what_is_not_a_time(self):
        for t in ("2026-02-29", "2026-13-01", "2026-1-1", "2026-01-01T24:00", "2026-01-01T10:60", "today", "",
                  "2026-01-01T10:00+25:00", "２026-01-01"):
            self.assertIsNone(V.moment(t), t)
        self.assertEqual(V.moment("2024-02-29T00:00:00.5Z"), V.moment("2024-02-29") + 0.5)

    def test_matches(self):
        for cell, op, want, yes in (("10", ">", "9", True), ("10", "=", "10.0", True), ("a", "=", "a", True),
                                    ("a", "<", "b", False), ("/login?x", "~", "login", True), ("", "=", "", True),
                                    ("2026-01-02", ">=", "2026-01-01T12:00:00Z", True), ("x", ">", "3", False),
                                    ("nan", "=", "nan", True), ("5", "!=", "5", False)):
            self.assertIs(V.matches(cell, op, want), yes, (cell, op, want))

    def test_conditions(self):
        self.assertEqual([c[1:] for c in V.conditions("a>=1; b = x y ;; c!=2;d~e=f", "where")],
                         [("a", ">=", "1"), ("b", "=", "x y"), ("c", "!=", "2"), ("d", "~", "e=f")])
        for bad in ("a", "=3"):
            with self.assertRaisesRegex(ValueError, "write name op value"):
                V.conditions(bad, "where")


class Reading(Case):
    def test_csv_agrees_with_the_csv_module(self):
        import csv
        import io as stdio
        rng = random.Random(2)
        for sep in ",;\t|":
            rows = [["".join(rng.choice('ab "\n' + sep) for _ in range(rng.randrange(6))).strip() + "z" for _ in range(3)]
                    for _ in range(60)]
            buf = stdio.StringIO()
            csv.writer(buf, delimiter=sep, lineterminator="\n").writerows([["p", "q", "r"]] + rows)
            got = self.load(buf.getvalue())
            self.assertEqual((got.columns, got.rows), (["p", "q", "r"], rows))

    def test_jsonl(self):
        t = self.load('{"a": 1, "b": "x"}\n\n{"c": null, "a": 2.5, "d": true}\n', "t.jsonl")
        self.assertEqual((t.columns, t.rows), (["a", "b", "c", "d"], [["1", "x", "", ""], ["2.5", "", "", "true"]]))
        self.assertEqual(t.describe(), {"rows": 2, "columns": 4})

    def test_refusals(self):
        for text, name, why in (("a,b\n1\n", "t.csv", "1 cells, the header names 2"), ("a,b\n", "t.csv", "at least one record"),
                                ("a,a\n1,2\n", "t.csv", "two columns"), ('a,b\n"x,2\n', "t.csv", "never closed"),
                                ('a,b\n"x"y,2\n', "t.csv", "after the closing quote"), ("a,\n1,2\n", "t.csv", "column name"),
                                ("[1]\n", "t.jsonl", "a record is a JSON object"), ('{"a": [1]}\n', "t.jsonl", "flat"),
                                ("\n", "t.jsonl", "no records")):
            with self.assertRaisesRegex(io.DataError, why):
                self.load(text, name)

    def test_quoted_cells_over_many_lines_take_linear_time(self):
        body = '""\n' * 100_000
        t = self.load('a,b\n"' + body + '",1\n')
        self.assertEqual(len(t.rows[0][0]), 200_000)
        with self.assertRaisesRegex(io.DataError, "more than 256 cells"):
            self.load("a,b\n" + '"x\n",' * 5000 + "1\n")

    def test_blank_separated_and_comments(self):
        t = self.load("# made by hand\nt  v\n1 2\n# more\n3 4\n", "t.dat")
        self.assertEqual((t.columns, t.rows), (["t", "v"], [["1", "2"], ["3", "4"]]))


class Chart(Case):
    LOG = "time,host,ms\n" + "".join(f"2026-01-01T00:{m:02d}:00Z,{'ab'[m % 2]},{m}\n" for m in range(60))

    def series(self, text, **p):
        return T.series(self.load(text), registry.get("data.table").resolve(p))

    def draw(self, text, w=300, h=160, **p):
        return T.table("s", palette("sci"), w, h, registry.get("data.table").resolve(p), self.load(text))

    def test_filter_group_and_aggregate(self):
        got = self.series(self.LOG, where="ms>=10; host=a", x="time", y="ms", bin=600, agg="sum")
        t0 = V.moment("2026-01-01")
        self.assertEqual(got["series"], [("ms", [(t0 + 600 * k, float(sum(range(10 * k, 10 * k + 10, 2)))) for k in range(1, 6)])])
        self.assertEqual((got["rows"], got["time"]), (25, True))

    def test_counts_include_the_empty_intervals(self):
        got = self.series("t\n0\n1\n35\n", x="t", bin=10, agg="count")
        self.assertEqual(got["series"], [("records", [(0.0, 2.0), (10.0, 0.0), (20.0, 0.0), (30.0, 1.0)])])

    def test_gaps_and_order(self):
        got = self.series("t,v,w\n3,1,\n1,2,5\n2,NA,6\n", x="t", y="v, w")
        self.assertEqual(got["series"], [("v", [(1.0, 2.0), (3.0, 1.0)]), ("w", [(1.0, 5.0), (2.0, 6.0)])])

    def test_claims(self):
        ok = "rows=60; max(ms)=59; min(ms)<=0; mean(ms)=29.5; count(ms)=60; sum(ms)=1770; first(ms)=0; last(ms)!=0"
        self.assertEqual(len(self.series(self.LOG, y="ms", claims=ok)["claims"]), 8)
        for claim, why in (("max(ms)<59", "is false: the value is 59.0"), ("max(x)<1", "is not known here"),
                           ("max(ms)~5", "compare with a number"), ("rows>60", "is false: the value is 60")):
            with self.assertRaisesRegex(ValueError, why.replace("(", r"\(").replace(")", r"\)")):
                self.series(self.LOG, y="ms", claims=claim)

    def test_refusals(self):
        for p, why in (({"y": "zz"}, "no column 'zz'"), ({"y": "host"}, "is not a number"), ({}, "y names no column"),
                       ({"y": "ms", "x": "host"}, "ISO 8601"), ({"y": "ms", "where": "ms>99"}, "nothing to draw"),
                       ({"y": "ms", "by": "ms"}, "more than 8"), ({"y": "ms,ms"}, "twice"),
                       ({"y": "ms", "by": "nope"}, "no column 'nope'"), ({"y": "ms,time", "by": "host"}, "single y")):
            with self.assertRaisesRegex(ValueError, why):
                self.series(self.LOG, **p)
        with self.assertRaisesRegex(ValueError, "above 0"):
            self.draw(self.LOG, y="ms", scale="log")
        with self.assertRaisesRegex(ValueError, "no room"):
            self.draw(self.LOG, w=20, h=20, y="ms")

    def test_a_bar_is_as_tall_as_its_value(self):
        cv = self.draw("t,v\n0,1\n1,2\n2,4\n", x="t", y="v", bin=1, mark="bars", grid=False, legend=False, h=211)
        c = palette("sci").ramp("cat")[0]
        tall = [sum(cv.get(x, y) == c for y in range(cv.h)) for x in range(cv.w)]
        heights = sorted({t for t in tall if t})
        self.assertEqual(len(heights), 3)
        self.assertAlmostEqual(heights[1] / heights[2], 0.5, delta=0.01)
        self.assertAlmostEqual(heights[0] / heights[2], 0.25, delta=0.01)

    def test_every_mark_scale_and_size_draws(self):
        for mark in ("line", "steps", "bars", "points"):
            for scale in ("linear", "log"):
                for b in (0, 300):
                    for size in ((90, 60), (640, 300)):
                        cv = self.draw(self.LOG, *size, where="ms>0", x="time", y="ms", by="host", bin=b, mark=mark,
                                       scale=scale, limits="20,30")
                        self.assertGreater(len(cv.mask()), 100)

    def test_names_outside_the_font_are_drawn_as_question_marks(self):
        self.draw("día,año\n1,2\n2,3\n", x="día", y="año")

    def test_a_single_value(self):
        self.draw("v\n7\n", y="v")


class Ticks(unittest.TestCase):
    def test_decimal(self):
        for n, k, t in ((0, 5, "0"), (15, 2, "1500"), (25, -2, "0.25"), (-5, -1, "-0.5"), (100, -2, "1"), (3, 12, "3E12"),
                        (3, -9, "3E-9"), (123, -5, "0.00123")):
            self.assertEqual(T.decimal(n, k), t)

    def test_labels_are_the_values_of_their_marks(self):
        rng = random.Random(3)
        for _ in range(2000):
            lo = rng.uniform(-1, 1) * 10.0 ** rng.randrange(-8, 9)
            hi = lo + rng.random() * 10.0 ** rng.randrange(-6, 9)
            if lo < hi:
                ticks = T.number_ticks(lo, hi, 6)
                self.assertLessEqual(len(ticks), 7)
                for v, t in ticks:
                    self.assertAlmostEqual(float(t), v, delta=abs(v) * 1e-12)

    def test_time_marks(self):
        t0 = V.moment("2026-03-01")
        self.assertEqual([t for _, t in T.time_ticks(t0, t0 + 7200, 4)], ["00:00", "00:30", "01:00", "01:30", "02:00"])
        self.assertEqual(T.time_ticks(t0 - 86400, t0 + 86400, 2)[0][1], "2026-02-28")
        self.assertEqual(T.time_ticks(t0 - 3600, t0 + 3600, 2)[1][1], "03-01 00:00")


if __name__ == "__main__":
    unittest.main()
