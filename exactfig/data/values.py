"""
The values and conditions of a table: numbers, times, `column op value` / valores y condiciones de una tabla.

A cell is text. It is a number when it is one in ASCII digits, a time when it is an ISO 8601 date or date and time, and text
otherwise. Conditions filter rows and claims state facts about what is drawn; both are written `left op right` with one of
OPS, several separated by `;`.
"""
from __future__ import annotations

import re

OPS = (">=", "<=", "!=", "=", ">", "<", "~")
# control characters, line and paragraph separators and bidirectional formatting: they show nothing, or something else than
# what is written. A fixed list, not str.isprintable(), whose answer depends on the Unicode version
UNSHOWN = re.compile("[\x00-\x1f\x7f-\x9f\u200e\u200f\u2028-\u202e\u2066-\u2069]")
_TIME = re.compile(r"([0-9]{4})-([0-9]{2})-([0-9]{2})(?:[T ]([0-9]{2}):([0-9]{2})(?::([0-9]{2})(?:\.([0-9]{1,9}))?)?"
                   r"(Z|[+-][0-9]{2}:[0-9]{2})?)?")
_DAYS = (31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31)


def number(t: str) -> float | None:
    """The finite number that `t` writes in ASCII, or None."""
    if not t.isascii():
        return None
    try:
        v = float(t)
    except ValueError:
        return None
    return v if v - v == 0 else None


def days(y: int, m: int, d: int) -> int:
    """Days from 1970-01-01 to a date of the Gregorian calendar (H. Hinnant's days_from_civil)."""
    y -= m <= 2
    era = y // 400
    yoe = y - era * 400
    doy = (153 * (m - 3 if m > 2 else m + 9) + 2) // 5 + d - 1
    return era * 146097 + yoe * 365 + yoe // 4 - yoe // 100 + doy - 719468


def date(day: int) -> tuple[int, int, int]:
    """The inverse of `days`: (year, month, day)."""
    z = day + 719468
    era = z // 146097
    doe = z - era * 146097
    yoe = (doe - doe // 1460 + doe // 36524 - doe // 146096) // 365
    doy = doe - (365 * yoe + yoe // 4 - yoe // 100)
    mp = (5 * doy + 2) // 153
    m = mp + 3 if mp < 10 else mp - 9
    return yoe + era * 400 + (m <= 2), m, doy - (153 * mp + 2) // 5 + 1


def moment(t: str) -> float | None:
    """Seconds since 1970-01-01T00:00:00Z of an ISO 8601 date (midnight) or date and time, or None. A time with no zone is
    read as UTC; leap seconds are not read."""
    m = _TIME.fullmatch(t)
    if not m:
        return None
    y, mo, d = int(m[1]), int(m[2]), int(m[3])
    h, mi, s = int(m[4] or 0), int(m[5] or 0), int(m[6] or 0)
    leap = y % 4 == 0 and (y % 100 != 0 or y % 400 == 0)
    if not 1 <= mo <= 12 or not 1 <= d <= _DAYS[mo - 1] + (leap and mo == 2) or h > 23 or mi > 59 or s > 59:
        return None
    zone = 0
    if m[8] and m[8] != "Z":
        zh, zm = int(m[8][1:3]), int(m[8][4:6])
        if zh > 23 or zm > 59:
            return None
        zone = (zh * 3600 + zm * 60) * (-1 if m[8][0] == "-" else 1)
    whole = days(y, mo, d) * 86400 + h * 3600 + mi * 60 + s - zone
    return whole + int(m[7]) / pow(10, len(m[7])) if m[7] else float(whole)


def conditions(text: str, what: str) -> list[tuple[str, str, str, str]]:
    """[(item, left, op, right)] of a `;`-separated list; the operator is the first of OPS in the item."""
    out = []
    for item in text.split(";"):
        item = item.strip()
        if not item:
            continue
        at = next(((i, op) for i in range(1, len(item)) for op in OPS if item.startswith(op, i)), None)
        if at is None:
            raise ValueError(f"{what} {ascii(item)}: write name op value, with one of {' '.join(OPS)}")
        i, op = at
        out.append((item, item[:i].strip(), op, item[i + len(op):].strip()))
    return out


def holds(a: float, op: str, b: float) -> bool:
    return {">=": a >= b, "<=": a <= b, "!=": a != b, "=": a == b, ">": a > b, "<": a < b}[op]


def matches(cell: str, op: str, want: str) -> bool:
    """Whether a cell satisfies `op want`: as numbers when both are numbers, as times when both are times; otherwise `=` and
    `!=` compare the text and an order is false. `~` is "contains"."""
    if op == "~":
        return want in cell
    for read in (number, moment):
        a, b = read(cell), read(want)
        if a is not None and b is not None:
            return holds(a, op, b)
    return cell == want if op == "=" else cell != want if op == "!=" else False


def check_claims(text: str, facts: dict[str, float]) -> list[str]:
    """Every claim `name op number` of `text` held against `facts`; the claims as written, or ValueError with the value
    that contradicts one."""
    done = []
    for item, name, op, right in conditions(text, "claim"):
        want = number(right)
        if op == "~" or want is None:
            raise ValueError(f"claim {ascii(item)}: compare with a number, using one of {' '.join(OPS[:-1])}")
        if name not in facts:
            raise ValueError(f"claim {ascii(item)}: {ascii(name)} is not known here (known: {ascii(list(facts)[:12])})")
        if not holds(facts[name], op, want):
            raise ValueError(f"claim {ascii(item)} is false: the value is {facts[name]!r}")
        done.append(item)
    return done
