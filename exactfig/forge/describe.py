"""
Alternative text, exact / texto alternativo, exacto.

A figure needs a text description for readers who cannot see it (screen readers, the `alt` attribute of a web page, a
journal's figure description). Tools that write it after the fact can only guess what a picture shows. exactfig knows:
a data generator draws only after its data have passed the checks its recipe states, so the description can state
those checks as facts. `text` is called after the generator has drawn; it never draws or checks anything itself.

  data.pratt               the prime, the number of certificate lines, what was checked on each
  data.circuit             gates, inputs, depth, the function, how many inputs give 1, checked on all 2^n inputs
  data.circuit_refutation  the claim refuted, the size it proves, the number of clauses up to the empty one
  data.refutation          the colouring claim refuted, n, the colours, the number of clauses
  data.coloring            the colourings, n, the colours, the rule each colour obeys
  data.catalog             the patterns, their cells, the rule, what each was checked to be, distinct or not
  data.dependent           the boards, their sizes and points, k and the topology checked, distinct or not
  data.dependent3d         the boxes, their sides and points, k and the topology checked, distinct or not
  anim.dependent3d         the box that turns, its sides and points, what was checked, the quarter turns
  data.instances           the masks; in compare mode TP, FP, FN and the exact panoptic quality
  data.sequence            the indices, the scale, the largest term, the new terms checked
  data.bits                the indices, the lengths in bits, the combs and numbers of ones checked
  data.table               the records kept, each series with its range, what an interval shows, the claims that held
  data.bytes               the bytes, their different values, entropy and repeated blocks, the claims that held
  data.bounds              the shape, the cells by kind, what was checked (order, symmetry, the stated cells)
  data.enclosures          the number of balls, the digits by which they miss 0, what was checked
  data.triangle            the areas, squarefree or not, a² + b² = c² and a·b/2 = n checked
  math.sandpile            the grid, the checks on the identity, the group order if stated
  anything else            the generator's own summary, its name and the picture's size

Pure functions: the same recipe and data give the same text, in English (the language of the generators' own names
and of most journals), with numbers written in full.
"""
from __future__ import annotations

from ..data.values import UNSHOWN, check_claims
from .circuit import target
from .coloring import parse_lengths

MAX_ALT = 1000


def _num(n: int) -> str:
    """An integer in full, or its digit count when it is very long."""
    s = str(n)
    return s if len(s) <= 40 else f"a {len(s)}-digit number ({s[:12]}…{s[-12:]})"


def function_words(spec: str, n: int) -> str:
    """'mod 3 1' → 'outputs 1 exactly when x1 + … + x5 leaves remainder 1 on division by 3', and so on."""
    toks = spec.split()
    xs = " + ".join(f"x{i}" for i in range(1, n + 1)) if n <= 4 else f"x1 + … + x{n}"
    if toks[0] == "mod":
        return f"outputs 1 exactly when {xs} leaves remainder {toks[2]} on division by {toks[1]}"
    if toks[0] == "threshold":
        return f"outputs 1 exactly when at least {toks[1]} of its {n} inputs are 1"
    if toks[0] == "parity":
        return f"outputs the parity of its {n} inputs"
    return f"computes the function with truth table {toks[1]} (bit m is its value on input m)"


def _pratt(p, data, w, h):
    root = data.nodes[0][0]
    return (f"The Pratt certificate that {_num(root)} is prime, drawn as a tree: {len(data.nodes)} lines, each checked "
            f"(p − 1 is the product of the stated factors and the witness has order exactly p − 1), every factor above "
            f"2 with a line of its own, down to the leaves 2. A node's disc grows with the bits of its prime.")


def _circuit(p, data, w, h):
    n, g = data.inputs, len(data.gates)
    d = {f"x{i}": 0 for i in range(1, n + 1)}
    for name, _, a, b in data.gates:
        d[name] = 1 + max(d[a], d[b])
    ones = bin(target(p["function"], n)).count("1")
    return (f"A Boolean circuit of {g} two-input gates on {n} inputs that {function_words(p['function'], n)}, checked on "
            f"all {1 << n} inputs{'; every gate leads to the output' if p['strict'] else ''}. Inputs on the top row, each "
            f"gate on the row of its depth ({d[data.output]} levels), coloured by its operation, the output ringed; along "
            f"the bottom, its value on each input in order, 1 on {ones} of the {1 << n}.")


