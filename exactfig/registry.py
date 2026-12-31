"""
The generator registry / el registro de generadores.

Only code registered here can produce an asset, and each generator declares a closed PARAMETER SCHEMA: unknown parameters are
rejected and every value has a type and a range. There is no "load a bitmap" or "paste these pixels" parameter anywhere, so a
recipe cannot smuggle an image in: what comes out is what the published algorithm computes from a few numbers.
Solo el código registrado produce assets, y cada generador tiene un esquema cerrado de parámetros (nada de colar un bitmap).

Each generator also names the modules it depends on; `code_sha256` hashes their source so the manifest says exactly which code
ran. Bump `version` whenever a change moves any output pixel or byte.
"""
from __future__ import annotations

import hashlib
import os
from dataclasses import dataclass, field
from typing import Any, Callable

from .data.values import UNSHOWN

PKG = os.path.dirname(os.path.abspath(__file__))
ALWAYS = ("rng.py", "fmath.py", "registry.py", "data/values.py")      # what every generator depends on


# ------------------------------------------------------------------------------------------------ parameter schema

@dataclass(frozen=True)
class P:
    """One parameter of a generator's closed schema: its kind, default, bounds or choices, and a line of documentation."""
    kind: str                     # int · float · str · bool · strlist · pair · numdict · text (ASCII) · words · shapes
    default: Any = None
    lo: float | None = None
    hi: float | None = None
    choices: tuple = ()
    maxlen: int = 8
    doc: str = ""

    def check(self, name: str, v):
        """Return `v` converted to this parameter's kind (ints accepted for floats), or raise ValueError saying why not.
        The value is quoted with ascii(), not repr(): repr() leaves a character as it is or escapes it depending on the
        Unicode version of the Python that runs (U+10D41 is escaped by 3.12, printed by 3.14)."""
        bad = ValueError(f"param {name!r}: {ascii(v)} is not a valid {self.kind}"
                         + (f" in [{self.lo}, {self.hi}]" if self.lo is not None else "")
                         + (f" from {list(self.choices)}" if self.choices else ""))
        if self.kind == "int":
            if isinstance(v, bool) or not isinstance(v, int) or not self.lo <= v <= self.hi: raise bad
        elif self.kind == "float":
            if isinstance(v, bool) or not isinstance(v, (int, float)) or not self.lo <= v <= self.hi: raise bad
            v = float(v)
        elif self.kind == "str":
            if not isinstance(v, str) or (self.choices and v not in self.choices): raise bad
        elif self.kind == "text":
            if not isinstance(v, str) or len(v) > self.maxlen or not v.isascii(): raise bad
        elif self.kind == "words":                                    # any language: names of columns, values of cells
            if not isinstance(v, str) or len(v) > self.maxlen or UNSHOWN.search(v): raise bad
        elif self.kind == "bool":
            if not isinstance(v, bool): raise bad
        elif self.kind == "strlist":
            if not isinstance(v, list) or not 1 <= len(v) <= self.maxlen or any(not isinstance(x, str) for x in v): raise bad
            if self.choices and any(x not in self.choices for x in v): raise bad
        elif self.kind == "pair":
            if v is None and self.default is not None: raise bad     # None only where it means something (julia's c)
            if v is not None and (not isinstance(v, list) or len(v) != 2
                                  or any(isinstance(x, bool) or not isinstance(x, (int, float)) or not self.lo <= x <= self.hi for x in v)):
                raise bad
        elif self.kind == "shapes":
            _check_shapes(name, v, self.maxlen)
        elif self.kind == "numdict":
            if not isinstance(v, dict) or len(v) > self.maxlen or any(
                    not isinstance(k, str) or len(k) > 16 or isinstance(x, bool) or not isinstance(x, (int, float)) or abs(x) > 1e6
                    for k, x in v.items()):
                raise bad
        else:
            raise AssertionError(self.kind)
        return v


SHAPE_TYPES = {"line": (2, 2), "polyline": (2, 64), "polygon": (3, 64), "rect": (2, 2), "circle": (1, 1),
               "marker": (1, 64), "arrow": (2, 2), "text": (1, 1), "scalebar": (1, 1)}
SHAPE_KEYS = {"type", "points", "r", "text", "ramp", "fill", "units"}


def _check_shapes(name: str, v, maxlen: int):
    """Annotation shapes (forge/annotate.py): at most `maxlen` shapes, each with a known type, the right number of
    points (at most 64), numbers within ±10⁴ and short ASCII text in the built-in font. Nothing here can hold an image."""
    from .forge.annotate import FONT
    if not isinstance(v, list) or len(v) > maxlen:
        raise ValueError(f"param {name!r}: a list of at most {maxlen} shapes")
    for k, s in enumerate(v):
        where = f"param {name!r}, shape {k}"
        if (not isinstance(s, dict) or set(s) - SHAPE_KEYS or not isinstance(s.get("type"), str)
                or s["type"] not in SHAPE_TYPES):     # a list as the type raised TypeError (unhashable)
            raise ValueError(f"{where}: keys among {sorted(SHAPE_KEYS)}, type one of {sorted(SHAPE_TYPES)}")
        lo, hi = SHAPE_TYPES[s["type"]]
        pts = s.get("points")
        if (not isinstance(pts, list) or not lo <= len(pts) <= hi
                or any(not isinstance(q, list) or len(q) != 2 or any(isinstance(c, bool) or not isinstance(c, (int, float))
                       or not abs(c) <= 1e4 for c in q) for q in pts)):
            raise ValueError(f"{where}: {s['type']} takes {lo}..{hi} points [x, y] with |x|, |y| ≤ 10⁴")
        r = s.get("r", 1)
        if isinstance(r, bool) or not isinstance(r, (int, float)) or not 0 <= r <= 1e4:
            raise ValueError(f"{where}: r must be a number in [0, 10⁴]")
        t = s.get("text", "")
        if not isinstance(t, str) or len(t) > 48 or not t.isascii() or any(ch.upper() not in FONT for ch in t):
            raise ValueError(f"{where}: text is at most 48 characters of the built-in font (A-Z, 0-9, punctuation)")
        if s.get("ramp", "ink") not in DATA_RAMPS or not isinstance(s.get("fill", False), bool) \
                or s.get("units", "pixel") not in ("pixel", "unit"):
            raise ValueError(f"{where}: ramp one of the palette ramps, fill true/false, units pixel or unit")


