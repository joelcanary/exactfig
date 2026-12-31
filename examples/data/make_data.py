"""
Make the example datasets in gallery/data, deterministically, from published formulas.

  franke-halton-256.csv   Franke's function (R. Franke, 1979, the standard test of scattered-data interpolation) at the
                          first 256 points of the Halton sequence in bases 2 and 3 on [0, 1]²; columns x, y, value
  plate-129.npy           steady temperature of a unit square plate whose top edge is held at sin(πx) and the other three
                          at 0: the exact solution of Laplace's equation, u(x, y) = sin(πx) · sinh(πy) / sinh(π), on a
                          129 × 129 grid (row 0 is y = 1), float64
  dem-192.pgm             a synthetic elevation model: four Gaussian massifs and fractal (fBm) detail on a
                          192 × 192 grid of 60 m cells, as a 16-bit greymap: elevation in metres = value × 2000 / 65535
  instances-demo.json     a synthetic segmentation scene of 160 × 120 pixels: six thick curves (filament-like) as the
                          ground truth and six predicted instances (four close matches, one too short to reach
                          IoU > 1/2, one with nothing under it, one curve missed), every mask in compressed COCO RLE;
                          integer geometry only, so every platform writes the same bytes
  congruent-ranks.ecpoints  rational points on y² = x³ − n²x for n = 34, 41 (rank ≥ 2) and 1254 (rank ≥ 3), found by a
                          search over x = a/d² (d ≤ 5) and chosen one by one while every sum with the torsion keeps a
                          witness that it is not twice a point (the check of data.rank); the bounds are those of the
                          Lean repository joelcanary/congruent-number-curves-lean (Palomar PALOMAR-2026-12-04-000045)
  testcard-480x320.png    a true-colour test card for image conversion: an OKLCh colour wheel (hue = angle, lightness
                          = radius), grey, red, green and blue ramps, and two shapes with anti-aliased edges (RGBA, 8 bits)

Run from the repository root:  python examples/data/make_data.py [OUT_DIR]   (default gallery/data)
The test suite regenerates them and checks every byte.
"""
from __future__ import annotations

import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", ".."))

from exactfig import fmath as fm  # noqa: E402
from exactfig.data.io import rle_string_from_counts, write_npy, write_pgm  # noqa: E402
from exactfig.pixel import palette as PAL, png  # noqa: E402
from exactfig.pixel import pxmath as M  # noqa: E402
from exactfig.forge import rank as RK  # noqa: E402


def halton(i: int, base: int) -> float:
    f, r = 1.0, 0.0
    while i > 0:
        f /= base
        r += f * (i % base)
        i //= base
    return r


def franke(x: float, y: float) -> float:
    a = 9 * x - 2
    b = 9 * y - 2
    return (0.75 * fm.exp(-(a * a + b * b) / 4)
            + 0.75 * fm.exp(-((9 * x + 1) * (9 * x + 1)) / 49 - (9 * y + 1) / 10)
            + 0.5 * fm.exp(-((9 * x - 7) * (9 * x - 7) + (9 * y - 3) * (9 * y - 3)) / 4)
            - 0.2 * fm.exp(-((9 * x - 4) * (9 * x - 4)) - (9 * y - 7) * (9 * y - 7)))


def sinh(t: float) -> float:
    return (fm.exp(t) - fm.exp(-t)) / 2


def dem(x: float, y: float) -> float:
    """Elevation in [0, 1] at (x, y) ∈ [0, 1]²."""
    def hill(cx, cy, r, hgt):
        dx, dy = x - cx, y - cy
        return hgt * fm.exp(-(dx * dx + dy * dy) / (2 * r * r))
    base = (hill(0.30, 0.30, 0.13, 0.9) + hill(0.70, 0.62, 0.17, 0.75) + hill(0.55, 0.20, 0.08, 0.45)
            + hill(0.22, 0.78, 0.10, 0.35))
    return base + 0.06 * M.fbm(x * 9.0, y * 9.0, seed=7, octaves=5)