def _added(data):
    for k, st in enumerate(data.steps):
        if st[0] == "a" and not st[2]:
            return sum(1 for s in data.steps[:k + 1] if s[0] == "a")
    return sum(1 for s in data.steps if s[0] == "a")


def _circuit_refutation(p, data, w, h):
    n, s = p["inputs"], p["gates"]
    return (f"An LRAT proof, checked step by step against a formula written from the claim, that no circuit of {s} "
            f"two-input gates on {n} inputs {function_words(p['function'], n)}; so such a circuit needs at least {s + 1} "
            f"gates. {_added(data)} added clauses up to the empty one, in proof order from left to right, one row per "
            f"gate, coloured by the kind of variable (choice of inputs, operation, value) most mentioned.")


def _claim(check, ks, r, distinct):
    if check == "ap":
        if len(set(ks)) == 1:
            return f"no colour holds a {ks[0]}-term arithmetic progression"
        return (f"colours 0 to {len(ks) - 1} hold no arithmetic progression of length "
                + ", ".join(str(k) for k in ks) + " respectively")
    if check == "schur":
        return "no colour holds x, y and x + y" + (" with x < y" if distinct else "")
    return "nothing is checked about the colours"


def _refutation(p, data, w, h):
    ks = parse_lengths(p["lengths"]) if p["check"] == "ap" else []
    r = p["colors"] or len(ks)
    return (f"An LRAT proof, checked step by step against a formula written from the claim, that 1..{p['length']} "
            f"cannot be coloured with {r} colours so that {_claim(p['check'], ks, r, p['distinct'])}. "
            f"{_added(data)} added clauses up to the empty one; one row per number, in proof order from left to right, "
            f"coloured by the colour its clauses mention most.")


def _coloring(p, data, w, h):
    cols = data.colorings
    ks = parse_lengths(p["lengths"]) if p["check"] == "ap" else []
    r = p["colors"] or max(1 + max(c) for c in cols)
    n = max(len(c) for c in cols)
    what = "colouring" if len(cols) == 1 else "colourings"
    return (f"{len(cols)} {what} of 1..{n} with {r} colours, checked: {_claim(p['check'], ks, r, p['distinct'])}. "
            f"Each number is a square coloured by its colour, 1 at the top left.")


def _catalog(p, data, w, h):
    pats = data.patterns
    pops = sorted({len(c) for c in pats})
    pop = f"{pops[0]} cells" if len(pops) == 1 else f"{pops[0]} to {pops[-1]} cells"
    what = {"still": ("strict still life" if p["strict"] else "still life"),
            "oscillator": f"oscillator of period exactly {p['period']}",
            "ship": f"spaceship that moves by ({p['shift']}) every {p['period']} generations",
            "none": "pattern"}[p["check"]]
    checked = "checked by simulation" if p["check"] != "none" else "not checked"
    distinct = ", no two equal up to rotation and reflection" if p["distinct"] else ""
    return (f"A catalogue of {len(pats)} patterns of {pop} under the Life-like rule {p['rule']}, each a {what} "
            f"({checked}{distinct}), drawn in a grid, live cells as squares.")


def _dependent(p, data, w, h):
    boards = data.boards
    pops = sorted({len(c) for _, _, c in boards})
    pop = f"{pops[0]} points" if len(pops) == 1 else f"{pops[0]} to {pops[-1]} points"
    sizes = sorted({(bw, bh) for bw, bh, _ in boards})
    size = (f"{sizes[0][0]} by {sizes[0][1]}" if len(sizes) == 1
            else f"sizes from {sizes[0][0]} by {sizes[0][1]} to {sizes[-1][0]} by {sizes[-1][1]}")
    where = "on the torus (rows and columns wrap around)" if p["topology"] == "torus" else "on the board"
    stated = ", with the stated numbers of points" if p["populations"].strip() else ""
    distinct = ", no two the same up to the symmetries of the board" if p["distinct"] else ""
    return (f"{len(boards)} {'board' if len(boards) == 1 else 'boards'} of {size} cells with {pop}, each checked: "
            f"every point has at most {p['k']} of its 8 neighbours {where}{stated}{distinct}. "
            f"Each board is drawn whole and framed, its points as squares.")


