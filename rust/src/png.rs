//! Minimal PNG writer and reader without dependencies: the Rust port of `exactfig/pixel/png.py`.
//!
//! Writes 8-bit indexed PNGs (colour type 3, PLTE and tRNS) and true-colour RGBA (type 6); reads colour types 0, 2, 3, 4
//! and 6 at 8 bits, non-interlaced, all five row filters. What the manifest signs is the PIXELS ([`pixels_sha256`]), not
//! the compressed bytes: two zlib implementations may compress the same pixels differently, and this one is not zlib.
//! It is deterministic (the same pixels give the same bytes here, on every platform) and its streams are standard
//! zlib (RFC 1950) with DEFLATE (RFC 1951) blocks, LZ77 over a 32 KiB window and the fixed Huffman code.
//!
//! The inflater accepts stored, fixed and dynamic blocks (what zlib writes) and never produces more than the image can
//! hold, so a small file cannot expand into a large allocation.

use crate::sha256::{hex, Sha256};
use std::fmt;

pub const SIG: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Why a file could not be read (the Python version raises `ValueError` with the same text).
#[derive(Debug, Clone, PartialEq)]
pub struct PngError(pub String);

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PngError {}

fn err<T>(s: impl Into<String>) -> Result<T, PngError> {
    Err(PngError(s.into()))
}

// ------------------------------------------------------------------------------------------ checksums

