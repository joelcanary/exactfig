"""
Animations: GIF and APNG, written and read in pure Python / animaciones GIF y APNG sin dependencias.

Both containers keep the palette lock: every frame is palette INDICES and the palette sits in the file (GIF global colour
table; PNG PLTE). Frames are full-size and replace the previous one, so any viewer shows exactly the computed frames.

  encode_gif    GIF89a, global colour table, LZW written here, NETSCAPE2.0 loop, delays in hundredths of a second
  encode_apng   APNG (PNG with acTL / fcTL / fdAT), delays in milliseconds
  decode        either container → (w, h, [(delay_ms, RGBA8 bytes), …]), composing frame rectangles and disposal as the
                formats say (enough to read back any GIF or APNG with 8-bit frames)
  frames_sha256 the canonical hash of an animation: size, frame count, and every frame's delay and canonical RGBA. It does not
                depend on the container: the same frames give the same hash as GIF or as APNG.

As with still images, `verify` compares decoded pixels; the file hash is informative unless --strict.

Reading is defensive: a file from outside may declare any size. `decode` refuses, with a ValueError and before allocating,
a canvas or a total (canvas × frames) above `MAX_PIXELS` (the renderer's own cap) or above the `max_pixels` the caller
expects, more than `MAX_FRAMES` frames, a frame rectangle outside the canvas, a missing or short colour table, an LZW
code size outside 2..8, compressed data that inflates past the frame it belongs to, a PNG chunk whose checksum is wrong,
and any truncated structure, each with a message of its own (the same on every Python, and in the Rust port).
"""
from __future__ import annotations

import hashlib
import struct
import zlib

from . import png

MAX_FRAMES = 1000
MAX_PIXELS = 64_000_000       # canvas pixels × frames; the same cap as render.MAX_ANIMATION_PIXELS


def _check_canvas(w, h, max_pixels):
    if not w or not h:
        raise ValueError("an animation of zero width or height")
    cap = MAX_PIXELS if max_pixels is None else min(max_pixels, MAX_PIXELS)
    if w * h > cap:
        raise ValueError(f"an animation of {w}x{h} pixels is more than the {cap}-pixel limit")


def _check_frame(k, x0, y0, fw, fh, w, h):
    """Frame k (from 0) must lie inside the canvas, and k + 1 frames must stay within MAX_FRAMES and MAX_PIXELS."""
    if not fw or not fh or x0 + fw > w or y0 + fh > h:
        raise ValueError(f"frame {k}: a {fw}x{fh} rectangle at ({x0}, {y0}) is not inside the {w}x{h} canvas")
    if k + 1 > MAX_FRAMES or (k + 1) * w * h > MAX_PIXELS:
        raise ValueError(f"more than {MAX_FRAMES} frames or {MAX_PIXELS} pixels in all")


# ------------------------------------------------------------------------------------------------ canonical hash

def frames_sha256(w: int, h: int, frames: list[tuple[int, bytes]]) -> str:
    """The animation's canonical hash: size, frame count, then every frame's delay and canonical RGBA."""
    hsh = hashlib.sha256(b"exactfig-anim1\0" + struct.pack(">III", w, h, len(frames)))
    for delay, rgba in frames:
        hsh.update(struct.pack(">I", delay) + png.canonical_rgba(rgba))
    return hsh.hexdigest()


# ------------------------------------------------------------------------------------------------ GIF

