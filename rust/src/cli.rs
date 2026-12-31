//! The `exactfig` command line, as `exactfig/cli.py` has it: the same sub-commands, options, output and exit codes
//! (0 done, 1 a check failed, 2 the user's input or environment, 3 a bug).
//!
//!   exactfig render RECIPE.json …  [--out-dir DIR] [--data-dir DIR]
//!   exactfig record RECIPE.json …  --manifest M.json
//!   exactfig verify [--manifest M.json] [--strict] [--json] [PATH …]
//!   exactfig cvd [--manifest M.json] [--min D] [--share S] [--json]
//!   exactfig alt [--manifest M.json] [--json]
//!   exactfig crate [--manifest M.json] [--date D] [--license SPDX] [--author A] [--name N]
//!   exactfig video RECIPE.json --out FILE.mp4 [--scale K] [--data-dir DIR]
//!   exactfig export RECIPE.json --out FILE.{csv,npy,ppm,txt,tex}  [--data-dir DIR]
//!   exactfig bundle RECIPE.json --out FIGURE.pyz  [--data-dir DIR]
//!   exactfig stream [--out-dir DIR] [--data-dir DIR]
//!   exactfig edit RECIPE.json --set KEY=VALUE …  [--out NEW.json] [--data-dir DIR]
//!   exactfig palette IMAGE --k K [--method median-cut|kmeans] [--size N] [--name NAME] [--out PAL.json]
//!   exactfig selftest [--gallery M.json]
//!   exactfig list
//!   exactfig palettes
//!
//! The parser takes what Python's argparse takes (abbreviated options, "--opt=value", "--", options in any order)
//! and refuses what it refuses, with the same message; the help and usage texts are argparse's own at 80 columns
//! (`pydoc::HELP`, copied from Python).

use crate::json::{self, Json};
use crate::{
    bundle, convert, cvd, dataio, export, palette, png, provenance, pydoc, registry, render, rocrate, selftest, stream,
    svg,
};
use std::io::{BufRead, Write};
use std::path::Path;

/// A failure, as Python's `main` sorts them: the user's input or environment (exit 2), or a bug (exit 3).
pub enum Fail {
    User(String),
    Internal(String, String),
}

impl From<String> for Fail {
    fn from(m: String) -> Fail {
        Fail::User(m)
    }
}

type R = Result<i32, Fail>;

const DEFAULT_MANIFEST: &str = "gallery/manifest.json";

/// How an option's value is read, as argparse's `type=` and `choices=` read it.
#[derive(Clone, Copy, PartialEq)]
enum Val {
    /// a flag (`store_true`)
    Flag,
    Text,
    Int,
    Float,
    /// `--method`: one of median-cut, kmeans
    Method,
}

