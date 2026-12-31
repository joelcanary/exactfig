"""
Readers of exact number files: triangles, points on curves, b-files and Pratt certificates / números exactos.
"""
from __future__ import annotations

import re
from dataclasses import dataclass

from ..jsontext import MAX_DIGITS
from .common import DataError, read_text

MAX_CURVE_POINTS = 8
MAX_CURVES = 64
MAX_TERMS = 100_000
_RATIONAL = re.compile(r"-?[0-9]+(/[0-9]+)?")


def _rational(tok: str, where: str):
    """An exact rational from '12', '-3' or 'p/q' (no decimals: they would not be exact)."""
    from fractions import Fraction
    t = tok.strip()
    num, sep, den = t.partition("/")
    if not _RATIONAL.fullmatch(t) or len(t) > MAX_DIGITS:
        raise DataError(f"{where}: {ascii(tok)} is not an integer or a fraction p/q")
    if sep and int(den) == 0:
        raise DataError(f"{where}: {ascii(tok)} has a zero denominator")
    return Fraction(int(num), int(den) if sep else 1)


@dataclass
class Triangles:
    """Right triangles in file order: (n, a, b, c) with exact fractions (legs a, b, hypotenuse c, stated area n)."""
    triangles: list

    def __len__(self):
        return len(self.triangles)

    def describe(self) -> dict:
        return {"triangles": len(self.triangles), "n": [str(t[0]) for t in self.triangles[:8]]}


def read_triangles(path: str) -> Triangles:
    """One triangle per line: `n a b c` (integers or fractions p/q)."""
    out = []
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        toks = line.split()
        where = f"{path}, line {k}"
        if len(toks) != 4:
            raise DataError(f"{where}: a triangle is 'n a b c' (4 numbers), found {len(toks)}")
        out.append(tuple(_rational(t, where) for t in toks))
        if len(out) > MAX_TERMS:
            raise DataError(f"{path}: more than {MAX_TERMS} triangles")
    if not out:
        raise DataError(f"{path}: no triangle")
    return Triangles(out)


@dataclass
class Curves:
    """Congruent-number curves in file order: (n, [(x, y), …]) with exact fractions."""
    curves: list

    def __len__(self):
        return len(self.curves)

    def describe(self) -> dict:
        return {"curves": len(self.curves), "n": [str(c[0]) for c in self.curves[:8]],
                "points": [len(c[1]) for c in self.curves[:8]]}


def read_ecpoints(path: str) -> Curves:
    """One curve per line: `n x1 y1 x2 y2 …` (integers or fractions p/q), 1 to MAX_CURVE_POINTS points."""
    out = []
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        toks = line.split()
        where = f"{path}, line {k}"
        if len(toks) < 3 or len(toks) % 2 == 0:
            raise DataError(f"{where}: a curve is 'n x1 y1 x2 y2 …' (n and then pairs), found {len(toks)} numbers")
        if (len(toks) - 1) // 2 > MAX_CURVE_POINTS:
            raise DataError(f"{where}: more than {MAX_CURVE_POINTS} points on one curve")
        v = [_rational(t, where) for t in toks]
        out.append((v[0], [(v[i], v[i + 1]) for i in range(1, len(v), 2)]))
        if len(out) > MAX_CURVES:
            raise DataError(f"{path}: more than {MAX_CURVES} curves")
    if not out:
        raise DataError(f"{path}: no curve")
    return Curves(out)


@dataclass
class Sequence:
    """Terms (n, a(n)) of an integer sequence, n consecutive."""
    terms: list

    def __len__(self):
        return len(self.terms)

    def describe(self) -> dict:
        return {"terms": len(self.terms), "n": [self.terms[0][0], self.terms[-1][0]]}


_BFILE_INT = re.compile(r"-?[0-9]+")
MAX_INDEX_DIGITS = 18          # an index fits in 64 bits


def read_bfile(path: str) -> Sequence:
    """An OEIS b-file: `n a(n)` per line, consecutive n; `#` lines and blank lines are skipped."""
    out = []
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] == "#":
            continue
        toks = line.split()
        where = f"{path}, line {k}"
        if len(toks) != 2 or not all(_BFILE_INT.fullmatch(t) for t in toks):   # lstrip("-") let "--2" through
            raise DataError(f"{where}: a b-file line is 'n a(n)', two integers")
        if len(toks[1]) > MAX_DIGITS:
            raise DataError(f"{where}: a term of more than {MAX_DIGITS} digits")
        if len(toks[0].lstrip("-")) > MAX_INDEX_DIGITS:
            raise DataError(f"{where}: an index of more than {MAX_INDEX_DIGITS} digits")
        n, v = int(toks[0]), int(toks[1])
        if out and n != out[-1][0] + 1:
            raise DataError(f"{where}: index {n} after {out[-1][0]}; a b-file lists consecutive indices")
        out.append((n, v))
        if len(out) > MAX_TERMS:
            raise DataError(f"{path}: more than {MAX_TERMS} terms")
    if not out:
        raise DataError(f"{path}: no terms")
    return Sequence(out)


@dataclass
class Pratt:
    """A Pratt certificate in file order: (p, g, [(q, e), ...]) per line; g is 0 on the line of the prime 2."""
    nodes: list

    def __len__(self):
        return len(self.nodes)

    def describe(self) -> dict:
        root = str(self.nodes[0][0])
        return {"primes": len(self.nodes), "root": root if len(root) <= 40 else root[:18] + "…" + root[-18:],
                "digits": len(root)}


def _natural(tok: str, where: str, what: str) -> int:
    if not (tok.isdigit() and tok.isascii()) or len(tok) > MAX_DIGITS:
        raise DataError(f"{where}: {what} {ascii(tok[:40])} is not a natural number of at most {MAX_DIGITS} digits")
    return int(tok)


def read_pratt(path: str) -> Pratt:
    """One prime per line: `p g q1^e1 q2^e2 …` (the factorisation of p − 1); `2` alone; the first line is the root."""
    out, seen = [], {}
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        where = f"{path}, line {k}"
        toks = line.split()
        p = _natural(toks[0], where, "the prime")
        if p in seen:
            raise DataError(f"{where}: {p} already has a line (line {seen[p]})")
        seen[p] = k
        if p == 2:
            if len(toks) != 1:
                raise DataError(f"{where}: the line of 2 is just '2' (2 needs no witness)")
            out.append((2, 0, []))
            continue
        if len(toks) < 3:
            raise DataError(f"{where}: a line is 'p g q1^e1 …': the prime, a witness and the factors of p − 1")
        g = _natural(toks[1], where, "the witness")
        fac = []
        for t in toks[2:]:
            q, hat, e = t.partition("^")
            fac.append((_natural(q, where, "the factor"), _natural(e, where, "the exponent") if hat else 1))
        if len(fac) > 4096:
            raise DataError(f"{where}: more than 4096 factors")
        out.append((p, g, fac))
        if len(out) > MAX_TERMS:
            raise DataError(f"{path}: more than {MAX_TERMS} lines")
    if not out:
        raise DataError(f"{path}: no prime")
    return Pratt(out)