def _lzw_encode(idx: list[int], min_size: int) -> bytes:
    """GIF LZW. Code widths follow the decoder's table exactly (it lags the encoder by one entry)."""
    clear, eoi = 1 << min_size, (1 << min_size) + 1
    out = bytearray()
    acc = nbits = 0

    def emit(code, width):
        nonlocal acc, nbits
        acc |= code << nbits
        nbits += width
        while nbits >= 8:
            out.append(acc & 255)
            acc >>= 8
            nbits -= 8

    table: dict[int, int] = {}
    nxt = eoi + 1                      # the encoder's next free code
    avail = eoi + 1                    # the decoder's next free code when it reads the next code
    first = True

    def put(code):
        nonlocal avail, first
        emit(code, min(12, avail.bit_length()))
        if first:
            first = False
        elif avail < 4096:
            avail += 1

    emit(clear, min_size + 1)
    prefix = idx[0]
    for k in idx[1:]:
        key = prefix << 8 | k
        code = table.get(key)
        if code is not None:
            prefix = code
            continue
        put(prefix)
        if nxt < 4096:
            table[key] = nxt
            nxt += 1
        else:                          # table full: start again
            emit(clear, min(12, avail.bit_length()))
            table.clear()
            nxt = avail = eoi + 1
            first = True
        prefix = k
    put(prefix)
    emit(eoi, min(12, avail.bit_length()))
    if nbits:
        out.append(acc & 255)
    return bytes(out)


def _lzw_decode(data: bytes, min_size: int, n: int) -> list[int]:
    clear, eoi = 1 << min_size, (1 << min_size) + 1
    size, avail = min_size + 1, eoi + 1
    table = {i: (i,) for i in range(clear)}
    out: list[int] = []
    prev = None
    acc = nbits = pos = 0
    while len(out) < n:
        while nbits < size:
            if pos >= len(data):
                raise ValueError("GIF: image data ends early")
            acc |= data[pos] << nbits
            pos += 1
            nbits += 8
        code = acc & ((1 << size) - 1)
        acc >>= size
        nbits -= size
        if code == clear:
            size, avail, prev = min_size + 1, eoi + 1, None
            table = {i: (i,) for i in range(clear)}
            continue
        if code == eoi:
            break
        if prev is None:
            if code not in table:
                raise ValueError("GIF: bad first code")
            entry = table[code]
        else:
            if code in table:
                entry = table[code]
                new = table[prev] + entry[:1]
            elif code == avail:
                entry = new = table[prev] + table[prev][:1]
            else:
                raise ValueError("GIF: bad LZW code")
            if avail < 4096:
                table[avail] = new
                avail += 1
                if avail == 1 << size and size < 12:
                    size += 1
        out.extend(entry)
        prev = code
    if len(out) < n:
        raise ValueError("GIF: too few pixels")
    return out[:n]


def _blocks(data: bytes) -> bytes:
    return b"".join(bytes([len(data[i:i + 255])]) + data[i:i + 255] for i in range(0, len(data), 255)) + b"\0"


def _prepare(kind, w, h, frames, palette_rgb, max_side, max_delay, step):
    """Check what an encoder is given and return its colour table and transparent index (None when no pixel is
    transparent). A frame of the wrong length or an index outside the palette used to give a corrupt file without a
    word, and a size or a delay that its fields cannot hold, struct.error."""
    if not 1 <= len(frames) <= MAX_FRAMES:
        raise ValueError(f"an animation has 1..{MAX_FRAMES} frames")
    if not (1 <= w <= max_side and 1 <= h <= max_side):
        raise ValueError(f"{kind}: the size must be 1..{max_side} pixels a side, not {w}x{h}")
    pal = [tuple(c) for c in palette_rgb]
    if not 1 <= len(pal) <= 256 or any(len(c) != 3 or not all(0 <= v <= 255 for v in c) for c in pal):
        raise ValueError(f"{kind}: the palette must be 1..256 colours (r, g, b) of 0..255")
    has_alpha = False
    for k, (delay, f) in enumerate(frames):
        if not 0 <= delay <= max_delay:
            raise ValueError(f"{kind}: frame {k}: the delay must be 0..{max_delay} ms, not {delay}")
        if delay % step:
            raise ValueError("GIF delays are in hundredths of a second: use multiples of 10 ms")
        if len(f) != w * h:
            raise ValueError(f"{kind}: frame {k} has {len(f)} pixels, not {w}x{h}")
        for c in f:
            if c is None:
                has_alpha = True
            elif not 0 <= c < len(pal):
                raise ValueError(f"{kind}: frame {k}: colour index {c} outside the {len(pal)}-colour palette")
    t = None
    if has_alpha:
        if len(pal) >= 256:
            raise ValueError("no room for a transparent index")
        t = len(pal)
        pal.append((0, 0, 0))
    return pal, t


