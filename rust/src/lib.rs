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

pub mod canvas;
pub mod fmath;
pub mod palette;
pub mod png;
pub mod pxmath;
pub mod rng;
pub mod sha256;
