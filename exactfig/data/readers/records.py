"""
Readers of tables of records and of raw bytes / tablas de registros y bytes de cualquier fichero.

  table   named columns, one record per row; every cell is kept as text, and what draws it decides what is a number or a time
            csv    delimited text whose first row names the columns: the separator is the first of `,` `;` tab `|` found in that
                   row, else blanks; a cell may be quoted ("" is a quote inside); lines that start with `#` are comments
            jsonl  JSON Lines (logs, event streams): one flat object per line; a key that a line does not have is an empty cell
  bytes   any file at all, as the bytes it holds
"""
from __future__ import annotations

from dataclasses import dataclass

from .common import DataError, _lines, _read, parse_json, read_text

MAX_RECORDS = 200_000
MAX_COLUMNS = 256
MAX_TABLE_CELLS = 4_000_000
MAX_COLUMN_NAME = 64
MAX_RAW = 4 * 1024 * 1024


@dataclass
class Table:
    """Column names and rows of text cells, each row as long as `columns`."""
    columns: list[str]
    rows: list[list[str]]

    def describe(self) -> dict:
        return {"rows": len(self.rows), "columns": len(self.columns)}


@dataclass
class Raw:
    """The bytes of a file."""
    data: bytes

    def describe(self) -> dict:
        return {}


def _quoted(line: str, sep: str) -> list[str] | int:
    """The cells of a delimited line that holds a quote, or the position of the quote that opens a cell with no end in it."""
    blanks = " " if sep == "\t" else " \t"
    out, i, n = [], 0, len(line)
    while True:
        if len(out) >= MAX_COLUMNS:
            raise ValueError(f"more than {MAX_COLUMNS} cells")
        while i < n and line[i] in blanks:
            i += 1
        if i < n and line[i] == '"':
            opened, cell, i = i, [], i + 1
            while True:
                j = line.find('"', i)
                if j < 0:
                    return opened
                cell.append(line[i:j])
                i = j + 1
                if i >= n or line[i] != '"':
                    break
                cell.append('"')
                i += 1
            while i < n and line[i] in blanks:
                i += 1
            if i < n and line[i] != sep:
                raise ValueError("text after the closing quote of a cell")
            out.append("".join(cell))
        else:
            j = line.find(sep, i)
            j = n if j < 0 else j
            out.append(line[i:j].strip())
            i = j
        if i >= n:
            return out
        i += 1


def _check_columns(columns: list[str], path: str) -> None:
    if len(columns) > MAX_COLUMNS:
        raise DataError(f"{path}: {len(columns)} columns is more than the limit of {MAX_COLUMNS}")
    for c in columns:
        if not c or len(c) > MAX_COLUMN_NAME:
            raise DataError(f"{path}: column name {ascii(c[:20])}: a name has 1 to {MAX_COLUMN_NAME} characters")
    if len(set(columns)) != len(columns):
        twice = next(c for i, c in enumerate(columns) if c in columns[:i])
        raise DataError(f"{path}: two columns are named {ascii(twice)}")


def _check_size(rows: int, columns: int, path: str) -> None:
    if rows > MAX_RECORDS or rows * columns > MAX_TABLE_CELLS:
        raise DataError(f"{path}: more than {MAX_RECORDS} records or {MAX_TABLE_CELLS} cells")


def read_table_csv(path: str) -> Table:
    """A table from delimited text with a header row (see the module)."""
    columns: list[str] = []
    rows: list[list[str]] = []
    sep = None
    held: list[str] = []                                    # the lines of a record whose quoted cell is still open
    quotes = first = 0                                      # quotes after the one that opened it; the record's first line
    for n, ln in enumerate(_lines(read_text(path)), 1):
        if held:
            held.append(ln)
            quotes += ln.count('"')
            if quotes % 2 == 0:                             # a pair is a quote inside the cell: it is still open
                continue
            ln, held = "\n".join(held), []
        elif not ln.strip() or ln.startswith("#"):
            continue
        else:
            first = n
            if not columns:
                sep = next((s for s in (",", ";", "\t", "|") if s in ln), None)
        cells = ln.split() if sep is None else [t.strip() for t in ln.split(sep)]
        if sep is not None and '"' in ln:
            try:
                got = _quoted(ln, sep)
            except ValueError as e:
                raise DataError(f"{path}:{first}: {e}") from None
            if isinstance(got, int):
                held, quotes = [ln], ln.count('"', got + 1)
                continue
            cells = got
        if not columns:
            columns = cells
            _check_columns(columns, path)
            continue
        if len(cells) != len(columns):
            raise DataError(f"{path}:{first}: {len(cells)} cells, the header names {len(columns)} columns")
        rows.append(cells)
        _check_size(len(rows), len(columns), path)
    if held:
        raise DataError(f"{path}:{first}: a quoted cell is never closed")
    if not rows:
        raise DataError(f"{path}: a table needs a header row and at least one record")
    return Table(columns, rows)


def _json_cell(v, where: str) -> str:
    if v is None:
        return ""
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (int, float)):
        return repr(v)
    if isinstance(v, str):
        return v
    raise DataError(f"{where} holds a list or an object: a record is flat")


def read_table_jsonl(path: str) -> Table:
    """A table from JSON Lines (see the module); the columns in the order in which the keys first appear."""
    columns: dict[str, int] = {}
    records: list[dict[int, str]] = []
    for n, ln in enumerate(_lines(read_text(path)), 1):
        if not ln.strip():
            continue
        obj = parse_json(ln, f"{path}:{n}")
        if not isinstance(obj, dict):
            raise DataError(f"{path}:{n}: a record is a JSON object")
        rec = {}
        for k, v in obj.items():
            if k not in columns:
                columns[k] = len(columns)
                _check_columns(list(columns), path)
            rec[columns[k]] = _json_cell(v, f"{path}:{n}: {ascii(k)}")
        records.append(rec)
        _check_size(len(records), len(columns), path)
    if not records or not columns:
        raise DataError(f"{path}: no records")
    return Table(list(columns), [[rec.get(i, "") for i in range(len(columns))] for rec in records])


def read_raw(path: str) -> Raw:
    """The bytes of a file, 1 to MAX_RAW of them."""
    data = _read(path)
    if not 1 <= len(data) <= MAX_RAW:
        raise DataError(f"{path}: {len(data)} bytes; 1 to {MAX_RAW} can be drawn")
    return Raw(data)