def encode_gif(w: int, h: int, frames: list[tuple[int, list[int | None]]], palette_rgb: list[tuple[int, int, int]]) -> bytes:
    """frames: (delay_ms, w*h indices or None for transparent). Delays must be multiples of 10 ms."""
    pal, t = _prepare("GIF", w, h, frames, palette_rgb, 65535, 655350, 10)
    has_alpha = t is not None
    bits = max(1, (len(pal) - 1).bit_length())
    gct = b"".join(bytes(c) for c in pal) + b"\0\0\0" * ((1 << bits) - len(pal))
    out = bytearray(b"GIF89a" + struct.pack("<HHBBB", w, h, 0x80 | 0x70 | (bits - 1), 0, 0) + gct)
    out += b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00"           # loop forever
    min_size = max(2, bits)
    for delay, f in frames:
        packed = (2 << 2 if has_alpha else 1 << 2) | (1 if has_alpha else 0)   # restore to background / keep
        out += b"\x21\xf9\x04" + struct.pack("<BHB", packed, delay // 10, t or 0) + b"\0"
        out += b"\x2c" + struct.pack("<HHHHB", 0, 0, w, h, 0)
        out += bytes([min_size]) + _blocks(_lzw_encode([t if c is None else c for c in f], min_size))
    out += b"\x3b"
    return bytes(out)


def _need(data, p, n, what):
    if p + n > len(data):
        raise ValueError(f"GIF: the file ends inside {what}")


def _sub_blocks(data, p, what):
    """The data of a chain of sub-blocks (a length byte, then that many bytes, until a zero length) and where it ends."""
    body = bytearray()
    while True:
        _need(data, p, 1, what)
        n = data[p]
        if not n:
            return bytes(body), p + 1
        _need(data, p + 1, n, what)
        body += data[p + 1:p + 1 + n]
        p += 1 + n


def _decode_gif(data: bytes, max_pixels=None):
    if data[:6] not in (b"GIF87a", b"GIF89a"):
        raise ValueError("not a GIF file")
    _need(data, 6, 7, "the screen descriptor")
    w, h, flags, bg, _ = struct.unpack("<HHBBB", data[6:13])
    _check_canvas(w, h, max_pixels)
    p = 13
    gct = None
    if flags & 0x80:
        n = 2 << (flags & 7)
        _need(data, p, 3 * n, "the global colour table")         # a short one was taken as it was
        gct = data[p:p + 3 * n]
        p += 3 * n
    canvas = bytearray(w * h * 4)
    frames = []
    delay, transp, disposal = 0, None, 0
    while p < len(data):
        b = data[p]
        if b == 0x3B:
            break
        if b == 0x21:
            _need(data, p, 2, "an extension")
            label = data[p + 1]
            body, p = _sub_blocks(data, p + 2, "an extension")
            if label == 0xF9 and len(body) >= 4:
                disposal = (body[0] >> 2) & 7
                delay = struct.unpack("<H", body[1:3])[0] * 10
                transp = body[3] if body[0] & 1 else None
            continue
        if b != 0x2C:
            raise ValueError("GIF: unexpected block")
        _need(data, p, 10, "an image descriptor")
        x0, y0, fw, fh, fl = struct.unpack("<HHHHB", data[p + 1:p + 10])
        p += 10
        _check_frame(len(frames), x0, y0, fw, fh, w, h)
        ct = gct
        if fl & 0x80:
            n = 2 << (fl & 7)
            _need(data, p, 3 * n, "a local colour table")
            ct = data[p:p + 3 * n]
            p += 3 * n
        if ct is None:
            raise ValueError("GIF: a frame without a colour table")
        if fl & 0x40:
            raise ValueError("GIF: interlaced frames are not supported")
        _need(data, p, 1, "an image")
        min_size = data[p]
        if not 2 <= min_size <= 8:       # the decoder built a table of 2**min_size entries: 255 never finished
            raise ValueError(f"GIF: an LZW minimum code size of {min_size} (it is 2 to 8)")
        body, p = _sub_blocks(data, p + 1, "an image")
        idx = _lzw_decode(body, min_size, fw * fh)
        if max(idx) * 3 + 3 > len(ct):
            raise ValueError("GIF: frame data shorter than the frame, or a colour index beyond its table")
        before = bytes(canvas)
        for j in range(fh):
            for i in range(fw):
                c = idx[j * fw + i]
                if c == transp:
                    continue
                q = ((y0 + j) * w + x0 + i) * 4
                canvas[q:q + 4] = ct[3 * c:3 * c + 3] + b"\xff"
        frames.append((delay, bytes(canvas)))
        if disposal == 2:
            for j in range(fh):
                for i in range(fw):
                    q = ((y0 + j) * w + x0 + i) * 4
                    canvas[q:q + 4] = b"\0\0\0\0"
        elif disposal == 3:
            canvas = bytearray(before)
        delay, transp, disposal = 0, None, 0
    if not frames:                       # a file cut inside its colour table read as an animation of no frames
        raise ValueError("GIF: no image in the file")
    return w, h, frames


# ------------------------------------------------------------------------------------------------ APNG

def encode_apng(w: int, h: int, frames: list[tuple[int, list[int | None]]], palette_rgb: list[tuple[int, int, int]]) -> bytes:
    """APNG bytes (acTL / fcTL / IDAT / fdAT) for full-size frames of palette indices; None is transparent."""
    pal, t = _prepare("APNG", w, h, frames, palette_rgb, 2 ** 31 - 1, 65535, 1)
    out = png.SIG + png._chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 3, 0, 0, 0))
    out += png._chunk(b"acTL", struct.pack(">II", len(frames), 0))
    out += png._chunk(b"PLTE", b"".join(bytes(c) for c in pal))
    if t is not None:
        out += png._chunk(b"tRNS", bytes(255 if i != t else 0 for i in range(t + 1)))
    seq = 0
    for k, (delay, f) in enumerate(frames):
        out += png._chunk(b"fcTL", struct.pack(">IIIIIHHBB", seq, w, h, 0, 0, delay, 1000, 0, 0))
        seq += 1
        raw = bytearray()
        for y in range(h):
            raw.append(0)
            raw += bytes(t if c is None else c for c in f[y * w:(y + 1) * w])
        z = zlib.compress(bytes(raw), 9)
        if k == 0:
            out += png._chunk(b"IDAT", z)
        else:
            out += png._chunk(b"fdAT", struct.pack(">I", seq) + z)
            seq += 1
    return out + png._chunk(b"IEND", b"")


