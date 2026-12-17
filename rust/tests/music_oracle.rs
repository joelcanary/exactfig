//! Every line of tests/fixtures/music.txt (written by exactfig.music.smf and exactfig.music.theory, see
//! make_music_fixture.py) must come out the same in Rust.

use exactfig::music::smf::{encode, Track};
use exactfig::music::sources::source;
use exactfig::music::theory::{best_voicing, harmonize, voice_leading_score, voicings};
use std::collections::BTreeMap;

fn unhex(h: &str) -> String {
    if h == "-" {
        return String::new();
    }
    let b: Vec<u8> = (0..h.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap())
        .collect();
    String::from_utf8(b).unwrap()
}

fn ints(s: &str) -> Vec<i64> {
    if s == "-" {
        return Vec::new();
    }
    s.split(',').map(|x| x.parse().unwrap()).collect()
}

fn show(v: &[i64]) -> String {
    if v.is_empty() {
        return "-".into();
    }
    v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")
}

fn hexs(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn rust_music_matches_python_line_for_line() {
    let fixture = include_str!("fixtures/music.txt");
    let (mut cases, mut nbad, mut bad) = (0, 0, Vec::new());
    for line in fixture.lines() {
        let (lhs, want) = line.split_once(" = ").unwrap();
        let f: Vec<&str> = lhs.split(' ').collect();
        let got = match f[0] {
            "smf" => {
                let tracks: Vec<Track> = if f[8] == "-" {
                    Vec::new()
                } else {
                    f[8].split('|')
                        .map(|t| {
                            let p: Vec<&str> = t.split('/').collect();
                            let prog: i64 = p[2].parse().unwrap();
                            let notes = if p[5] == "-" {
                                Vec::new()
                            } else {
                                p[5].split(',')
                                    .map(|n| {
                                        let q: Vec<i64> = n.split(':').map(|x| x.parse().unwrap()).collect();
                                        (q[0], q[1], q[2], q[3])
                                    })
                                    .collect()
                            };
                            Track {
                                name: unhex(p[0]),
                                channel: p[1].parse().unwrap(),
                                program: if prog < 0 { None } else { Some(prog) },
                                volume: p[3].parse().unwrap(),
                                pan: p[4].parse().unwrap(),
                                notes,
                            }
                        })
                        .collect()
                };
                let n = |i: usize| f[i].parse::<i64>().unwrap();
                hexs(
                    &encode(
                        &unhex(f[1]),
                        &unhex(f[2]),
                        n(4),
                        n(5),
                        n(6),
                        n(7),
                        &tracks,
                        &unhex(f[3]),
                    )
                    .unwrap(),
                )
            }
            "harm" => {
                let mut cad = BTreeMap::new();
                for kv in f[3].split(';') {
                    let (k, v) = kv.split_once(':').unwrap();
                    cad.insert(
                        k.parse::<usize>().unwrap(),
                        v.split('.').map(|x| x.parse().unwrap()).collect(),
                    );
                }
                let (roots, sk) = harmonize(f[1], &ints(f[2]), &cad);
                format!("{} {}", show(&roots), show(&sk))
            }
            "voice" => {
                let prev = if f[1] == "-" { None } else { Some(ints(f[1])) };
                let pcs = ints(f[2]);
                let (lo, hi): (i64, i64) = (f[3].parse().unwrap(), f[4].parse().unwrap());
                let cnt = voicings(&pcs, lo, hi, 4).len();
                let best = match best_voicing(prev.as_deref(), &pcs, lo, hi, 4) {
                    Ok(v) => show(&v),
                    Err(_) => "ERR".into(),
                };
                format!("{cnt} {best}")
            }
            "score" => voice_leading_score(&ints(f[1]), &ints(f[2]), 4).to_string(),
            "src" => {
                let args: Vec<(String, f64)> = if f[4] == "-" {
                    Vec::new()
                } else {
                    f[4].split(',')
                        .map(|kv| {
                            let (k, v) = kv.split_once('=').unwrap();
                            (k.to_string(), v.parse::<f64>().unwrap())
                        })
                        .collect()
                };
                let d = source(f[1], f[2].parse().unwrap(), f[3].parse().unwrap(), &args);
                let fb = |x: f64| format!("{:016x}", x.to_bits());
                let or_dash = |s: String| if s.is_empty() { "-".to_string() } else { s };
                let feat = d
                    .feature
                    .iter()
                    .map(|(t, i)| format!("{}:{i}", fb(*t)))
                    .collect::<Vec<_>>()
                    .join(",");
                let perc = d
                    .perc
                    .iter()
                    .map(|(t, n, v)| format!("{}:{n}:{v}", fb(*t)))
                    .collect::<Vec<_>>()
                    .join(",");
                let dynamics = d.dynamics.as_ref().map_or("-".to_string(), |v| {
                    v.iter().map(|x| fb(*x)).collect::<Vec<_>>().join(",")
                });
                let mask = |m: &Option<Vec<bool>>| {
                    m.as_ref().map_or("-".to_string(), |v| {
                        v.iter().map(|&b| if b { '1' } else { '0' }).collect()
                    })
                };
                format!(
                    "{} {} {} {} {} {} {}",
                    show(&d.skeleton),
                    or_dash(feat),
                    or_dash(perc),
                    dynamics,
                    mask(&d.mask_acc),
                    mask(&d.mask_bass),
                    mask(&d.mask_feature)
                )
            }
            k => panic!("unknown case {k}"),
        };
        cases += 1;
        if got != want {
            nbad += 1;
        }
        if got != want && bad.len() < 5 {
            bad.push(format!("{lhs}\n  want {want}\n  got  {got}"));
        }
    }
    assert!(cases >= 2500, "only {cases} cases");
    assert!(nbad == 0, "{nbad} mismatches, first:\n{}", bad.join("\n"));
}
