//! `exactfig selftest`: does this machine reproduce exactfig's results bit for bit? The checks of
//! `exactfig/selftest.py`, with its expected values:
//!
//!   1. fmath   portable functions against IEEE 754 bit patterns fixed when they were written
//!   2. render  small recipes of every kind against the content hashes they gave when recorded
//!   3. repeat  the same recipe twice in this process gives the same bytes (no hidden state)
//!   4. gallery with --gallery: `verify --strict` on a manifest

use crate::{fmath, json, provenance, render};

const FMATH: [(&str, &[f64], &str); 8] = [
    ("sin", &[1.0], "0x1.aed548f090ceep-1"),
    ("sin", &[100000.0], "0x1.24daa9c527e96p-5"),
    ("cos", &[157.9], "0x1.5d28e40602207p-1"),
    ("atan2", &[1.0, -2.0], "0x1.56c6e7397f5aep+1"),
    ("exp", &[-20.25], "0x1.b93de1e27ca3bp-30"),
    ("log", &[1e-300], "-0x1.5963447f87fb5p+9"),
    ("log2", &[10.0], "0x1.a934f0979a371p+1"),
    ("pow", &[0.3, 2.4], "0x1.c77e018c0c76ep-5"),
];

const RECIPES: [(&str, &str); 10] = [
    (
        r#"{"generator": "anim.life", "seed": "selftest", "palette": "sci", "size": [16, 12], "params": {"frames": 6}}"#,
        "4580498b9c7899cb1857155b385b2ce2dd710cb94409ec1f732814988b8af025",
    ),
    (
        r#"{"generator": "anim.wave", "seed": "selftest", "palette": "sci", "size": [24, 16], "params": {"frames": 3, "every": 3, "sponge": 3}}"#,
        "ee4d9c22bbd09f92d3d0eb46e9c7a95cde4c3986a9f5dcf68e2b1d88ae38a3ff",
    ),
    (
        r#"{"generator": "anim.epicycles", "seed": "selftest", "palette": "sci", "size": [24, 24], "params": {"samples": 32, "terms": 6, "frames": 3}}"#,
        "6b3ea50275de00707715fb05c138525541d4d6ab356f302ac3561cd4ae7347a8",
    ),
    (
        r#"{"generator": "forge.fractal.julia", "seed": "selftest", "size": [24, 24]}"#,
        "c66ec17aad3f862c8f1a0567eb8f81ce5c2dabf63766e472d5284e318e4266e3",
    ),
    (
        r#"{"generator": "math.domain", "seed": "selftest", "palette": "sci", "size": [24, 24]}"#,
        "be46f2de5c7864762793aa63bb89ee4c587a8a6f8293da8bd2b340eff0b37dde",
    ),
    (
        r#"{"generator": "math.fourier", "seed": "selftest", "palette": "sci", "size": [40, 24], "params": {"orders": "1,9"}}"#,
        "33341d708776d3f6e7a619bb2ecdab5d3e062e0206a8f410d5cd5feeed4c85cb",
    ),
    (
        r#"{"generator": "math.logistic", "seed": "selftest", "palette": "sci", "size": [32, 20], "params": {"warmup": 100, "samples": 60}}"#,
        "1b7049532d5567ae143f42f64dc3a950614b6e4f508ff6b09194ed6b9e2424c6",
    ),
    (
        r#"{"generator": "forge.tile.terrain", "seed": "selftest", "size": [16, 16]}"#,
        "3b8eced5e7553a52ccd4cddc3f2cef96359c5999857a4618c2af7e25687c9af4",
    ),
    (
        r#"{"generator": "draw.annotate", "seed": "selftest", "palette": "sci", "size": [24, 12], "params": {"shapes": [{"type": "text", "points": [[1, 1]], "text": "EXACT 0.2"}, {"type": "arrow", "points": [[2, 10], [20, 10]], "r": 3}]}}"#,
        "1cd6235f544564c7ccdd37598096d2142ae0d61f11dcc6a028392f5a2ed410a9",
    ),
    (
        r#"{"generator": "music.piece", "seed": "selftest", "params": {"bars": 8, "source": "pisano"}}"#,
        "ad56bb2cb6ad93af5107ac5cdcf49e55dd19f176e65ba1a48f3e1c6e13dc7c5e",
    ),
];