def _decode_apng(data: bytes, max_pixels=None):
    if data[:8] != png.SIG:
        raise ValueError("not a PNG file")
    p = 8
    w = h = None
    plte = trns = None
    frames_meta = []                   # (fcTL fields, compressed data)
    cur = None
    actl = False
    while p < len(data):
        # cut, short or damaged chunks raised struct.error or zlib.error, whose words change with the Python version,
        # and the checksums were not read: now each says what is wrong, as png.decode does
        if p + 12 > len(data):
            raise ValueError("APNG: truncated (a chunk header is cut off)")
        n, kind = struct.unpack(">I4s", data[p:p + 8])
        name = png.chunk_name(kind)
        if p + 12 + n > len(data):
            raise ValueError(f"APNG: truncated (the {name} chunk is cut off)")
        body = data[p + 8:p + 8 + n]
        if zlib.crc32(kind + body) & 0xFFFFFFFF != struct.unpack(">I", data[p + 8 + n:p + 12 + n])[0]:
            raise ValueError(f"APNG: bad checksum in the {name} chunk")
        p += 12 + n
        if kind == b"IHDR":
            if n != 13:
                raise ValueError("APNG: bad IHDR")
            w, h, depth, ctype, _, _, inter = struct.unpack(">IIBBBBB", body)
            if depth != 8 or ctype != 3 or inter:
                raise ValueError("APNG: only 8-bit indexed, non-interlaced frames are read")
            _check_canvas(w, h, max_pixels)
        elif kind == b"acTL":
            actl = True
        elif kind == b"PLTE":
            plte = body
        elif kind == b"tRNS":
            trns = body
        elif kind == b"fcTL":
            if n != 26:
                raise ValueError("APNG: bad fcTL")
            cur = [struct.unpack(">IIIIIHHBB", body), bytearray()]
            frames_meta.append(cur)
        elif kind == b"IDAT" and cur is not None:
            cur[1] += body
        elif kind == b"fdAT" and cur is not None:
            if n < 4:
                raise ValueError("APNG: bad fdAT")
            cur[1] += body[4:]
        elif kind == b"IEND":
            break
    if not actl or not frames_meta:
        raise ValueError("not an animated PNG (no acTL / fcTL)")
    if w is None or plte is None or not plte or len(plte) % 3:
        raise ValueError("APNG: no IHDR or no valid PLTE")
    canvas = bytearray(w * h * 4)
    out = []
    for k, ((seq, fw, fh, x0, y0, dn, dd, dispose, blend), z) in enumerate(frames_meta):
        _check_frame(k, x0, y0, fw, fh, w, h)
        need = fh * (fw + 1)
        try:
            raw = zlib.decompressobj().decompress(bytes(z), need + 1)     # never inflate past the frame
        except zlib.error:
            raise ValueError(f"APNG: the image data of frame {k} does not decompress") from None
        if len(raw) != need:
            raise ValueError(f"APNG: frame {k} has {len(raw)} bytes of image data, {need} expected")
        rows = png._unfilter(raw, fw, fh, 1)
        if max((max(line, default=0) for line in rows), default=0) * 3 + 3 > len(plte):
            raise ValueError(f"APNG: frame {k} uses a colour index beyond its {len(plte) // 3}-colour palette")
        before = bytes(canvas)
        for j, line in enumerate(rows):
            for i, c in enumerate(line):
                a = trns[c] if trns is not None and c < len(trns) else 255
                q = ((y0 + j) * w + x0 + i) * 4
                if a == 0 and blend == 1:
                    continue
                canvas[q:q + 4] = plte[3 * c:3 * c + 3] + bytes([a])
        out.append((dn * 1000 // (dd or 100), bytes(canvas)))
        if dispose == 1:
            for j in range(fh):
                for i in range(fw):
                    q = ((y0 + j) * w + x0 + i) * 4
                    canvas[q:q + 4] = b"\0\0\0\0"
        elif dispose == 2:
            canvas = bytearray(before)
    return w, h, out


def decode(data: bytes, max_pixels: int | None = None):
    """GIF or APNG bytes → (w, h, [(delay_ms, RGBA8), …]). `max_pixels` caps the canvas (e.g. the size a manifest
    recorded); a damaged, truncated or oversized file raises ValueError saying what is wrong, never another exception."""
    try:
        if data[:3] == b"GIF":
            return _decode_gif(data, max_pixels)
        return _decode_apng(data, max_pixels)
    except ValueError:
        raise
    except (IndexError, KeyError, TypeError, struct.error, zlib.error) as ex:   # a safety net: no known file reaches it
        raise ValueError(f"damaged animation ({type(ex).__name__}: {ex})") from None
