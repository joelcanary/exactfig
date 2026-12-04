//! Every line of tests/fixtures/rng.txt (written by Python's hashlib and exactfig.rng, see make_rng_fixture.py) must
//! come out the same in Rust; plus the examples of FIPS 180-4 for SHA-256.

use exactfig::rng::{seed_int, Rng};
use exactfig::sha256::{hex, sha256, Sha256};

fn unhex(h: &str) -> Vec<u8> {
    if h == "-" {
        return Vec::new();
    }
    (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        .collect()
}

fn text(h: &str) -> String {
    String::from_utf8(unhex(h)).expect("UTF-8")
}

fn bits(h: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(h, 16).unwrap())
}

fn fb(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

#[test]
fn fips_180_4_examples() {
    assert_eq!(
        hex(&sha256(b"abc")),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        hex(&sha256(b"")),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        hex(&sha256(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        )),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );
    let mut s = Sha256::new(); // a million 'a', fed in uneven pieces
    let chunk = [b'a'; 997];
    let mut left = 1_000_000usize;
    while left > 0 {
        let n = left.min(chunk.len());
        s.update(&chunk[..n]);
        left -= n;
    }
    assert_eq!(
        hex(&s.finish()),
        "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
    );
}

#[test]
fn rust_rng_matches_python_stream_for_stream() {
    let fixture = include_str!("fixtures/rng.txt");
    let (mut cases, mut bad) = (0, Vec::new());
    for line in fixture.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let t: Vec<&str> = line.split(' ').collect();
        cases += 1;
        let got: Vec<String> = match t[0] {
            "sha" => vec![hex(&sha256(&unhex(t[1])))],
            "u32" => {
                let mut r = Rng::new(&text(t[1]));
                (0..12).map(|_| r.u32().to_string()).collect()
            }
            "random" => {
                let mut r = Rng::new(&text(t[1]));
                (0..8).map(|_| fb(r.random())).collect()
            }
            "randint" => {
                let mut r = Rng::new(&text(t[1]));
                let (a, b): (i64, i64) = (t[2].parse().unwrap(), t[3].parse().unwrap());
                (0..8).map(|_| r.randint(a, b).to_string()).collect()
            }
            "uniform" => {
                let mut r = Rng::new(&text(t[1]));
                let (a, b) = (bits(t[2]), bits(t[3]));
                (0..6).map(|_| fb(r.uniform(a, b))).collect()
            }
            "weighted" => {
                let mut r = Rng::new(&text(t[1]));
                let opts: Vec<(String, f64)> = t[2]
                    .split(',')
                    .map(|kv| {
                        let (k, w) = kv.split_once(':').unwrap();
                        (k.to_string(), w.parse().unwrap())
                    })
                    .collect();
                (0..10).map(|_| r.weighted(&opts).clone()).collect()
            }
            "fork" => {
                let mut r = Rng::new(&text(t[1]));
                for _ in 0..3 {
                    r.u32();
                }
                let mut f = r.fork(&text(t[2]));
                (0..6).map(|_| f.u32().to_string()).collect()
            }
            "seedint" => vec![seed_int(&text(t[1]), &text(t[2])).to_string()],
            other => panic!("unknown case {other}"),
        };
        let want: Vec<String> = t[t.len() - got.len()..]
            .iter()
            .map(|s| s.to_string())
            .collect();
        if got != want {
            bad.push(format!("{line}\n   rust: {}", got.join(" ")));
        }
    }
    assert!(cases > 1000, "{cases} cases");
    assert!(
        bad.is_empty(),
        "{} of {cases} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(10)].join("\n")
    );
}
