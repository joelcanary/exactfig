//! exactfig, in Rust.
//!
//! The Python package in `exactfig/` is being ported here module by module, until the whole project is Rust. Each
//! ported module must reproduce the Python one bit for bit: the Python code is the oracle until the port covers the
//! gallery, and the tests in `rust/tests/` compare against fixtures that the Python code writes.
//!
//! Ported so far:
//!
//! - [`fmath`]: portable floating-point maths (fdlibm with basic arithmetic only), the base of every generator.
//! - [`sha256`]: SHA-256 without dependencies (seeds now, provenance hashes later).
//! - [`rng`]: deterministic randomness, xorshift32 seeded by SHA-256, stream for stream.
//! - [`png`]: the PNG writer and reader, with its own deflate and inflate; checked on the pixels of every gallery PNG.
//! - [`palette`]: OKLab, the built-in palettes and their builders, and the nearest colour.
//! - [`pxmath`]: dithering, noise, Worley, automata, fractals, curves, Bresenham, signed distances, Poisson disc.
//! - [`canvas`]: the grid of palette indices with its primitives, shading, outline, scaling and PNG output.
//! - [`json`]: a JSON reader that gives the values `json.loads` gives (NaN and ±Infinity included, key order kept).
//! - [`dither`]: a scalar field onto a palette ramp, ordered (Bayer) or by error diffusion.
//! - [`registry`]: the closed parameter schemas of the ported generators, with Python's messages.
//! - [`bigint`]: integers of any size (+, −, ×, floor division, decimal, bits, correctly rounded `float()` and true
//!   division, `isqrt`, modular powers), as Python's `int`.
//! - [`rational`]: exact fractions with the values and the text of Python's `Fraction`.
//! - [`pystr`]: Python's text rules the data readers rely on (`strip`, `split`, `splitlines`, `float()`, `ascii()`).
//! - [`dataio`]: the readers of data files (CSV, PGM, NPY, JSON, Esri ASCII, Matrix Market, FITS, tables, JSON Lines, raw
//!   bytes and the formats of the checked figures), with Python's doubles and messages.
//! - [`export`]: the exact pixels of an image as CSV, NumPy, PPM, text or TikZ.
//! - [`bundle`]: one file that redraws a figure and checks it with Python alone.
//! - [`stream`]: recipes in, figures out, one JSON line at a time.
//! - [`field`]: scalar fields on the pixel grid: resampling, colour range, Horn's hill-shading, contour levels and
//!   marching-squares iso-lines.
//! - [`scatter`]: exact Delaunay triangulation, piecewise-linear and nearest-sample reconstruction.
//! - [`forge`]: the pixel-art generators (stone, terrain and cave tiles, critters, gems, L-system trees, skies, Julia)
//!   the pictures of classical mathematics (domain colouring, logistic map, Ulam spiral, times-table circle, Fourier,
//!   the sandpile identity), the data generators (a gridded field, scattered samples, boards of k-dependent cells and boxes of cubes, the terms of b-files as bars or in binary, right
//!   triangles with rational sides, colourings of 1..n, lower bounds for the rank of congruent-number curves,
//!   Pratt certificates of primality, catalogues of cell patterns, PNG and PPM pictures)
//!   and the animations (Life-like
//!   automata, waves, the Lorenz attractor, heat on a grid, epicycles, sequences of grids, a box of cubes turning).
//! - [`anim`]: the GIF and APNG writers and readers (LZW included), with the frame hash of the animations.
//! - [`music`]: music.piece, a looping piece from a mathematical sequence (57 sources), harmonised by dynamic
//!   programming with optimal voice leading, written as a Standard MIDI File byte for byte as Python writes it.
//! - [`svg`]: the SVG writer and reader, with the alternative text and the provenance inside the file.
//! - [`render`]: recipe → normal form (input files pinned by SHA-256) → canvas → PNG and content hash, as
//!   `exactfig record` does for these generators.

pub mod anim;
pub mod bigint;
pub mod bundle;
pub mod canvas;
pub mod cli;
pub mod convert;
pub mod cvd;
pub mod dataio;
pub mod dither;
pub mod export;
pub mod field;
pub mod fmath;
pub mod forge;
pub mod json;
pub mod music;
pub mod palette;
pub mod png;
pub mod provenance;
pub mod pxmath;
pub mod pydoc;
pub mod pysrc;
pub mod pystr;
pub mod rational;
pub mod registry;
pub mod render;
pub mod rng;
pub mod rocrate;
pub mod scatter;
pub mod selftest;
pub mod sha256;
pub mod stream;
pub mod svg;