/// Python's `float.hex()`: "0x1.<13 hex digits>p<exponent>", "0x0.<…>p-1022" below the normal range.
pub fn float_hex(x: f64) -> String {
    if x.is_nan() {
        return "nan".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let sign = if x.is_sign_negative() { "-" } else { "" };
    let bits = x.to_bits();
    let exp = ((bits >> 52) & 0x7ff) as i64;
    let man = bits & ((1u64 << 52) - 1);
    if exp == 0 && man == 0 {
        return format!("{sign}0x0.0p+0");
    }
    let (lead, e) = if exp == 0 { (0, -1022) } else { (1, exp - 1023) };
    format!("{sign}0x{lead}.{man:013x}p{}{}", if e < 0 { "-" } else { "+" }, e.abs())
}

/// Python's repr of the arguments tuple: "(1.0,)" or "(1.0, -2.0)".
fn args_repr(args: &[f64]) -> String {
    let parts: Vec<String> = args.iter().map(|&a| fmath::py_repr(a)).collect();
    if parts.len() == 1 {
        format!("({},)", parts[0])
    } else {
        format!("({})", parts.join(", "))
    }
}

/// Run the checks, report each line through `log`, and return whether all pass. A manifest that cannot be read is an
/// error (as in Python, where `provenance.verify` raises out of `selftest.run`).
pub fn run(log: &mut dyn FnMut(&str), gallery: Option<&str>) -> Result<bool, String> {
    let mut ok = true;
    for (name, args, want) in FMATH {
        let v = match name {
            "sin" => fmath::sin(args[0]).unwrap_or(f64::NAN),
            "cos" => fmath::cos(args[0]).unwrap_or(f64::NAN),
            "atan2" => fmath::atan2(args[0], args[1]),
            "exp" => fmath::exp(args[0]),
            "log" => fmath::log(args[0]).unwrap_or(f64::NAN),
            "log2" => fmath::log2(args[0]).unwrap_or(f64::NAN),
            _ => fmath::pow(args[0], args[1]).unwrap_or(f64::NAN),
        };
        let got = float_hex(v);
        let good = got == want;
        ok &= good;
        log(&format!(
            "{} fmath.{name}{}{}",
            if good { "ok  " } else { "FAIL" },
            args_repr(args),
            if good {
                String::new()
            } else {
                format!(": {got}, expected {want}")
            }
        ));
    }
    let mut first = None;
    for (text, want) in RECIPES {
        let recipe = json::parse(text).expect("a recipe");
        let got = match render::render(&recipe, ".") {
            Ok(r) => r.content_sha256,
            Err(ex) => format!("error: {ex}"),
        };
        let good = got == want;
        ok &= good;
        let g = recipe.get("generator").and_then(json::Json::as_str).unwrap_or("");
        let head = |t: &str| t.chars().take(16).collect::<String>();
        log(&format!(
            "{} {g}{}",
            if good { "ok  " } else { "FAIL" },
            if good {
                String::new()
            } else {
                format!(": {}…, expected {}…", head(&got), head(want))
            }
        ));
        first.get_or_insert(recipe);
    }
    let first = first.expect("recipes");
    let hash = || render::render(&first, ".").map(|r| r.content_sha256).ok();
    let again = hash() == hash() && hash().is_some();
    ok &= again;
    log(&format!(
        "{} the same recipe twice gives the same bytes",
        if again { "ok  " } else { "FAIL" }
    ));
    if let Some(g) = gallery {
        let (checks, top) = provenance::verify(g, true, &[])?;
        let bad: Vec<&provenance::Check> = checks.iter().filter(|c| !c.ok).collect();
        let mut line = format!(
            "{g}: {}/{} assets reproduced exactly",
            checks.len() - bad.len(),
            checks.len()
        );
        for c in bad.iter().take(10) {
            line.push_str(&format!(
                "\n     ✗ {}: {}",
                c.path,
                c.problems.first().map_or("", |p| p.as_str())
            ));
        }
        let good = bad.is_empty() && top.is_empty();
        ok &= good;
        log(&format!("{} {line}", if good { "ok  " } else { "FAIL" }));
    }
    log(if ok {
        "all checks passed: this machine reproduces exactfig bit for bit"
    } else {
        "some checks FAILED (see above)"
    });
    Ok(ok)
}
