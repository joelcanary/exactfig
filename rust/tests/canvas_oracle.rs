//! Every line of tests/fixtures/canvas.txt (written by exactfig.pixel.pxmath, exactfig.pixel.canvas and fmath.total,
//! see make_canvas_fixture.py) must come out the same in Rust.

use exactfig::canvas::{distance, signature, Canvas, Signature};
use exactfig::fmath::total;
use exactfig::palette::builtin;
use exactfig::pxmath as m;
use exactfig::rng::Rng;
use exactfig::sha256::{hex, sha256};
use std::collections::HashMap;
use std::sync::Arc;

fn bits(h: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(h, 16).unwrap())
}

fn fb(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}

fn sha(text: &str) -> String {
    hex(&sha256(text.as_bytes()))
}

fn pts_text<'a>(pts: impl IntoIterator<Item = &'a (i64, i64)>) -> String {
    pts.into_iter()
        .map(|(x, y)| format!("{x}.{y}"))
        .collect::<Vec<_>>()
        .join(",")
}

fn per(s: &str) -> Option<i64> {
    if s == "-" {
        None
    } else {
        Some(s.parse().unwrap())
    }
}

fn opt(s: &str) -> Option<i64> {
    per(s)
}

fn i(s: &str) -> i64 {
    s.parse().unwrap()
}

