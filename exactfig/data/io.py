"""
Data input in standard formats / entrada de datos en formatos estándar.

Two shapes of data, each from several standard formats, all read with the standard library only:

  grid    a regular 2-D field of numbers (rows from top to bottom)
            .csv .tsv .txt .dat .xyz
                                 numbers separated by commas, semicolons, tabs or spaces; `#` starts a comment; empty
                                 fields, `nan` and `NA` are missing values
            .pgm                 Netpbm greymap, ASCII (P2) or binary (P5), 8 or 16 bits (big-endian, as the format says)
            .npy                 NumPy array file, format 1.0–3.0, 2-D, C or Fortran order; float16/32/64, signed and
                                 unsigned integers of 1–8 bytes, either byte order, bool (no pickled objects)
            .json                {"values": [[…], …]} or a bare list of rows; `null` is a missing value
            .asc                 Esri ASCII grid (ArcGIS, QGIS, GDAL), `nodata_value` missing
            .mtx                 Matrix Market matrix (SciPy, Julia, MATLAB), sparse or dense
            .fits / .fit / .fts  the first 2-D image of a FITS file (astronomy), scaled, BLANK missing
  points  scattered samples (x, y, value)
            .csv .tsv .txt .dat .xyz
                                 three columns, an optional header row of names
            .json                {"points": [[x, y, v], …]} or {"x": […], "y": […], "value": […]}
  table   named columns and one record per row: measurements, logs, results (data.table)
            .csv .tsv .txt .dat  a header row, then the records, separated by `,` `;` tab `|` or blanks; quoted cells may hold
                                 separators and line breaks; lines that start with `#` are comments
            .jsonl .ndjson       JSON Lines: one flat object per line, its keys the columns
  bytes   any file as the bytes it holds: a cipher text, a firmware image, a capture (data.bytes)
            raw (any extension, `format` must say so)
  image   a true-colour picture to convert to palette pixels (data.image)
            .png                 8-bit grey, grey + alpha, RGB, RGBA or indexed, non-interlaced
            .ppm                 Netpbm pixmap, ASCII (P3) or binary (P6), 8 bits
  frames  a sequence of grids of the same shape (a simulation computed elsewhere, e.g. by a Lean program)
            .json                {"frames": [[[…], …], …]}; any other keys (a "source", a "theorem") are kept as metadata
  patterns a catalogue of cell patterns (e.g. every still life of n cells of a Life-like rule, listed by a search program)
            catalog (any extension, `format` must say so)   one pattern per line, its rows separated by spaces, `O` or `*`
                                 alive and `.` dead, optionally preceded by `WxH:`, which is then checked; `#` or `!`
                                 starts a comment line
  instances instance masks of one image (segmentation): the ground truth and, optionally, a prediction
            instances (a .json file, `format` must say so)  {"width": W, "height": H, "truth": [mask, …],
                                 "prediction": [mask, …], "meta": {"date": "…", …}}; a mask is COCO run-length encoding
                                 {"size": [H, W], "counts": [ …] or "compressed string"} or {"cells": [[x, y], …]}
  triangles right triangles with rational sides (e.g. the triangles of congruent numbers)
            triangles (any extension, `format` must say so)  one per line: `n a b c`, each an integer or a fraction p/q
                                 (legs a, b, hypotenuse c, area n); `#` or `!` starts a comment line
  curves    rational points on the congruent-number curves y² = x³ − n²x (e.g. points that prove a lower bound for the rank)
            ecpoints (any extension, `format` must say so)  one curve per line: `n x1 y1 x2 y2 …`, each an integer or a
                                 fraction p/q, at most 8 points; `#` or `!` starts a comment line
  sequence  terms of an integer sequence
            bfile (any extension, `format` must say so)  the OEIS b-file format: one `n a(n)` per line, `#` comments
  primes    a Pratt certificate: a proof that a number is prime that anyone can check (Lucas's converse of Fermat)
            pratt (any extension, `format` must say so)  one prime per line, `p g q1^e1 q2^e2 …`: a witness g and the
                                 factorisation of p − 1 (`^e` may be left out when e = 1); the first line is the prime the
                                 certificate is for, and every factor q > 2 has a line of its own; `2` alone is allowed;
                                 `#` or `!` starts a comment line
  colorings colourings of 1..n (e.g. a SAT solver's witness that 1..n can be coloured without a monochromatic
            arithmetic progression, or split into sum-free sets)
            coloring (any extension, `format` must say so)  one colouring per line: either one digit per number
                                 (`0112…`, colours 0-9) or numbers separated by spaces or commas; `#` or `!` starts a
                                 comment line
  circuit   a Boolean circuit of two-input gates (a straight-line program), e.g. a smallest circuit found by a search
            circuit (any extension, `format` must say so)  `inputs n` first, then one gate per line `name = op a b`
                                 (a, b are x1..xn or earlier gates; op is and, or, xor, nand, nor, xnor, andnot = a ∧ ¬b,
                                 notand = ¬a ∧ b, ornot = a ∨ ¬b, notor = ¬a ∨ b, or a table t0110 giving op(0,0),
                                 op(0,1), op(1,0), op(1,1)), and `output name` last; `#` or `!` starts a comment line
  proof     a clausal proof that a formula has no solution (the "no" half of a SAT answer), e.g. that 1..n cannot be
            coloured without a monochromatic progression
            lrat (any extension, `format` must say so)  the textual LRAT format of SAT solvers and drat-trim: an added
                                 clause `id lit … 0 hint … 0`, a deletion `id d id … 0`; lines starting with `c` are
                                 comments; binary LRAT is not read
  bounds    a table of exact values and bounds (e.g. the known Ramsey or van der Waerden numbers)
            bounds (any extension, `format` must say so)  rows of cells separated by commas, semicolons or tabs; the
                                 first row is a corner label and the column labels, every other row a row label and its
                                 cells; a cell is an integer `9`, a bound `>170`, `>=171`, `<46`, `<=45` (`≥`, `≤` too), a
                                 range `43..46`, `?` (unknown) or `-` / empty (no such entry); `#` starts a comment
  enclosures  certified balls |z − c| ≤ r around values computed with interval arithmetic
            enclosures (any extension, `format` must say so)  one ball per line, `label, re, im, radius`, separated by
                                 commas, semicolons or tabs; the numbers are exact decimals (`-6.7688`, `3.88e-46`), read
                                 as fractions; the radius is positive; `#` starts a comment

The reader is chosen by `format` or else by the file extension. A file is data, never code: nothing is evaluated, object
arrays are refused, and sizes are capped (`MAX_CELLS`, `MAX_POINTS`, `MAX_BYTES`).

Every number is parsed by Python's `float`/`int`, which round correctly on every platform, so the same file gives the same
doubles everywhere. The recipe pins the file by its SHA-256.
"""
from __future__ import annotations