fn crc_table() -> [u32; 256] {
    let mut t = [0u32; 256];
    for (n, e) in t.iter_mut().enumerate() {
        let mut c = n as u32;
        for _ in 0..8 {
            c = if c & 1 == 1 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        *e = c;
    }
    t
}

/// CRC-32 of ISO 3309 / ITU-T V.42, as zlib's crc32.
pub fn crc32(data: &[u8]) -> u32 {
    let t = crc_table();
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = t[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// Adler-32 (RFC 1950).
pub fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for chunk in data.chunks(5552) {
        for &x in chunk {
            a += x as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    (b << 16) | a
}

// ------------------------------------------------------------------------------------------ DEFLATE tables

const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258,
];
const LEN_EXTRA: [u8; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145,
    8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u8; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];

// ------------------------------------------------------------------------------------------ compression

struct BitWriter {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl BitWriter {
    fn put(&mut self, value: u32, bits: u32) {
        self.acc |= (value as u64) << self.n;
        self.n += bits;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }

    /// A Huffman code, most significant bit first (DEFLATE packs codes bit-reversed into the LSB-first stream).
    fn code(&mut self, code: u32, len: u32) {
        let mut r = 0;
        for i in 0..len {
            r |= ((code >> i) & 1) << (len - 1 - i);
        }
        self.put(r, len);
    }

    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

fn fixed_lit(w: &mut BitWriter, sym: u32) {
    match sym {
        0..=143 => w.code(0x30 + sym, 8),
        144..=255 => w.code(0x190 + sym - 144, 9),
        256..=279 => w.code(sym - 256, 7),
        _ => w.code(0xC0 + sym - 280, 8),
    }
}

fn put_length(w: &mut BitWriter, len: usize) {
    let i = LEN_BASE.iter().rposition(|&b| b as usize <= len).unwrap();
    fixed_lit(w, 257 + i as u32);
    if LEN_EXTRA[i] > 0 {
        w.put((len - LEN_BASE[i] as usize) as u32, LEN_EXTRA[i] as u32);
    }
}

fn put_distance(w: &mut BitWriter, dist: usize) {
    let i = DIST_BASE.iter().rposition(|&b| b as usize <= dist).unwrap();
    w.code(i as u32, 5);
    if DIST_EXTRA[i] > 0 {
        w.put((dist - DIST_BASE[i] as usize) as u32, DIST_EXTRA[i] as u32);
    }
}

const WINDOW: usize = 32768;
const MAX_CHAIN: usize = 256;
const HASH_BITS: u32 = 15;

fn hash3(d: &[u8], i: usize) -> usize {
    let v = (d[i] as u32) << 16 | (d[i + 1] as u32) << 8 | d[i + 2] as u32;
    (v.wrapping_mul(0x9E37_79B1) >> (32 - HASH_BITS)) as usize
}

/// A zlib stream (RFC 1950) of `data`: one DEFLATE block with the fixed Huffman code, greedy LZ77 with lazy
/// evaluation of one step, matches of 3 to 258 bytes up to 32 KiB back. Deterministic.
pub fn zlib_compress(data: &[u8]) -> Vec<u8> {
    let mut w = BitWriter {
        out: vec![0x78, 0xDA],
        acc: 0,
        n: 0,
    };
    w.put(1, 1); // BFINAL
    w.put(1, 2); // BTYPE = 01, fixed Huffman
    let n = data.len();
    let mut head = vec![usize::MAX; 1 << HASH_BITS];
    let mut prev = vec![usize::MAX; n.max(1)];
    let insert = |head: &mut Vec<usize>, prev: &mut Vec<usize>, i: usize| {
        if i + 2 < n {
            let h = hash3(data, i);
            prev[i] = head[h];
            head[h] = i;
        }
    };
    let longest = |head: &Vec<usize>, prev: &Vec<usize>, i: usize| -> (usize, usize) {
        if i + 2 >= n {
            return (0, 0);
        }
        let (mut best, mut dist) = (0usize, 0usize);
        let mut cand = head[hash3(data, i)];
        let mut chain = 0;
        let limit = (n - i).min(258);
        while cand != usize::MAX && i - cand <= WINDOW && chain < MAX_CHAIN {
            if data[cand + best.min(limit - 1)] == data[i + best.min(limit - 1)] {
                let mut l = 0;
                while l < limit && data[cand + l] == data[i + l] {
                    l += 1;
                }
                if l > best {
                    best = l;
                    dist = i - cand;
                    if l == limit {
                        break;
                    }
                }
            }
            cand = prev[cand];
            chain += 1;
        }
        if best >= 3 {
            (best, dist)
        } else {
            (0, 0)
        }
    };
    let mut i = 0;
    while i < n {
        let (l, d) = longest(&head, &prev, i);
        if l == 0 {
            fixed_lit(&mut w, data[i] as u32);
            insert(&mut head, &mut prev, i);
            i += 1;
            continue;
        }
        insert(&mut head, &mut prev, i);
        let (l2, _) = longest(&head, &prev, i + 1);
        if l2 > l {
            fixed_lit(&mut w, data[i] as u32); // lazy: a longer match starts one byte later
            i += 1;
            continue;
        }
        put_length(&mut w, l);
        put_distance(&mut w, d);
        for k in i + 1..i + l {
            insert(&mut head, &mut prev, k);
        }
        i += l;
    }
    fixed_lit(&mut w, 256);
    let mut out = w.finish();
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

// ------------------------------------------------------------------------------------------ decompression

struct BitReader<'a> {
    d: &'a [u8],
    pos: usize,
    acc: u64,
    n: u32,
}

impl BitReader<'_> {
    fn bits(&mut self, k: u32) -> Result<u32, PngError> {
        while self.n < k {
            if self.pos >= self.d.len() {
                return err(EOF_MARK);
            }
            self.acc |= (self.d[self.pos] as u64) << self.n;
            self.pos += 1;
            self.n += 8;
        }
        let v = (self.acc & ((1u64 << k) - 1)) as u32;
        self.acc >>= k;
        self.n -= k;
        Ok(v)
    }

    fn align(&mut self) {
        let r = self.n % 8;
        self.acc >>= r;
        self.n -= r;
    }
}

/// A canonical Huffman decoder (counts per length and symbols in code order), as in zlib's puff.c.
struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Huffman, PngError> {
        let mut count = [0u16; 16];
        for &l in lengths {
            count[l as usize] += 1;
        }
        let mut left: i32 = 1;
        for &c in &count[1..] {
            left = 2 * left - c as i32;
            if left < 0 {
                return err("damaged PNG (the image data does not decompress)");
            }
        }
        let mut offs = [0u16; 16];
        for l in 1..15 {
            offs[l + 1] = offs[l] + count[l];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbol[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Huffman { count, symbol })
    }

    fn decode(&self, r: &mut BitReader) -> Result<u16, PngError> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= r.bits(1)? as i32;
            let c = self.count[len] as i32;
            if code - c < first {
                return Ok(self.symbol[(index + (code - first)) as usize]);
            }
            index += c;
            first = (first + c) << 1;
            code <<= 1;
        }
        err("damaged PNG (the image data does not decompress)")
    }
}

/// What the bit reader says when the input runs out (never shown: `zlib_decompress` turns it into the output so far).
const EOF_MARK: &str = "(end of the zlib input)";

/// Inflate a zlib stream, refusing to produce more than `limit` bytes (the image's own size, plus one).
///
/// It behaves as Python's `zlib.decompressobj().decompress(data, limit)`, which `exactfig.pixel.png` uses: a stream cut
/// short gives what it holds so far (the caller then sees the wrong length), a stream that ends checks its Adler-32, and
/// bytes after the end are ignored.
pub fn zlib_decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, PngError> {
    let mut out: Vec<u8> = Vec::new();
    match inflate(data, limit, &mut out) {
        Err(e) if e.0 != EOF_MARK => Err(e),
        _ => Ok(out),
    }
}

fn inflate(data: &[u8], limit: usize, out: &mut Vec<u8>) -> Result<(), PngError> {
    let bad = || PngError("damaged PNG (the image data does not decompress)".into());
    if data.len() < 2 {
        return err(EOF_MARK);
    }
    if data[0] & 0x0F != 8
        || data[0] >> 4 > 7
        || ((data[0] as u32) << 8 | data[1] as u32) % 31 != 0
        || data[1] & 0x20 != 0
    {
        return Err(bad());
    }
    let mut r = BitReader {
        d: &data[2..],
        pos: 0,
        acc: 0,
        n: 0,
    };
    let mut fixed: Option<(Huffman, Huffman)> = None;
    loop {
        let last = r.bits(1)?;
        let kind = r.bits(2)?;
        match kind {
            0 => {
                r.align();
                let len = r.bits(16)?;
                let nlen = r.bits(16)?;
                if len != !nlen & 0xFFFF {
                    return Err(bad());
                }
                for _ in 0..len {
                    if out.len() >= limit {
                        return Ok(());
                    }
                    out.push(r.bits(8)? as u8);
                }
            }
            1 | 2 => {
                let dynamic;
                let (lit, dist) = if kind == 1 {
                    if fixed.is_none() {
                        let mut l = [0u8; 288];
                        for (i, x) in l.iter_mut().enumerate() {
                            *x = match i {
                                0..=143 => 8,
                                144..=255 => 9,
                                256..=279 => 7,
                                _ => 8,
                            };
                        }
                        fixed = Some((Huffman::new(&l)?, Huffman::new(&[5u8; 30])?));
                    }
                    let f = fixed.as_ref().unwrap();
                    (&f.0, &f.1)
                } else {
                    let nlen = r.bits(5)? as usize + 257;
                    let ndist = r.bits(5)? as usize + 1;
                    let ncode = r.bits(4)? as usize + 4;
                    if nlen > 286 || ndist > 30 {
                        return Err(bad());
                    }
                    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut cl = [0u8; 19];
                    for &o in ORDER.iter().take(ncode) {
                        cl[o] = r.bits(3)? as u8;
                    }
                    let ch = Huffman::new(&cl)?;
                    let mut lengths = vec![0u8; nlen + ndist];
                    let mut i = 0;
                    while i < nlen + ndist {
                        let s = ch.decode(&mut r)?;
                        if s < 16 {
                            lengths[i] = s as u8;
                            i += 1;
                            continue;
                        }
                        let (val, rep) = match s {
                            16 => {
                                if i == 0 {
                                    return Err(bad());
                                }
                                (lengths[i - 1], 3 + r.bits(2)? as usize)
                            }
                            17 => (0, 3 + r.bits(3)? as usize),
                            _ => (0, 11 + r.bits(7)? as usize),
                        };
                        if i + rep > nlen + ndist {
                            return Err(bad());
                        }
                        for x in &mut lengths[i..i + rep] {
                            *x = val;
                        }
                        i += rep;
                    }
                    if lengths[256] == 0 {
                        return Err(bad());
                    }
                    dynamic = (Huffman::new(&lengths[..nlen])?, Huffman::new(&lengths[nlen..])?);
                    (&dynamic.0, &dynamic.1)
                };
                loop {
                    let s = lit.decode(&mut r)? as usize;
                    if s < 256 {
                        if out.len() >= limit {
                            return Ok(());
                        }
                        out.push(s as u8);
                    } else if s == 256 {
                        break;
                    } else {
                        let s = s - 257;
                        if s >= 29 {
                            return Err(bad());
                        }
                        let len = LEN_BASE[s] as usize + r.bits(LEN_EXTRA[s] as u32)? as usize;
                        let ds = dist.decode(&mut r)? as usize;
                        if ds >= 30 {
                            return Err(bad());
                        }
                        let d = DIST_BASE[ds] as usize + r.bits(DIST_EXTRA[ds] as u32)? as usize;
                        if d > out.len() {
                            return Err(bad());
                        }
                        for _ in 0..len {
                            if out.len() >= limit {
                                return Ok(());
                            }
                            out.push(out[out.len() - d]);
                        }
                    }
                }
            }
            _ => return Err(bad()),
        }
        if last == 1 {
            break;
        }
    }
    r.align();
    let mut want = 0u32;
    for _ in 0..4 {
        want = want << 8 | r.bits(8)?;
    }
    if want != adler32(out) {
        return Err(bad());
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------ PNG

/// A PNG chunk: length, type, data and the CRC of type and data.
pub fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut kd = Vec::with_capacity(4 + data.len());
    kd.extend_from_slice(kind);
    kd.extend_from_slice(data);
    out.extend_from_slice(&kd);
    out.extend_from_slice(&crc32(&kd).to_be_bytes());
}

fn ihdr(w: u32, h: u32, ctype: u8) -> Vec<u8> {
    let mut v = Vec::with_capacity(13);
    v.extend_from_slice(&w.to_be_bytes());
    v.extend_from_slice(&h.to_be_bytes());
    v.extend_from_slice(&[8, ctype, 0, 0, 0]);
    v
}

/// An indexed PNG: `idx` holds w·h palette indices, `transparent` the index that is transparent, if any.
pub fn encode_indexed(
    w: u32,
    h: u32,
    idx: &[u8],
    palette_rgb: &[[u8; 3]],
    transparent: Option<u8>,
) -> Result<Vec<u8>, PngError> {
    if palette_rgb.len() > 256 {
        return err("indexed PNG holds at most 256 colours");
    }
    let (w_, h_) = (w as usize, h as usize);
    assert_eq!(idx.len(), w_ * h_, "encode_indexed: {} indices for {w}x{h}", idx.len());
    let mut raw = Vec::with_capacity(h_ * (w_ + 1));
    for y in 0..h_ {
        raw.push(0);
        raw.extend_from_slice(&idx[y * w_..(y + 1) * w_]);
    }
    let plte: Vec<u8> = palette_rgb.iter().flatten().copied().collect();
    let mut out = SIG.to_vec();
    chunk(&mut out, b"IHDR", &ihdr(w, h, 3));
    chunk(&mut out, b"PLTE", &plte);
    if let Some(t) = transparent {
        let trns: Vec<u8> = (0..=t).map(|i| if i != t { 255 } else { 0 }).collect();
        chunk(&mut out, b"tRNS", &trns);
    }
    chunk(&mut out, b"IDAT", &zlib_compress(&raw));
    chunk(&mut out, b"IEND", b"");
    Ok(out)
}

/// A true-colour RGBA PNG (colour type 6, 8 bits), filter 0 on every row.
pub fn encode_rgba(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let (w_, h_) = (w as usize, h as usize);
    assert_eq!(rgba.len(), w_ * h_ * 4, "encode_rgba: {} bytes for {w}x{h}", rgba.len());
    let mut raw = Vec::with_capacity(h_ * (4 * w_ + 1));
    for y in 0..h_ {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * w_ * 4..(y + 1) * w_ * 4]);
    }
    let mut out = SIG.to_vec();
    chunk(&mut out, b"IHDR", &ihdr(w, h, 6));
    chunk(&mut out, b"IDAT", &zlib_compress(&raw));
    chunk(&mut out, b"IEND", b"");
    out
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = a as i16 + b as i16 - c as i16;
    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

/// Undo the five PNG row filters (8-bit samples, `bpp` bytes per pixel); `raw` holds h rows of 1 + w·bpp bytes.
pub fn unfilter(raw: &[u8], w: usize, h: usize, bpp: usize) -> Result<Vec<Vec<u8>>, PngError> {
    let stride = w * bpp;
    let mut prev = vec![0u8; stride];
    let mut rows = Vec::with_capacity(h);
    let mut q = 0;
    for _ in 0..h {
        let f = raw[q];
        q += 1;
        let mut line = raw[q..q + stride].to_vec();
        q += stride;
        for i in 0..stride {
            let a = if i >= bpp { line[i - bpp] } else { 0 };
            let b = prev[i];
            let c = if i >= bpp { prev[i - bpp] } else { 0 };
            line[i] = match f {
                0 => line[i],
                1 => line[i].wrapping_add(a),
                2 => line[i].wrapping_add(b),
                3 => line[i].wrapping_add(((a as u16 + b as u16) >> 1) as u8),
                4 => line[i].wrapping_add(paeth(a, b, c)),
                _ => return err(format!("bad PNG filter {f}")),
            };
        }
        prev = line.clone();
        rows.push(line);
    }
    Ok(rows)
}

/// A chunk type for a message: its four letters, or its hex when it is not four ASCII letters (damage could put a
/// newline or any byte there, and the message would carry it), as Python's `png.chunk_name`.
pub fn chunk_name(k: &[u8]) -> String {
    if !k.is_empty() && k.iter().all(u8::is_ascii_alphabetic) {
        k.iter().map(|&b| b as char).collect()
    } else {
        let digits: String = k.iter().map(|b| format!("{b:02x}")).collect();
        format!("0x{digits}")
    }
}

/// (w, h, RGBA8 bytes) of a PNG; a truncated, damaged or oversized file is an error saying which.
pub fn decode(data: &[u8], max_pixels: Option<u64>) -> Result<(u32, u32, Vec<u8>), PngError> {
    if data.len() < 8 || &data[..8] != SIG {
        return err("not a PNG file");
    }
    let mut p = 8;
    let (mut idat, mut plte, mut trns): (Vec<u8>, Option<&[u8]>, Option<&[u8]>) = (Vec::new(), None, None);
    let mut hdr: Option<(u32, u32, u8, u8, u8)> = None;
    while p < data.len() {
        if p + 12 > data.len() {
            return err("truncated PNG (a chunk header is cut off)");
        }
        let n = u32::from_be_bytes(data[p..p + 4].try_into().unwrap()) as usize;
        let kind = &data[p + 4..p + 8];
        if p + 12 + n > data.len() {
            return err(format!("truncated PNG (the {} chunk is cut off)", chunk_name(kind)));
        }
        let body = &data[p + 8..p + 8 + n];
        let want = u32::from_be_bytes(data[p + 8 + n..p + 12 + n].try_into().unwrap());
        if crc32(&data[p + 4..p + 8 + n]) != want {
            return err(format!("damaged PNG (bad checksum in the {} chunk)", chunk_name(kind)));
        }
        p += 12 + n;
        match kind {
            b"IHDR" => {
                if n != 13 {
                    return err("damaged PNG (bad IHDR)");
                }
                let w = u32::from_be_bytes(body[0..4].try_into().unwrap());
                let h = u32::from_be_bytes(body[4..8].try_into().unwrap());
                if w == 0 || h == 0 {
                    return err("PNG of zero width or height");
                }
                if let Some(m) = max_pixels {
                    if w as u64 * h as u64 > m {
                        return err(format!("PNG of {w}x{h} is more than the {m}-pixel limit"));
                    }
                }
                hdr = Some((w, h, body[8], body[9], body[12]));
            }
            b"PLTE" => plte = Some(body),
            b"tRNS" => trns = Some(body),
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
    }
    let (w, h, depth, ctype, interlace) = match hdr {
        Some(x) => x,
        None => return err("damaged PNG (no IHDR)"),
    };
    if depth != 8 || interlace != 0 || ![0u8, 2, 3, 4, 6].contains(&ctype) {
        return err(format!(
            "unsupported PNG (bit depth {depth}, colour type {ctype}, interlace {interlace})"
        ));
    }
    let bpp = match ctype {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        _ => 4,
    };
    let (wu, hu) = (w as usize, h as usize);
    let stride = wu * bpp;
    let need = hu * (stride + 1);
    let raw = zlib_decompress(&idat, need + 1)?;
    if raw.len() != need {
        return err(format!(
            "damaged PNG (image data of {} bytes, {need} expected)",
            raw.len()
        ));
    }
    let rows = unfilter(&raw, wu, hu, bpp)?;
    let mut out = Vec::with_capacity(wu * hu * 4);
    for line in rows {
        match ctype {
            6 => out.extend_from_slice(&line),
            2 => {
                for px in line.chunks_exact(3) {
                    out.extend_from_slice(&[px[0], px[1], px[2], 255]);
                }
            }
            0 => {
                for &v in &line {
                    out.extend_from_slice(&[v, v, v, 255]);
                }
            }
            4 => {
                for px in line.chunks_exact(2) {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
            }
            _ => {
                let pl = match plte {
                    Some(pl) if pl.len() % 3 == 0 => pl,
                    _ => return err("damaged PNG (an indexed image without a valid PLTE)"),
                };
                for &i in &line {
                    let i = i as usize;
                    if 3 * i + 3 > pl.len() {
                        return err(format!(
                            "damaged PNG (colour index {i} beyond a {}-colour palette)",
                            pl.len() / 3
                        ));
                    }
                    let a = match trns {
                        Some(t) if i < t.len() => t[i],
                        _ => 255,
                    };
                    out.extend_from_slice(&[pl[3 * i], pl[3 * i + 1], pl[3 * i + 2], a]);
                }
            }
        }
    }
    Ok((w, h, out))
}

/// Fully transparent pixels count as equal, (0, 0, 0, 0), whatever colour lies under them.
pub fn canonical_rgba(rgba: &[u8]) -> Vec<u8> {
    let mut b = rgba.to_vec();
    for px in b.chunks_exact_mut(4) {
        if px[3] == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        }
    }
    b
}

/// The canonical hash of an image, what the manifest signs: SHA-256 of "exactfig-rgba8\0", the size and the
/// canonical RGBA8 bytes.
pub fn pixels_sha256(w: u32, h: u32, rgba: &[u8]) -> String {
    let mut s = Sha256::new();
    s.update(b"exactfig-rgba8\0");
    s.update(&w.to_be_bytes());
    s.update(&h.to_be_bytes());
    s.update(&canonical_rgba(rgba));
    hex(&s.finish())
}
