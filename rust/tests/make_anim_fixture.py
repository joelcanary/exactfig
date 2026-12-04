"""Write rust/tests/fixtures/anim.txt: what exactfig.pixel.anim (the Python oracle) does with animations, for
rust/tests/anim_oracle.rs to compare on every line.

  enc TAB <case as JSON> TAB <GIF: ok:<sha256 of the file>:<frames_sha256> | err:message> TAB <APNG: ok:<frames_sha256> | err:message>
  dec TAB <max_pixels or -> TAB <file hex> TAB <ok:w:h:frames:frames_sha256 | err:message>

The GIF bytes must be Python's byte for byte; the APNG bytes may differ (zlib against our deflate), so for APNG the Rust
test decodes its own file and compares the frames. Encoding cases are random animations (palettes of 1 to 256 colours,
transparent pixels, runs and noise, frames large enough to fill the LZW table) and, one in six, a defect the encoder
must refuse. Decoding cases are files written by the encoders, GIFs and APNGs built here with what exactfig never
writes (frame rectangles, local colour tables, every disposal, tRNS with partial alpha, every row filter, a default
image, data split across chunks, random LZW code streams with and without clear codes), and the same damaged: cut
short, bytes flipped, inserted or removed, a chunk checksum made right again so the damage is found further in.

Run from the repository root:  python rust/tests/make_anim_fixture.py
"""
import json
import os
import struct
import sys
import zlib

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig.pixel import anim, png  # noqa: E402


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

    def unit(self):
        return (self.next() >> 11) / 9007199254740992.0

    def pick(self, seq):
        return seq[self.below(len(seq))]


def palette(r, n):
    return [[r.below(256), r.below(256), r.below(256)] for _ in range(n)]


