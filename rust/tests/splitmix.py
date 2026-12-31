"""The random stream of the fixture writers: SplitMix64, the same on every machine and every Python."""
import struct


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

    def span(self, a, b):
        return a + (b - a) * self.unit()

    def anybits(self):
        """A double of any bit pattern: subnormals, infinities and NaN included."""
        return struct.unpack("<d", struct.pack("<Q", self.next()))[0]
