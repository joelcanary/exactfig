"""Write rust/tests/fixtures/png.txt: what exactfig.pixel.png.decode (the Python oracle) says about PNG files that exactfig
itself never writes: every colour type, every row filter, odd sizes, and damaged files (cut short, flipped bits with the
chunk checksum made right again, missing chunks, palettes too short). rust/tests/png_oracle.rs must agree on every line.

  ok  <max_pixels or -> <png hex> <w> <h> <pixels_sha256>
  err <max_pixels or -> <png hex> <message>                  (the message runs to the end of the line; UTF-8, since a
                                                             damaged chunk name is shown as Latin-1)

Run from the repository root:  python rust/tests/make_png_fixture.py
"""
import os
import struct
import sys
import zlib

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig.pixel import png  # noqa: E402

SIG = b"\x89PNG\r\n\x1a\n"


class SplitMix:
    def __init__(self, s):
        self.s = s

    def next(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & 0xFFFFFFFFFFFFFFFF
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & 0xFFFFFFFFFFFFFFFF
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & 0xFFFFFFFFFFFFFFFF
        return z ^ (z >> 31)

    def below(self, n):
        return self.next() % n


def chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)


def paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    return a if pa <= pb and pa <= pc else (b if pb <= pc else c)


def filtered(rows, bpp, filters):
    """Encode the rows with the given filter per row (the inverse of what a decoder undoes)."""
    raw, prev = bytearray(), bytes(len(rows[0]))
    for row, f in zip(rows, filters):
        out = bytearray()
        for i, x in enumerate(row):
            a = row[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            pred = (0, a, b, (a + b) // 2, paeth(a, b, c))[f]
            out.append((x - pred) & 0xFF)
        raw.append(f)
        raw += out
        prev = row
    return bytes(raw)


def build(w, h, ctype, rows, filters, plte=None, trns=None, level=6, extra=b""):
    bpp = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
    out = SIG + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, ctype, 0, 0, 0)) + extra
    if plte is not None:
        out += chunk(b"PLTE", plte)
    if trns is not None:
        out += chunk(b"tRNS", trns)
    z = zlib.compress(filtered(rows, bpp, filters), level)
    return out + chunk(b"IDAT", z[:len(z) // 2]) + chunk(b"IDAT", z[len(z) // 2:]) + chunk(b"IEND", b"")


def case(data, max_pixels=None):
    mp = "-" if max_pixels is None else str(max_pixels)
    try:
        w, h, rgba = png.decode(data, max_pixels)
    except ValueError as e:
        return f"err {mp} {data.hex()} {e}"
    return f"ok {mp} {data.hex()} {w} {h} {png.pixels_sha256(w, h, rgba)}"


def main():
    rnd = SplitMix(20261204)
    out = []
    good = []
    for ctype in (0, 2, 3, 4, 6):
        bpp = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[ctype]
        for (w, h) in ((1, 1), (3, 2), (5, 7), (16, 3), (2, 9)):
            for rep in range(3):
                ncol = 1 + rnd.below(20)
                if ctype == 3:
                    rows = [bytes(rnd.below(ncol) for _ in range(w)) for _ in range(h)]
                else:   # smooth rows, so that every filter has something to predict
                    rows = [bytes((x * 13 + y * 7 + rnd.below(4)) & 0xFF for x in range(w * bpp)) for y in range(h)]
                filters = [rnd.below(5) for _ in range(h)] if rep else [y % 5 for y in range(h)]
                plte = bytes(rnd.below(256) for _ in range(3 * ncol)) if ctype == 3 else None
                trns = bytes(rnd.below(256) for _ in range(rnd.below(ncol + 1))) if ctype == 3 and rep else None
                data = build(w, h, ctype, rows, filters, plte, trns, level=rep * 4 + 1,
                             extra=chunk(b"tEXt", b"k\x00v") if rep == 2 else b"")
                good.append(data)
                out.append(case(data))
    # what exactfig writes, read back
    out.append(case(png.encode_rgba(3, 2, bytes(range(24)))))
    out.append(case(png.encode_indexed(4, 2, [0, 1, 2, 3, 3, 2, 1, 0], [(1, 2, 3), (4, 5, 6), (7, 8, 9), (10, 11, 12)], 2)))
    # the pixel limit
    for mp in (0, 1, 13, 14, 100):
        out.append(case(good[2 * 3 + 2], mp))
    # damaged: cut short at every length of a small file
    small = good[5 * 3 + 4]
    for n in range(len(small)):
        out.append(case(small[:n]))
    # damaged: a flipped bit in the image data, with the chunk checksum made right again (the zlib stream itself breaks)
    for k, src in enumerate(good[:: 7]):
        p = 8
        while p < len(src):
            n, kind = struct.unpack(">I4s", src[p:p + 8])
            if kind == b"IDAT" and n:
                for _ in range(6):
                    body = bytearray(src[p + 8:p + 8 + n])
                    body[rnd.below(n)] ^= 1 << rnd.below(8)
                    out.append(case(src[:p] + chunk(b"IDAT", bytes(body)) + src[p + 12 + n:]))
                break
            p += 12 + n
    # damaged: a flipped bit anywhere, checksum left alone
    for _ in range(40):
        src = good[rnd.below(len(good))]
        b = bytearray(src)
        b[8 + rnd.below(len(b) - 8)] ^= 1 << rnd.below(8)
        out.append(case(bytes(b)))
    # structure
    ihdr = lambda w, h, d, c, i: chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, d, c, 0, 0, i))   # noqa: E731
    end = chunk(b"IEND", b"")
    one = chunk(b"IDAT", zlib.compress(b"\x00\x05"))
    out += [case(b""), case(b"\x89PNG"), case(b"GIF89a" + bytes(20)), case(SIG), case(SIG + end),
            case(SIG + chunk(b"IHDR", b"\x00" * 12) + end),
            case(SIG + ihdr(0, 1, 8, 0, 0) + one + end), case(SIG + ihdr(1, 0, 8, 0, 0) + one + end),
            case(SIG + ihdr(1, 1, 16, 0, 0) + one + end), case(SIG + ihdr(1, 1, 8, 1, 0) + one + end),
            case(SIG + ihdr(1, 1, 8, 0, 1) + one + end), case(SIG + ihdr(1, 1, 8, 0, 0) + one + end),
            case(SIG + ihdr(1, 1, 8, 0, 0) + one),                       # no IEND: still read
            case(SIG + ihdr(1, 1, 8, 0, 0) + one + end + b"junk after the end"),
            case(SIG + ihdr(1, 1, 8, 0, 0) + chunk(b"IDAT", zlib.compress(b"\x00\x05\x06")) + end),   # one byte too many
            case(SIG + ihdr(2, 1, 8, 0, 0) + one + end),                 # one byte too few
            case(SIG + ihdr(1, 1, 8, 0, 0) + chunk(b"IDAT", zlib.compress(b"\x05\x05")) + end),   # filter 5
            case(SIG + ihdr(1, 1, 8, 3, 0) + one + end),                 # indexed, no PLTE
            case(SIG + ihdr(1, 1, 8, 3, 0) + chunk(b"PLTE", b"\x01\x02") + one + end),
            case(SIG + ihdr(1, 1, 8, 3, 0) + chunk(b"PLTE", b"\x01\x02\x03") + one + end),   # index 5 of 1
            case(SIG + ihdr(1, 1, 8, 0, 0) + chunk(b"IDAT", b"") + end),
            case(SIG + ihdr(1, 1, 8, 0, 0) + chunk(b"IDAT", b"\x78") + end),
            case(SIG + ihdr(1, 1, 8, 0, 0) + chunk(b"IDAT", b"\x78\x9c") + end),
            case(SIG + ihdr(1, 1, 8, 0, 0) + chunk(b"IDAT", b"\x78\x9d\x01") + end),
            case(SIG + ihdr(1, 1, 8, 0, 0) + chunk(b"IDAT", zlib.compress(b"\x00\x05")[:-4]) + end),   # no Adler-32
            case(SIG + ihdr(1, 1, 8, 0, 0) + chunk(b"IDAT", zlib.compress(b"\x00\x05")[:-1] + b"\x00") + end)]
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "png.txt")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("# exactfig.pixel.png.decode (Python); made by rust/tests/make_png_fixture.py\n")
        fh.write("\n".join(out) + "\n")
    print(path, len(out), "cases")


if __name__ == "__main__":
    main()
