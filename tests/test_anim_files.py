"""The GIF and APNG writers and readers on what they must refuse, found while porting them to Rust: each case below was
accepted, wrote a corrupt file, ran without end, or raised an error whose words changed with the Python version."""
import random
import struct
import time
import unittest
import zlib

from exactfig.pixel import anim, png

PAL = [(0, 0, 0), (255, 255, 255)]


def gif():
    return anim.encode_gif(2, 2, [(100, [0, 1, 1, 0])], PAL)


def apng():
    return anim.encode_apng(2, 2, [(100, [0, 1, 1, 0]), (50, [1, 1, 0, None])], PAL)


class Readers(unittest.TestCase):
    def refuses(self, data, words):
        with self.assertRaises(ValueError) as cm:
            anim.decode(data)
        self.assertEqual(str(cm.exception), words)

    def test_lzw_minimum_code_size_is_bounded(self):
        # a minimum code size of n built a table of 2^n entries: 255 never finished
        g = bytearray(gif())
        g[g.index(b"\x2c") + 10] = 255
        t = time.monotonic()
        self.refuses(bytes(g), "GIF: an LZW minimum code size of 255 (it is 2 to 8)")
        self.assertLess(time.monotonic() - t, 1)

    def test_gif_cut_short_says_where(self):
        g = gif()
        self.refuses(g[:15], "GIF: the file ends inside the global colour table")    # was accepted, with no frames
        self.refuses(g[:8], "GIF: the file ends inside the screen descriptor")
        self.refuses(g[:13 + 6], "GIF: no image in the file")

    def test_apng_checksums_are_read(self):
        a = bytearray(apng())
        j = a.index(b"IDAT")
        a[j + 6] ^= 0xFF
        self.refuses(bytes(a), "APNG: bad checksum in the IDAT chunk")
        self.refuses(apng()[:40], "APNG: truncated (a chunk header is cut off)")
        self.refuses(apng()[:50], "APNG: truncated (the acTL chunk is cut off)")

    def test_short_fctl_is_refused(self):
        a = apng()
        fc = a.index(b"fcTL")
        n = struct.unpack(">I", a[fc - 4:fc])[0]
        body = a[fc + 4:fc + 14]
        short = a[:fc - 4] + png._chunk(b"fcTL", body) + a[fc + 4 + n + 4:]
        self.refuses(short, "APNG: bad fcTL")

    def test_damaged_chunk_type_is_named_in_hex(self):
        # damage could put a newline or any byte in the chunk type, and the message carried it
        a = bytearray(apng())
        j = a.index(b"IDAT")
        a[j + 3] = 0x0A
        self.refuses(bytes(a), "APNG: bad checksum in the 0x4944410a chunk")
        p = bytearray(png.encode_indexed(1, 1, [0], PAL, None))
        p[p.index(b"IDAT") + 1] = 0xC5
        with self.assertRaises(ValueError) as cm:
            png.decode(bytes(p))
        self.assertEqual(str(cm.exception), "damaged PNG (bad checksum in the 0x49c54154 chunk)")

    def test_damage_gives_a_plain_message(self):
        # no struct.error or zlib.error words, no control characters, and never the catch-all
        r = random.Random(10)
        files = [gif(), apng(), anim.encode_gif(9, 7, [(10, [k % 5 for k in range(63)])] * 3, PAL * 3)]
        for _ in range(3000):
            b = bytearray(r.choice(files))
            for _ in range(r.randint(1, 3)):
                b[r.randrange(len(b))] = r.randrange(256)
            if r.random() < 0.3:
                del b[r.randrange(len(b)):]
            try:
                anim.decode(bytes(b))
            except ValueError as ex:
                msg = str(ex)
                self.assertNotIn("damaged animation (", msg)
                self.assertTrue(msg.isprintable(), msg)


class Writers(unittest.TestCase):
    def refuses(self, f, words):
        with self.assertRaises(ValueError) as cm:
            f()
        self.assertEqual(str(cm.exception), words)

    def test_indices_outside_the_palette(self):
        # the GIF was written, corrupt; the APNG raised "bytes must be in range(0, 256)"
        self.refuses(lambda: anim.encode_gif(1, 1, [(100, [9])], PAL),
                     "GIF: frame 0: colour index 9 outside the 2-colour palette")
        self.refuses(lambda: anim.encode_apng(1, 1, [(100, [300])], PAL),
                     "APNG: frame 0: colour index 300 outside the 2-colour palette")

    def test_short_frames(self):
        self.refuses(lambda: anim.encode_gif(2, 2, [(100, [0])], PAL), "GIF: frame 0 has 1 pixels, not 2x2")
        self.refuses(lambda: anim.encode_apng(2, 2, [(100, [0] * 5)], PAL), "APNG: frame 0 has 5 pixels, not 2x2")

    def test_delays_and_sizes_out_of_the_format(self):
        # these raised struct.error
        self.refuses(lambda: anim.encode_gif(1, 1, [(700000, [0])], PAL),
                     "GIF: frame 0: the delay must be 0..655350 ms, not 700000")
        self.refuses(lambda: anim.encode_apng(1, 1, [(70000, [0])], PAL),
                     "APNG: frame 0: the delay must be 0..65535 ms, not 70000")
        self.refuses(lambda: anim.encode_gif(70000, 1, [(100, [0] * 70000)], PAL),
                     "GIF: the size must be 1..65535 pixels a side, not 70000x1")

    def test_round_trip(self):
        r = random.Random(11)
        for n in (1, 2, 5, 200, 255):
            pal = [(r.randrange(256), r.randrange(256), r.randrange(256)) for _ in range(n)]
            frames = [(10 * r.randrange(50), [None if r.random() < 0.1 else r.randrange(n) for _ in range(77)])
                      for _ in range(3)]
            for enc in (anim.encode_gif, anim.encode_apng):
                w, h, got = anim.decode(enc(11, 7, frames, pal))
                self.assertEqual((w, h, [d for d, _ in got]), (11, 7, [d for d, _ in frames]))
                for (_, idx), (_, rgba) in zip(frames, got):
                    want = b"".join(bytes(pal[c]) + b"\xff" if c is not None else b"\0\0\0\0" for c in idx)
                    self.assertEqual(png.canonical_rgba(rgba), png.canonical_rgba(want))


if __name__ == "__main__":
    unittest.main()