def pixels(r, n, ncol, alpha):
    """n indices below ncol: noise, runs, or stripes; None (transparent) at the rate `alpha`."""
    style = r.below(3)
    out, c = [], r.below(ncol)
    for i in range(n):
        if style == 0 or (style == 1 and r.below(6) == 0):
            c = r.below(ncol)
        elif style == 2:
            c = (i // 3) % ncol
        out.append(None if alpha and r.unit() < alpha else c)
    return out


# ------------------------------------------------------------------------------------------------ encoding

def enc_case(r):
    k = r.below(40)
    if k == 0:                                         # noise over 256 colours: enough codes to fill the LZW table
        w, h, ncol = 72, 60, 256
        case = {"w": w, "h": h, "palette": palette(r, ncol),
                "frames": [[100, [r.below(256) for _ in range(w * h)]]]}
        return case
    elif k == 1:
        w, h, ncol = 1, 1, 1 + r.below(3)
    else:
        w, h, ncol = 1 + r.below(16), 1 + r.below(12), r.pick([1, 2, 3, 4, 5, 8, 9, 16, 17, 31, 64, 129, 200, 255, 256])
    alpha = r.pick([0, 0, 0.1, 0.5]) if ncol < 256 or r.below(4) else 0.05
    frames = [[r.pick([0, 10, 80, 100, 990, 5000]) if r.below(8) else r.pick([655350, 65530, 20]),
               pixels(r, w * h, ncol, alpha)] for _ in range(1 + r.below(3))]
    case = {"w": w, "h": h, "frames": frames, "palette": palette(r, ncol)}
    if r.below(6) == 0:
        d = r.below(11)
        f = frames[r.below(len(frames))]
        if d == 0:
            f[0] = r.pick([-10, 655360, 65540, 65535, 15])       # out of range, or not a multiple of 10 (GIF only)
        elif d == 1:
            f[1][r.below(len(f[1]))] = r.pick([ncol, -1, 300])
        elif d == 2:
            f[1] = f[1][:-1] if r.below(2) else f[1] + [0]
        elif d == 3:
            case["w"] = r.pick([0, 70000, -1])
        elif d == 4:
            case["palette"] = r.pick([[], palette(r, 257)])
        elif d == 5:
            case["palette"][0] = r.pick([[256, 0, 0], [0, -1, 0]])
        elif d == 6:
            case["palette"] = palette(r, 256)
            f[1][0] = None
        elif d == 7:
            case["frames"] = []
        elif d == 8:
            case.update(w=1, h=1, frames=[[10, [0]]] * 1001)
        elif d == 9:
            case["h"] = 0
        else:
            f[0] = 65535 + r.below(2) * 5
    return case


def run(f):
    try:
        return "ok:" + f()
    except ValueError as ex:
        return "err:" + str(ex)


def frames_hash(data):
    w, h, frames = anim.decode(data)
    return anim.frames_sha256(w, h, frames)


def enc_line(case):
    frames = [(d, f) for d, f in case["frames"]]
    pal = [tuple(c) for c in case["palette"]]

    def gif():
        data = anim.encode_gif(case["w"], case["h"], frames, pal)
        return __import__("hashlib").sha256(data).hexdigest() + ":" + frames_hash(data)

    def apng():
        return frames_hash(anim.encode_apng(case["w"], case["h"], frames, pal))

    text = json.dumps(case, separators=(",", ":"))
    return f"enc\t{text}\t{run(gif)}\t{run(apng)}"


# ------------------------------------------------------------------------------------------------ GIF built here

def lzw_codes(r, min_size, n, clear_codes):
    """A random but mostly valid LZW code stream for n pixels, written at the widths the decoder expects; sometimes
    without any clear code, so the table fills and stays full."""
    clear, eoi = 1 << min_size, (1 << min_size) + 1
    size, avail, prev, made = min_size + 1, eoi + 1, None, 0
    lens = {i: 1 for i in range(clear)}
    codes = [(clear, size)]
    while made < n:
        if clear_codes and prev is not None and r.below(200) == 0:
            codes.append((clear, size))
            size, avail, prev = min_size + 1, eoi + 1, None
            lens = {i: 1 for i in range(clear)}
            continue
        if prev is None:
            code = r.below(clear)
        else:
            code = r.pick([r.below(clear), r.below(avail), avail]) if avail > eoi + 1 else r.pick([r.below(clear), avail])
            if code in (clear, eoi):
                code = 0
        if r.below(400) == 0:
            code = r.pick([avail + 1, eoi, (1 << size) - 1])           # a bad code, or the end too early
        codes.append((code, size))
        if code == eoi or code > avail or (prev is None and code >= clear) or (code not in lens and code != avail):
            break
        length = lens[code] if code in lens else lens[prev] + 1
        if prev is not None and avail < 4096:
            lens[avail] = lens[prev] + 1
            avail += 1
            if avail == 1 << size and size < 12:
                size += 1
        made += length
        prev = code
    if r.below(5):
        codes.append((eoi, size))
    acc = nbits = 0
    out = bytearray()
    for code, width in codes:
        acc |= code << nbits
        nbits += width
        while nbits >= 8:
            out.append(acc & 255)
            acc >>= 8
            nbits -= 8
    if nbits:
        out.append(acc & 255)
    return bytes(out)


def sub_blocks(data, r):
    out = bytearray()
    i = 0
    while i < len(data):
        n = min(len(data) - i, r.pick([255, 255, 1 + r.below(255)]))
        out += bytes([n]) + data[i:i + n]
        i += n
    return bytes(out) + b"\0"


def built_gif(r):
    w, h = 1 + r.below(20), 1 + r.below(16)
    gbits = r.pick([0, 1, 1, 2, 3, 4, 7])
    has_gct = r.below(6) != 0
    out = bytearray(r.pick([b"GIF89a", b"GIF89a", b"GIF87a"]) + struct.pack("<HHBBB", w, h, (0x80 if has_gct else 0)
                                                                            | 0x70 | gbits, 0, 0))
    if has_gct:
        out += bytes(r.below(256) for _ in range(3 * (2 << gbits)))
    for _ in range(1 + r.below(4)):
        for _ in range(r.below(3)):
            label = r.pick([0xF9, 0xF9, 0xFE, 0xFF, 0x01])
            if label == 0xF9:
                body = struct.pack("<BHB", (r.below(4) << 2) | r.below(2), r.below(300), r.below(256))
            else:
                body = bytes(r.below(256) for _ in range(r.below(30)))
            out += bytes([0x21, label]) + sub_blocks(body, r)
        fw, fh = 1 + r.below(w), 1 + r.below(h)
        x0, y0 = r.below(w - fw + 1), r.below(h - fh + 1)
        if r.below(30) == 0:
            x0 += 1                                     # outside the canvas
        lbits = r.pick([0, 1, 2, 3, 7])
        local = r.below(4) == 0 or not has_gct
        fl = (0x80 | lbits if local else 0) | (0x40 if r.below(40) == 0 else 0)
        out += b"\x2c" + struct.pack("<HHHHB", x0, y0, fw, fh, fl)
        if local:
            out += bytes(r.below(256) for _ in range(3 * (2 << lbits)))
        bits = (lbits if local else gbits) + 1
        min_size = max(2, bits)
        if r.below(30) == 0:
            min_size = r.pick([0, 1, 9, 12, 255])
        out += bytes([min_size])
        if 2 <= min_size <= 8 and r.below(2):
            idx = [r.below(1 << bits) if r.below(8) else r.below(1 << min_size) for _ in range(fw * fh)]
            data = anim._lzw_encode(idx, min_size)
        elif 2 <= min_size <= 8:
            data = lzw_codes(r, min_size, fw * fh, r.below(3) != 0)
        else:
            data = bytes(r.below(256) for _ in range(r.below(20)))
        out += sub_blocks(data, r)
    if r.below(6):
        out += b"\x3b"
    if r.below(8) == 0:
        out += bytes(r.below(256) for _ in range(r.below(8)))
    return bytes(out)


# ------------------------------------------------------------------------------------------------ APNG built here

def chunk(kind, body):
    return png._chunk(kind, body)


def filtered_rows(r, rows, bpp=1):
    """Apply a random PNG filter to each row (the inverse of png._unfilter), or write a bad filter type rarely."""
    out = bytearray()
    prev = bytes(len(rows[0])) if rows else b""
    for line in rows:
        f = r.below(5) if r.below(60) else r.pick([5, 9])
        enc = bytearray()
        for i, x in enumerate(line):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            pred = (0, a, b, (a + b) >> 1, png._paeth(a, b, c))[f] if f < 5 else 0
            enc.append((x - pred) & 255)
        out += bytes([f]) + enc
        prev = line
    return bytes(out)


def built_apng(r):
    w, h = 1 + r.below(16), 1 + r.below(12)
    ncol = r.pick([1, 2, 5, 16, 16, 40, 256])
    depth, ctype, inter = 8, 3, 0
    if r.below(30) == 0:
        depth, ctype, inter = r.pick([(4, 3, 0), (8, 2, 0), (8, 3, 1)])
    out = bytearray(png.SIG + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, depth, ctype, 0, 0, inter)))
    nframes = 1 + r.below(4)
    if r.below(20):
        out += chunk(b"acTL", struct.pack(">II", nframes, 0))
    if r.below(25):
        out += chunk(b"PLTE", bytes(r.below(256) for _ in range(3 * ncol - (1 if r.below(40) == 0 else 0))))
    if r.below(3) == 0:
        out += chunk(b"tRNS", bytes(r.pick([0, 0, 255, r.below(256)]) for _ in range(r.below(ncol + 1))))
    if r.below(6) == 0:                                  # a default image that is not part of the animation
        rows = [bytes(r.below(ncol) for _ in range(w)) for _ in range(h)]
        out += chunk(b"IDAT", zlib.compress(filtered_rows(r, rows)))
    seq = 0
    for k in range(nframes):
        fw, fh = 1 + r.below(w), 1 + r.below(h)
        x0, y0 = r.below(w - fw + 1), r.below(h - fh + 1)
        if r.below(40) == 0:
            fw += 1
        out += chunk(b"fcTL", struct.pack(">IIIIIHHBB", seq, fw, fh, x0, y0, r.below(2000), r.pick([0, 100, 1000, 7]),
                                          r.below(3) if r.below(20) else 3, r.below(2)))
        seq += 1
        rows = [bytes(r.below(ncol) if r.below(400) else r.below(256) for _ in range(fw)) for _ in range(fh)]
        raw = filtered_rows(r, rows)
        if r.below(30) == 0:
            raw = raw[:-1] if r.below(2) else raw + b"\0"
        z = zlib.compress(raw, r.pick([0, 1, 6, 9]))
        parts = [z] if r.below(3) else [z[:len(z) // 2], z[len(z) // 2:]]
        for part in parts:
            if k == 0 and r.below(8):
                out += chunk(b"IDAT", part)
            else:
                out += chunk(b"fdAT", struct.pack(">I", seq) + part)
                seq += 1
    if r.below(30) == 0:
        out += chunk(b"fcTL", b"\0" * 10)
    if r.below(30) == 0:
        out += chunk(b"fdAT", b"\0\0")
    out += chunk(b"IEND", b"")
    return bytes(out)


# ------------------------------------------------------------------------------------------------ damage

def fix_crcs(data):
    """Recompute every PNG chunk checksum that can be found, so damage inside a chunk is not caught by its CRC."""
    if data[:8] != png.SIG:
        return data
    out, p = bytearray(data[:8]), 8
    while p + 12 <= len(data):
        n = struct.unpack(">I", data[p:p + 4])[0]
        if p + 12 + n > len(data):
            break
        kind, body = data[p + 4:p + 8], data[p + 8:p + 8 + n]
        out += data[p:p + 8 + n] + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)
        p += 12 + n
    return bytes(out + data[p:])


def damage(r, data):
    k = r.below(6)
    b = bytearray(data)
    if k == 0:
        return bytes(b[:r.below(len(b))])
    if k == 1:
        for _ in range(1 + r.below(3)):
            b[r.below(len(b))] ^= 1 << r.below(8)
    elif k == 2:
        i = r.below(len(b) + 1)
        b[i:i] = bytes(r.below(256) for _ in range(1 + r.below(4)))
    elif k == 3:
        i = r.below(len(b))
        del b[i:i + 1 + r.below(4)]
    elif k == 4:
        b[r.below(len(b))] = r.pick([0, 255, 1, 0x3B, 0x21, 0x2C])
    else:
        b[6 + r.below(max(1, len(b) - 6))] = r.below(256)
    out = bytes(b)
    return fix_crcs(out) if r.below(2) else out


def dec_line(r, data):
    mp = None
    if r.below(8) == 0:
        mp = r.pick([0, 1, 15, 16, 100, 10 ** 9, -1])
    try:
        w, h, frames = anim.decode(data, mp)
        res = f"ok:{w}:{h}:{len(frames)}:{anim.frames_sha256(w, h, frames)}"
    except ValueError as ex:
        res = "err:" + str(ex)
    assert not res.startswith("err:damaged animation ("), (res, data.hex())    # the safety net must not be reached
    return f"dec\t{'-' if mp is None else mp}\t{data.hex()}\t{res}"


def main():
    r = SplitMix(0x5EED_000A)
    lines = []
    made = []
    for _ in range(300):
        case = enc_case(r)
        lines.append(enc_line(case))
        if len(case["frames"]) <= 4:
            frames = [(d, f) for d, f in case["frames"]]
            for enc in (anim.encode_gif, anim.encode_apng):
                try:
                    data = enc(case["w"], case["h"], frames, [tuple(c) for c in case["palette"]])
                except ValueError:
                    continue
                if len(data) < 1500:
                    made.append(data)
    files = made[:200] + [built_gif(r) for _ in range(260)] + [built_apng(r) for _ in range(260)]
    files += [b"", b"GIF", b"GIF89", b"GIF88a" + bytes(20), png.SIG, png.SIG + b"\0\0\0", b"\x89PNG\r\n\x1a\r"]
    for data in files:
        lines.append(dec_line(r, data))
    for _ in range(500):
        lines.append(dec_line(r, damage(r, r.pick(files[:720]))))
    path = os.path.join(ROOT, "rust", "tests", "fixtures", "anim.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")
    enc = [x for x in lines if x.startswith("enc")]
    dec = [x for x in lines if x.startswith("dec")]
    print(f"{path}: {len(enc)} encodings ({sum(chr(9) + 'err:' in x for x in enc)} refused by GIF), "
          f"{len(dec)} files ({sum(chr(9) + 'err:' in x for x in dec)} refused)")


if __name__ == "__main__":
    main()