@dataclass
class Generator:
    """A registered generator: name, version, kind, the function that draws, its parameter schema, the source
    files its output depends on (hashed into code_sha256), default and maximum size, and the input it reads."""
    name: str
    version: str
    kind: str                                   # "image" | "animation" | "midi"
    fn: Callable
    params: dict[str, P]
    modules: tuple[str, ...]                    # rutas relativas al paquete (fichero .py o carpeta)
    summary: str
    size: tuple[int, int] = (32, 32)            # tamaño por defecto (imágenes)
    max_size: int = 512
    data: str | None = None                     # "grid" | "points": the recipe names an input file
    # an animation whose frame count comes from its input: (params, data) -> frames, or None to let the generator
    # refuse; render checks the pixel budget with it before drawing
    frames_of: Callable | None = None
    _code: str | None = field(default=None, repr=False)

    def resolve(self, given: dict) -> dict:
        """Check the given parameters against the schema and return all of them, defaults filled in."""
        if not isinstance(given, dict):              # set() of a number raised TypeError; of a string, took its letters
            raise ValueError(f"{self.name}: params must be an object")
        unknown = set(given) - set(self.params)
        if unknown:
            raise ValueError(f"{self.name}: unknown params {ascii(sorted(unknown))} (known: {sorted(self.params)})")
        return {k: spec.check(k, given[k]) if k in given else spec.default for k, spec in self.params.items()}

    def code_sha256(self) -> str:
        """SHA-256 del código fuente del que depende la salida (finales de línea normalizados a \\n)."""
        if self._code is None:
            files = set()
            for m in self.modules + ALWAYS:
                path = os.path.join(PKG, m)
                if os.path.isdir(path):
                    files |= {os.path.relpath(os.path.join(d, f), PKG) for d, _, names in os.walk(path)
                              for f in names if f.endswith(".py")}
                else:
                    files.add(m)
            h = hashlib.sha256()
            for rel in sorted(f.replace(os.sep, "/") for f in files):
                with open(os.path.join(PKG, rel), "rb") as fh:
                    h.update(rel.encode() + b"\0" + fh.read().replace(b"\r\n", b"\n") + b"\0")
            self._code = h.hexdigest()
        return self._code


RAMPS = ("stone", "moss", "sea", "ember", "sun", "dusk", "ink", "bone", "grey", "all")
DATA_RAMPS = RAMPS + ("seq", "div", "cyc", "paper", "mark", "cat")


def _data_params() -> dict:
    """Parameters shared by the data generators (forge/datavis.py)."""
    return {
        "mode": P("str", "value", choices=("value", "shade", "relief"),
                  doc="colour by value, hill-shade, or both (colour moved along its ramp by the shading)"),
        "ramp": P("str", "seq", choices=DATA_RAMPS, doc="the palette ramp values are mapped to, low to high"),
        "dither": P("str", "none", choices=("none", "bayer", "floyd", "atkinson"),
                    doc="between ramp steps: none (nearest step), ordered Bayer 8×8, or error diffusion"),
        "range": P("pair", None, -1e12, 1e12, doc="[low, high] of the colour scale; default: the data's finite min, max"),
        "contours": P("int", 0, 0, 64, doc="number of evenly spaced iso-lines inside the range"),
        "interval": P("float", 0.0, 0.0, 1e12, doc="iso-lines at every multiple of this value (overrides contours)"),
        "contour_ramp": P("str", "ink", choices=DATA_RAMPS),
        "azimuth": P("float", 315.0, 0.0, 360.0, doc="light direction, degrees clockwise from up (315 = top-left)"),
        "altitude": P("float", 45.0, 0.0, 90.0, doc="light elevation above the horizon, degrees"),
        "exaggeration": P("float", 1.0, 0.0, 1e6, doc="multiplies the values before shading: unit conversion to ground units × vertical exaggeration"),
        "cell": P("float", 1.0, 1e-9, 1e12, doc="ground size of one data cell (field) or data unit (scatter), in value units"),
        "relief": P("float", 2.0, 0.0, 8.0, doc="relief mode: ramp steps moved by full light or full shadow"),
        "nodata_ramp": P("str", "", choices=("",) + DATA_RAMPS, doc="colour for pixels without data; empty = transparent"),
    }


def _box_params() -> dict:
    """The parameters shared by the figures of k-dependent sets in boxes, still and turning."""
    return {
        "k": P("int", 4, 0, 26, doc="every point has at most k of its 26 neighbours (3D kings graph) in the set"),
        "topology": P("str", "torus", choices=("torus", "plane"),
                      doc="torus: the three coordinates wrap around; plane: cells outside the box are empty"),
        "population": P("int", 0, 0, 10 ** 6, doc="every box has exactly this many points; 0 = any"),
        "count": P("int", 0, 0, 100000, doc="the file has exactly this many boxes; 0 = any"),
        "distinct": P("bool", True, doc="refuse two boxes equal up to the symmetries of the box (on the torus "
                                        "with its translations)"),
        "repeat": P("int", 1, 1, 4, doc="periods drawn along each axis"),
        "explode": P("int", 0, 0, 4, doc="empty cube heights between layers (0 = solid; isometric view puts "
                                         "(x, y, z) and (x+1, y+1, z+1) in the same place)"),
        "padding": P("int", 2, 0, 64, doc="pixels around each picture"),
        "max_unit": P("int", 0, 0, 64, doc="largest cube unit in pixels (a cube is 4 units wide); 0 = as large as fits"),
        "color_by": P("str", "height", choices=("height", "one"), doc="colour the cubes by their height, or all alike"),
        "ramp": P("str", "seq", choices=DATA_RAMPS),
        "tone": P("float", 0.6, 0.0, 1.0, doc="position on the ramp when color_by is one"),
        "edge_ramp": P("str", "ink", choices=DATA_RAMPS, doc="outlines: the darkest tone of this ramp"),
        "floor": P("bool", True, doc="draw the outline of the floor of the box"),
        "frame_ramp": P("str", "grey", choices=DATA_RAMPS, doc="the floor outline"),
        "background": P("str", "ink", choices=("",) + DATA_RAMPS),
    }


