"""
Readers of tables of bounds and of certified enclosures / tablas de cotas y encierros certificados.
"""
from __future__ import annotations

from dataclasses import dataclass

from ..exact import parse_cell, parse_decimal
from .common import DataError, _table_head, read_text

MAX_ENCLOSURES = 256
MAX_TABLE_SIDE = 64
MAX_LABEL = 16


@dataclass
class Bounds:
    """A table of exact values and bounds: `corner` label, column labels, and rows (label, cells). A cell is None (no
    entry) or (text, lo, hi): the integers it allows are lo ≤ x ≤ hi, with None for an open end; lo == hi is an exact
    value, (None, None) is unknown."""
    corner: str
    cols: list
    rows: list

    def __len__(self):
        return len(self.rows)

    def describe(self) -> dict:
        return {"rows": len(self.rows), "columns": len(self.cols),
                "cells": sum(1 for _, cells in self.rows for c in cells if c is not None)}


def read_bounds(path: str) -> Bounds:
    """A table of exact values and bounds (see the module): first row the corner and the column labels, then one row
    per label, every row with as many cells as there are columns."""
    rows = _table_head(read_text(path), MAX_TABLE_SIDE + 2, MAX_TABLE_SIDE + 1)   # enough to see a table too large
    if len(rows) < 2:
        raise DataError(f"{path}: a bounds table needs a row of column labels and at least one row")
    (_, head, k), body = rows[0], rows[1:]
    if k < 2:
        raise DataError(f"{path}, line {rows[0][0]}: the first row is the corner label and at least one column label")
    if k - 1 > MAX_TABLE_SIDE or len(body) > MAX_TABLE_SIDE:
        raise DataError(f"{path}: more than {MAX_TABLE_SIDE} rows or columns")
    corner, cols = head[0], head[1:]
    out = []
    for n, toks, k in body:
        where = f"{path}, line {n}"
        if k != len(cols) + 1:
            raise DataError(f"{where}: {k - 1} cells, the first row has {len(cols)} column labels")
        cells = []
        for k, t in enumerate(toks[1:]):
            try:
                cells.append(parse_cell(t))
            except ValueError as e:
                raise DataError(f"{where}, column {k + 1}: {e}") from None
        out.append((toks[0], cells))
    for lab in [corner] + cols + [r[0] for r in out]:
        if len(lab) > MAX_LABEL:
            raise DataError(f"{path}: label {ascii(lab[:20])} is longer than {MAX_LABEL} characters")
    labels = [r[0] for r in out]
    if len(set(labels)) != len(labels) or len(set(cols)) != len(cols):
        raise DataError(f"{path}: two rows or two columns have the same label")
    return Bounds(corner, cols, out)


@dataclass
class Enclosures:
    """Certified balls: rows (label, re, im, radius) of exact fractions; the true value lies within radius of re + im·i."""
    rows: list

    def __len__(self):
        return len(self.rows)

    def describe(self) -> dict:
        return {"enclosures": len(self.rows)}


def read_enclosures(path: str) -> Enclosures:
    """Certified balls (see the module): `label, re, im, radius` per line, exact decimals, a positive radius."""
    rows = _table_head(read_text(path), MAX_ENCLOSURES + 1, 4)    # enough to see a file too long
    if not rows:
        raise DataError(f"{path}: no enclosures")
    if len(rows) > MAX_ENCLOSURES:
        raise DataError(f"{path}: more than {MAX_ENCLOSURES} enclosures")
    out = []
    for n, toks, k in rows:
        where = f"{path}, line {n}"
        if k != 4:
            raise DataError(f"{where}: {k} fields; write label, re, im, radius")
        lab = toks[0]
        if not lab or len(lab) > MAX_LABEL or ":" in lab:
            raise DataError(f"{where}: the label must have 1 to {MAX_LABEL} characters and no ':'")
        try:
            re_, im, r = (parse_decimal(t) for t in toks[1:])
        except ValueError as e:
            raise DataError(f"{where}: {e}") from None
        if r <= 0:
            raise DataError(f"{where}: the radius must be positive (an exact value is a ball of positive radius too)")
        out.append((lab, re_, im, r))
    labels = [r[0] for r in out]
    if len(set(labels)) != len(labels):
        raise DataError(f"{path}: two enclosures have the same label")
    return Enclosures(out)