def testcard(w: int = 480, h: int = 320) -> bytes:
    """RGBA8 bytes of the test card."""
    out = bytearray()
    cx, cy, rmax = w * 0.36, h * 0.42, h * 0.40
    bars = h - 56
    for j in range(h):
        for i in range(w):
            x, y = i + 0.5, j + 0.5
            if y >= bars:                                     # four ramps, 14 px each
                k = int((y - bars) // 14)
                t = (x / w) * 255.0
                rgb = ((t, t, t), (t, 0.0, 0.0), (0.0, t, 0.0), (0.0, 0.0, t))[min(3, k)]
            else:
                dx, dy = x - cx, y - cy
                r = fm.sqrt(dx * dx + dy * dy) / rmax
                hue = fm.atan2(-dy, dx) * 180.0 / fm.pi % 360.0
                L = 0.86 - 0.45 * min(1.0, r)
                C = 0.13 * min(1.0, r * 1.6)
                rgb = PAL.oklab_to_rgb((L, C * fm.cos(fm.radians(hue)), C * fm.sin(fm.radians(hue))))
                # two shapes on the right, edges anti-aliased over one pixel by their signed distance
                for sd, col in ((M.sd_circle(x - w * 0.80, y - h * 0.28, 44.0), (250.0, 236.0, 120.0)),
                                (M.sd_box(x - w * 0.80, y - h * 0.66, 40.0, 26.0), (40.0, 60.0, 150.0))):
                    a = min(1.0, max(0.0, 0.5 - sd))
                    rgb = tuple(c * (1 - a) + q * a for c, q in zip(rgb, col))
            out += bytes(min(255, max(0, int(fm.floor(v + 0.5)))) for v in rgb) + b"\xff"
    return bytes(out)


def _curve(w, h, x0, y0, x1, y1, bend, r, t0=0, t1=64):
    """Pixels within distance r of the quadratic curve from (x0, y0) to (x1, y1) bulging by `bend` pixels sideways,
    sampled at t = t0..t1 of 64 steps; integer arithmetic only."""
    out = set()
    dx, dy = x1 - x0, y1 - y0
    L = max(1, abs(dx), abs(dy))
    for t in range(t0, t1 + 1):
        b = bend * 4 * t * (64 - t)                     # 4 t (1 − t) in 64ths², times bend: peak `bend` at t = 1/2
        cx = x0 + (dx * t) // 64 - (dy * b) // (4096 * L)
        cy = y0 + (dy * t) // 64 + (dx * b) // (4096 * L)
        for yy in range(cy - r, cy + r + 1):
            for xx in range(cx - r, cx + r + 1):
                if 0 <= xx < w and 0 <= yy < h and (xx - cx) * (xx - cx) + (yy - cy) * (yy - cy) <= r * r:
                    out.add((xx, yy))
    return out


def _rle(cells, w, h):
    """Compressed COCO RLE of a set of (x, y): runs down the columns, starting with background."""
    counts, run, cur = [], 0, 0
    for x in range(w):
        for y in range(h):
            v = 1 if (x, y) in cells else 0
            if v != cur:
                counts.append(run)
                run, cur = 0, v
            run += 1
    counts.append(run)
    return {"size": [h, w], "counts": rle_string_from_counts(counts)}


def instances_demo() -> str:
    w, h = 160, 120
    truth = [_curve(w, h, 10, 15, 70, 25, 8, 3), _curve(w, h, 95, 10, 150, 40, -10, 2),
             _curve(w, h, 15, 55, 40, 100, 6, 3), _curve(w, h, 60, 60, 120, 75, 12, 2),
             _curve(w, h, 130, 65, 145, 110, 5, 3), _curve(w, h, 60, 100, 110, 112, -4, 2)]
    pred = [_curve(w, h, 11, 16, 71, 26, 8, 3), _curve(w, h, 96, 11, 150, 41, -10, 2),
            _curve(w, h, 16, 56, 41, 100, 6, 2), _curve(w, h, 60, 61, 120, 76, 12, 2),
            _curve(w, h, 130, 65, 145, 110, 5, 3, 0, 24),          # only the first third: IoU below 1/2
            _curve(w, h, 75, 38, 85, 48, 0, 3)]                      # nothing under it: a false positive
    taken = set()                                                    # predictions must not overlap: earlier ones win
    for k, m in enumerate(pred):
        pred[k] = m - taken
        taken |= m
    obj = {"width": w, "height": h,
           "truth": [_rle(m, w, h) for m in truth], "prediction": [_rle(m, w, h) for m in pred],
           "meta": {"date": "synthetic", "panel": "single", "source": "examples/data/make_data.py"}}
    return json.dumps(obj, separators=(",", ":")) + "\n"


def curve_points(n: int, dmax: int, span: int):
    """Rational points (x, y), y > 0, on y² = x³ − n²x with x = a/d² in lowest terms, d ≤ dmax and −n < x < 0 or
    n < x ≤ n + span, in order of d, then of a."""
    from fractions import Fraction
    from math import gcd, isqrt
    out = []
    for d in range(1, dmax + 1):
        d2, d4 = d * d, d * d * d * d
        for a in list(range(-n * d2 + 1, 0)) + list(range(n * d2 + 1, (n + span) * d2 + 1)):
            if gcd(a, d) != 1:
                continue
            v = a * a * a - n * n * a * d4                  # y² · d⁶
            r = isqrt(v) if v > 0 else -1
            if r > 0 and r * r == v:
                out.append((Fraction(a, d2), Fraction(r, d2 * d)))
    return out


def rank_points(n: int, k: int, dmax: int = 5, span: int = 200):
    """k points of curve_points(n, …) chosen greedily: a point is kept when the points kept so far and it still pass
    the check of data.rank (every combination with the torsion has a witness that it is not twice a point)."""
    params = {"curves": 0, "rank": 0, "squarefree": True, "exact": False, "max_prime": 1000}
    kept = []
    for P in curve_points(n, dmax, span):
        try:
            RK.check([(n, kept + [P])], params)
        except ValueError:
            continue
        kept.append(P)
        if len(kept) == k:
            return kept
    raise ValueError(f"n = {n}: only {len(kept)} independent points found")


def congruent_ranks() -> str:
    lines = ["# Rational points on the congruent-number curves y^2 = x^3 - n^2 x: one curve per line, 'n x1 y1 x2 y2 ...'.",
             "# Made by examples/data/make_data.py (a search over x = a/d^2, points kept while they stay independent).",
             "# k points whose sums with the torsion are all outside 2E prove rank >= k; exactfig checks it before drawing."]
    for n, k in ((34, 2), (41, 2), (1254, 3)):
        lines.append(" ".join([str(n)] + [f"{c}" for P in rank_points(n, k) for c in P]))
    return "\n".join(lines) + "\n"


def exact_ranks() -> str:
    lines = ["# Points on y^2 = x^3 - n^2 x: as many independent ones as the 2-descent allows, so the rank is exact.",
             "# Made by examples/data/make_data.py; one curve per line, 'n x1 y1 x2 y2 ...'."]
    for n, k in ((5, 1), (6, 1), (41, 2), (1254, 3)):
        lines.append(" ".join([str(n)] + [f"{c}" for P in rank_points(n, k) for c in P]))
    return "\n".join(lines) + "\n"


def aes128(key: bytes):
    """AES-128 (FIPS 197): the function that encrypts one 16-byte block. For the example only: slow, and not constant-time."""
    def mul(a, b):
        out = 0
        while b:
            if b & 1:
                out ^= a
            a = a << 1 ^ (0x11b if a & 0x80 else 0)
            b >>= 1
        return out

    box = []
    for a in range(256):
        inv = next((b for b in range(256) if mul(a, b) == 1), 0)
        r = 0x63
        for k in range(5):
            r ^= (inv << k | inv >> (8 - k)) & 0xff
        box.append(r)
    keys = [list(key[i:i + 4]) for i in range(0, 16, 4)]
    rcon = 1
    for i in range(4, 44):
        t = keys[-1]
        if i % 4 == 0:
            t = [box[t[1]] ^ rcon, box[t[2]], box[t[3]], box[t[0]]]
            rcon = mul(rcon, 2)
        keys.append([a ^ b for a, b in zip(keys[i - 4], t)])
    rounds = [sum(keys[i:i + 4], []) for i in range(0, 44, 4)]
    two, three = [mul(a, 2) for a in range(256)], [mul(a, 3) for a in range(256)]

    def encrypt(block: bytes) -> bytes:
        s = [a ^ b for a, b in zip(block, rounds[0])]
        for r in range(1, 11):
            s = [box[s[(i + 4 * (i % 4)) % 16]] for i in range(16)]          # SubBytes and ShiftRows
            if r < 10:
                s = [two[s[c + i]] ^ three[s[c + (i + 1) % 4]] ^ s[c + (i + 2) % 4] ^ s[c + (i + 3) % 4]
                     for c in range(0, 16, 4) for i in range(4)]
            s = [a ^ b for a, b in zip(s, rounds[r])]
        return bytes(s)
    return encrypt


def ciphertexts() -> tuple[bytes, bytes]:
    """A 128 x 128 raster of a disc and a frame, one byte per pixel, encrypted with AES-128 and the key of FIPS 197
    appendix B: block by block (ECB), and with a counter (CTR, counter from 0)."""
    plain = bytes(255 if (x - 64) ** 2 + (y - 64) ** 2 < 1600 or min(x, y, 127 - x, 127 - y) < 8 else 0
                  for y in range(128) for x in range(128))
    enc = aes128(bytes.fromhex("2b7e151628aed2a6abf7158809cf4f3c"))
    blocks = [plain[i:i + 16] for i in range(0, len(plain), 16)]
    ecb = b"".join(enc(b) for b in blocks)
    ctr = b"".join(bytes(a ^ b for a, b in zip(block, enc(i.to_bytes(16, "big")))) for i, block in enumerate(blocks))
    return ecb, ctr


def request_log() -> str:
    """A synthetic log of a web service, six hours of it: one JSON object per request. From 03:00 to 03:40 one request in
    three fails. Integer arithmetic only, so the file is the same everywhere."""
    from datetime import datetime, timedelta, timezone
    start, state, t, out = datetime(2026, 1, 15, tzinfo=timezone.utc), 20260115, 0, []

    def rnd(n):
        nonlocal state
        state = (state * 6364136223846793005 + 1442695040888963407) % 2 ** 64
        return (state >> 33) % n
    while True:
        t += 5 + rnd(20)
        if t >= 6 * 3600:
            return "".join(out)
        down = 3 * 3600 <= t < 3 * 3600 + 2400
        status = (503 if rnd(3) == 0 else 200) if down else (404 if rnd(25) == 0 else 200)
        ms = 40 + rnd(60) + (300 + rnd(500) if status == 503 else 0)
        when = (start + timedelta(seconds=t)).strftime("%Y-%m-%dT%H:%M:%SZ")
        out.append(f'{{"time": "{when}", "path": "{("/", "/api", "/login")[rnd(3)]}", "status": {status}, "ms": {ms}}}\n')


def make(out_dir: str) -> list[str]:
    os.makedirs(out_dir, exist_ok=True)
    paths = []
    p = os.path.join(out_dir, "franke-halton-256.csv")
    with open(p, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("x,y,value\n")
        for i in range(1, 257):
            x, y = halton(i, 2), halton(i, 3)
            fh.write(f"{x!r},{y!r},{franke(x, y)!r}\n")
    paths.append(p)
    n = 129
    rows = [[fm.sin(fm.pi * (i / (n - 1))) * sinh(fm.pi * (1 - j / (n - 1))) / sinh(fm.pi) for i in range(n)]
            for j in range(n)]
    for r in rows:                              # sin(π · 1) is not exactly 0 in floating point; the boundary is
        r[0] = r[-1] = 0.0
    p = os.path.join(out_dir, "plate-129.npy")
    write_npy(p, rows)
    paths.append(p)
    n = 192
    z = [[dem((i + 0.5) / n, 1 - (j + 0.5) / n) for i in range(n)] for j in range(n)]
    lo = min(min(r) for r in z)
    hi = max(max(r) for r in z)
    p = os.path.join(out_dir, "dem-192.pgm")
    write_pgm(p, [[int(fm.floor((v - lo) / (hi - lo) * 65535 + 0.5)) for v in r] for r in z], 65535)
    paths.append(p)
    p = os.path.join(out_dir, "instances-demo.json")
    with open(p, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(instances_demo())
    paths.append(p)
    p = os.path.join(out_dir, "congruent-ranks.ecpoints")
    with open(p, "w", encoding="utf-8", newline="\n") as fh:
        fh.write(congruent_ranks())
    paths.append(p)
    p = os.path.join(out_dir, "testcard-480x320.png")
    with open(p, "wb") as fh:
        fh.write(png.encode_rgba(480, 320, testcard()))
    paths.append(p)
    ecb, ctr = ciphertexts()
    for name, data in (("exact-ranks.ecpoints", exact_ranks().encode()), ("aes-ecb.bin", ecb), ("aes-ctr.bin", ctr),
                       ("requests.jsonl", request_log().encode())):
        paths.append(os.path.join(out_dir, name))
        with open(paths[-1], "wb") as fh:
            fh.write(data)
    return paths


if __name__ == "__main__":
    for path in make(sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "..", "gallery", "data")):
        print(path)