def _gens() -> dict[str, Generator]:
    from .forge import (annotate, bits, bounds, catalog, circuit, circuit_refutation, coloring, datavis, dependent,
                        dependent3d, enclosures, flora, icons, instances, mathviz, motion, pratt, rank, rawbytes, refutation,
                        sandpile, sequence, skies, sprites, table, tiles, triangle)
    from .music import composer, generator as music_gen
    from .music.sources import SOURCES
    from .music.theory import MODES
    pix = ("pixel",)
    motion_ = ("forge/annotate.py", "forge/motion.py")
    gens = [
        Generator("forge.tile.stone", "1", "image", tiles.stone, {
            "cells": P("int", 4, 1, 32, doc="slabs across the tile"),
            "jitter": P("float", 0.9, 0.0, 1.0, doc="0 = exact grid, 1 = free Voronoi"),
            "mortar": P("float", 0.10, 0.0, 0.6, doc="joint width (F2 − F1 threshold)"),
            "cracks": P("float", 0.4, 0.0, 1.0),
            "ramp": P("str", "stone", choices=RAMPS),
            "joint_ramp": P("str", "ink", choices=RAMPS),
        }, pix + ("forge/tiles.py",), "tileable Voronoi slabs with bevel, fBm grain and ridged cracks"),
        Generator("forge.tile.terrain", "1", "image", tiles.terrain, {
            "world_x": P("int", 0, -100000, 100000, doc="tile column in the world"),
            "world_y": P("int", 0, -100000, 100000, doc="tile row in the world"),
            "scale": P("float", 24.0, 2.0, 512.0, doc="pixels per noise unit"),
            "water": P("float", 0.40, 0.0, 1.0), "sand": P("float", 0.04, 0.0, 0.3),
            "forest": P("float", 0.62, 0.0, 1.0), "rock": P("float", 0.78, 0.0, 1.0),
        }, pix + ("forge/tiles.py",), "fBm terrain in world coordinates (seamless across tiles), Bayer band edges"),
        Generator("forge.tile.cave", "1", "image", tiles.cave, {
            "fill": P("float", 0.53, 0.0, 1.0), "steps": P("int", 4, 0, 12),
            "moss": P("float", 0.35, 0.0, 1.0),
            "ramp": P("str", "stone", choices=RAMPS), "floor_ramp": P("str", "stone", choices=RAMPS),
        }, pix + ("forge/tiles.py",), "tileable cellular-automaton caves with depth-shaded walls"),
        Generator("forge.sprite.critters", "1", "image", sprites.critters, {
            "cell": P("int", 16, 8, 64), "cols": P("int", 4, 1, 32), "count": P("int", 8, 1, 256),
            "ramps": P("strlist", ["moss", "sea", "ember", "sun", "dusk"], choices=RAMPS, maxlen=10),
            "variety": P("float", 0.12, 0.0, 0.5, doc="minimum signature distance between two critters"),
        }, pix + ("forge/sprites.py",), "a sheet of symmetric critters: probability mask, automaton, volume shading", (64, 32)),
        Generator("forge.icon.gem", "1", "image", icons.gem, {
            "shape": P("str", "round", choices=("round", "square", "diamond", "hex", "drop")),
            "facets": P("int", 8, 3, 24), "table": P("float", 0.45, 0.1, 0.9),
            "light_deg": P("float", 225.0, 0.0, 360.0, doc="direction of the light (225 = top-left)"),
            "ramp": P("str", "sea", choices=RAMPS),
        }, pix + ("forge/icons.py",), "SDF gem icon with angular facets", (16, 16)),
        Generator("forge.flora.tree", "2", "image", flora.tree, {
            "preset": P("str", "bush", choices=tuple(flora.PRESETS)), "iterations": P("int", 4, 1, 7),
            "angle": P("float", 24.0, 1.0, 90.0), "sway": P("float", 8.0, 0.0, 45.0),
            "leaf_size": P("float", 3.0, 0.0, 12.0), "foliage": P("float", 0.8, 0.0, 1.0),
            "wood_ramp": P("str", "stone", choices=RAMPS), "leaf_ramp": P("str", "moss", choices=RAMPS),
        }, pix + ("forge/flora.py",), "stochastic L-system tree with Vogel-spiral leaf clumps", (48, 48)),
        Generator("forge.sky.gradient", "1", "image", skies.sky, {
            "ramps": P("strlist", ["dusk", "ember"], choices=RAMPS, maxlen=4), "reverse": P("bool", False),
            "gamma": P("float", 1.0, 0.2, 5.0), "dither": P("str", "floyd", choices=("floyd", "atkinson", "bayer")),
            "star_gap": P("float", 6.0, 0.0, 64.0, doc="Poisson-disc radius between stars in px: 0 = none, otherwise at least 1"),
            "star_band": P("float", 0.45, 0.0, 1.0, doc="top fraction of the sky that gets stars"),
        }, pix + ("forge/skies.py",), "palette-locked gradient sky (error diffusion or Bayer) with Poisson-disc stars", (64, 32)),
        Generator("forge.fractal.julia", "1", "image", skies.julia, {
            "preset": P("int", 0, 0, 63), "c": P("pair", None, -2.0, 2.0, doc="explicit c = [re, im]"),
            "zoom": P("float", 1.0, 0.1, 1000.0), "max_iter": P("int", 32, 4, 512),
            "ramp": P("str", "dusk", choices=RAMPS),
        }, pix + ("forge/skies.py",), "Julia set, escape time to a ramp with Bayer 8×8", (48, 48)),
        Generator("data.field", "1", "image", datavis.field, {
            **_data_params(),
            "resample": P("str", "bilinear", choices=("bilinear", "nearest"), doc="grid → output pixels"),
        }, pix + ("data", "forge/datavis.py"), "a grid of values: colour scale, hill-shading, iso-lines",
            (256, 256), 2048, data="grid"),
        Generator("data.scatter", "1", "image", datavis.scatter, {
            **_data_params(),
            "method": P("str", "linear", choices=("linear", "nearest"),
                        doc="Delaunay piecewise-linear interpolation, or nearest sample (Voronoi cells)"),
            "points": P("str", "none", choices=("none", "dot", "cross"), doc="mark the samples"),
            "point_ramp": P("str", "mark", choices=DATA_RAMPS),
        }, pix + ("data", "forge/datavis.py"), "scattered samples (x, y, value) reconstructed on the raster (exact Delaunay)",
            (256, 256), 2048, data="points"),
        Generator("anim.life", "1", "animation", motion.life, {
            "rule": P("text", "B3/S23", maxlen=24, doc="Life-like rule: birth and survival neighbour counts, e.g. B36/S23"),
            "pattern": P("str", "random", choices=("random",) + tuple(motion.PATTERNS), doc="random soup or a classic pattern"),
            "fill": P("float", 0.35, 0.0, 1.0, doc="random soup: probability that a cell starts alive"),
            "box": P("float", 0.5, 0.0, 1.0, doc="random soup: side of the seeded central box, as a fraction of the board"),
            "wrap": P("bool", True, doc="torus (edges join) or a bounded board"),
            "frames": P("int", 60, 1, 1000), "every": P("int", 1, 1, 64, doc="generations per frame"),
            "delay": P("int", 80, 20, 5000, doc="milliseconds per frame (multiple of 10)"),
            "ramp": P("str", "seq", choices=DATA_RAMPS, doc="live cells by age: newborn at the bright end"),
            "age_step": P("int", 2, 1, 1000, doc="generations per ramp step"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS, doc="dead cells; empty = transparent"),
        }, pix + ("data",) + motion_, "Life-like cellular automata, any B/S rule, coloured by age", (96, 64), 1024),
        Generator("anim.wave", "1", "animation", motion.wave, {
            "scene": P("str", "double-slit", choices=("double-slit", "single-slit", "point", "two-sources")),
            "speed": P("float", 0.5, 0.05, 0.7, doc="Courant number c·dt/dx (stable up to 1/√2)"),
            "period": P("float", 12.0, 3.0, 200.0, doc="source period in time steps"),
            "separation": P("float", 16.0, 1.0, 1000.0, doc="slit or source separation, in cells"),
            "opening": P("float", 4.0, 1.0, 1000.0, doc="slit width, in cells"),
            "sponge": P("int", 10, 1, 200, doc="width of the absorbing border, in cells"),
            "contrast": P("float", 1.5, 0.1, 100.0, doc="amplitude 1/contrast reaches the ends of the ramp"),
            "frames": P("int", 60, 1, 1000), "every": P("int", 4, 1, 64, doc="time steps per frame"),
            "delay": P("int", 60, 20, 5000), "ramp": P("str", "div", choices=DATA_RAMPS),
            "wall_ramp": P("str", "ink", choices=DATA_RAMPS),
        }, pix + ("data",) + motion_, "the 2-D wave equation (leapfrog): slits, diffraction, interference", (128, 80), 1024),
        Generator("anim.lorenz", "1", "animation", motion.lorenz, {
            "sigma": P("float", 10.0, 0.0, 100.0), "rho": P("float", 28.0, 0.0, 200.0), "beta": P("float", 8.0 / 3.0, 0.0, 20.0),
            "start": P("pair", [1.0, 1.0], -100.0, 100.0, doc="initial x, y"), "start_z": P("float", 1.0, -100.0, 200.0),
            "dt": P("float", 0.005, 1e-5, 0.05, doc="RK4 time step"),
            "warmup": P("int", 2600, 0, 1000000, doc="steps run before the first frame (from (1, 1, 1) the orbit circles one "
                        "focus until t ≈ 13.5 before it starts to switch wings)"),
            "steps_per_frame": P("int", 20, 1, 1000), "trail": P("int", 2500, 2, 100000, doc="steps kept in the trail"),
            "view": P("str", "xz", choices=("xz", "xy", "yz")),
            "frames": P("int", 120, 1, 1000), "delay": P("int", 40, 20, 5000),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "head_ramp": P("str", "mark", choices=DATA_RAMPS),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data",) + motion_, "the Lorenz attractor by Runge-Kutta 4, drawn as a fading trail", (128, 128), 1024),
        Generator("anim.diffuse", "1", "animation", motion.diffuse, {
            "alpha": P("float", 0.2, 0.0, 0.25, doc="diffusion number α·dt/dx² (stable up to 1/4)"),
            "frames": P("int", 40, 1, 1000), "every": P("int", 10, 1, 1000, doc="time steps per frame"),
            "delay": P("int", 80, 20, 5000), "ramp": P("str", "seq", choices=DATA_RAMPS),
            "range": P("pair", None, -1e12, 1e12, doc="[low, high] of the colour scale; default: the first frame's min, max"),
        }, pix + ("data",) + motion_, "the heat equation run on a data grid: its own diffusion, frame by frame",
            (128, 128), 1024, data="grid"),
        Generator("compose", "1", "image", None, {},
                  ("render.py",), "stack image layers (any image generator, data included) with over / under / mask",
                  (256, 256), 2048),
        Generator("draw.annotate", "1", "image", annotate.annotate, {
            "shapes": P("shapes", [], maxlen=64, doc="lines, arrows, rectangles, circles, markers, text, scale bars"),
        }, pix + ("forge/annotate.py",), "vector annotations on a transparent canvas (the top layer of a figure)",
            (256, 256), 2048),
        Generator("math.domain", "1", "image", mathviz.domain, {
            "function": P("str", "(z^2-1)(z-2-i)^2/(z^2+2+2i)", choices=tuple(mathviz.FUNCTIONS)),
            "centre": P("pair", [0.0, 0.0], -1e6, 1e6, doc="centre of the view in the complex plane"),
            "span": P("float", 6.0, 1e-9, 1e6, doc="width of the view"),
            "modulus_lines": P("bool", True, doc="iso-lines of |f| at powers of two"),
            "ramp": P("str", "cyc", choices=DATA_RAMPS, doc="cyclic ramp for the phase"),
            "line_ramp": P("str", "ink", choices=DATA_RAMPS),
        }, pix + ("data", "forge/mathviz.py"), "enhanced phase portrait of a complex function (Wegert)", (256, 256), 2048),
        Generator("math.logistic", "1", "image", mathviz.logistic, {
            "r": P("pair", [2.8, 4.0], 0.0, 4.0, doc="range of the parameter r, one column each"),
            "x": P("pair", [0.0, 1.0], 0.0, 1.0, doc="range of x shown, bottom to top"),
            "x0": P("float", 0.5, 0.0, 1.0), "warmup": P("int", 600, 0, 100000), "samples": P("int", 400, 1, 100000),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/mathviz.py"), "bifurcation diagram of the logistic map", (320, 200), 2048),
        Generator("math.ulam", "1", "image", mathviz.ulam, {
            "mode": P("str", "primes", choices=("primes", "residue")),
            "modulus": P("int", 6, 2, 64, doc="residue mode: colour n by n mod m"),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/mathviz.py"), "the Ulam spiral: primes, or residues mod m", (201, 201), 2048),
        Generator("math.modmult", "1", "image", mathviz.modmult, {
            "n": P("int", 200, 2, 5000, doc="points on the circle"), "k": P("float", 2.0, 0.0, 1000.0, doc="multiplier"),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "background": P("str", "ink", choices=("",) + DATA_RAMPS),
            "circle_ramp": P("str", "", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/mathviz.py"), "chords j → k·j mod n on a circle (cardioid, nephroid, …)", (256, 256), 2048),
        Generator("data.image", "1", "image", datavis.image, {
            "resample": P("str", "area", choices=("area", "nearest"),
                          doc="area: exact area-weighted mean in linear light; nearest: the source pixel under each centre"),
            "dither": P("str", "floyd", choices=("none", "bayer", "floyd"),
                        doc="nearest palette colour directly, after a Bayer 8×8 offset, or with Floyd–Steinberg diffusion"),
            "spread": P("float", 48.0, 0.0, 255.0, doc="Bayer: size of the offset, in 0..255 units"),
            "ramp": P("str", "all", choices=DATA_RAMPS, doc="the palette colours a pixel may take"),
            "edges": P("bool", False, doc="draw a Sobel outline where OKLab lightness changes fast"),
            "edge_threshold": P("float", 0.25, 0.0, 10.0, doc="gradient of OKLab lightness above which a pixel is an edge"),
            "edge_ramp": P("str", "ink", choices=DATA_RAMPS),
        }, pix + ("data", "forge/datavis.py"), "a true-colour picture (PNG, PPM) resampled and quantised to the palette",
            (128, 128), 2048, data="image"),
        Generator("data.catalog", "1", "image", catalog.catalog, {
            "rule": P("text", "B3/S23", maxlen=24, doc="Life-like rule the patterns are checked under, e.g. B368/S245"),
            "check": P("str", "still", choices=("still", "oscillator", "ship", "none"),
                       doc="refuse to draw unless every pattern is a still life, an oscillator of `period`, or a ship "
                           "moving by `shift` every `period` generations"),
            "period": P("int", 2, 1, 1000, doc="oscillator or ship: exact period"),
            "shift": P("text", "1,1", maxlen=24, doc="ship: dx,dy per period (y grows downwards)"),
            "strict": P("bool", False, doc="still lifes: refuse pseudo still lifes (islands that split into still groups)"),
            "population": P("int", 0, 0, 100000, doc="every pattern has exactly this many live cells; 0 = any"),
            "count": P("int", 0, 0, 100000, doc="the catalogue has exactly this many patterns (a sequence term); 0 = any"),
            "distinct": P("bool", True, doc="refuse two patterns that are equal up to rotation and reflection"),
            "columns": P("int", 0, 0, 1000, doc="0 = chosen from the number of patterns and the aspect ratio"),
            "padding": P("int", 1, 0, 64, doc="pixels around each pattern inside its tile"),
            "cell_gap": P("int", 1, 0, 16, doc="pixels between neighbouring cells (at most a third of a cell)"),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "tone": P("float", 0.75, 0.0, 1.0, doc="position on the ramp"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/catalog.py") + motion_,
            "a catalogue of cell patterns as a mosaic, checked first (still life / oscillator, population, count)",
            (256, 256), 2048, data="patterns"),
        Generator("data.dependent", "1", "image", dependent.dependent, {
            "k": P("int", 4, 0, 8, doc="every point has at most k of its 8 neighbours (kings graph) in the set"),
            "topology": P("str", "torus", choices=("torus", "plane"),
                          doc="torus: rows and columns wrap around; plane: cells outside the board are empty"),
            "population": P("int", 0, 0, 10 ** 6, doc="every board has exactly this many points; 0 = any"),
            "populations": P("text", "", maxlen=4000, doc="the numbers of points of the boards in file order, "
                                                          "comma-separated (e.g. sequence terms); checked exactly"),
            "count": P("int", 0, 0, 100000, doc="the file has exactly this many boards; 0 = any"),
            "distinct": P("bool", True, doc="refuse two boards equal up to the symmetries of the board (on the "
                                            "torus with its translations)"),
            "columns": P("int", 0, 0, 1000, doc="0 = chosen from the number of boards and the aspect ratio"),
            "padding": P("int", 2, 0, 64, doc="pixels around each board inside its tile"),
            "cell_gap": P("int", 1, 0, 16, doc="pixels between neighbouring cells (at most a third of a cell)"),
            "frame": P("bool", True, doc="draw the outline of each board, so the whole tile shows"),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "tone": P("float", 0.75, 0.0, 1.0, doc="position on the ramp"),
            "frame_ramp": P("str", "grey", choices=DATA_RAMPS, doc="the outline of the boards"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/dependent.py"),
            "boards of cells in which every point has at most k neighbours (kings graph, on the torus or the plane), "
            "checked first: k, the populations, distinct up to symmetry", (256, 256), 2048, data="boards"),
        Generator("data.dependent3d", "1", "image", dependent3d.dependent3d, {
            **_box_params(),
            "columns": P("int", 0, 0, 1000, doc="0 = chosen from the number of boxes and the aspect ratio"),
        }, pix + ("data", "forge/dependent.py", "forge/dependent3d.py") + motion_,
            "boxes of cubes in which every cube has at most k of its 26 neighbours (on the 3D torus or in the box), "
            "checked first, drawn in isometric view", (256, 256), 2048, data="boxes"),
        Generator("anim.dependent3d", "1", "animation", dependent3d.spin3d, {
            **_box_params(),
            "box": P("int", 1, 1, 100000, doc="which box of the file turns (all are checked)"),
            "turns": P("int", 4, 1, 4, doc="quarter turns about the vertical axis"),
            "build": P("bool", True, doc="in each quarter, add the layers one by one from the bottom"),
            "hold": P("int", 8, 1, 100, doc="the finished box stays this many frames"),
            "delay": P("int", 120, 20, 5000),
        }, pix + ("data", "forge/dependent.py", "forge/dependent3d.py") + motion_,
            "one box of a 3D k-dependent set (checked first) turning by quarter turns, built layer by layer",
            (256, 256), 1024, data="boxes", frames_of=dependent3d.spin_frames),
        Generator("data.coloring", "1", "image", coloring.coloring, {
            "check": P("str", "ap", choices=("ap", "schur", "none"),
                       doc="refuse to draw unless no colour holds an arithmetic progression of its length (van der "
                           "Waerden), or no colour holds x, y, x + y (Schur)"),
            "lengths": P("text", "3", maxlen=200, doc="ap: one progression length for every colour, or one per colour"),
            "distinct": P("bool", False, doc="schur: only x < y (weak Schur numbers)"),
            "colors": P("int", 0, 0, 64, doc="number of colours; 0 = from lengths, or any"),
            "length": P("int", 0, 0, 5000, doc="every colouring colours exactly 1..length; 0 = any"),
            "count": P("int", 0, 0, 100000, doc="number of colourings in the file; 0 = any"),
            "proof_sha256": P("text", "", maxlen=64, doc="SHA-256 of the proof that 1..length+1 cannot be coloured "
                              "(recorded in the manifest; an LRAT proof is checked by data.refutation)"),
            "columns": P("int", 0, 0, 5000, doc="numbers per row; 0 = all on one row"),
            "separate": P("bool", True, doc="an empty row between colourings"),
            "cell_gap": P("int", 1, 0, 16, doc="pixels between neighbouring squares (at most a third of a square)"),
            "ramp": P("str", "cyc", choices=DATA_RAMPS, doc="colour c is taken evenly round the ramp"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/coloring.py"),
            "colourings of 1..n (SAT witnesses), checked first: no monochromatic progression (van der Waerden) or sum (Schur)",
            (256, 64), 2048, data="colorings"),
        Generator("data.instances", "1", "image", instances.instances, {
            "mode": P("str", "compare", choices=("compare", "instances"),
                      doc="compare truth and prediction on one panel, or draw one set of instances"),
            "show": P("str", "truth", choices=("truth", "prediction"), doc="instances mode: which set"),
            "partition": P("bool", True, doc="refuse instances that share a pixel (off only to draw raw detections)"),
            "tp": P("int", -1, -1, 1000000, doc="stated true positives (-1 = not stated)"),
            "fp": P("int", -1, -1, 1000000, doc="stated false positives (-1 = not stated)"),
            "fn": P("int", -1, -1, 1000000, doc="stated false negatives (-1 = not stated)"),
            "pq": P("text", "", maxlen=40, doc="stated panoptic quality: a decimal (checked to its digits) or a fraction"),
            "expect": P("text", "", maxlen=400, doc="key=value;… that must match the data's meta (captions)"),
            "ramp": P("str", "cyc", choices=DATA_RAMPS, doc="instances mode: hues of the instances"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/instances.py"),
            "instance masks (COCO RLE) checked first: no empty mask, no overlap, one-to-one IoU > 1/2, exact PQ, captions",
            (256, 256), 2048, data="instances"),
        Generator("data.triangle", "1", "image", triangle.triangles, {
            "squarefree": P("bool", True, doc="every area n is squarefree (the convention for congruent numbers)"),
            "distinct": P("bool", True, doc="no area n appears twice"),
            "count": P("int", 0, 0, 100000, doc="number of triangles in the file; 0 = any"),
            "columns": P("int", 0, 0, 1000, doc="0 = chosen from the number of triangles and the aspect ratio"),
            "ramp": P("str", "seq", choices=DATA_RAMPS, doc="fill: the order of n along the light part of the ramp"),
            "edge_ramp": P("str", "paper", choices=DATA_RAMPS),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/triangle.py"),
            "right triangles with rational sides (congruent numbers), checked exactly: a² + b² = c², a·b/2 = n",
            (256, 256), 2048, data="triangles"),
        Generator("data.rank", "1", "image", rank.rank, {
            "rank": P("int", 0, 0, 8, doc="the lower bound each curve states: its number of points; 0 = any"),
            "curves": P("int", 0, 0, 64, doc="number of curves in the file; 0 = any"),
            "squarefree": P("bool", True, doc="every n is squarefree (the convention for congruent numbers)"),
            "exact": P("bool", False, doc="the points also reach the upper bound of the 2-descent: the rank is exact"),
            "max_prime": P("int", 1000, 3, 100000, doc="the largest odd prime tried as a witness that a number is not "
                                                       "a square"),
            "text_size": P("int", 2, 1, 4, doc="pixel scale of the 3×5 font"),
            "legend": P("bool", True, doc="a legend of the three coordinates, under the tables"),
            "ramp": P("str", "cat", choices=DATA_RAMPS, doc="cell colour by the coordinate that is not a square: x, "
                                                           "x − n, x + n (cat: safe for colour-blind readers)"),
            "text_ramp": P("str", "ink", choices=DATA_RAMPS),
            "label_ramp": P("str", "paper", choices=DATA_RAMPS),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/rank.py", "forge/annotate.py", "forge/descent.py", "forge/triangle.py"),
            "rank lower bounds (or exact ranks) for y² = x³ − n²x, checked first: points on the curve, every combination "
            "with the torsion outside 2E (a sign or a prime as witness), and the upper bound by 2-descent",
            (320, 320), 2048, data="curves"),
        Generator("data.pratt", "1", "image", pratt.pratt, {
            "prime": P("text", "", maxlen=4000, doc="the prime the certificate proves (its first line); empty = any"),
            "primes": P("int", 0, 0, 100000, doc="number of lines in the certificate; 0 = any"),
            "ramp": P("str", "seq", choices=DATA_RAMPS, doc="node colour by the bits of its prime, along the light part"),
            "edge_ramp": P("str", "grey", choices=DATA_RAMPS),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/pratt.py"),
            "a Pratt certificate of primality as a tree, checked first: p − 1 factored, g of order p − 1, down to 2",
            (256, 160), 2048, data="primes"),
        Generator("data.circuit", "2", "image", circuit.circuit, {
            "function": P("text", "", maxlen=400, doc="what the circuit computes: mod M R, threshold K, parity or "
                                                      "table HEX (bit m = the value on input m)"),
            "inputs": P("int", 0, 0, 20, doc="number of inputs; 0 = the file's"),
            "gates": P("int", 0, 0, 100000, doc="number of gates in the file; 0 = any"),
            "strict": P("bool", True, doc="every gate leads to the output"),
            "proof_sha256": P("text", "", maxlen=64, doc="SHA-256 of a proof that no smaller circuit exists; recorded, "
                                                         "not checked"),
            "ramp": P("str", "cyc", choices=DATA_RAMPS, doc="gate colour by its operation: the operations used, evenly round the ramp (cat: safe for colour-blind readers)"),
            "input_ramp": P("str", "grey", choices=DATA_RAMPS),
            "edge_ramp": P("str", "grey", choices=DATA_RAMPS, doc="wires (middle step) and the 0 cells (a quarter of the way up)"),
            "mark_ramp": P("str", "paper", choices=DATA_RAMPS, doc="the ring of the output and the 1 cells"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/circuit.py"),
            "a Boolean circuit of two-input gates, checked first on every one of its 2^n inputs against the function",
            (480, 320), 2048, data="circuit"),
        Generator("data.circuit_refutation", "1", "image", circuit_refutation.circuit_refutation, {
            "function": P("text", "", maxlen=400, doc="the function, as in data.circuit: mod M R, threshold K, parity "
                                                      "or table HEX"),
            "inputs": P("int", 0, 0, 12, doc="the n of the claim (at least 2)"),
            "gates": P("int", 0, 0, 64, doc="the s of the claim 'no circuit of s gates': the size is at least s + 1"),
            "steps": P("int", 0, 0, 10 ** 7, doc="clauses the proof adds up to the empty one; 0 = any"),
            "ramp": P("str", "cyc", choices=DATA_RAMPS, doc="the three kinds of variable taken evenly round the ramp"),
            "mark_ramp": P("str", "paper", choices=DATA_RAMPS, doc="the column of the empty clause"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/circuit_refutation.py", "forge/circuit.py", "forge/refutation.py",
                  "forge/coloring.py"),
            "an LRAT proof that no circuit of s gates computes the function, checked first against a formula exactfig "
            "writes from the claim", (512, 112), 2048, data="proof"),
        Generator("data.refutation", "1", "image", refutation.refutation, {
            "check": P("str", "ap", choices=("ap", "schur"),
                       doc="the claim refuted: 1..length cannot be coloured without a monochromatic progression of its "
                           "length (van der Waerden), or split into sum-free sets (Schur)"),
            "lengths": P("text", "3", maxlen=200, doc="ap: one progression length for every colour, or one per colour"),
            "distinct": P("bool", False, doc="schur: only x < y (weak Schur numbers)"),
            "colors": P("int", 0, 0, 64, doc="number of colours; 0 = from lengths"),
            "length": P("int", 0, 0, 5000, doc="the n of the claim; the formula is written by exactfig from it"),
            "steps": P("int", 0, 0, 10 ** 7, doc="clauses the proof adds up to the empty one; 0 = any"),
            "ramp": P("str", "cyc", choices=DATA_RAMPS, doc="colour c is taken evenly round the ramp (as data.coloring)"),
            "mark_ramp": P("str", "paper", choices=DATA_RAMPS, doc="the column of the empty clause"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/refutation.py", "forge/coloring.py"),
            "an LRAT proof that 1..n cannot be coloured, checked first against a formula exactfig writes from the claim",
            (512, 112), 2048, data="proof"),
        Generator("data.sequence", "1", "image", sequence.sequence, {
            "scale": P("str", "log", choices=("log", "linear"), doc="bar height: log10(a + 1), or a itself"),
            "new_from": P("int", -1, -1, 10 ** 9, doc="first index of the new terms, drawn in ramp_new; -1 = none"),
            "terms": P("text", "", maxlen=4000, doc="the terms from new_from on, comma-separated; checked exactly"),
            "first": P("int", -1, -1, 10 ** 9, doc="stated first index; -1 = any"),
            "last": P("int", -1, -1, 10 ** 9, doc="stated last index; -1 = any"),
            "count": P("int", 0, 0, 100000, doc="number of terms; 0 = any"),
            "nonneg": P("bool", True, doc="refuse negative terms"),
            "ramp_old": P("str", "grey", choices=DATA_RAMPS), "ramp_new": P("str", "seq", choices=DATA_RAMPS),
            "axis_ramp": P("str", "grey", choices=DATA_RAMPS),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/sequence.py"),
            "the terms of an integer sequence (OEIS b-file) as bars, the new terms highlighted and checked",
            (480, 200), 2048, data="sequence"),
        Generator("data.table", "1", "image", table.table, {
            "where": P("words", "", maxlen=2000, doc="conditions on the records, `column op value` separated by ';' "
                                                     "(>= <= != = > < and ~ for contains); empty = all"),
            "x": P("words", "", maxlen=64, doc="column of numbers or ISO 8601 times; empty = the record's number"),
            "y": P("words", "", maxlen=1000, doc="columns to draw, comma-separated; may be empty to count records"),
            "by": P("words", "", maxlen=64, doc="column whose values split a single y into series; empty = none"),
            "bin": P("float", 0.0, 0.0, 1e15, doc="width in x of the intervals that are aggregated (seconds for times); "
                                                  "0 = every record"),
            "agg": P("str", "mean", choices=("count", "sum", "mean", "min", "max"), doc="what each interval shows"),
            "mark": P("str", "line", choices=("line", "steps", "bars", "points")),
            "scale": P("str", "linear", choices=("linear", "log"), doc="the vertical scale"),
            "limits": P("text", "", maxlen=400, doc="values marked by a dashed line, comma-separated"),
            "claims": P("words", "", maxlen=4000, doc="what must hold of the values drawn, e.g. max(latency)<=250; rows=1440"),
            "marker": P("int", 1, 0, 8, doc="half-side of a point in pixels"),
            "legend": P("bool", True), "grid": P("bool", True), "text_size": P("int", 1, 1, 8),
            "ramp": P("str", "cat", choices=DATA_RAMPS), "limit_ramp": P("str", "mark", choices=DATA_RAMPS),
            "axis_ramp": P("str", "grey", choices=DATA_RAMPS), "text_ramp": P("str", "ink", choices=DATA_RAMPS),
            "background": P("str", "", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/table.py", "forge/annotate.py"),
            "a chart of a table (measurements, logs): filtered, grouped in time, compared, its claims checked first",
            (480, 240), 2048, data="table"),
        Generator("data.bytes", "1", "image", rawbytes.rawbytes, {
            "color_by": P("str", "value", choices=("value", "class", "repeat"),
                          doc="the byte, its class (zero, control, printable, high, 0xff), or the repeated blocks"),
            "order": P("str", "hilbert", choices=("hilbert", "rows")),
            "offset": P("int", 0, 0, 10 ** 9, doc="first byte drawn"),
            "length": P("int", 0, 0, 10 ** 9, doc="bytes drawn; 0 = to the end"),
            "block": P("int", 16, 1, 4096, doc="block size in bytes, for repeats (16 = an AES block)"),
            "columns": P("int", 0, 0, 2048, doc="bytes per row with order rows; 0 = as square as possible"),
            "cell": P("int", 0, 0, 64, doc="pixels per byte; 0 = the largest that fits"),
            "claims": P("text", "", maxlen=1000, doc="what must hold of the bytes, e.g. repeats=0; entropy>7.9; size=4096"),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "plain_ramp": P("str", "grey", choices=DATA_RAMPS),
            "background": P("str", "", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/rawbytes.py"),
            "the bytes of any file (a cipher text, firmware, a capture): value, class or repeated blocks, with its entropy",
            (256, 256), 2048, data="bytes"),
        Generator("data.bits", "1", "image", bits.bits, {
            "combs": P("text", "", maxlen=4000, doc="where the ones are, n:start,step,count separated by ';', each "
                                                    "checked bit for bit"),
            "complete": P("bool", True, doc="with combs: every drawn term has one"),
            "ones": P("text", "", maxlen=4000, doc="number of ones of a term, n:k separated by ';'"),
            "first": P("int", -1, -1, 10 ** 9, doc="first index drawn; -1 = the first of the file"),
            "last": P("int", -1, -1, 10 ** 9, doc="last index drawn; -1 = the last of the file"),
            "count": P("int", 0, 0, 256, doc="number of drawn terms; 0 = any"),
            "scale": P("str", "each", choices=("each", "common"), doc="each row to its own width, or one scale for all"),
            "text_size": P("int", 2, 1, 4, doc="pixel scale of the 3×5 font"),
            "ramp": P("str", "seq", choices=DATA_RAMPS, doc="the ones"),
            "zero_ramp": P("str", "grey", choices=DATA_RAMPS, doc="the line of zeros (the middle step)"),
            "label_ramp": P("str", "paper", choices=DATA_RAMPS, doc="labels"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/bits.py", "forge/annotate.py"),
            "the binary expansions of exact integers (OEIS b-file), the positions of their ones checked bit for bit",
            (480, 160), 2048, data="sequence"),
        Generator("data.bounds", "1", "image", bounds.bounds, {
            "rows": P("int", 0, 0, 64, doc="number of rows of the table; 0 = any"),
            "columns": P("int", 0, 0, 64, doc="number of columns; 0 = any"),
            "exact": P("int", -1, -1, 4096, doc="number of exact cells; -1 = any"),
            "bounded": P("int", -1, -1, 4096, doc="number of cells that are bounds or ranges; -1 = any"),
            "monotone": P("str", "none", choices=("none", "rows", "columns", "both"),
                          doc="the values never decrease left to right along the rows, down the columns, or both"),
            "symmetric": P("bool", False, doc="square, row labels = column labels, cell (i, j) = cell (j, i)"),
            "claims": P("text", "", maxlen=4000, doc="cells the figure states, row,column:cell separated by ';' "
                                                     "(e.g. 5,3:>2173), each checked to allow exactly those integers"),
            "text_size": P("int", 2, 1, 4, doc="pixel scale of the 3×5 font"),
            "legend": P("bool", True, doc="a legend of the kinds of cell present, under the table"),
            "ramp": P("str", "cat", choices=DATA_RAMPS, doc="cell colour by kind: lower bound, exact, range, upper "
                                                           "bound, evenly along the ramp (cat: safe for colour-blind "
                                                           "readers)"),
            "grid_ramp": P("str", "grey", choices=DATA_RAMPS, doc="unknown cells (the middle step)"),
            "text_ramp": P("str", "ink", choices=DATA_RAMPS, doc="the values written in the cells"),
            "label_ramp": P("str", "paper", choices=DATA_RAMPS, doc="row and column labels and the legend"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/bounds.py", "forge/annotate.py"),
            "a table of exact values and bounds (Ramsey, van der Waerden numbers…), checked first: ranges non-empty, "
            "stated cells, order and symmetry", (320, 200), 2048, data="bounds"),
        Generator("data.enclosures", "1", "image", enclosures.enclosures, {
            "rows": P("int", 0, 0, 256, doc="number of enclosures; 0 = any"),
            "min_digits": P("int", 0, 0, 10000, doc="every ball misses 0 by at least this many decimal digits: "
                                                   "|c| ≥ 10^d · r"),
            "claims": P("text", "", maxlen=4000, doc="bounds on |z| the caption quotes, label:>=v or label:<=v separated "
                                                     "by ';', each checked for every z in the ball"),
            "agrees": P("text", "", maxlen=4000, doc="published values each ball must lie near, label:re,im,tol "
                                                     "separated by ';' (|z − ref| ≤ tol for every z in the ball)"),
            "text_size": P("int", 2, 1, 4, doc="pixel scale of the 3×5 font"),
            "legend": P("bool", True, doc="a legend of the two marks under the axis"),
            "ramp": P("str", "seq", choices=DATA_RAMPS, doc="the bar (middle step) and the centre mark (last step)"),
            "grid_ramp": P("str", "grey", choices=DATA_RAMPS, doc="the powers of ten (the middle step)"),
            "label_ramp": P("str", "paper", choices=DATA_RAMPS, doc="labels, the radius mark and the legend"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/enclosures.py", "forge/annotate.py"),
            "certified enclosures (interval arithmetic) on a log10 axis, each ball checked exactly to exclude 0, "
            "with the bounds and published values it is quoted with", (360, 120), 2048, data="enclosures"),
        Generator("math.sandpile", "1", "image", sandpile.sandpile, {
            "n": P("int", 64, 1, 160, doc="side of the grid; the border leaks to a sink"),
            "order": P("text", "", maxlen=400, doc="stated order of the sandpile group (checked for n ≤ 14)"),
            "ramp": P("str", "seq", choices=DATA_RAMPS, doc="0, 1, 2, 3 grains as four steps of the ramp"),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("forge/sandpile.py",), "the identity of the sandpile group on an n × n grid, checked: stable, e ⊕ e = e",
            (256, 256), 2048),
        Generator("math.fourier", "1", "image", mathviz.fourier, {
            "wave": P("str", "square", choices=("square", "sawtooth", "triangle")),
            "orders": P("text", "1,3,9,27", maxlen=64, doc="comma-separated numbers of terms, one curve each (1..2000)"),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "axis_ramp": P("str", "grey", choices=DATA_RAMPS),
            "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data", "forge/mathviz.py"), "Fourier partial sums of a square, sawtooth or triangle wave (Gibbs phenomenon)",
            (320, 200), 2048),
        Generator("anim.epicycles", "1", "animation", motion.epicycles, {
            "curve": P("str", "heart", choices=motion.CURVES),
            "samples": P("int", 256, 8, 1024, doc="points of the curve, and size of the DFT"),
            "terms": P("int", 24, 1, 1024, doc="largest coefficients kept, one circle each"),
            "frames": P("int", 120, 1, 1000), "delay": P("int", 40, 20, 5000),
            "ramp": P("str", "seq", choices=DATA_RAMPS), "circle_ramp": P("str", "grey", choices=DATA_RAMPS),
            "curve_ramp": P("str", "grey", choices=DATA_RAMPS), "background": P("str", "ink", choices=("",) + DATA_RAMPS),
        }, pix + ("data",) + motion_, "a closed curve drawn by epicycles: its discrete Fourier transform, term by term",
            (192, 192), 1024),
        Generator("anim.frames", "1", "animation", motion.frames, {
            "ramp": P("str", "seq", choices=DATA_RAMPS),
            "range": P("pair", None, -1e12, 1e12, doc="[low, high] of the colour scale; default: min, max over all frames"),
            "delay": P("int", 100, 20, 5000),
        }, pix + ("data",) + motion_, "a sequence of grids computed elsewhere (e.g. by Lean), frame by frame",
            (64, 64), 1024, data="frames", frames_of=lambda p, data: len(data.grids)),
        Generator("music.piece", "1", "midi", music_gen.piece, {
            "title": P("text", "Untitled", maxlen=64), "text": P("text", "", maxlen=200),
            "copyright": P("text", "", maxlen=120),
            "source": P("str", "pisano", choices=tuple(SOURCES)), "args": P("numdict", {}, maxlen=4),
            "mode": P("str", "dorian", choices=tuple(MODES)), "tonic": P("int", 62, 36, 84),
            "bpm": P("int", 96, 30, 220), "meter": P("str", "4/4", choices=tuple(composer.METERS)),
            "bars": P("int", 16, 8, 64), "ensemble": P("str", "forest", choices=tuple(composer.ENSEMBLES)),
            "density": P("str", "flow", choices=tuple(composer.DENSITY)), "lush": P("bool", True),
            "perc": P("str", "", choices=("", "hand")),
            "kind": P("str", "day", choices=("day", "night", "combat")),
        }, ("music",), "a looping piece from a mathematical sequence: harmonised by dynamic programming, optimal voice leading"),
    ]
    return {g.name: g for g in gens}


_REG: dict[str, Generator] | None = None


def all_generators() -> dict[str, Generator]:
    """Every registered generator by name (built on first use)."""
    global _REG
    if _REG is None:
        _REG = _gens()
    return _REG


def get(name: str) -> Generator:
    """The generator called `name`; ValueError listing the known names if there is none."""
    reg = all_generators()
    if not isinstance(name, str) or name not in reg:     # a list raised TypeError (unhashable)
        raise ValueError(f"unknown generator {ascii(name)} (known: {', '.join(reg)})")
    return reg[name]