def _dependent3d(p, data, w, h):
    boxes = data.boxes
    pops = sorted({len(c) for _, c in boxes})
    pop = f"{pops[0]} points" if len(pops) == 1 else f"{pops[0]} to {pops[-1]} points"
    sizes = sorted({d for d, _ in boxes})
    size = ("x".join(map(str, sizes[0])) if len(sizes) == 1
            else f"sides from {'x'.join(map(str, sizes[0]))} to {'x'.join(map(str, sizes[-1]))}")
    where = "on the 3D torus (all three coordinates wrap around)" if p["topology"] == "torus" else "in the box"
    distinct = ", no two the same up to the symmetries of the box" if p["distinct"] else ""
    rep = f", {p['repeat']} periods along each axis" if p["repeat"] > 1 else ""
    return (f"{len(boxes)} {'box' if len(boxes) == 1 else 'boxes'} of {size} cells with {pop}, each checked: every "
            f"point has at most {p['k']} of its 26 neighbours {where}{distinct}. Drawn in isometric view as unit "
            f"cubes{rep}, coloured by {'height' if p['color_by'] == 'height' else 'one tone'}.")


def _spin3d(p, data, w, h):
    dims, cells = data.boxes[p["box"] - 1]
    build = ", built layer by layer from the bottom" if p["build"] else ""
    return (f"Box {p['box']} of {len(data.boxes)} ({'x'.join(map(str, dims))}, {len(cells)} points; every box checked: "
            f"every point has at most {p['k']} of its 26 neighbours "
            f"{'on the 3D torus' if p['topology'] == 'torus' else 'in the box'}) turning by {p['turns']} quarter "
            f"turns about the vertical axis{build}, in isometric view.")


def _instances(p, data, w, h):
    from .instances import match, panoptic_quality
    if p["mode"] == "instances":
        # the set the generator draws: the truth when the data has no prediction, whatever `show` says
        shown = "truth" if p["show"] == "truth" or data.prediction is None else "prediction"
        masks = data.truth if shown == "truth" else data.prediction
        sep = ", no two sharing a pixel" if p["partition"] else ""
        return (f"{len(masks)} instance masks ({shown}) of a {data.width} × {data.height} image, none empty{sep}, "
                f"each in its own hue.")
    q = panoptic_quality(match(data.truth, data.prediction), len(data.truth), len(data.prediction))
    pq = f"{float(q['pq']):.4f} (exactly {q['pq'].numerator}/{q['pq'].denominator})" if q["pq"] is not None else "undefined"
    return (f"{len(data.truth)} ground-truth instances against {len(data.prediction)} predictions in a "
            f"{data.width} × {data.height} image, matched one to one by IoU above 1/2: {q['tp']} true positives, "
            f"{q['fp']} false positives, {q['fn']} false negatives, panoptic quality {pq}. Agreed pixels in colour, "
            f"pixels only one side has in grey, false positives warm, false negatives cool.")


def _sequence(p, data, w, h):
    terms = data.terms
    first, last = terms[0][0], terms[-1][0]
    new = ""
    if p["new_from"] >= 0:
        k = sum(1 for n, _ in terms if n >= p["new_from"])
        new = f"; the {k} terms from n = {p['new_from']} on are highlighted and checked against the stated values"
    return (f"The terms a({first}) to a({last}) of an integer sequence as bars on a "
            f"{'logarithmic' if p['scale'] == 'log' else 'linear'} scale, the largest {_num(max(a for _, a in terms))}"
            f"{new}.")


def _triangles(p, data, w, h):
    ns = [str(t[0]) for t in data.triangles]
    areas = ", ".join(ns) if len(ns) <= 12 else ", ".join(ns[:12]) + f" and {len(ns) - 12} more"
    return (f"{len(ns)} right triangles with rational sides, of areas {areas}"
            f"{' (each squarefree, a congruent number)' if p['squarefree'] else ''}; for each, a² + b² = c² and "
            f"a·b/2 = n were checked in exact fractions.")


