"""
JSON text, read the same on every Python / texto JSON, leído igual en cada Python.

`parse_json` is `json.loads` with the differences between Python versions taken out: nesting deeper than MAX_JSON_DEPTH
is refused before parsing (json.loads raises RecursionError on some versions and reads it on others), an integer of
more than MAX_DIGITS digits is refused (int() refuses 4,300 on 3.11+ and took any length before), a lone surrogate from
a \\uXXXX escape is refused (UTF-8 cannot write it, and Rust cannot hold it), and a syntax error has the newest message.
The data readers (data/io.py) and the SVG reader (pixel/svg.py) use it. Pure: text in, value or error out.
"""
from __future__ import annotations

import json
import re

MAX_DIGITS = 4000            # below the 4300-digit limit Python 3.11+ (and 3.10.7+) puts on int(str)
MAX_JSON_DEPTH = 64


def _json_depth(text: str) -> int:
    """The deepest nesting of [ and { outside strings (scanned before parsing, so that a deep file is refused the same
    way on every Python: json.loads raises RecursionError on some versions and accepts the file on others)."""
    depth = deepest = 0
    in_str = esc = False
    for ch in text:
        if in_str:
            if esc:
                esc = False
            elif ch == "\\":
                esc = True
            elif ch == '"':
                in_str = False
        elif ch == '"':
            in_str = True
        elif ch in "[{":
            depth += 1
            deepest = max(deepest, depth)
        elif ch in "]}":
            depth -= 1
    return deepest


def _open_string(text: str, end: int) -> int:
    """The opening quote of the JSON string still open at `end` (the text before `end` is valid JSON so far)."""
    start, i = -1, 0
    while i < end:
        c = text[i]
        if start < 0:
            if c == '"':
                start = i
        elif c == "\\":
            i += 1
        elif c == '"':
            start = -1
        i += 1
    return start


_ESCAPE = re.compile(r"\\(?:u([0-9a-fA-F]{4})|.)", re.S)
LONE_SURROGATE = "a \\uXXXX escape gives a lone surrogate, which is not a character"


def _lone_surrogate(text: str) -> bool:
    """Whether a \\uXXXX escape of a valid JSON text gives a lone surrogate: a high one not followed at once by a low
    one, or a low one on its own. json.loads keeps it in the string; UTF-8 cannot write it, and Rust cannot hold it."""
    pending = -1                                         # where a high surrogate's escape ends, waiting for its low one
    for m in _ESCAPE.finditer(text):
        u = int(m[1], 16) if m[1] else -1
        if pending >= 0:
            if m.start() == pending and 0xDC00 <= u < 0xE000:
                pending = -1
                continue
            return True
        if 0xD800 <= u < 0xDC00:
            pending = m.end()
        elif 0xDC00 <= u < 0xE000:
            return True
    return pending >= 0


def parse_json(text: str, path: str, error=ValueError):
    """json.loads(text), the same on every Python: a file nested more than MAX_JSON_DEPTH deep or with an integer of more
    than MAX_DIGITS digits is refused (json.loads raises RecursionError for the first on some versions, int() refuses
    the second on 3.11+ and takes it before), and a syntax error has the same message everywhere. Raises `error`."""
    if _json_depth(text) > MAX_JSON_DEPTH:
        raise error(f"{path}: JSON nested more than {MAX_JSON_DEPTH} deep")

    def integer(s):
        n = len(s) - s.startswith("-")
        if n > MAX_DIGITS:
            raise error(f"{path}: an integer of {n} digits (at most {MAX_DIGITS})")
        return int(s)

    try:
        obj = json.loads(text, parse_int=integer)
    except json.JSONDecodeError as ex:
        msg, pos = ex.msg, ex.pos
        # Python 3.13 names a trailing comma at the comma ("Illegal trailing comma before end of array"); 3.12 reports
        # the bracket after it ("Expecting value"). The newer message, on every Python.
        closing = {"Expecting value": "]", "Expecting property name enclosed in double quotes": "}"}.get(msg)
        if closing and text[pos:pos + 1] == closing:
            before = text[:pos].rstrip(" \t\n\r")
            if before.endswith(","):
                pos = len(before) - 1
                msg = "Illegal trailing comma before end of " + ("array" if closing == "]" else "object")
        # A \uXXXX escape that ends the text: Python 3.12 calls it invalid (it wants something after the four digits),
        # 3.14 reads it and finds the string unterminated. The newer message, on every Python.
        if (msg == "Invalid \\uXXXX escape" and pos + 5 == len(text) and text[pos] == "u"
                and all(c in "0123456789abcdefABCDEF" for c in text[pos + 1:])):
            msg, pos = "Unterminated string starting at", _open_string(text, pos)
        line = text.count("\n", 0, pos) + 1
        col = pos - text.rfind("\n", 0, pos)
        raise error(f"{path}: not valid JSON ({msg}, line {line}, column {col})") from None
    if "\\u" in text and _lone_surrogate(text):
        raise error(f"{path}: not valid JSON ({LONE_SURROGATE})")
    return obj
