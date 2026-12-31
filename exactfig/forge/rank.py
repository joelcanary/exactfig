"""
Lower bounds for the rank of the congruent-number curves, checked before they are drawn / cotas inferiores del rango.

For a positive integer n, the curve E_n : y² = x³ − n²x has rank r ≥ 1 exactly when n is a congruent number. Its
torsion is the four points O, (0, 0), (n, 0) and (−n, 0). k rational points P_1 … P_k prove r ≥ k with a certificate that
anyone can check in exact fractions:

  on the curve     y² = x³ − n²x for each point, and y ≠ 0 (a point with y ≠ 0 has infinite order: the torsion is the
                   four points above)
  outside 2E       for every non-empty choice of points and every torsion point t, the point R = Σ P_i (over the
                   choice) + t is not twice a rational point. If R = (x, y) = 2S with y ≠ 0, then x, x − n and x + n are
                   all squares of rationals; so one of the three that is not a square is enough. Its witness is its
                   sign (a negative number is not a square) or an odd prime p such that u·v is not a square modulo p,
                   where the number is u/v in lowest terms (Euler's criterion: (u·v)^((p−1)/2) ≡ −1 mod p).

When the (2^k − 1) · 4 points R all have a witness, the classes of P_1 … P_k in E(Q) / (2E(Q) + torsion) are independent
over F_2, and since E(Q) / torsion ≅ Z^r, that group is (Z/2)^r: so r ≥ k. Both facts used here, the torsion of E_n and
the doubling criterion, are proved in Lean 4 in the repository joelcanary/congruent-number-curves-lean (registered in
Palomar as PALOMAR-2026-12-04-000045), together with this independence argument. That is a lower bound. With `exact` the
upper bound is computed too, by complete 2-descent (forge/descent.py), and the curve is refused unless the two meet: only then
is the rank written with `=`.

exactfig searches the witnesses itself (they are cheap: a sign, or the first prime up to `max_prime` that works) and
refuses, naming the point and the combination, when a point is off the curve, when a combination lands on a torsion
point or in 2E (every coordinate a square), or when no witness is found below `max_prime`. Each curve is drawn as a
table: one row per combination of points, one column per torsion point, each cell coloured by the coordinate that is not
a square (x, x − n or x + n) with its witness written in it.
"""
from __future__ import annotations

import math
from fractions import Fraction

from ..pixel.canvas import Canvas
from .annotate import _text, text_width
from .descent import selmer_bound
from .triangle import check_squarefree

COORDS = ("x", "x-n", "x+n")
NAMES = {"x": "X", "x-n": "X-N", "x+n": "X+N"}


def on_curve(P, n) -> bool:
    x, y = P
    return y * y == x * x * x - n * n * x


def add(P, Q, n):
    """P + Q on y² = x³ − n²x, in exact fractions; None is the point at infinity O."""
    if P is None:
        return Q
    if Q is None:
        return P
    (x1, y1), (x2, y2) = P, Q
    if x1 == x2:
        if y1 + y2 == 0:
            return None
        m = (3 * x1 * x1 - n * n) / (2 * y1)
    else:
        m = (y2 - y1) / (x2 - x1)
    x3 = m * m - x1 - x2
    return (x3, m * (x1 - x3) - y1)


def torsion(n):
    z = Fraction(0)
    return [None, (z, z), (Fraction(n), z), (Fraction(-n), z)]


TORSION_NAMES = ("+O", "+(0,0)", "+(N,0)", "+(-N,0)")


def odd_primes(limit: int):
    sieve = bytearray([1]) * (limit + 1)
    sieve[0:2] = b"\x00\x00"
    for i in range(2, math.isqrt(limit) + 1):
        if sieve[i]:
            sieve[i * i::i] = bytearray(len(sieve[i * i::i]))
    return [p for p in range(3, limit + 1) if sieve[p]]


