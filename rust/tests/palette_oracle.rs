//! Every line of tests/fixtures/palette.txt (written by exactfig.pixel.palette, see make_palette_fixture.py) must come out
//! the same in Rust: OKLab both ways to the bit, the three builders to the hex, and the nearest colour to the index.

use exactfig::palette::{
    build_mf32, build_mono4, build_sci, builtin, from_hex, oklab, oklab_to_rgb, Ramps, MF32, MONO4, SCI,
};

fn bits(h: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(h, 16).unwrap())
}

fn fb(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

fn three(t: &[&str]) -> [f64; 3] {
    [bits(t[0]), bits(t[1]), bits(t[2])]
}

fn ramps_text(r: &Ramps) -> String {
    r.iter()
        .map(|(k, v)| format!("{k}:{}", v.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(".")))
        .collect::<Vec<_>>()
        .join(";")
}

#[test]
fn builders_give_the_frozen_palettes() {
    assert_eq!(build_mf32().0, MF32.to_vec());
    assert_eq!(build_mono4().0, MONO4.to_vec());
    assert_eq!(build_sci().0, SCI.to_vec());
    assert_eq!(
        builtin("sci").unwrap().ramp("cat").unwrap(),
        &[46, 47, 48, 49, 50, 51, 52]
    );
    assert!(builtin("nope").is_err());
    assert!(from_hex("#12345").is_err() && from_hex("#12345g").is_err());
    assert_eq!(from_hex("##A0b1C2").unwrap(), [0xa0, 0xb1, 0xc2]);
}

#[test]
fn rust_palette_matches_python_case_for_case() {
    let fixture = include_str!("fixtures/palette.txt");
    let pals: Vec<_> = ["mf32", "mono4", "sci"].iter().map(|n| builtin(n).unwrap()).collect();
    let (mut cases, mut bad) = (0, Vec::new());
    for line in fixture.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let t: Vec<&str> = line.split(' ').collect();
        cases += 1;
        let (got, want): (String, String) = match t[0] {
            "oklab" => (oklab(three(&t[1..4])).map(fb).join(" "), t[4..7].join(" ")),
            "tolab" => (oklab_to_rgb(three(&t[1..4])).map(fb).join(" "), t[4..7].join(" ")),
            "build" => {
                let (c, r) = match t[1] {
                    "mf32" => build_mf32(),
                    "mono4" => build_mono4(),
                    _ => build_sci(),
                };
                (format!("{} {}", c.join(","), ramps_text(&r)), t[2..4].join(" "))
            }
            "nearest" => {
                let pal = pals.iter().find(|p| p.name == t[1]).unwrap();
                let among: Option<Vec<usize>> = if t[5] == "-" {
                    None
                } else {
                    Some(t[5].split('.').map(|i| i.parse().unwrap()).collect())
                };
                (
                    pal.nearest(three(&t[2..5]), among.as_deref()).to_string(),
                    t[6].to_string(),
                )
            }
            other => panic!("unknown case {other}"),
        };
        if got != want {
            bad.push(format!("{line}\n   rust: {got}"));
        }
    }
    assert!(cases > 2000, "{cases} cases");
    assert!(
        bad.is_empty(),
        "{} of {cases} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(10)].join("\n")
    );
}
