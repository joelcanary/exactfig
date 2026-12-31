"""
Readers of true-colour pictures: PNG and PPM / imágenes en color.
"""
from __future__ import annotations

from dataclasses import dataclass

from .common import DataError, _read
from .grids import _netpbm_head, _netpbm_samples

MAX_IMAGE_PIXELS = 4096 * 4096


@dataclass
class Image:
    """A decoded picture: width, height and RGBA8 bytes, row 0 at the top."""
    width: int
    height: int
    rgba: bytes

    def describe(self) -> dict:
        opaque = sum(1 for i in range(3, len(self.rgba), 4) if self.rgba[i] >= 128)
        return {"shape": [self.height, self.width], "opaque": opaque}


def _check_image(w, h, rgba, path) -> Image:
    if w * h > MAX_IMAGE_PIXELS:
        raise DataError(f"{path}: {w}×{h} pixels is more than the limit of {MAX_IMAGE_PIXELS}")
    return Image(w, h, rgba)


def read_png(path: str) -> Image:
    """An 8-bit, non-interlaced PNG of any colour type (decoded by exactfig's own reader)."""
    from ...pixel import png
    data = _read(path)
    try:
        w, h, rgba = png.decode(data, MAX_IMAGE_PIXELS)
    except (ValueError, KeyError, IndexError) as ex:
        raise DataError(f"{path}: {ex}") from None
    return _check_image(w, h, rgba, path)


def read_ppm(path: str) -> Image:
    """A Netpbm pixmap, ASCII (P3) or binary (P6), with maxval up to 255 (scaled to 0..255)."""
    data = _read(path)
    magic = data[:2]
    if magic not in (b"P3", b"P6"):
        raise DataError(f"{path}: not a PPM file (P3 or P6)")
    ((w, wt), (h, ht), (maxval, _)), pos = _netpbm_head(data, "PPM", path)
    if not (w > 0 and h > 0 and 0 < maxval < 256):
        raise DataError(f"{path}: only 8-bit PPM (maxval ≤ 255) is read")
    if w * h > MAX_IMAGE_PIXELS:
        raise DataError(f"{path}: {wt}×{ht} pixels is more than the limit of {MAX_IMAGE_PIXELS}")
    if magic == b"P6":
        raw = data[pos + 1:pos + 1 + 3 * w * h]
        if len(raw) != 3 * w * h:
            raise DataError(f"{path}: the raster is truncated")
        vals = list(raw)
    else:
        vals = _netpbm_samples(data, pos, 3 * w * h, path)
    if any(v > maxval for v in vals):
        raise DataError(f"{path}: a sample is larger than maxval {maxval}")
    out = bytearray()
    for i in range(0, len(vals), 3):
        out += bytes(v * 255 // maxval for v in vals[i:i + 3]) + b"\xff"
    return Image(w, h, bytes(out))
