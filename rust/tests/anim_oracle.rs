//! Every line of tests/fixtures/anim.txt (written by rust/tests/make_anim_fixture.py from exactfig.pixel.anim) must come
//! out the same in Rust: the same GIF bytes or the same message for each animation to encode, the same frames after an
//! APNG round trip (the deflate stream may differ from zlib's, the pixels may not), and the same frames or the same
//! message for each file to decode, damaged ones included.

use exactfig::anim::{decode, encode_apng, encode_gif, frames_sha256, Frame};
use exactfig::json::{parse, Json};
use exactfig::sha256::{hex, sha256};

fn int(j: &Json) -> i64 {
    match j {
        Json::Int(s) => s.parse().unwrap(),
        other => panic!("not an integer: {other:?}"),
    }
}

fn arr(j: &Json) -> &[Json] {
    match j {
        Json::Arr(v) => v,
        other => panic!("not an array: {other:?}"),
    }
}

fn field<'a>(j: &'a Json, key: &str) -> &'a Json {
    match j {
        Json::Obj(kv) => &kv.iter().find(|(k, _)| k == key).unwrap().1,
        other => panic!("not an object: {other:?}"),
    }
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
        .collect()
}

fn outcome<T>(r: Result<T, String>, ok: impl FnOnce(T) -> String) -> String {
    match r {
        Ok(v) => format!("ok:{}", ok(v)),
        Err(e) => format!("err:{e}"),
    }
}

fn frames_hash(data: &[u8]) -> String {
    let (w, h, frames) = decode(data, None).unwrap();
    frames_sha256(w, h, &frames)
}

#[test]
fn anim_matches_python() {
    let fixture = include_str!("fixtures/anim.txt");
    let (mut enc, mut dec, mut ok) = (0, 0, 0);
    for (n, line) in fixture.lines().enumerate() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "enc" => {
                let case = parse(f[1]).unwrap();
                let (w, h) = (int(field(&case, "w")), int(field(&case, "h")));
                let frames: Vec<Frame> = arr(field(&case, "frames"))
                    .iter()
                    .map(|fr| {
                        let fr = arr(fr);
                        let px = arr(&fr[1])
                            .iter()
                            .map(|p| if *p == Json::Null { None } else { Some(int(p)) });
                        (int(&fr[0]), px.collect())
                    })
                    .collect();
                let palette: Vec<[i64; 3]> = arr(field(&case, "palette"))
                    .iter()
                    .map(|c| {
                        let c = arr(c);
                        [int(&c[0]), int(&c[1]), int(&c[2])]
                    })
                    .collect();
                let gif = outcome(encode_gif(w, h, &frames, &palette), |d| {
                    format!("{}:{}", hex(&sha256(&d)), frames_hash(&d))
                });
                assert_eq!(gif, f[2], "line {}: GIF of {}", n + 1, f[1]);
                let apng = outcome(encode_apng(w, h, &frames, &palette), |d| frames_hash(&d));
                assert_eq!(apng, f[3], "line {}: APNG of {}", n + 1, f[1]);
                enc += 1;
            }
            "dec" => {
                let mp = if f[1] == "-" {
                    None
                } else {
                    Some(f[1].parse::<i64>().unwrap())
                };
                let got = outcome(decode(&unhex(f[2]), mp), |(w, h, frames)| {
                    format!("{w}:{h}:{}:{}", frames.len(), frames_sha256(w, h, &frames))
                });
                assert_eq!(got, f[3], "line {}: decode of {}", n + 1, f[2]);
                ok += got.starts_with("ok:") as usize;
                dec += 1;
            }
            other => panic!("line {}: unknown kind {other}", n + 1),
        }
    }
    assert_eq!((enc, dec), (300, 1227));
    assert!(ok >= 500, "only {ok} files decoded");
}