import os

from .jsontext import LONE_SURROGATE, MAX_DIGITS, MAX_JSON_DEPTH  # noqa: F401
from .readers.boards import (MAX_BOX_SIDE, MAX_COLORING, MAX_COLORS, MAX_PATTERN_SIDE, MAX_PATTERNS,  # noqa: F401
                             Boards, Boxes, Catalog, Colorings, read_boards, read_boards3d, read_catalog, read_coloring)
from .readers.common import (MAX_BYTES, MAX_CELLS, MAX_POINTS, DataError, Grid, Points, _lines, _table,  # noqa: F401
                             _table_head, decode_text, parse_json, read_text, sha256_file)
from .readers.grids import (_NPY_KINDS, MAX_FRAMES, Frames, read_frames_json, read_grid_csv, read_grid_json,  # noqa: F401
                            read_npy, read_pgm, read_points_csv, read_points_json, write_npy, write_pgm)
from .readers.images import MAX_IMAGE_PIXELS, Image, read_png, read_ppm  # noqa: F401
from .readers.instances import (MAX_INSTANCE_PIXELS, MAX_INSTANCES, Instances, _mask_pixels, read_instances,  # noqa: F401
                                rle_counts_from_string, rle_string_from_counts)
from .readers.logic import (GATE_OPS, MAX_CIRCUIT_INPUTS, MAX_GATES, MAX_PROOF_STEPS, Circuit, Proof,  # noqa: F401
                            read_circuit, read_lrat)
from .readers.numbers import (MAX_CURVE_POINTS, MAX_CURVES, MAX_INDEX_DIGITS, MAX_TERMS, Curves, Pratt,  # noqa: F401
                              Sequence, Triangles, read_bfile, read_ecpoints, read_pratt, read_triangles)
from .readers.records import MAX_RAW, MAX_RECORDS, Raw, Table, read_raw, read_table_csv, read_table_jsonl  # noqa: F401
from .readers.science import read_asc, read_fits, read_mtx
from .readers.tables import (MAX_ENCLOSURES, MAX_LABEL, MAX_TABLE_SIDE, Bounds, Enclosures,  # noqa: F401
                             read_bounds, read_enclosures)

# The one table of what can be read: shape of the data → format → reader.
READERS = {
    "grid": {"csv": read_grid_csv, "pgm": read_pgm, "npy": read_npy, "json": read_grid_json, "asc": read_asc,
             "mtx": read_mtx, "fits": read_fits},
    "points": {"csv": read_points_csv, "json": read_points_json},
    "table": {"csv": read_table_csv, "jsonl": read_table_jsonl},
    "bytes": {"raw": read_raw},
    "frames": {"json": read_frames_json},
    "image": {"png": read_png, "ppm": read_ppm},
    "patterns": {"catalog": read_catalog},
    "boards": {"boards": read_boards},
    "boxes": {"boards3d": read_boards3d},
    "colorings": {"coloring": read_coloring},
    "instances": {"instances": read_instances},
    "triangles": {"triangles": read_triangles},
    "curves": {"ecpoints": read_ecpoints},
    "sequence": {"bfile": read_bfile},
    "primes": {"pratt": read_pratt},
    "proof": {"lrat": read_lrat},
    "circuit": {"circuit": read_circuit},
    "bounds": {"bounds": read_bounds},
    "enclosures": {"enclosures": read_enclosures},
}
FORMATS = {shape: tuple(readers) for shape, readers in READERS.items()}
_EXT = {".asc": "asc", ".csv": "csv", ".dat": "csv", ".fit": "fits", ".fits": "fits", ".fts": "fits", ".json": "json",
        ".jsonl": "jsonl", ".mtx": "mtx", ".ndjson": "jsonl", ".npy": "npy", ".pgm": "pgm", ".png": "png", ".ppm": "ppm",
        ".tsv": "csv", ".txt": "csv", ".xyz": "csv"}


def format_of(path: str, fmt: str | None = None) -> str:
    """The reader to use: `fmt` if given, else the one for the file's extension."""
    if fmt:
        return fmt
    ext = os.path.splitext(path)[1].lower()
    if ext not in _EXT:
        raise DataError(f"{path}: unknown data format (give 'format', or use one of {', '.join(sorted(_EXT))})")
    return _EXT[ext]


def load(path: str, shape: str, fmt: str | None = None):
    """Read `path` as data of a `shape` (a key of READERS) with the reader of its format."""
    f = format_of(path, fmt)
    readers = READERS[shape]
    if f not in readers:
        raise DataError(f"{path}: {ascii(f)} cannot hold {shape} data (use one of {', '.join(readers)})")
    return readers[f](path)