/// An option: its name, how its value is read, whether it is required.
type Opt = (&'static str, Val, bool);

struct Spec {
    name: &'static str,
    /// in the order Python adds them (argparse lists missing ones in that order)
    options: &'static [Opt],
    /// the positional argument, if any, and how many values it takes: '1', '+' (one or more) or '*' (any)
    positional: Option<(&'static str, char)>,
}

const SPECS: [Spec; 15] = [
    Spec {
        name: "render",
        options: &[("--out-dir", Val::Text, false), ("--data-dir", Val::Text, false)],
        positional: Some(("recipes", '+')),
    },
    Spec {
        name: "record",
        options: &[("--manifest", Val::Text, true)],
        positional: Some(("recipes", '+')),
    },
    Spec {
        name: "verify",
        options: &[
            ("--manifest", Val::Text, false),
            ("--strict", Val::Flag, false),
            ("--json", Val::Flag, false),
        ],
        positional: Some(("paths", '*')),
    },
    Spec {
        name: "cvd",
        options: &[
            ("--manifest", Val::Text, false),
            ("--min", Val::Float, false),
            ("--share", Val::Float, false),
            ("--json", Val::Flag, false),
        ],
        positional: None,
    },
    Spec {
        name: "alt",
        options: &[("--manifest", Val::Text, false), ("--json", Val::Flag, false)],
        positional: None,
    },
    Spec {
        name: "crate",
        options: &[
            ("--manifest", Val::Text, false),
            ("--date", Val::Text, false),
            ("--license", Val::Text, false),
            ("--author", Val::Text, false),
            ("--name", Val::Text, false),
        ],
        positional: None,
    },
    Spec {
        name: "palette",
        options: &[
            ("--k", Val::Int, true),
            ("--method", Val::Method, false),
            ("--size", Val::Int, false),
            ("--name", Val::Text, false),
            ("--out", Val::Text, false),
        ],
        positional: Some(("image", '1')),
    },
    Spec {
        name: "edit",
        options: &[
            ("--set", Val::Text, true),
            ("--out", Val::Text, false),
            ("--data-dir", Val::Text, false),
        ],
        positional: Some(("recipe", '1')),
    },
    Spec {
        name: "video",
        options: &[
            ("--out", Val::Text, true),
            ("--scale", Val::Int, false),
            ("--data-dir", Val::Text, false),
        ],
        positional: Some(("recipe", '1')),
    },
    Spec {
        name: "export",
        options: &[("--out", Val::Text, true), ("--data-dir", Val::Text, false)],
        positional: Some(("recipe", '1')),
    },
    Spec {
        name: "bundle",
        options: &[("--out", Val::Text, true), ("--data-dir", Val::Text, false)],
        positional: Some(("recipe", '1')),
    },
    Spec {
        name: "stream",
        options: &[("--out-dir", Val::Text, false), ("--data-dir", Val::Text, false)],
        positional: None,
    },
    Spec {
        name: "selftest",
        options: &[("--gallery", Val::Text, false)],
        positional: None,
    },
    Spec {
        name: "list",
        options: &[],
        positional: None,
    },
    Spec {
        name: "palettes",
        options: &[],
        positional: None,
    },
];

/// The parsed arguments of one sub-command.
struct Args {
    opts: Vec<(&'static str, String)>,
    flags: Vec<&'static str>,
    pos: Vec<String>,
}

impl Args {
    /// The last value given for an option (argparse keeps the last).
    fn get(&self, k: &str) -> Option<&str> {
        self.opts.iter().rev().find(|(o, _)| *o == k).map(|(_, v)| v.as_str())
    }
    /// Every value given for a repeatable option (`append`), in order.
    fn all(&self, k: &str) -> Vec<String> {
        self.opts
            .iter()
            .filter(|(o, _)| *o == k)
            .map(|(_, v)| v.clone())
            .collect()
    }
    fn flag(&self, k: &str) -> bool {
        self.flags.contains(&k)
    }
}

/// What parsing ends in, besides parsed arguments.
enum Stop {
    /// print this and exit 0 (`-h`, `--version`)
    Print(String),
    /// a usage error of the program ("") or of a sub-command: its usage, then "prog: error: message", exit 2
    Usage(&'static str, String),
}

fn usage_error(cmd: &str, msg: &str, err: &mut String) -> i32 {
    let prog = if cmd.is_empty() {
        "exactfig".to_string()
    } else {
        format!("exactfig {cmd}")
    };
    err.push_str(&format!("{}{prog}: error: {msg}\n", pydoc::usage(cmd)));
    2
}

/// argparse's test for a value that starts with "-" but is a negative number, not an option (`^-\d+$|^-\d*\.\d+$`;
/// no option of this program looks like one).
fn negative_number(t: &str) -> bool {
    let d = &t[1..];
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    digits(d)
        || d.split_once('.')
            .is_some_and(|(a, b)| a.bytes().all(|c| c.is_ascii_digit()) && digits(b))
}

/// Whether argparse reads `t` as an option string rather than a value.
fn looks_like_option(t: &str, names: &[&str]) -> bool {
    if !t.starts_with('-') || t == "-" || negative_number(t) {
        return false;
    }
    let head = t.split_once('=').map_or(t, |(h, _)| h);
    // a dash and a space, not naming an option: a value
    names
        .iter()
        .any(|n| *n == head || (head.starts_with("--") && n.starts_with(head)))
        || !t.contains(' ')
}

/// The option `name` names: itself, or the one option it abbreviates (argparse's allow_abbrev).
fn resolve(name: &str, names: &[&'static str]) -> Result<Option<&'static str>, String> {
    if let Some(n) = names.iter().find(|n| **n == name) {
        return Ok(Some(n));
    }
    if !name.starts_with("--") {
        return Ok(None);
    }
    let found: Vec<&'static str> = names.iter().filter(|n| n.starts_with(name)).copied().collect();
    match found.len() {
        0 => Ok(None),
        1 => Ok(Some(found[0])),
        _ => Err(format!("ambiguous option: {name} could match {}", found.join(", "))),
    }
}

/// Check a value as argparse converts it: an error message, or None.
fn check_value(name: &str, v: Val, value: &str) -> Option<String> {
    let bad = |what: &str| {
        Some(format!(
            "argument {name}: invalid {what} value: {}",
            json::py_str_repr(value)
        ))
    };
    match v {
        Val::Int if py_int(value).is_none() => bad("int"),
        Val::Float if py_float(value).is_none() => bad("float"),
        Val::Method if value != "median-cut" && value != "kmeans" => Some(format!(
            "argument {name}: invalid choice: {} (choose from median-cut, kmeans)",
            json::py_str_repr(value)
        )),
        _ => None,
    }
}

/// One sub-command's arguments, as argparse's sub-parser takes them: options in any order (abbreviated or with "="),
/// positionals in contiguous runs, "--" ending the options. Returns the arguments and what it did not recognise
/// (argparse leaves those to the program's parser, which refuses them after the sub-command has parsed).
fn parse(spec: &'static Spec, argv: &[String]) -> Result<(Args, Vec<String>), Stop> {
    let mut a = Args {
        opts: Vec::new(),
        flags: Vec::new(),
        pos: Vec::new(),
    };
    let mut extras = Vec::new();
    let mut names: Vec<&'static str> = vec!["-h", "--help"];
    names.extend(spec.options.iter().map(|o| o.0));
    let mut positional_left = spec.positional.is_some();
    let mut run: Vec<String> = Vec::new();
    let flush = |run: &mut Vec<String>, a: &mut Args, extras: &mut Vec<String>, left: &mut bool| {
        if run.is_empty() {
            return;
        }
        match spec.positional {
            Some((_, n)) if *left => {
                *left = false;
                if n == '1' {
                    a.pos.push(run.remove(0));
                    extras.append(run);
                } else {
                    a.pos.append(run);
                }
            }
            _ => extras.append(run),
        }
    };
    let mut i = 0;
    let mut only_pos = false;
    while i < argv.len() {
        let t = &argv[i];
        i += 1;
        if !only_pos && t == "--" {
            only_pos = true;
            continue;
        }
        if only_pos || !looks_like_option(t, &names) {
            run.push(t.clone());
            continue;
        }
        flush(&mut run, &mut a, &mut extras, &mut positional_left);
        let (head, inline) = match t.split_once('=') {
            Some((h, v)) if h.starts_with("--") => (h, Some(v.to_string())),
            _ => (t.as_str(), None),
        };
        let Some(name) = resolve(head, &names).map_err(|m| Stop::Usage(spec.name, m))? else {
            extras.push(t.clone());
            continue;
        };
        if name == "-h" || name == "--help" {
            return Err(Stop::Print(pydoc::help(spec.name).to_string()));
        }
        let o = spec.options.iter().find(|o| o.0 == name).expect("an option");
        if o.1 == Val::Flag {
            if let Some(v) = inline {
                let m = format!("argument {name}: ignored explicit argument {}", json::py_str_repr(&v));
                return Err(Stop::Usage(spec.name, m));
            }
            a.flags.push(o.0);
            continue;
        }
        let value = match inline {
            Some(v) => v,
            None => match argv.get(i) {
                Some(v) if only_pos || !looks_like_option(v, &names) => {
                    i += 1;
                    v.clone()
                }
                _ => {
                    return Err(Stop::Usage(
                        spec.name,
                        format!("argument {name}: expected one argument"),
                    ))
                }
            },
        };
        if let Some(m) = check_value(name, o.1, &value) {
            return Err(Stop::Usage(spec.name, m));
        }
        a.opts.push((o.0, value));
    }
    flush(&mut run, &mut a, &mut extras, &mut positional_left);
    let mut missing: Vec<&str> = Vec::new();
    if let Some((p, n)) = spec.positional {
        if n != '*' && a.pos.is_empty() {
            missing.push(p);
        }
    }
    missing.extend(spec.options.iter().filter(|o| o.2 && a.get(o.0).is_none()).map(|o| o.0));
    if !missing.is_empty() {
        return Err(Stop::Usage(
            spec.name,
            format!("the following arguments are required: {}", missing.join(", ")),
        ));
    }
    Ok((a, extras))
}

/// An int as argparse's `type=int` reads it (Python's `int()` of ASCII text): blanks around, a sign, digits with
/// single `_` between them.
pub fn py_int(t: &str) -> Option<i64> {
    let s = t.trim();
    let (neg, d) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    if d.is_empty()
        || d.starts_with('_')
        || d.ends_with('_')
        || d.contains("__")
        || !d.chars().all(|c| c.is_ascii_digit() || c == '_')
    {
        return None;
    }
    let v: i64 = d.replace('_', "").parse().ok()?;
    Some(if neg { -v } else { v })
}

/// A float as argparse's `type=float` reads it (Python's `float()`).
fn py_float(t: &str) -> Option<f64> {
    crate::pystr::py_float(t)
}

/// Python's `format(x, ".Ng")`.
pub fn fmt_g(x: f64, prec: usize) -> String {
    if x == 0.0 {
        return "0".into();
    }
    if !x.is_finite() {
        return if x.is_nan() {
            "nan".into()
        } else if x > 0.0 {
            "inf".into()
        } else {
            "-inf".into()
        };
    }
    let p = prec.max(1);
    let sci = format!("{:.*e}", p - 1, x);
    let (mant, exp) = sci.split_once('e').expect("an exponent");
    let exp: i32 = exp.parse().expect("an integer");
    let strip = |t: &str| {
        if t.contains('.') {
            t.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            t.to_string()
        }
    };
    if -4 <= exp && exp < p as i32 {
        strip(&format!("{:.*}", (p as i32 - 1 - exp).max(0) as usize, x))
    } else {
        format!("{}e{}{:02}", strip(mant), if exp < 0 { '-' } else { '+' }, exp.abs())
    }
}

/// The program's own arguments, up to the sub-command: `-h`, `--version` (or an abbreviation), anything else
/// starting with "-" left over for the end, and the sub-command.
fn parse_top(argv: &[String]) -> Result<(&'static Spec, Vec<String>, Vec<String>), Stop> {
    let names: [&'static str; 3] = ["-h", "--help", "--version"];
    let mut extras = Vec::new();
    for (k, t) in argv.iter().enumerate() {
        if t == "--" {
            continue;
        }
        if looks_like_option(t, &names) {
            let head = if t.starts_with("--") {
                t.split_once('=').map_or(t.as_str(), |(h, _)| h)
            } else {
                t
            };
            match resolve(head, &names).map_err(|m| Stop::Usage("", m))? {
                Some("--version") => {
                    return Err(Stop::Print(format!("exactfig {}\n", crate::pysrc::VERSION)));
                }
                Some(_) => return Err(Stop::Print(pydoc::help("").to_string())),
                None => extras.push(t.clone()),
            }
            continue;
        }
        let Some(spec) = SPECS.iter().find(|s| s.name == t) else {
            let names: Vec<&str> = SPECS.iter().map(|s| s.name).collect();
            let m = format!(
                "argument cmd: invalid choice: {} (choose from {})",
                json::py_str_repr(t),
                names.join(", ")
            );
            return Err(Stop::Usage("", m));
        };
        return Ok((spec, argv[k + 1..].to_vec(), extras));
    }
    Err(Stop::Usage("", "the following arguments are required: cmd".into()))
}

/// One command line with nothing on its standard input: what goes to stdout and to stderr, and the exit code.
pub fn run(argv: &[String], out: &mut String, err: &mut String) -> i32 {
    let mut live = Vec::new();
    let code = run_io(argv, &mut std::io::empty(), &mut live, out, err);
    out.push_str(&String::from_utf8_lossy(&live));
    code
}

/// As [`run`], for a command that reads `input` and answers on `live` while it works (`stream`).
pub fn run_io(
    argv: &[String],
    input: &mut dyn BufRead,
    live: &mut dyn Write,
    out: &mut String,
    err: &mut String,
) -> i32 {
    let parsed = parse_top(argv).and_then(|(spec, rest, mut extras)| {
        let (args, more) = parse(spec, &rest)?;
        extras.extend(more);
        if extras.is_empty() {
            Ok((spec, args))
        } else {
            Err(Stop::Usage("", format!("unrecognized arguments: {}", extras.join(" "))))
        }
    });
    let (spec, args) = match parsed {
        Ok(p) => p,
        Err(Stop::Print(text)) => {
            out.push_str(&text);
            return 0;
        }
        Err(Stop::Usage(cmd, m)) => return usage_error(cmd, &m, err),
    };
    // the values were checked while parsing; these are their defaults
    let int_of = |k: &str, default: i64| args.get(k).and_then(py_int).unwrap_or(default);
    let float_of = |k: &str, default: f64| args.get(k).and_then(py_float).unwrap_or(default);
    let manifest = args.get("--manifest").unwrap_or(DEFAULT_MANIFEST).to_string();
    let data_dir = args.get("--data-dir").unwrap_or(".").to_string();
    let result: R = match spec.name {
        "render" => cmd_render(&args.pos, args.get("--out-dir").unwrap_or("."), &data_dir, out),
        "record" => {
            let mut log = |l: &str| {
                out.push_str(l);
                out.push('\n');
            };
            provenance::record(&args.pos, &manifest, &mut log)
                .map(|_| 0)
                .map_err(Fail::User)
        }
        "verify" => match provenance::main_verify(&manifest, args.flag("--strict"), args.flag("--json"), &args.pos) {
            Ok((text, code)) => {
                out.push_str(&text);
                Ok(code)
            }
            Err(m) => Err(Fail::User(m)),
        },
        "cvd" => cmd_cvd(
            &manifest,
            float_of("--min", 0.06),
            float_of("--share", 0.005),
            args.flag("--json"),
            out,
        ),
        "alt" => cmd_alt(&manifest, args.flag("--json"), out),
        "crate" => {
            let o = rocrate::Options {
                date: args.get("--date").map(String::from),
                license: args.get("--license").map(String::from),
                name: args.get("--name").map(String::from),
                author: args.get("--author").map(String::from),
            };
            match rocrate::write(&manifest, &o) {
                Ok(p) => {
                    out.push_str(&p);
                    out.push('\n');
                    if o.license.as_deref().unwrap_or("").is_empty() {
                        err.push_str(
                            "exactfig: note: no --license given; RO-Crate recommends one (e.g. --license CC-BY-4.0)\n",
                        );
                    }
                    Ok(0)
                }
                Err(m) => Err(Fail::User(m)),
            }
        }
        "palette" => {
            let (k, size) = (int_of("--k", 0), int_of("--size", 128));
            if !(2..=256).contains(&k) || !(1..=4096).contains(&size) {
                Err(Fail::User("--k must be 2..256 and --size 1..4096".into()))
            } else {
                let method = args.get("--method").unwrap_or("kmeans");
                let name = args.get("--name").unwrap_or("derived");
                cmd_palette(
                    &args.pos[0],
                    k as usize,
                    method,
                    size as usize,
                    name,
                    args.get("--out"),
                    out,
                )
            }
        }
        "edit" => cmd_edit(&args.pos[0], &args.all("--set"), args.get("--out"), &data_dir, out),
        "video" => {
            let o = args.get("--out").unwrap_or("").to_string();
            cmd_video(
                &args.pos[0],
                &o,
                int_of("--scale", 4).clamp(1, 16) as usize,
                &data_dir,
                out,
            )
        }
        "export" => cmd_export(&args.pos[0], args.get("--out").unwrap_or(""), &data_dir, out),
        "bundle" => cmd_bundle(&args.pos[0], args.get("--out").unwrap_or(""), &data_dir, out),
        "stream" => stream::run(input, live, args.get("--out-dir").unwrap_or("."), &data_dir).map_err(Fail::User),
        "selftest" => {
            let mut log = |l: &str| {
                out.push_str(l);
                out.push('\n');
            };
            selftest::run(&mut log, args.get("--gallery"))
                .map(|ok| if ok { 0 } else { 1 })
                .map_err(Fail::User)
        }
        "list" => cmd_list(out),
        _ => cmd_palettes(out),
    };
    match result {
        Ok(code) => code,
        Err(Fail::User(m)) => {
            err.push_str(&format!("exactfig: {m}\n"));
            2
        }
        Err(Fail::Internal(kind, m)) => {
            err.push_str(&format!(
                "exactfig: internal error ({kind}: {m}). This is a bug in exactfig, not in your input: run again with EXACTFIG_DEBUG=1 for the traceback and report it.\n"
            ));
            3
        }
    }
}

/// `os.path.splitext(os.path.basename(path))[0]`.
fn stem(path: &str) -> String {
    let base = path.rsplit(['/', std::path::MAIN_SEPARATOR]).next().unwrap_or(path);
    match base.rfind('.') {
        Some(dot) if base[..dot].chars().any(|c| c != '.') => base[..dot].to_string(),
        _ => base.to_string(),
    }
}

fn cmd_render(files: &[String], out_dir: &str, data_dir: &str, out: &mut String) -> R {
    let d = Path::new(out_dir);
    if d.exists() && !d.is_dir() {
        return Err(Fail::User(format!(
            "--out-dir {} is a file, not a folder",
            crate::pystr::py_ascii(out_dir)
        )));
    }
    for rf in files {
        let recipe = provenance::load_recipe(rf)?;
        let r = render::render(&recipe, data_dir)?;
        let ext = match r.kind {
            "image" => ".png",
            "animation" => ".gif",
            _ => ".mid",
        };
        let name = match recipe.get("output") {
            Some(o) => provenance::output_name(o, r.kind)?,
            None => stem(rf) + ext,
        };
        let path = d.join(&name);
        let shown = path.to_string_lossy().into_owned();
        write(&shown, &r.data)?;
        out.push_str(&format!("{shown}  {}\n", &r.content_sha256[..16]));
    }
    Ok(0)
}

/// `cli._write`: the file, and the folders it is in.
fn write(path: &str, data: &[u8]) -> Result<(), String> {
    if let Some(dir) = provenance::abspath(path).parent() {
        std::fs::create_dir_all(dir).map_err(|e| provenance::io_msg(&dir.to_string_lossy(), &e))?;
    }
    std::fs::write(path, data).map_err(|e| provenance::io_msg(path, &e))
}

fn cmd_export(rf: &str, out_path: &str, data_dir: &str, out: &mut String) -> R {
    let ext = render::extension(out_path);
    let fmt = ext.trim_start_matches('.');
    if !export::FORMATS.contains(&fmt) {
        return Err(Fail::User(format!(
            "--out {}: the extension chooses the format, one of {}",
            crate::pystr::py_ascii(out_path),
            export::FORMATS.join(", ")
        )));
    }
    let r = render::render_as(&provenance::load_recipe(rf)?, data_dir, Some("png"))?;
    if r.kind != "image" {
        return Err(Fail::User(format!(
            "{rf} is not an image: export takes the pixels of one image"
        )));
    }
    let (w, _, rgba) = png::decode(&r.data, None).map_err(|e| e.0)?;
    write(out_path, &export::encode(fmt, w as usize, &rgba, &r.palette)?)?;
    out.push_str(&format!(
        "{out_path}  {}x{}  {}\n",
        r.width,
        r.height,
        &r.content_sha256[..16]
    ));
    Ok(0)
}

fn cmd_bundle(rf: &str, out_path: &str, data_dir: &str, out: &mut String) -> R {
    let data = bundle::build(&provenance::load_recipe(rf)?, data_dir, &stem(rf))?;
    write(out_path, &data)?;
    let name = out_path
        .rsplit(['/', std::path::MAIN_SEPARATOR])
        .next()
        .unwrap_or(out_path);
    out.push_str(&format!(
        "{out_path}  {} bytes  (python {name} draws the figure and checks it)\n",
        data.len()
    ));
    Ok(0)
}

fn sorted_assets(man: &Json) -> Vec<(String, Json)> {
    let mut assets = match man.get("assets") {
        Some(Json::Obj(kv)) => kv.clone(),
        _ => Vec::new(),
    };
    assets.sort_by(|a, b| a.0.cmp(&b.0));
    assets
}

fn cmd_alt(manifest: &str, as_json: bool, out: &mut String) -> R {
    let man = provenance::load(manifest)?;
    let texts: Vec<(String, String)> = sorted_assets(&man)
        .iter()
        .map(|(rel, e)| {
            (
                rel.clone(),
                e.get("alt").and_then(Json::as_str).unwrap_or("").to_string(),
            )
        })
        .collect();
    if as_json {
        let doc = Json::Obj(texts.iter().map(|(k, t)| (k.clone(), Json::Str(t.clone()))).collect());
        out.push_str(&json::dumps_indent(&doc, 1));
        out.push('\n');
    } else {
        for (rel, t) in texts {
            let t = if t.is_empty() {
                "(no alternative text: recorded before 0.10.0; record again)".to_string()
            } else {
                t
            };
            out.push_str(&format!("{rel}\t{t}\n"));
        }
    }
    Ok(0)
}

fn cmd_list(out: &mut String) -> R {
    let num = |n: &registry::Num| match n {
        registry::Num::I(i) => i.to_string(),
        registry::Num::F(f) => crate::fmath::py_repr(*f),
    };
    for g in registry::all() {
        out.push_str(&format!("{}  v{}  [{}]  {}\n", g.name, g.version, g.kind, g.summary));
        if g.kind == "image" || g.kind == "animation" {
            out.push_str(&format!(
                "    size default [{}, {}], max {}\n",
                g.size.0, g.size.1, g.max_size
            ));
        }
        for (k, p) in &g.params {
            let rng = match (&p.lo, &p.hi) {
                (Some(lo), Some(hi)) => format!(" {}..{}", num(lo), num(hi)),
                (Some(lo), None) => format!(" {}..None", num(lo)),
                _ => String::new(),
            };
            let ch = if p.choices.is_empty() {
                String::new()
            } else if p.choices.len() <= 12 {
                let shown: Vec<String> = p.choices.iter().map(|c| json::py_str_repr(c)).collect();
                format!(" one of [{}]", shown.join(", "))
            } else {
                format!(" ({} choices)", p.choices.len())
            };
            let doc = pydoc::doc(g.name, k);
            out.push_str(&format!(
                "    {k:12} {}{rng}{ch}  default {}{}\n",
                p.kind.name(),
                json::dumps_py(&p.default, true, false),
                if doc.is_empty() {
                    String::new()
                } else {
                    format!("  — {doc}")
                }
            ));
        }
    }
    Ok(0)
}

fn cmd_palettes(out: &mut String) -> R {
    for name in palette::builtin_names() {
        let pal = palette::builtin(name).map_err(|e| e.0)?;
        out.push_str(&format!("{name}  ({} colours)\n", pal.hex.len()));
        for (r, idx) in &pal.ramps {
            let hexes: Vec<&str> = idx.iter().map(|&i| pal.hex[i].as_str()).collect();
            out.push_str(&format!("    {r:6} {}\n", hexes.join(" ")));
        }
    }
    Ok(0)
}

fn cmd_palette(
    path: &str,
    k: usize,
    method: &str,
    size: usize,
    name: &str,
    out_path: Option<&str>,
    out: &mut String,
) -> R {
    let fmt = dataio::format_of(path)?;
    if !Path::new(path).is_file() {
        return Err(Fail::User(format!("{path}: no such file or directory")));
    }
    let raw = dataio::read_file(path)?;
    let dataio::Data::Image(img) = dataio::load_bytes(path, &raw, "image", fmt)? else {
        return Err(Fail::User(format!("{path}: not an image")));
    };
    let scale = img.width.max(img.height) as f64 / size as f64;
    let w = ((img.width as f64 / scale).round_ties_even() as usize).max(1);
    let h = ((img.height as f64 / scale).round_ties_even() as usize).max(1);
    let px = convert::resample(img.width, img.height, &img.rgba, w, h, false);
    let rgb = if method == "median-cut" {
        convert::median_cut(&px, k)?
    } else {
        convert::kmeans(&px, k, 30)?
    };
    let pal = convert::palette_object(name, &rgb);
    let text = json::dumps_py(&pal, false, false);
    if let Some(p) = out_path {
        std::fs::write(p, format!("{text}\n")).map_err(|e| provenance::io_msg(p, &e))?;
    }
    out.push_str(&text);
    out.push('\n');
    Ok(0)
}

/// Python's type name of a JSON value, for the message of a bug.
fn type_name(v: &Json) -> &'static str {
    match v {
        Json::Null => "NoneType",
        Json::Bool(_) => "bool",
        Json::Int(_) => "int",
        Json::Float(_) => "float",
        Json::Str(_) => "str",
        Json::Arr(_) => "list",
        Json::Obj(_) => "dict",
    }
}

/// A list index as Python reads `node[int(part)]`: negative counts from the end.
fn index(part: &str, len: usize, assign: bool) -> Result<usize, Fail> {
    let i = py_int(part).ok_or_else(|| {
        Fail::User(format!(
            "invalid literal for int() with base 10: {}",
            json::py_str_repr(part)
        ))
    })?;
    let j = if i < 0 { i + len as i64 } else { i };
    if j < 0 || j >= len as i64 {
        let m = if assign {
            "list assignment index out of range"
        } else {
            "list index out of range"
        };
        return Err(Fail::Internal("IndexError".into(), m.into()));
    }
    Ok(j as usize)
}

/// `edit`'s walk down a dotted path: lists by index, objects by key (created empty when missing).
fn set_path(node: &mut Json, parts: &[&str], value: Json) -> Result<(), Fail> {
    let (part, rest) = (parts[0], &parts[1..]);
    if rest.is_empty() {
        return match node {
            Json::Arr(items) => {
                let i = index(part, items.len(), true)?;
                items[i] = value;
                Ok(())
            }
            Json::Obj(kv) => {
                match kv.iter_mut().find(|(k, _)| k == part) {
                    Some(slot) => slot.1 = value,
                    None => kv.push((part.to_string(), value)),
                }
                Ok(())
            }
            other => Err(Fail::Internal(
                "TypeError".into(),
                format!("'{}' object does not support item assignment", type_name(other)),
            )),
        };
    }
    match node {
        Json::Arr(items) => {
            let i = index(part, items.len(), false)?;
            set_path(&mut items[i], rest, value)
        }
        Json::Obj(kv) => {
            if !kv.iter().any(|(k, _)| k == part) {
                kv.push((part.to_string(), Json::Obj(Vec::new())));
            }
            let slot = kv.iter_mut().find(|(k, _)| k == part).expect("there");
            set_path(&mut slot.1, rest, value)
        }
        other => Err(Fail::Internal(
            "AttributeError".into(),
            format!("'{}' object has no attribute 'setdefault'", type_name(other)),
        )),
    }
}

fn cmd_edit(rf: &str, sets: &[String], out_path: Option<&str>, data_dir: &str, out: &mut String) -> R {
    let mut recipe = provenance::load_recipe(rf)?;
    for item in sets {
        let Some((key, raw)) = item.split_once('=').filter(|(k, _)| !k.is_empty()) else {
            return Err(Fail::User(format!(
                "--set {}: use KEY=VALUE",
                crate::pystr::py_ascii(item)
            )));
        };
        let value = json::parse(raw).unwrap_or_else(|_| Json::Str(raw.to_string()));
        let parts: Vec<&str> = key.split('.').collect();
        set_path(&mut recipe, &parts, value)?;
    }
    render::normalize(&recipe, Some(data_dir))?;
    let path = out_path.filter(|p| !p.is_empty()).unwrap_or(rf);
    std::fs::write(path, json::dumps_py(&recipe, false, false) + "\n").map_err(|e| provenance::io_msg(path, &e))?;
    out.push_str(&format!("{path}: {} change(s), valid\n", sets.len()));
    Ok(0)
}

fn cmd_cvd(manifest: &str, minimum: f64, share: f64, as_json: bool, out: &mut String) -> R {
    if !(0.0 < minimum && minimum < 1.0) || !(0.0..1.0).contains(&share) {
        return Err(Fail::User(
            "--min must be between 0 and 1, --share between 0 and 1".into(),
        ));
    }
    let base = provenance::base_of(manifest);
    let man = provenance::load(manifest)?;
    let mut report: Vec<(String, Json)> = Vec::new();
    for (rel, e) in sorted_assets(&man) {
        if e.get("kind").and_then(Json::as_str) != Some("image") {
            continue;
        }
        let p = Path::new(&base).join(&rel);
        let shown = p.to_string_lossy().into_owned();
        let raw = std::fs::read(&p).map_err(|e| provenance::io_msg(&shown, &e))?;
        let rgba = if rel.to_lowercase().ends_with(".svg") {
            svg::decode(&raw)?.rgba
        } else {
            png::decode(&raw, None).map_err(|e| e.0)?.2
        };
        let mut counts: std::collections::BTreeMap<[u8; 3], u64> = Default::default();
        for px in rgba.chunks_exact(4).filter(|p| p[3] != 0) {
            *counts.entry([px[0], px[1], px[2]]).or_default() += 1;
        }
        let total = counts.values().sum::<u64>().max(1) as f64;
        let cols: Vec<[u8; 3]> = counts
            .iter()
            .filter(|(_, &n)| n as f64 >= share * total)
            .map(|(c, _)| *c)
            .collect();
        let hexes: Vec<String> = cols
            .iter()
            .map(|c| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
            .collect();
        let fc: Vec<[f64; 3]> = cols.iter().map(|c| [c[0] as f64, c[1] as f64, c[2] as f64]).collect();
        let mut entry: Vec<(String, Json)> = Vec::new();
        for (v, a) in cvd::audit(&fc, minimum) {
            let (closest, pair) = match a.closest {
                Some((d, i, j)) => (
                    Json::Float(format!("{d:.4}").parse().expect("a number")),
                    Json::Arr(vec![Json::Str(hexes[i].clone()), Json::Str(hexes[j].clone())]),
                ),
                None => (Json::Null, Json::Null),
            };
            let below = Json::Int(a.below.len().to_string());
            entry.push((
                v.to_string(),
                Json::Obj(vec![
                    ("closest".into(), closest),
                    ("pair".into(), pair),
                    ("below".into(), below),
                ]),
            ));
        }
        entry.push(("colours".into(), Json::Int(cols.len().to_string())));
        report.push((rel.clone(), Json::Obj(entry)));
    }
    if as_json {
        out.push_str(&json::dumps_indent(&Json::Obj(report), 1));
        out.push('\n');
        return Ok(0);
    }
    for (rel, r) in &report {
        let cells: Vec<String> = cvd::VISIONS
            .iter()
            .map(|v| {
                let x = r.get(v).expect("each vision");
                match x.get("closest") {
                    Some(Json::Float(d)) => {
                        let below = x.get("below").and_then(Json::as_i64).unwrap_or(0);
                        let extra = if below > 0 {
                            format!(" ({below} pairs below)")
                        } else {
                            String::new()
                        };
                        format!("{v} {d:.3}{extra}")
                    }
                    _ => format!("{v} -"),
                }
            })
            .collect();
        let colours = r.get("colours").map(Json::py_repr).unwrap_or_default();
        out.push_str(&format!("{rel}\t{colours} colours\t{}\n", cells.join(" | ")));
    }
    Ok(0)
}

/// The first program of that name on the PATH (`shutil.which`).
fn which(prog: &str) -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH")?;
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{prog}.exe"), prog.to_string()]
    } else {
        vec![prog.to_string()]
    };
    std::env::split_paths(&path)
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

fn cmd_video(rf: &str, out_path: &str, scale: usize, data_dir: &str, out: &mut String) -> R {
    use std::io::Write;
    let Some(ffmpeg) = which("ffmpeg") else {
        return Err(Fail::User(
            "ffmpeg is not installed: install it, or share the GIF/APNG (which verify can check)".into(),
        ));
    };
    let recipe = provenance::load_recipe(rf)?;
    let r = render::render_as(&recipe, data_dir, Some("apng"))?;
    if r.kind != "animation" {
        return Err(Fail::User(format!("{rf} is not an animation")));
    }
    let (w, h, frames) = crate::anim::decode(&r.data, None)?;
    let (w, h) = (w as usize, h as usize);
    let (ww, hh) = (w * scale, h * scale);
    let (w2, h2) = (ww + ww % 2, hh + hh % 2); // yuv420p needs even sides: pad with the first palette colour
    let fill: Vec<u8> = (0..3)
        .map(|i| u8::from_str_radix(r.palette[0].get(1 + 2 * i..3 + 2 * i).unwrap_or("00"), 16).unwrap_or(0))
        .collect();
    let fps = 1000.0 / frames[0].0 as f64;
    let size = format!("{w2}x{h2}");
    let rate = fmt_g(fps, 6);
    let mut child = std::process::Command::new(&ffmpeg)
        .args([
            "-loglevel",
            "error",
            "-y",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-s",
            &size,
            "-r",
            &rate,
        ])
        .args([
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "12",
            "-movflags",
            "+faststart",
            out_path,
        ])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| provenance::io_msg(&ffmpeg.to_string_lossy(), &e))?;
    if let Some(stdin) = child.stdin.as_mut() {
        for (_, rgba) in &frames {
            let mut img = Vec::with_capacity(w2 * h2 * 3);
            for y in 0..h2 {
                for x in 0..w2 {
                    if x < ww && y < hh {
                        let q = ((y / scale) * w + x / scale) * 4;
                        if rgba[q + 3] != 0 {
                            img.extend_from_slice(&rgba[q..q + 3]);
                            continue;
                        }
                    }
                    img.extend_from_slice(&fill);
                }
            }
            if stdin.write_all(&img).is_err() {
                break;
            }
        }
    }
    drop(child.stdin.take());
    if !child.wait().map(|s| s.success()).unwrap_or(false) {
        return Err(Fail::User("ffmpeg failed".into()));
    }
    out.push_str(&format!(
        "{out_path}  {} frames, {w2}x{h2}, {} fps  (frames: {})\n",
        frames.len(),
        fmt_g(fps, 3),
        &r.content_sha256[..16]
    ));
    Ok(0)
}
