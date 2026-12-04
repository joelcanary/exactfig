//! Animations, GIF and APNG: the Rust port of `exactfig/pixel/anim.py`.
//!
//! Both containers keep the palette lock: every frame is palette indices and the palette sits in the file (GIF global
//! colour table, PNG PLTE). Frames are full size and replace the previous one, so any viewer shows exactly the computed
//! frames. The GIF bytes are Python's, byte for byte (the LZW coder is the same); the APNG bytes are not (its zlib against
//! our deflate), which is why what the manifest signs is [`frames_sha256`]: the size, the frame count and every frame's
//! delay and canonical RGBA, the same for both containers.
//!
//! [`decode`] reads either container back to RGBA frames, composing frame rectangles and disposal as the formats say,
//! and refuses a damaged, truncated or oversized file with Python's message before allocating anything large.

use crate::png::{self, canonical_rgba, crc32};
use crate::sha256::{hex, Sha256};
use std::collections::HashMap;

pub const MAX_FRAMES: u64 = 1000;
/// Canvas pixels × frames; the same cap as the renderer's.
pub const MAX_PIXELS: u64 = 64_000_000;

/// A frame to encode: its delay in milliseconds and its w·h palette indices (`None` is transparent).
pub type Frame = (i64, Vec<Option<i64>>);
/// A decoded animation: width, height and the frames as (delay in milliseconds, RGBA8 bytes).
pub type Decoded = (u32, u32, Vec<(u32, Vec<u8>)>);

type R<T> = Result<T, String>;

fn bit_length(x: u64) -> u32 {
    64 - x.leading_zeros()
}

/// The animation's canonical hash: size, frame count, then every frame's delay and canonical RGBA.
pub fn frames_sha256(w: u32, h: u32, frames: &[(u32, Vec<u8>)]) -> String {
    let mut s = Sha256::new();
    s.update(b"exactfig-anim1\0");
    s.update(&w.to_be_bytes());
    s.update(&h.to_be_bytes());
    s.update(&(frames.len() as u32).to_be_bytes());
    for (delay, rgba) in frames {
        s.update(&delay.to_be_bytes());
        s.update(&canonical_rgba(rgba));
    }
    hex(&s.finish())
}

fn check_canvas(w: u64, h: u64, max_pixels: Option<i64>) -> R<()> {
    if w == 0 || h == 0 {
        return Err("an animation of zero width or height".into());
    }
    let cap = match max_pixels {
        None => MAX_PIXELS as i64,
        Some(m) => m.min(MAX_PIXELS as i64),
    };
    if (w * h) as i64 > cap {
        return Err(format!(
            "an animation of {w}x{h} pixels is more than the {cap}-pixel limit"
        ));
    }
    Ok(())
}