fn bitstr(v: &[bool]) -> String {
    v.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

/// Replay the drawing operations of a `canvas` or `sig` line; returns the canvas and the text of the point sets.
fn replay(name: &str, w: usize, h: usize, ops: &str) -> (Canvas, String) {
    let pal = Arc::new(builtin(name).unwrap());
    let mut cv = Canvas::new(w, h, pal.clone()).unwrap();
    let mut seen: Vec<String> = Vec::new();
    for op in ops.split(';') {
        let a: Vec<&str> = op.split(':').collect();
        let f = |k: usize| bits(a[k]);
        match a[0] {
            "set" => cv.set(i(a[1]), i(a[2]), opt(a[3])).unwrap(),
            "setf" => cv.set_f(f(1), f(2), opt(a[3])).unwrap(),
            "line" | "circle" | "disc" | "ellipse" | "rect" => {
                let c = opt(a[5]);
                let pts = match a[0] {
                    "line" => cv.line(f(1), f(2), f(3), f(4), c),
                    "circle" => cv.circle(f(1), f(2), f(3), c),
                    "disc" => cv.disc(f(1), f(2), f(3), c),
                    "ellipse" => cv.ellipse(f(1), f(2), f(3), f(4), c),
                    _ => cv.rect(f(1), f(2), f(3), f(4), c),
                }
                .unwrap();
                seen.push(pts_text(&pts));
            }
            "polygon" => {
                let poly: Vec<(f64, f64)> = if a[1] == "-" {
                    vec![]
                } else {
                    a[1].split(',')
                        .map(|p| {
                            let (x, y) = p.split_once('/').unwrap();
                            (bits(x), bits(y))
                        })
                        .collect()
                };
                let pts = cv.polygon(&poly, opt(a[2])).unwrap();
                seen.push(pts_text(&pts));
            }
            "shade" => {
                let mask = cv.disc(f(1), f(2), f(3), None).unwrap();
                let ramp: Vec<i64> = pal.ramp(a[4]).unwrap().iter().map(|&k| k as i64).collect();
                cv.shade_by_light(&mask, &ramp, (f(5), f(6)), a[7] == "1").unwrap();
            }
            "outline" => cv.outline(i(a[1])).unwrap(),
            "paste" => {
                let mut sub = Canvas::new(i(a[1]) as usize, i(a[2]) as usize, pal.clone()).unwrap();
                sub.disc(f(3), f(4), f(5), opt(a[6])).unwrap();
                cv.paste(&sub, i(a[7]), i(a[8])).unwrap();
            }
            other => panic!("unknown op {other}"),
        }
    }
    (cv, seen.join("|"))
}

fn sig_text(s: &Signature) -> String {
    let shape: String = s.shape.iter().map(|b| b.to_string()).collect();
    let hist = s
        .hist
        .iter()
        .map(|(c, v)| format!("{c}:{}", fb(*v)))
        .collect::<Vec<_>>()
        .join(",");
    format!("{shape} {}", if hist.is_empty() { "-".to_string() } else { hist })
}

#[test]
fn rust_pxmath_and_canvas_match_python_case_for_case() {
    let fixture = include_str!("fixtures/canvas.txt");
    let (mut cases, mut bad) = (0, Vec::new());
    let mut kinds: HashMap<String, usize> = HashMap::new();
    let mut sigs: Vec<Signature> = Vec::new();
    for line in fixture.lines() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let t: Vec<&str> = line.split(' ').collect();
        cases += 1;
        *kinds.entry(t[0].to_string()).or_insert(0) += 1;
        let n = t.len();
        let (got, want): (String, String) = match t[0] {
            "total" => {
                let xs: Vec<f64> = if t[1] == "-" {
                    vec![]
                } else {
                    t[1].split(',').map(bits).collect()
                };
                (fb(total(xs)), t[2].into())
            }
            "bayer" => (fb(m::bayer(i(t[1]), i(t[2]), i(t[3]))), t[4].into()),
            "dither" => ((m::dither(i(t[1]), i(t[2]), bits(t[3])) as u8).to_string(), t[4].into()),
            "hash2" => (fb(m::hash2(i(t[1]), i(t[2]), i(t[3]))), t[4].into()),
            "vnoise" => (
                fb(m::value_noise(bits(t[1]), bits(t[2]), i(t[3]), per(t[4]))),
                t[5].into(),
            ),
            "fbm" => (
                fb(m::fbm(
                    bits(t[1]),
                    bits(t[2]),
                    i(t[3]),
                    i(t[4]),
                    bits(t[5]),
                    bits(t[6]),
                    per(t[7]),
                )),
                t[8].into(),
            ),
            "ridged" => (
                fb(m::ridged(bits(t[1]), bits(t[2]), i(t[3]), i(t[4]), per(t[5]))),
                t[6].into(),
            ),
            "warp" => {
                let (x, y) = m::warp(bits(t[1]), bits(t[2]), i(t[3]), bits(t[4]), bits(t[5]));
                (format!("{} {}", fb(x), fb(y)), t[6..8].join(" "))
            }
            "worley" => {
                let r = m::worley(bits(t[1]), bits(t[2]), i(t[3]), bits(t[4]), per(t[5]));
                (
                    format!(
                        "{} {} {} {} {} {}",
                        fb(r.f1),
                        fb(r.f2),
                        r.cell.0,
                        r.cell.1,
                        fb(r.dx),
                        fb(r.dy)
                    ),
                    t[6..12].join(" "),
                )
            }
            "cave" => {
                let rock: Vec<bool> = t[6].chars().map(|c| c == '1').collect();
                let out = m::cave_step(&rock, i(t[1]) as usize, i(t[2]) as usize, i(t[3]), i(t[4]), t[5] == "1");
                (bitstr(&out), t[7].into())
            }
            "cellular" => {
                let alive = m::cellular(i(t[1]), i(t[2]), &mut Rng::new(t[3]), bits(t[4]), i(t[5]), 5, 4);
                (sha(&pts_text(&alive)), t[6].into())
            }
            "julia" => (
                m::julia(bits(t[1]), bits(t[2]), bits(t[3]), bits(t[4]), i(t[5])).to_string(),
                t[6].into(),
            ),
            "bezier" | "bpoints" => {
                let p: Vec<(f64, f64)> = (0..4).map(|k| (bits(t[1 + 2 * k]), bits(t[2 + 2 * k]))).collect();
                if t[0] == "bezier" {
                    let tt = bits(t[9]);
                    let b = m::bezier(p[0], p[1], p[2], p[3], tt);
                    let d = m::bezier_tangent(p[0], p[1], p[2], p[3], tt);
                    (
                        format!("{} {} {} {}", fb(b.0), fb(b.1), fb(d.0), fb(d.1)),
                        t[10..14].join(" "),
                    )
                } else {
                    (sha(&pts_text(&m::bezier_points(p[0], p[1], p[2], p[3]))), t[9].into())
                }
            }
            "vogel" => {
                let v = m::vogel(i(t[1]), bits(t[2]));
                (
                    sha(&v
                        .iter()
                        .map(|p| format!("{} {}", fb(p.0), fb(p.1)))
                        .collect::<Vec<_>>()
                        .join(" ")),
                    t[3].into(),
                )
            }
            "line" => (
                pts_text(&m::line(i(t[1]), i(t[2]), i(t[3]), i(t[4]))),
                t.get(5).copied().unwrap_or("").into(),
            ),
            "circle" => (sha(&pts_text(&m::circle(i(t[1])))), t[2].into()),
            "sd" => {
                let v: Vec<f64> = t[1..9].iter().map(|s| bits(s)).collect();
                (
                    format!(
                        "{} {} {}",
                        fb(m::sd_circle(v[0], v[1], v[2])),
                        fb(m::sd_box(v[0], v[1], v[2], v[3])),
                        fb(m::sd_segment(v[0], v[1], v[4], v[5], v[6], v[7]))
                    ),
                    t[9..12].join(" "),
                )
            }
            "poisson" => {
                let pts = m::poisson_disc(bits(t[1]), bits(t[2]), bits(t[3]), &mut Rng::new(t[4]), i(t[5])).unwrap();
                let text = pts
                    .iter()
                    .map(|p| format!("{} {}", fb(p.0), fb(p.1)))
                    .collect::<Vec<_>>()
                    .join(" ");
                (format!("{} {}", pts.len(), sha(&text)), t[6..8].join(" "))
            }
            "diffuse" => {
                let (w, h, lv) = (i(t[1]) as usize, i(t[2]) as usize, i(t[3]));
                let field: Vec<f64> = t[5].split(',').map(bits).collect();
                let digits = |v: Vec<i64>| v.iter().map(|d| d.to_string()).collect::<String>();
                (
                    format!(
                        "{} {}",
                        digits(m::floyd_steinberg(&field, w, h, lv, t[4] == "1").unwrap()),
                        digits(m::atkinson(&field, w, h, lv).unwrap())
                    ),
                    t[6..8].join(" "),
                )
            }
            "canvas" => {
                let (cv, seen) = replay(t[1], i(t[2]) as usize, i(t[3]) as usize, t[5]);
                let out = cv.scaled(i(t[4]) as usize).unwrap();
                (
                    format!("{} {}", hex(&sha256(&out.to_rgba())), sha(&seen)),
                    t[6..8].join(" "),
                )
            }
            "sig" => {
                let (cv, _) = replay(t[1], i(t[2]) as usize, i(t[3]) as usize, t[4]);
                let s = signature(&cv, 8);
                let txt = sig_text(&s);
                sigs.push(s);
                (txt, t[5..n].join(" "))
            }
            "dist" => (
                fb(distance(&sigs[i(t[1]) as usize], &sigs[i(t[2]) as usize])),
                t[3].into(),
            ),
            "error" => {
                let msg = match Canvas::new(i(t[1]) as usize, i(t[2]) as usize, Arc::new(builtin("mono4").unwrap())) {
                    Err(e) => e.0,
                    Ok(mut cv) => match cv.set(1, 1, Some(4)) {
                        Err(e) => e.0,
                        Ok(()) => "no error".into(),
                    },
                };
                (msg, t[3..n].join(" "))
            }
            other => panic!("unknown case {other}"),
        };
        if got != want {
            bad.push(format!(
                "{}\n   python: {want}\n   rust:   {got}",
                &line[..line.len().min(160)]
            ));
        }
    }
    let mut k: Vec<_> = kinds.into_iter().collect();
    k.sort();
    assert!(cases > 3000, "{cases} cases: {k:?}");
    assert!(
        bad.is_empty(),
        "{} of {cases} differ:\n{}",
        bad.len(),
        bad[..bad.len().min(10)].join("\n")
    );
}

#[test]
fn png_of_a_canvas_reads_back() {
    let pal = Arc::new(builtin("mf32").unwrap());
    let mut cv = Canvas::new(9, 7, pal.clone()).unwrap();
    cv.disc(4.0, 3.0, 3.0, Some(5)).unwrap();
    cv.outline(0).unwrap();
    let (w, h, rgba) = exactfig::png::decode(&cv.to_png().unwrap(), None).unwrap();
    assert_eq!((w, h), (9, 7));
    assert_eq!(
        exactfig::png::pixels_sha256(w, h, &rgba),
        exactfig::png::pixels_sha256(9, 7, &cv.to_rgba())
    );
    assert!(cv.set(0, 0, Some(32)).is_err() && cv.set(-1, 0, Some(99)).is_ok());
    // the lock, but only on the canvas
}