def _rank(p, data, w, h):
    parts = [f"n = {c[0]} (rank {'exactly' if p['exact'] else 'at least'} {len(c[1])})" for c in data.curves]
    combos = sum(((1 << len(c[1])) - 1) * 4 for c in data.curves)
    what = "Exact ranks" if p["exact"] else "Lower bounds for the rank"
    upper = " A complete 2-descent gives the same number as an upper bound." if p["exact"] else ""
    return (f"{what} of the curves y² = x³ − n²x: {'; '.join(parts)}. For each curve, a table of the "
            f"sums of its points plus each of the four torsion points ({combos} in all), each cell naming which of x, "
            f"x − n or x + n is not a square and the witness, its sign or a prime; all checked in exact fractions "
            f"before drawing.{upper}")


def _sandpile(p, data, w, h):
    n = p["n"]
    order = f" Its group order {p['order']} was checked against the number of spanning trees." if p["order"] else ""
    return (f"The identity of the sandpile group of a {n} × {n} grid, computed with Creutz's formula and checked to be "
            f"stable and to satisfy e ⊕ e = e; 0, 1, 2 and 3 grains as four steps of colour.{order}")


def _bounds(p, data, w, h):
    from .bounds import NAMES, kind
    counts = {k: 0 for k in NAMES}
    for _, cells in data.rows:
        for c in cells:
            if c is not None:
                counts[kind(c)] += 1
    parts = [f"{n} {'exact values' if k == 'exact' else NAMES[k].lower() + ('s' if n != 1 else '')}"
             for k, n in counts.items() if n and k != "exact"]
    parts = ([f"{counts['exact']} exact value{'s' if counts['exact'] != 1 else ''}"] if counts["exact"] else []) + parts
    checks = ["every range non-empty"]
    if p["monotone"] != "none":
        checks.append({"rows": "the values not decreasing along the rows", "columns": "the values not decreasing down "
                       "the columns", "both": "the values not decreasing along rows and columns"}[p["monotone"]])
    if p["symmetric"]:
        checks.append("the table symmetric")
    from .bounds import parse_claims
    claims = parse_claims(p["claims"])
    if claims:
        shown = "; ".join(f"{r}, {c}: {cell[0]}" for r, c, cell in claims[:6])
        checks.append(f"the stated cells ({shown}{' …' if len(claims) > 6 else ''})")
    return (f"A table of {len(data.rows)} rows by {len(data.cols)} columns ({data.corner}): {', '.join(parts)}. Each "
            f"cell shows its value and is coloured by its kind. Checked before drawing: {', '.join(checks)}.")


def _enclosures(p, data, w, h):
    from .enclosures import check, parse_agrees, parse_claims
    rows = check(data.rows, p)
    lo = min(rows, key=lambda r: r[3])
    checks = ["every ball excludes 0"]
    if p["min_digits"]:
        checks.append(f"by at least {p['min_digits']} digits")
    claims = parse_claims(p["claims"])
    if claims:
        checks.append(f"{len(claims)} stated bound{'s' if len(claims) != 1 else ''} on |z|, for every value in the ball")
    agrees = parse_agrees(p["agrees"])
    if agrees:
        checks.append(f"agreement with {len(agrees)} published value{'s' if len(agrees) != 1 else ''} within the stated "
                      f"tolerance")
    return (f"{len(rows)} certified enclosures |z − c| ≤ r on a logarithmic axis: for each, a bar from the radius r to "
            f"the distance |c| of the centre from 0, and the number of decimal digits by which the ball misses 0 (from "
            f"{lo[3]} for {lo[0]} to {max(r[3] for r in rows)}). Checked exactly before drawing: {', '.join(checks)}.")


def _claimed(held):
    return f" Checked before drawing: {'; '.join(held)}." if held else ""


