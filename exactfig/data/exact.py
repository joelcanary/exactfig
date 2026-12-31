r"""
Exact numbers as text: integers, decimals and bounds, read without rounding / números exactos escritos como texto.

The grammar that data files (data/readers) and recipe parameters (forge) share. Digits are ASCII digits: `\d` and int() also
take those of every script, and which characters these are depends on the Unicode version of the Python running them.
"""
from __future__ import annotations

import re
from fractions import Fraction

from .. import fmath as fm

MAX_DIGITS = 4000
MAX_EXPONENT = 1000
_DEC = re.compile(r"(?P<s>[-+]?)(?P<i>[0-9]+)(?:\.(?P<f>[0-9]+))?(?:[eE](?P<e>[-+]?[0-9]+))?")
_CELL = re.compile(r"(?P<exact>-?[0-9]+)|(?P<op>>=|<=|>|<) ?(?P<b>-?[0-9]+)|(?P<lo>-?[0-9]+) ?\.\. ?(?P<hi>-?[0-9]+)"
                   r"|(?P<q>\?)")                # ASCII digits: \d and int() take those of every script
_LOG10_2 = 0.30102999566398120


def shown(s: str) -> str:
    """`s` as ascii() writes it, without the quotes: plain text stays as it is, a control character is escaped."""
    return ascii(s)[1:-1]


def ascii_int(t: str) -> int:
    """int(t) for ASCII text, else ValueError: int() also reads the digits of every script, and which characters are
    digits depends on the Unicode version of the Python running it."""
    if not t.isascii():
        raise ValueError(t)
    return int(t)


def log10_int(v: int) -> float:
    """log10(v) for an integer v ≥ 1 of any size, from its bit length and leading 53 bits."""
    bl = v.bit_length()
    if bl <= 1000:
        return fm.log(float(v)) / fm.log(10.0)
    lead = v >> (bl - 53)
    return fm.log(float(lead)) / fm.log(10.0) + (bl - 53) * _LOG10_2


def p10(e: int) -> Fraction:
    """10^e as an exact fraction, for any integer e (integer powers only: no float is ever raised)."""
    return Fraction(pow(10, e)) if e >= 0 else Fraction(1, pow(10, -e))


def parse_decimal(tok: str) -> Fraction:
    """An exact decimal: `12`, `-0.5`, `3.88e-46`; read as a fraction, never rounded."""
    t = tok.strip()
    m = _DEC.fullmatch(t)
    if not m:
        raise ValueError(f"{ascii(t[:40])} is not a decimal number (write e.g. -6.7688, 3.88e-46)")
    digits = m["i"] + (m["f"] or "")
    if len(digits) > MAX_DIGITS:
        raise ValueError(f"a number of more than {MAX_DIGITS} digits")
    es = m["e"] or "0"
    # the length first: int() of a long exponent fails with a message of its own, which depends on the Python version
    if len(es) > 6 or abs(int(es)) > MAX_EXPONENT:
        raise ValueError(f"the exponent of {ascii(t[:40])} is beyond ±{MAX_EXPONENT}")
    e = int(es) - len(m["f"] or "")
    v = Fraction(int(digits)) * p10(e)
    return -v if m["s"] == "-" else v


def parse_cell(tok: str):
    """One cell: None (empty or `-`), or (text, lo, hi), the integers lo ≤ x ≤ hi it allows, None for an open end.
    `9` is exact; `>170` allows 171 and up, `>=171` too; `<46` and `<=45` allow up to 45; `43..46` is a range; `?` is
    unknown. `≥`, `≤` are read as `>=`, `<=`; one space may follow the sign or surround `..`, no other. Digits
    are ASCII."""
    t = tok.strip().replace("≥", ">=").replace("≤", "<=")
    if t in ("", "-"):
        return None
    if len(t) > MAX_DIGITS + 4:
        raise ValueError(f"a cell of more than {MAX_DIGITS} digits")
    m = _CELL.fullmatch(t)
    if not m:
        raise ValueError(f"cell {ascii(tok)} is not an integer, a bound (>n, >=n, <n, <=n), a range a..b, ? or -")
    t = t.replace(" ", "")                     # the text drawn: `> 170` is shown as `>170`
    if m["exact"]:
        v = int(m["exact"])
        return (t, v, v)
    if m["op"]:
        b = int(m["b"])
        return (t,) + {">": (b + 1, None), ">=": (b, None), "<": (None, b - 1), "<=": (None, b)}[m["op"]]
    if m["lo"]:
        lo, hi = int(m["lo"]), int(m["hi"])
        if lo > hi:
            raise ValueError(f"the range {t} is empty")
        return (t, lo, hi)
    return (t, None, None)
