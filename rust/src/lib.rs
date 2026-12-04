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
//! - [`bigint`]: integers of any size (+, −, ×, floor division, decimal), as Python's `int`.
//! - [`field`]: scalar fields on the pixel grid (marching-squares contours so far).
//! - [`forge`]: the pixel-art generators (stone, terrain and cave tiles, critters, gems, L-system trees, skies, Julia)
//!   and the pictures of classical mathematics (domain colouring, logistic map, Ulam spiral, times-table circle, Fourier, the sandpile identity).
//! - [`render`]: recipe → normal form → canvas → PNG and content hash, as `exactfig record` does for these generators.

pub mod bigint;
pub mod canvas;
pub mod dither;
pub mod field;
pub mod fmath;
pub mod forge;
pub mod json;
pub mod palette;
pub mod png;
pub mod pxmath;
pub mod registry;
pub mod render;
pub mod rng;
pub mod sha256;