/// Frame k (from 0) must lie inside the canvas, and k + 1 frames must stay within MAX_FRAMES and MAX_PIXELS.
#[allow(clippy::too_many_arguments)]
fn check_frame(k: u64, x0: u64, y0: u64, fw: u64, fh: u64, w: u64, h: u64) -> R<()> {
    if fw == 0 || fh == 0 || x0 + fw > w || y0 + fh > h {
        return Err(format!(
            "frame {k}: a {fw}x{fh} rectangle at ({x0}, {y0}) is not inside the {w}x{h} canvas"
        ));
    }
    if k + 1 > MAX_FRAMES || (k + 1) * w * h > MAX_PIXELS {
        return Err(format!("more than {MAX_FRAMES} frames or {MAX_PIXELS} pixels in all"));
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------ GIF

struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    fn emit(&mut self, code: u32, width: u32) {
        self.acc |= (code as u64) << self.n;
        self.n += width;
        while self.n >= 8 {
            self.out.push((self.acc & 255) as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
}

/// GIF LZW. Code widths follow the decoder's table exactly (it lags the encoder by one entry).
fn lzw_encode(idx: &[u8], min_size: u32) -> Vec<u8> {
    let (clear, eoi) = (1u32 << min_size, (1u32 << min_size) + 1);
    let mut b = Bits {
        out: Vec::new(),
        acc: 0,
        n: 0,
    };
    let mut table: HashMap<u32, u32> = HashMap::new();
    let mut nxt = eoi + 1;
    let mut avail = eoi + 1;
    let mut first = true;
    b.emit(clear, min_size + 1);
    let mut prefix = idx[0] as u32;
    let put = |b: &mut Bits, code: u32, avail: &mut u32, first: &mut bool| {
        b.emit(code, 12.min(bit_length(*avail as u64)));
        if *first {
            *first = false;
        } else if *avail < 4096 {
            *avail += 1;
        }
    };
    for &k in &idx[1..] {
        let key = prefix << 8 | k as u32;
        if let Some(&code) = table.get(&key) {
            prefix = code;
            continue;
        }
        put(&mut b, prefix, &mut avail, &mut first);
        if nxt < 4096 {
            table.insert(key, nxt);
            nxt += 1;
        } else {
            b.emit(clear, 12.min(bit_length(avail as u64)));
            table.clear();
            nxt = eoi + 1;
            avail = eoi + 1;
            first = true;
        }
        prefix = k as u32;
    }
    put(&mut b, prefix, &mut avail, &mut first);
    b.emit(eoi, 12.min(bit_length(avail as u64)));
    if b.n > 0 {
        b.out.push((b.acc & 255) as u8);
    }
    b.out
}

/// GIF LZW decoding of `n` indices. The table is kept as prefix links (code → (prefix, last index), and the first
/// index and length of each string), which is Python's table of tuples without copying them.
fn lzw_decode(data: &[u8], min_size: u32, n: usize) -> R<Vec<u8>> {
    let (clear, eoi) = (1usize << min_size, (1usize << min_size) + 1);
    let mut size = min_size + 1;
    let mut avail = eoi + 1;
    let mut prefix = vec![0usize; 4096];
    let mut last = vec![0u8; 4096];
    let mut first = vec![0u8; 4096];
    let mut len = vec![0usize; 4096];
    for i in 0..clear {
        last[i] = i as u8;
        first[i] = i as u8;
        len[i] = 1;
    }
    let in_table = |code: usize, avail: usize| code < clear || (code > eoi && code < avail);
    let mut out: Vec<u8> = Vec::with_capacity(n + 4096);
    let mut prev: Option<usize> = None;
    let (mut acc, mut nbits, mut pos) = (0u64, 0u32, 0usize);
    let mut buf = Vec::with_capacity(4096);
    while out.len() < n {
        while nbits < size {
            if pos >= data.len() {
                return Err("GIF: image data ends early".into());
            }
            acc |= (data[pos] as u64) << nbits;
            pos += 1;
            nbits += 8;
        }
        let code = (acc & ((1 << size) - 1)) as usize;
        acc >>= size;
        nbits -= size;
        if code == clear {
            size = min_size + 1;
            avail = eoi + 1;
            prev = None;
            continue;
        }
        if code == eoi {
            break;
        }
        let entry_code;
        match prev {
            None => {
                if !in_table(code, avail) {
                    return Err("GIF: bad first code".into());
                }
                entry_code = code;
            }
            Some(p) => {
                let new_first;
                if in_table(code, avail) {
                    new_first = first[code];
                } else if code == avail {
                    new_first = first[p];
                } else {
                    return Err("GIF: bad LZW code".into());
                }
                if avail < 4096 {
                    prefix[avail] = p;
                    last[avail] = new_first;
                    first[avail] = first[p];
                    len[avail] = len[p] + 1;
                    avail += 1;
                    if avail == 1 << size && size < 12 {
                        size += 1;
                    }
                }
                entry_code = code;
            }
        }
        // the string of entry_code, written backwards then reversed (when code == avail it was just added)
        buf.clear();
        let mut c = entry_code;
        loop {
            buf.push(last[c]);
            if len[c] == 1 {
                break;
            }
            c = prefix[c];
        }
        out.extend(buf.iter().rev());
        prev = Some(code);
    }
    if out.len() < n {
        return Err("GIF: too few pixels".into());
    }
    out.truncate(n);
    Ok(out)
}

fn blocks(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len() + data.len() / 255 + 2);
    for c in data.chunks(255) {
        out.push(c.len() as u8);
        out.extend_from_slice(c);
    }
    out.push(0);
    out
}

/// Check what an encoder is given; the colour table (palette, then black for the transparent index if a pixel is
/// transparent) and the transparent index.
#[allow(clippy::too_many_arguments)]
fn prepare(
    kind: &str,
    w: i64,
    h: i64,
    frames: &[Frame],
    palette: &[[i64; 3]],
    max_side: i64,
    max_delay: i64,
    step: i64,
) -> R<(Vec<[u8; 3]>, Option<u8>)> {
    if !(1..=MAX_FRAMES as usize).contains(&frames.len()) {
        return Err(format!("an animation has 1..{MAX_FRAMES} frames"));
    }
    if !((1..=max_side).contains(&w) && (1..=max_side).contains(&h)) {
        return Err(format!(
            "{kind}: the size must be 1..{max_side} pixels a side, not {w}x{h}"
        ));
    }
    if !(1..=256).contains(&palette.len()) || palette.iter().any(|c| c.iter().any(|v| !(0..=255).contains(v))) {
        return Err(format!(
            "{kind}: the palette must be 1..256 colours (r, g, b) of 0..255"
        ));
    }
    let mut pal: Vec<[u8; 3]> = palette.iter().map(|c| [c[0] as u8, c[1] as u8, c[2] as u8]).collect();
    let mut has_alpha = false;
    for (k, (delay, f)) in frames.iter().enumerate() {
        if !(0..=max_delay).contains(delay) {
            return Err(format!(
                "{kind}: frame {k}: the delay must be 0..{max_delay} ms, not {delay}"
            ));
        }
        if delay % step != 0 {
            return Err("GIF delays are in hundredths of a second: use multiples of 10 ms".into());
        }
        if f.len() as i64 != w * h {
            return Err(format!("{kind}: frame {k} has {} pixels, not {w}x{h}", f.len()));
        }
        for c in f {
            match c {
                None => has_alpha = true,
                Some(c) if !(0..pal.len() as i64).contains(c) => {
                    return Err(format!(
                        "{kind}: frame {k}: colour index {c} outside the {}-colour palette",
                        pal.len()
                    ))
                }
                Some(_) => {}
            }
        }
    }
    let mut t = None;
    if has_alpha {
        if pal.len() >= 256 {
            return Err("no room for a transparent index".into());
        }
        t = Some(pal.len() as u8);
        pal.push([0, 0, 0]);
    }
    Ok((pal, t))
}

fn indices(f: &[Option<i64>], t: Option<u8>) -> Vec<u8> {
    f.iter().map(|c| c.map_or(t.unwrap_or(0), |c| c as u8)).collect()
}

/// GIF89a: global colour table, LZW, NETSCAPE2.0 loop, delays in hundredths of a second (multiples of 10 ms).
pub fn encode_gif(w: i64, h: i64, frames: &[Frame], palette: &[[i64; 3]]) -> R<Vec<u8>> {
    let (pal, t) = prepare("GIF", w, h, frames, palette, 65535, 655350, 10)?;
    let has_alpha = t.is_some();
    let bits = bit_length(pal.len() as u64 - 1).max(1);
    let mut out = b"GIF89a".to_vec();
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    out.extend_from_slice(&[0x80 | 0x70 | (bits - 1) as u8, 0, 0]);
    for c in &pal {
        out.extend_from_slice(c);
    }
    out.extend(std::iter::repeat_n(0u8, 3 * ((1usize << bits) - pal.len())));
    out.extend_from_slice(b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00");
    let min_size = bits.max(2);
    for (delay, f) in frames {
        let packed: u8 = if has_alpha { (2 << 2) | 1 } else { 1 << 2 };
        out.extend_from_slice(b"\x21\xf9\x04");
        out.push(packed);
        out.extend_from_slice(&((delay / 10) as u16).to_le_bytes());
        out.push(t.unwrap_or(0));
        out.push(0);
        out.push(0x2c);
        for v in [0u16, 0, w as u16, h as u16] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.push(0);
        out.push(min_size as u8);
        out.extend(blocks(&lzw_encode(&indices(f, t), min_size)));
    }
    out.push(0x3b);
    Ok(out)
}

fn need(data: &[u8], p: usize, n: usize, what: &str) -> R<()> {
    if p + n > data.len() {
        return Err(format!("GIF: the file ends inside {what}"));
    }
    Ok(())
}

fn sub_blocks(data: &[u8], mut p: usize, what: &str) -> R<(Vec<u8>, usize)> {
    let mut body = Vec::new();
    loop {
        need(data, p, 1, what)?;
        let n = data[p] as usize;
        if n == 0 {
            return Ok((body, p + 1));
        }
        need(data, p + 1, n, what)?;
        body.extend_from_slice(&data[p + 1..p + 1 + n]);
        p += 1 + n;
    }
}

fn le16(d: &[u8], p: usize) -> u64 {
    u16::from_le_bytes([d[p], d[p + 1]]) as u64
}

fn decode_gif(data: &[u8], max_pixels: Option<i64>) -> R<Decoded> {
    need(data, 6, 7, "the screen descriptor")?;
    let (w, h, flags) = (le16(data, 6), le16(data, 8), data[10]);
    check_canvas(w, h, max_pixels)?;
    let mut p = 13;
    let mut gct: Option<&[u8]> = None;
    if flags & 0x80 != 0 {
        let n = 2usize << (flags & 7);
        need(data, p, 3 * n, "the global colour table")?;
        gct = Some(&data[p..p + 3 * n]);
        p += 3 * n;
    }
    let (wu, hu) = (w as usize, h as usize);
    let mut canvas = vec![0u8; wu * hu * 4];
    let mut frames: Vec<(u32, Vec<u8>)> = Vec::new();
    let (mut delay, mut transp, mut disposal): (u32, Option<u8>, u8) = (0, None, 0);
    while p < data.len() {
        let b = data[p];
        if b == 0x3b {
            break;
        }
        if b == 0x21 {
            need(data, p, 2, "an extension")?;
            let label = data[p + 1];
            let (body, q) = sub_blocks(data, p + 2, "an extension")?;
            p = q;
            if label == 0xf9 && body.len() >= 4 {
                disposal = (body[0] >> 2) & 7;
                delay = le16(&body, 1) as u32 * 10;
                transp = if body[0] & 1 != 0 { Some(body[3]) } else { None };
            }
            continue;
        }
        if b != 0x2c {
            return Err("GIF: unexpected block".into());
        }
        need(data, p, 10, "an image descriptor")?;
        let (x0, y0, fw, fh, fl) = (
            le16(data, p + 1),
            le16(data, p + 3),
            le16(data, p + 5),
            le16(data, p + 7),
            data[p + 9],
        );
        p += 10;
        check_frame(frames.len() as u64, x0, y0, fw, fh, w, h)?;
        let mut ct = gct;
        if fl & 0x80 != 0 {
            let n = 2usize << (fl & 7);
            need(data, p, 3 * n, "a local colour table")?;
            ct = Some(&data[p..p + 3 * n]);
            p += 3 * n;
        }
        let Some(ct) = ct else {
            return Err("GIF: a frame without a colour table".into());
        };
        if fl & 0x40 != 0 {
            return Err("GIF: interlaced frames are not supported".into());
        }
        need(data, p, 1, "an image")?;
        let min_size = data[p];
        if !(2..=8).contains(&min_size) {
            return Err(format!("GIF: an LZW minimum code size of {min_size} (it is 2 to 8)"));
        }
        let (body, q) = sub_blocks(data, p + 1, "an image")?;
        p = q;
        let (fwu, fhu, x0u, y0u) = (fw as usize, fh as usize, x0 as usize, y0 as usize);
        let idx = lzw_decode(&body, min_size as u32, fwu * fhu)?;
        if *idx.iter().max().unwrap() as usize * 3 + 3 > ct.len() {
            return Err("GIF: frame data shorter than the frame, or a colour index beyond its table".into());
        }
        let before = canvas.clone();
        for j in 0..fhu {
            for i in 0..fwu {
                let c = idx[j * fwu + i];
                if Some(c) == transp {
                    continue;
                }
                let q = ((y0u + j) * wu + x0u + i) * 4;
                let c = c as usize;
                canvas[q..q + 3].copy_from_slice(&ct[3 * c..3 * c + 3]);
                canvas[q + 3] = 255;
            }
        }
        frames.push((delay, canvas.clone()));
        if disposal == 2 {
            for j in 0..fhu {
                let q = ((y0u + j) * wu + x0u) * 4;
                canvas[q..q + 4 * fwu].fill(0);
            }
        } else if disposal == 3 {
            canvas = before;
        }
        (delay, transp, disposal) = (0, None, 0);
    }
    if frames.is_empty() {
        return Err("GIF: no image in the file".into());
    }
    Ok((w as u32, h as u32, frames))
}

// ------------------------------------------------------------------------------------------------ APNG

/// APNG (acTL / fcTL / IDAT / fdAT) for full-size frames of palette indices; delays in milliseconds.
pub fn encode_apng(w: i64, h: i64, frames: &[Frame], palette: &[[i64; 3]]) -> R<Vec<u8>> {
    let (pal, t) = prepare("APNG", w, h, frames, palette, (1 << 31) - 1, 65535, 1)?;
    let (wu, hu) = (w as usize, h as usize);
    let mut out = png::SIG.to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 3, 0, 0, 0]);
    png::chunk(&mut out, b"IHDR", &ihdr);
    let mut actl = (frames.len() as u32).to_be_bytes().to_vec();
    actl.extend_from_slice(&[0, 0, 0, 0]);
    png::chunk(&mut out, b"acTL", &actl);
    png::chunk(&mut out, b"PLTE", &pal.concat());
    if let Some(t) = t {
        let trns: Vec<u8> = (0..=t).map(|i| if i != t { 255 } else { 0 }).collect();
        png::chunk(&mut out, b"tRNS", &trns);
    }
    let mut seq: u32 = 0;
    for (k, (delay, f)) in frames.iter().enumerate() {
        let mut fctl = Vec::with_capacity(26);
        for v in [seq, w as u32, h as u32, 0, 0] {
            fctl.extend_from_slice(&v.to_be_bytes());
        }
        fctl.extend_from_slice(&(*delay as u16).to_be_bytes());
        fctl.extend_from_slice(&1000u16.to_be_bytes());
        fctl.extend_from_slice(&[0, 0]);
        png::chunk(&mut out, b"fcTL", &fctl);
        seq += 1;
        let idx = indices(f, t);
        let mut raw = Vec::with_capacity(hu * (wu + 1));
        for y in 0..hu {
            raw.push(0);
            raw.extend_from_slice(&idx[y * wu..(y + 1) * wu]);
        }
        let z = png::zlib_compress(&raw);
        if k == 0 {
            png::chunk(&mut out, b"IDAT", &z);
        } else {
            let mut body = seq.to_be_bytes().to_vec();
            body.extend_from_slice(&z);
            png::chunk(&mut out, b"fdAT", &body);
            seq += 1;
        }
    }
    png::chunk(&mut out, b"IEND", b"");
    Ok(out)
}

fn be32(d: &[u8], p: usize) -> u64 {
    u32::from_be_bytes([d[p], d[p + 1], d[p + 2], d[p + 3]]) as u64
}

fn be16(d: &[u8], p: usize) -> u64 {
    u16::from_be_bytes([d[p], d[p + 1]]) as u64
}

struct Fctl {
    fw: u64,
    fh: u64,
    x0: u64,
    y0: u64,
    dn: u64,
    dd: u64,
    dispose: u8,
    blend: u8,
}

fn decode_apng(data: &[u8], max_pixels: Option<i64>) -> R<Decoded> {
    if data.len() < 8 || &data[..8] != png::SIG {
        return Err("not a PNG file".into());
    }
    let mut p = 8;
    let mut wh: Option<(u64, u64)> = None;
    let (mut plte, mut trns): (Option<&[u8]>, Option<&[u8]>) = (None, None);
    let mut meta: Vec<(Fctl, Vec<u8>)> = Vec::new();
    let mut actl = false;
    while p < data.len() {
        if p + 12 > data.len() {
            return Err("APNG: truncated (a chunk header is cut off)".into());
        }
        let n = be32(data, p) as usize;
        let kind = &data[p + 4..p + 8];
        let name = png::chunk_name(kind);
        if p + 12 + n > data.len() {
            return Err(format!("APNG: truncated (the {name} chunk is cut off)"));
        }
        let body = &data[p + 8..p + 8 + n];
        if crc32(&data[p + 4..p + 8 + n]) as u64 != be32(data, p + 8 + n) {
            return Err(format!("APNG: bad checksum in the {name} chunk"));
        }
        p += 12 + n;
        match kind {
            b"IHDR" => {
                if n != 13 {
                    return Err("APNG: bad IHDR".into());
                }
                let (w, h) = (be32(body, 0), be32(body, 4));
                if body[8] != 8 || body[9] != 3 || body[12] != 0 {
                    return Err("APNG: only 8-bit indexed, non-interlaced frames are read".into());
                }
                check_canvas(w, h, max_pixels)?;
                wh = Some((w, h));
            }
            b"acTL" => actl = true,
            b"PLTE" => plte = Some(body),
            b"tRNS" => trns = Some(body),
            b"fcTL" => {
                if n != 26 {
                    return Err("APNG: bad fcTL".into());
                }
                let f = Fctl {
                    fw: be32(body, 4),
                    fh: be32(body, 8),
                    x0: be32(body, 12),
                    y0: be32(body, 16),
                    dn: be16(body, 20),
                    dd: be16(body, 22),
                    dispose: body[24],
                    blend: body[25],
                };
                meta.push((f, Vec::new()));
            }
            b"IDAT" if !meta.is_empty() => meta.last_mut().unwrap().1.extend_from_slice(body),
            b"fdAT" if !meta.is_empty() => {
                if n < 4 {
                    return Err("APNG: bad fdAT".into());
                }
                meta.last_mut().unwrap().1.extend_from_slice(&body[4..]);
            }
            b"IEND" => break,
            _ => {}
        }
    }
    if !actl || meta.is_empty() {
        return Err("not an animated PNG (no acTL / fcTL)".into());
    }
    let (Some((w, h)), Some(plte)) = (wh, plte) else {
        return Err("APNG: no IHDR or no valid PLTE".into());
    };
    if plte.is_empty() || plte.len() % 3 != 0 {
        return Err("APNG: no IHDR or no valid PLTE".into());
    }
    let wu = w as usize;
    let mut canvas = vec![0u8; wu * h as usize * 4];
    let mut out = Vec::with_capacity(meta.len());
    for (k, (f, z)) in meta.iter().enumerate() {
        check_frame(k as u64, f.x0, f.y0, f.fw, f.fh, w, h)?;
        let (fw, fh, x0, y0) = (f.fw as usize, f.fh as usize, f.x0 as usize, f.y0 as usize);
        let need = fh * (fw + 1);
        let raw = png::zlib_decompress(z, need + 1)
            .map_err(|_| format!("APNG: the image data of frame {k} does not decompress"))?;
        if raw.len() != need {
            return Err(format!(
                "APNG: frame {k} has {} bytes of image data, {need} expected",
                raw.len()
            ));
        }
        let rows = png::unfilter(&raw, fw, fh, 1).map_err(|e| e.0)?;
        let top = rows.iter().flat_map(|r| r.iter()).copied().max().unwrap_or(0) as usize;
        if top * 3 + 3 > plte.len() {
            return Err(format!(
                "APNG: frame {k} uses a colour index beyond its {}-colour palette",
                plte.len() / 3
            ));
        }
        let before = canvas.clone();
        for (j, line) in rows.iter().enumerate() {
            for (i, &c) in line.iter().enumerate() {
                let c = c as usize;
                let a = match trns {
                    Some(t) if c < t.len() => t[c],
                    _ => 255,
                };
                if a == 0 && f.blend == 1 {
                    continue;
                }
                let q = ((y0 + j) * wu + x0 + i) * 4;
                canvas[q..q + 3].copy_from_slice(&plte[3 * c..3 * c + 3]);
                canvas[q + 3] = a;
            }
        }
        let dd = if f.dd == 0 { 100 } else { f.dd };
        out.push(((f.dn * 1000 / dd) as u32, canvas.clone()));
        if f.dispose == 1 {
            for j in 0..fh {
                let q = ((y0 + j) * wu + x0) * 4;
                canvas[q..q + 4 * fw].fill(0);
            }
        } else if f.dispose == 2 {
            canvas = before;
        }
    }
    Ok((w as u32, h as u32, out))
}

/// GIF or APNG bytes → (w, h, [(delay_ms, RGBA8), …]). `max_pixels` caps the canvas (e.g. the size a manifest
/// recorded); a damaged, truncated or oversized file is an error saying what is wrong.
pub fn decode(data: &[u8], max_pixels: Option<i64>) -> R<Decoded> {
    if data.starts_with(b"GIF") {
        if !(data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a")) {
            return Err("not a GIF file".into());
        }
        return decode_gif(data, max_pixels);
    }
    decode_apng(data, max_pixels)
}
