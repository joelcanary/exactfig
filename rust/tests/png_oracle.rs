//! The PNG reader and writer against the gallery: every gallery PNG (written by Python's zlib) must decode in Rust to the
//! pixels the manifest recorded (`content_sha256`), and what Rust writes must decode back to the same pixels, in Rust and
//! (through the gallery check in CI) in Python. The compressed bytes may differ between zlib builds; the pixels may not.

use exactfig::png::{
    adler32, crc32, decode, encode_indexed, encode_rgba, pixels_sha256, zlib_compress, zlib_decompress,
};
use exactfig::sha256::{hex, sha256};
use std::path::Path;

#[test]
fn checksums_known_values() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b"IEND"), 0xAE42_6082);
    assert_eq!(adler32(b""), 1);
    assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    let big = vec![0xFFu8; 100_000]; // the modulo has to be taken in time
    let (mut a, mut b) = (1u64, 0u64);
    for &x in &big {
        a = (a + x as u64) % 65521;
        b = (b + a) % 65521;
    }
    assert_eq!(adler32(&big), ((b << 16) | a) as u32);
}

fn lcg(seed: u64) -> impl FnMut() -> u32 {
    let mut s = seed;
    move || {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (s >> 33) as u32
    }
}

#[test]
fn deflate_roundtrip() {
    let mut r = lcg(7);
    let mut cases: Vec<Vec<u8>> = vec![vec![], vec![0], b"abcabcabcabcabcabc".to_vec(), vec![7; 70_000]];
    for n in [1usize, 2, 3, 257, 258, 259, 1000, 40_000, 100_000] {
        cases.push((0..n).map(|_| r() as u8).collect()); // incompressible
        cases.push((0..n).map(|_| (r() % 3) as u8).collect()); // few symbols
        cases.push((0..n).map(|i| (i / 300) as u8 ^ (r() % 2) as u8).collect());
        // long runs, small noise
    }
    for c in cases {
        let z = zlib_compress(&c);
        assert_eq!(zlib_decompress(&z, c.len() + 1).unwrap(), c, "len {}", c.len());
        if !c.is_empty() {
            // as Python's decompressobj: the limit cuts the output, a cut stream gives what it holds, the checksum counts
            assert_eq!(zlib_decompress(&z, c.len() - 1).unwrap(), &c[..c.len() - 1]);
            let cut = zlib_decompress(&z[..z.len() - 5], c.len() + 1).unwrap();
            assert_eq!(cut, &c[..cut.len()]);
            let mut sum = z.clone();
            *sum.last_mut().unwrap() ^= 1;
            assert!(zlib_decompress(&sum, c.len() + 1).is_err());
        }
    }
}

#[test]
fn encode_decode_roundtrip() {
    let mut r = lcg(42);
    for (w, h) in [(1u32, 1u32), (2, 3), (17, 5), (64, 64), (333, 7)] {
        let n = (w * h) as usize;
        let pal: Vec<[u8; 3]> = (0u32..13)
            .map(|k| [(k * 19) as u8, (255 - k * 19) as u8, (k * 37 % 256) as u8])
            .collect();
        let idx: Vec<u8> = (0..n).map(|_| (r() % 13) as u8).collect(); // colour 12 is the transparent one
        let png = encode_indexed(w, h, &idx, &pal, Some(12)).unwrap();
        let (dw, dh, rgba) = decode(&png, None).unwrap();
        assert_eq!((dw, dh), (w, h));
        for (i, &k) in idx.iter().enumerate() {
            let px = &rgba[4 * i..4 * i + 4];
            if k == 12 {
                assert_eq!(px[3], 0);
            } else {
                let c = pal[k as usize];
                assert_eq!(px, [c[0], c[1], c[2], 255]);
            }
        }
        let raw: Vec<u8> = (0..4 * n).map(|_| r() as u8).collect();
        let png = encode_rgba(w, h, &raw);
        let (dw, dh, back) = decode(&png, None).unwrap();
        assert_eq!((dw, dh, back), (w, h, raw.clone()));
        assert!(decode(&png, Some(n as u64 - 1)).is_err() || n == 1);
    }
}

