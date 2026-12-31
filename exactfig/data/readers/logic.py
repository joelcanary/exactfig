"""
Readers of Boolean circuits and LRAT proofs / circuitos booleanos y pruebas LRAT.
"""
from __future__ import annotations

import re
from dataclasses import dataclass

from .common import DataError, _read, decode_text, read_text

MAX_GATES = 100_000
MAX_CIRCUIT_INPUTS = 20      # the check evaluates all 2^n inputs, bit-parallel
GATE_OPS = {"and": "0001", "or": "0111", "xor": "0110", "nand": "1110", "nor": "1000", "xnor": "1001",
            "andnot": "0010", "notand": "0100", "ornot": "1011", "notor": "1101"}
MAX_PROOF_STEPS = 2_000_000


@dataclass
class Proof:
    """An LRAT proof in file order: ("a", id, lits, hints) for an added clause, ("d", ids) for a deletion."""
    steps: list

    def __len__(self):
        return len(self.steps)

    def describe(self) -> dict:
        added = sum(1 for s in self.steps if s[0] == "a")
        return {"steps": len(self.steps), "added": added, "deletions": len(self.steps) - added}


def _lrat_int(t: str, where: str):
    """An LRAT number: ASCII digits after an optional minus (leading zeros skipped), at most 18 digits; None if `t` is
    not one."""
    d = t[1:] if t[:1] == "-" else t
    if not d or not d.isascii() or not d.isdigit():
        return None
    d = d.lstrip("0") or "0"
    if len(d) > 18:
        raise DataError(f"{where}: a number of more than 18 digits")
    return -int(d) if t[:1] == "-" else int(d)


def read_lrat(path: str) -> Proof:
    """Textual LRAT: `id lit … 0 hint … 0` adds a clause, `id d id … 0` deletes clauses; `c …` is a comment. Numbers
    are ASCII digits after an optional minus."""
    raw = _read(path)
    if b"\x00" in raw[:4096] or raw[:1] in (b"a", b"d"):      # binary LRAT starts each step with the byte 'a' or 'd'
        raise DataError(f"{path}: binary LRAT; write the proof as text (e.g. CaDiCaL --lrat --binary=false)")
    out = []
    for k, line in enumerate(decode_text(raw, path).splitlines(), 1):
        toks = line.split()
        if not toks or toks[0] == "c":
            continue
        where = f"{path}, line {k}"
        if len(toks) >= 2 and toks[1] == "d":
            nums = [_lrat_int(t, where) for t in toks[:1] + toks[2:]]
            if None in nums or len(nums) < 2 or nums[-1] != 0 or min(nums[:-1]) < 1:
                raise DataError(f"{where}: a deletion is 'id d id … 0'")
            out.append(("d", tuple(nums[1:-1])))
        else:
            nums = [_lrat_int(t, where) for t in toks]
            if None in nums:
                raise DataError(f"{where}: an LRAT line is integers, 'id lit … 0 hint … 0'")
            if len(nums) < 3 or nums[0] < 1 or nums[-1] != 0 or nums.count(0) != 2:
                raise DataError(f"{where}: an added clause is 'id lit … 0 hint … 0' (two zeros)")
            z = nums.index(0)
            out.append(("a", nums[0], tuple(nums[1:z]), tuple(nums[z + 1:-1])))
        if len(out) > MAX_PROOF_STEPS:
            raise DataError(f"{path}: more than {MAX_PROOF_STEPS} proof steps")
    if not out:
        raise DataError(f"{path}: no proof step")
    return Proof(out)


@dataclass
class Circuit:
    """A circuit in file order: `inputs` = n, `gates` = [(name, table, a, b)] with table the 4 characters op(0,0),
    op(0,1), op(1,0), op(1,1) and a, b names of inputs (x1..xn) or earlier gates, `output` = a gate name."""
    inputs: int
    gates: list
    output: str

    def __len__(self):
        return len(self.gates)

    def describe(self) -> dict:
        return {"inputs": self.inputs, "gates": len(self.gates), "output": self.output}


_NAME = re.compile(r"[A-Za-z_][A-Za-z0-9_]{0,63}\Z")


def read_circuit(path: str) -> Circuit:
    """`inputs n`, then `name = op a b` per gate, then `output name`; names are checked to be defined before use."""
    n, gates, output, known = None, [], None, {}
    for k, raw in enumerate(read_text(path).splitlines(), 1):
        line = raw.strip()
        if not line or line[0] in "#!":
            continue
        where = f"{path}, line {k}"
        toks = line.split()
        if output is not None:
            raise DataError(f"{where}: nothing may follow the `output` line")
        if n is None:
            if len(toks) != 2 or toks[0] != "inputs" or not (toks[1].isdigit() and toks[1].isascii()):
                raise DataError(f"{where}: the first line is `inputs n`")
            digits = toks[1].lstrip("0")         # int() refuses more than 4300 digits with its own error
            n = int(digits or "0") if len(digits) <= 6 else MAX_CIRCUIT_INPUTS + 1
            if not 1 <= n <= MAX_CIRCUIT_INPUTS:
                raise DataError(f"{where}: between 1 and {MAX_CIRCUIT_INPUTS} inputs")
            known = {f"x{i}": f"line {k}" for i in range(1, n + 1)}
            continue
        if toks[0] == "output":
            if len(toks) != 2 or toks[1] not in known:
                raise DataError(f"{where}: `output name`, with a gate or input defined above")
            output = toks[1]
            continue
        if len(toks) != 5 or toks[1] != "=":
            raise DataError(f"{where}: a gate is `name = op a b`")
        name, op, a, b = toks[0], toks[2], toks[3], toks[4]
        if not _NAME.match(name):
            raise DataError(f"{where}: {ascii(name[:40])} is not a name (a letter, then letters, digits or _)")
        if name in known:
            raise DataError(f"{where}: {name} is already defined ({known[name]})")
        if op in GATE_OPS:
            table = GATE_OPS[op]
        elif len(op) == 5 and op[0] == "t" and set(op[1:]) <= {"0", "1"}:
            table = op[1:]
        else:
            raise DataError(f"{where}: unknown gate {ascii(op[:20])} (use {', '.join(GATE_OPS)} or a table such as t0110)")
        for arg in (a, b):
            if arg not in known:
                raise DataError(f"{where}: {ascii(arg[:40])} is used before it is defined (a circuit has no cycles)")
        known[name] = f"line {k}"
        gates.append((name, table, a, b))
        if len(gates) > MAX_GATES:
            raise DataError(f"{path}: more than {MAX_GATES} gates")
    if n is None:
        raise DataError(f"{path}: no `inputs` line")
    if output is None:
        raise DataError(f"{path}: no `output` line")
    return Circuit(n, gates, output)