def witness(q: Fraction, primes):
    """Why the rational q is not a square: ("sign", None) when q < 0, ("prime", p) for the first odd prime p in `primes`
    with u·v a non-residue mod p (q = u/v in lowest terms); ("square", None) when q is a square; None if no witness."""
    if q < 0:
        return ("sign", None)
    m = q.numerator * q.denominator
    r = math.isqrt(m)
    if r * r == m:
        return ("square", None)
    for p in primes:
        a = m % p
        if a and pow(a, (p - 1) // 2, p) == p - 1:
            return ("prime", p)
    return None


def combinations(k: int):
    """The non-empty choices of k points, as tuples of 0/1, by number of points then in order: P1, P2, P1+P2, …"""
    out = []
    for mask in range(1, 1 << k):
        out.append(tuple((mask >> i) & 1 for i in range(k)))
    out.sort(key=lambda e: (sum(e), [-b for b in e]))
    return out


def label(eps) -> str:
    return "+".join(f"P{i + 1}" for i, b in enumerate(eps) if b)


def check(curves, p) -> dict:
    """Check every curve (see the module); return the counts and, per curve, the table of witnesses."""
    if p["curves"] and len(curves) != p["curves"]:
        raise ValueError(f"{len(curves)} curves in the file, the recipe states {p['curves']}")
    primes = odd_primes(p["max_prime"])
    seen, tables, used, spent = {}, [], 0, [0]
    for c, (n, pts) in enumerate(curves, 1):
        where = f"curve {c} (n = {n})"
        if n.denominator != 1 or n < 1:
            raise ValueError(f"{where}: n must be a positive integer")
        n = int(n)
        if p["squarefree"]:
            check_squarefree(n, where, spent)
        if n in seen:
            raise ValueError(f"{where}: n = {n} already appears as curve {seen[n]}")
        seen[n] = c
        if p["rank"] and len(pts) != p["rank"]:
            raise ValueError(f"{where}: {len(pts)} points, the recipe states rank ≥ {p['rank']} (one point per unit)")
        for i, P in enumerate(pts, 1):
            if not on_curve(P, n):
                x, y = P
                raise ValueError(f"{where}: P{i} is not on y² = x³ − n²x: y² − (x³ − n²x) = "
                                 f"{y * y - (x * x * x - n * n * x)}")
            if P[1] == 0:
                raise ValueError(f"{where}: P{i} has y = 0, a torsion point: it proves nothing about the rank")
        rows = []
        for eps in combinations(len(pts)):
            base = None
            for b, P in zip(eps, pts):
                if b:
                    base = add(base, P, n)
            cells = []
            for t, tname in zip(torsion(n), TORSION_NAMES):
                R = add(base, t, n)
                at = f"{where}: {label(eps)}{tname.upper().replace('N', str(n))}"
                if R is None or R[1] == 0:
                    raise ValueError(f"{at} is a torsion point: the points are not independent")
                found = None
                squares = 0
                for name, e in zip(COORDS, (0, n, -n)):
                    w = witness(R[0] - e, primes)
                    if w and w[0] == "square":
                        squares += 1
                    elif w:
                        found = (name, w)
                        break
                if found is None:
                    if squares == 3:
                        raise ValueError(f"{at} has x, x − n and x + n all squares (x = {R[0]}): it may be twice a "
                                         f"point, and the points do not prove rank ≥ {len(pts)}")
                    raise ValueError(f"{at}: no witness up to max_prime = {p['max_prime']} that x, x − n or x + n is "
                                     f"not a square (x = {R[0]}); give a larger max_prime")
                if found[1][0] == "prime":
                    used = max(used, found[1][1])
                cells.append(found)
            rows.append((label(eps), cells))
        if p["exact"]:
            try:
                bound = selmer_bound(n)
            except ValueError as e:
                raise ValueError(f"{where}: {e}") from None
            if bound != len(pts):
                raise ValueError(f"{where}: the points prove rank ≥ {len(pts)} and the 2-descent rank ≤ {bound}: they do "
                                 f"not settle the exact rank")
        tables.append((n, len(pts), rows))
    return {"curves": len(curves), "combinations": sum(len(r) * 4 for _, _, r in tables), "largest_prime": used,
            "tables": tables}


def _cell_text(found) -> str:
    name, (kind, prime) = found
    return f"{NAMES[name]}{'<0' if kind == 'sign' else ':' + str(prime)}"


def layout(tables, p) -> dict:
    s = p["text_size"]
    pad = s + 1
    tw = lambda t: text_width(t, s)  # noqa: E731
    ch = 5 * s + 2 * pad
    blocks = []
    for n, k, rows in tables:
        title = f"N = {n}   RANK {'=' if p['exact'] else '>='} {k}"
        colw = [max([tw(TORSION_NAMES[j].upper())] + [tw(_cell_text(cells[j])) for _, cells in rows]) + 2 * pad
                for j in range(4)]
        labw = max([tw(lab) for lab, _ in rows]) + 2 * pad
        width = max(labw + sum(c + 1 for c in colw), tw(title))
        height = (ch + 1) * (len(rows) + 2) - 1
        blocks.append({"title": title, "colw": colw, "labw": labw, "width": width, "height": height})
    gap = 3 * ch // 2
    return {"s": s, "pad": pad, "ch": ch, "blocks": blocks, "gap": gap,
            "width": max(b["width"] for b in blocks),
            "height": sum(b["height"] for b in blocks) + gap * (len(blocks) - 1)}


def rank(seed, pal, w, h, p, data) -> Canvas:
    """Generator data.rank: check (see the module), then one table per curve, stacked, and the legend underneath."""
    tables = check(data.curves, p)["tables"]
    L = layout(tables, p)
    s, pad, ch = L["s"], L["pad"], L["ch"]
    legw = sum(5 * s + 2 * s + text_width(NAMES[c], s) for c in COORDS) + 8 * s if p["legend"] else 0
    width = max(L["width"], legw)
    height = L["height"] + ((ch + 1) if p["legend"] else 0)
    if width > w or height > h:
        raise ValueError(f"the tables need {width} × {height} pixels at text_size {s}; give a larger size or a smaller "
                         f"text_size")
    ramp = pal.ramp(p["ramp"])
    colour = {c: ramp[i * len(ramp) // len(COORDS)] for i, c in enumerate(COORDS)}
    ink = pal.ramp(p["text_ramp"])[0]
    lab = pal.ramp(p["label_ramp"])[0]
    cv = Canvas(w, h, pal)
    if p["background"]:
        cv.rect(0, 0, w - 1, h - 1, pal.ramp(p["background"])[0])
    ox, y = (w - width) // 2, (h - height) // 2
    for (n, k, rows), B in zip(tables, L["blocks"]):
        _text(cv, ox + pad, y + pad, B["title"], s, lab)
        y += ch + 1
        xs, x = [], ox + B["labw"] + 1
        for cw in B["colw"]:
            xs.append(x)
            x += cw + 1
        for j in range(4):
            t = TORSION_NAMES[j].upper()
            _text(cv, xs[j] + (B["colw"][j] - text_width(t, s)) // 2, y + pad, t, s, lab)
        for name, cells in rows:
            y += ch + 1
            _text(cv, ox + pad, y + pad, name, s, lab)
            for j, found in enumerate(cells):
                cw = B["colw"][j]
                cv.rect(xs[j], y, xs[j] + cw - 1, y + ch - 1, colour[found[0]])
                t = _cell_text(found)
                _text(cv, xs[j] + (cw - text_width(t, s)) // 2, y + pad, t, s, ink)
        y += ch + 1 + L["gap"]
    if p["legend"]:
        y = (h - height) // 2 + L["height"] + 1 + pad
        x = ox
        for c in COORDS:
            cv.rect(x, y, x + 5 * s - 1, y + 5 * s - 1, colour[c])
            x += 5 * s + 2 * s
            _text(cv, x, y, NAMES[c], s, lab)
            x += text_width(NAMES[c], s) + 4 * s
    return cv