def _table(p, data, w, h):
    from .table import series
    got = series(data, p)
    kind = {"line": "Line chart", "steps": "Step chart", "bars": "Bar chart", "points": "Dot plot"}[p["mark"]]
    n = len(got["series"])
    each = "; ".join(f"{UNSHOWN.sub('?', label)}: {len(pts)} value{'s' if len(pts) != 1 else ''}, from {min(v for _, v in pts)!r} to "
                     f"{max(v for _, v in pts)!r}" for label, pts in got["series"])
    kept = f"{got['rows']} of {len(data.rows)} records" + (f" (those with {p['where'].strip()})" if p["where"].strip() else "")
    unit = " seconds" if got["time"] else ""
    group = f", the {p['agg']} in each interval of {p['bin']!r}{unit}" if p["bin"] > 0 else ""
    return (f"{kind} of {n} series against {p['x'] or 'the number of the record'}, from {kept}{group}"
            f"{', on a logarithmic scale' if p['scale'] == 'log' else ''}. {each}.{_claimed(got['claims'])}")


def _bytes(p, data, w, h):
    from .rawbytes import selected, statistics
    st = statistics(selected(data, p), p["block"])
    colour = {"value": "its value", "class": "its class (zero, control, printable, high, 0xff)",
              "repeat": f"the repeated blocks of {p['block']} bytes"}[p["color_by"]]
    order = "along a Hilbert curve" if p["order"] == "hilbert" else "in rows"
    return (f"{st['size']} bytes of a file, one cell each {order}, coloured by {colour}: {st['distinct']} different values, "
            f"entropy {st['entropy']:.4f} bits per byte, {st['repeats']} of {st['blocks']} blocks of {p['block']} bytes equal to "
            f"an earlier one.{_claimed(check_claims(p['claims'], st))}")


def _bits(p, data, w, h):
    from .bits import check, parse_combs, parse_ones
    rows = check(data, p)
    nb = [u[-1] + 1 for _, _, u in rows]
    combs, counts = parse_combs(p["combs"]), parse_ones(p["ones"])
    done = []
    if combs:
        done.append(f"the positions of all the ones of {len(combs)} term{'s' if len(combs) != 1 else ''}, at equal steps "
                    f"("
                    + "; ".join(f"a({n}): {a}" if k == 1 else f"a({n}): {a}, {a + st}" + (", …" if k > 3 else "")
                                + (f", {a + (k - 1) * st}" if k > 2 else "") for n, a, st, k in combs[:12])
                    + (f" and {len(combs) - 12} more)" if len(combs) > 12 else ")"))
    if counts:
        done.append(f"the number of ones of {len(counts)} term{'s' if len(counts) != 1 else ''}")
    span = f"a({rows[0][0]})" if len(rows) == 1 else f"The terms a({rows[0][0]}) to a({rows[-1][0]})"
    size = f"{nb[0]} bits" if len(set(nb)) == 1 else f"{min(nb)} to {max(nb)} bits"
    return (f"{span} of an integer sequence in binary, one per row with the units on the right, {size} long"
            f"{', each row to its own width' if p['scale'] == 'each' else ', all on one scale'}."
            + (f" Checked exactly before drawing: {'; '.join(done)}." if done else ""))


DESCRIBE = {"data.bits": _bits, "data.bounds": _bounds, "data.bytes": _bytes, "data.catalog": _catalog,
            "data.circuit": _circuit, "data.circuit_refutation": _circuit_refutation, "data.coloring": _coloring,
            "data.dependent": _dependent, "data.dependent3d": _dependent3d, "anim.dependent3d": _spin3d,
            "data.enclosures": _enclosures, "data.instances": _instances, "data.pratt": _pratt, "data.rank": _rank,
            "data.refutation": _refutation, "data.sequence": _sequence, "data.table": _table,
            "data.triangle": _triangles, "math.sandpile": _sandpile}


def text(gen, params: dict, data, w: int, h: int) -> str:
    """The alternative text of one drawn layer (see the module)."""
    fn = DESCRIBE.get(gen.name)
    if fn:
        out = fn(params, data, w, h)
    else:
        kind = {"image": "image", "animation": "animation", "midi": "MIDI piece"}[gen.kind]
        size = f"{w} × {h} pixels, " if gen.kind != "midi" else ""
        out = f"{gen.summary[:1].upper()}{gen.summary[1:]} ({kind}, {size}exactfig generator {gen.name})."
    return out if len(out) <= MAX_ALT else out[:MAX_ALT - 1] + "…"