#[test]
fn bad_files_are_refused() {
    let png = encode_rgba(2, 2, &[9u8; 16]);
    assert!(decode(b"not a png", None).is_err());
    assert!(decode(&png[..png.len() - 5], None).is_err());
    let mut bad = png.clone();
    bad[45] ^= 1; // inside IDAT: the CRC no longer matches
    assert!(decode(&bad, None).is_err());
}

/// The text of `"key": "value"` lines, in file order (the manifest is written by json.dump with indent).
fn values(text: &str, key: &str) -> Vec<String> {
    let pat = format!("\"{key}\": \"");
    text.lines()
        .filter_map(|l| {
            l.trim_start()
                .strip_prefix(&pat)
                .map(|v| v.trim_end_matches(',').trim_end_matches('"').to_string())
        })
        .collect()
}

#[test]
fn every_gallery_png_decodes_to_the_recorded_pixels() {
    let gallery = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("gallery");
    let manifest = std::fs::read_to_string(gallery.join("manifest.json")).expect("gallery/manifest.json");
    // each output block has file_sha256 and then its content_sha256 (inputs have a content_sha256 of their own)
    let (mut files, mut contents) = (Vec::new(), Vec::new());
    let mut lines = manifest.lines();
    while let Some(l) = lines.next() {
        if let Some(f) = values(l, "file_sha256").pop() {
            let c = lines
                .by_ref()
                .find_map(|m| values(m, "content_sha256").pop())
                .expect("content_sha256");
            files.push(f);
            contents.push(c);
        }
    }
    let mut n = 0;
    let mut names: Vec<_> = std::fs::read_dir(&gallery)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    names.sort();
    for p in names.into_iter().filter(|p| p.extension().is_some_and(|e| e == "png")) {
        let bytes = std::fs::read(&p).unwrap();
        let fsha = hex(&sha256(&bytes));
        let k = files
            .iter()
            .position(|f| *f == fsha)
            .unwrap_or_else(|| panic!("{} not in the manifest", p.display()));
        let (w, h, rgba) = decode(&bytes, None).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
        assert_eq!(pixels_sha256(w, h, &rgba), contents[k], "{}", p.display());
        // and Rust's writer keeps them
        let (w2, h2, back) = decode(&encode_rgba(w, h, &rgba), None).unwrap();
        assert_eq!(pixels_sha256(w2, h2, &back), contents[k]);
        n += 1;
    }
    assert!(n >= 50, "only {n} PNGs found");
}

#[test]
fn rust_decoder_matches_python_case_for_case() {
    let fixture = include_str!("fixtures/png.txt");
    let (mut cases, mut bad) = (0, Vec::new());
    for line in fixture.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let t: Vec<&str> = line.splitn(4, ' ').collect();
        cases += 1;
        let mp: Option<u64> = if t[1] == "-" { None } else { Some(t[1].parse().unwrap()) };
        let data: Vec<u8> = (0..t[2].len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&t[2][i..i + 2], 16).unwrap())
            .collect();
        let got = match decode(&data, mp) {
            Ok((w, h, rgba)) => format!("ok {w} {h} {}", pixels_sha256(w, h, &rgba)),
            Err(e) => format!("err {}", e.0),
        };
        let want = format!("{} {}", t[0], t.get(3).copied().unwrap_or(""));
        if got != want {
            bad.push(format!(
                "{} {} [{} bytes]
   python: {want}
   rust:   {got}",
                t[0],
                t[1],
                data.len()
            ));
        }
    }
    assert!(cases > 300, "{cases} cases");
    assert!(
        bad.is_empty(),
        "{} of {cases} differ:
{}",
        bad.len(),
        bad[..bad.len().min(12)].join(
            "
"
        )
    );
}
