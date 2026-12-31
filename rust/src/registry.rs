//! The generator registry: the Rust port of `exactfig/registry.py`, for the generators ported so far.
//!
//! Each generator declares a closed parameter schema: unknown parameters are refused and every value has a type and a
//! range, with the same messages as Python. A generator that exists in Python but is not ported yet is refused by name.

use crate::canvas::Canvas;
use crate::dataio::values::unshown;
use crate::dataio::Data;
use crate::forge;
use crate::forge::motion::Frames;
use crate::json::{py_str_repr, Json};
use crate::palette::Palette;
use crate::pystr::py_ascii;
use std::sync::Arc;

/// A bound of a parameter, printed as Python prints the literal in registry.py (`1`, `0.0`, `512.0`).
#[derive(Debug, Clone, Copy)]
pub enum Num {
    I(i64),
    F(f64),
}

impl Num {
    fn f(self) -> f64 {
        match self {
            Num::I(i) => i as f64,
            Num::F(x) => x,
        }
    }

    fn text(self) -> String {
        match self {
            Num::I(i) => i.to_string(),
            Num::F(x) => crate::fmath::py_repr(x),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Int,
    Float,
    Str,
    Text,
    /// one line of any language (`text` is ASCII)
    Words,
    Bool,
    StrList,
    Pair,
    Shapes,
    NumDict,
}

impl Kind {
    /// The kind's name, as `exactfig list` prints it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Int => "int",
            Kind::Float => "float",
            Kind::Str => "str",
            Kind::Text => "text",
            Kind::Words => "words",
            Kind::Bool => "bool",
            Kind::StrList => "strlist",
            Kind::Pair => "pair",
            Kind::Shapes => "shapes",
            Kind::NumDict => "numdict",
        }
    }
}

/// One parameter of a closed schema.
#[derive(Debug, Clone)]
pub struct P {
    pub kind: Kind,
    pub default: Json,
    pub lo: Option<Num>,
    pub hi: Option<Num>,
    pub choices: Vec<&'static str>,
    pub maxlen: usize,
}

fn jstr(s: &str) -> Json {
    Json::Str(s.into())
}

impl P {
    pub fn int(default: i64, lo: i64, hi: i64) -> P {
        P {
            kind: Kind::Int,
            default: Json::Int(default.to_string()),
            lo: Some(Num::I(lo)),
            hi: Some(Num::I(hi)),
            choices: vec![],
            maxlen: 8,
        }
    }
    pub fn float(default: f64, lo: f64, hi: f64) -> P {
        P {
            kind: Kind::Float,
            default: Json::Float(default),
            lo: Some(Num::F(lo)),
            hi: Some(Num::F(hi)),
            choices: vec![],
            maxlen: 8,
        }
    }
    pub fn str(default: &str, choices: &[&'static str]) -> P {
        P {
            kind: Kind::Str,
            default: jstr(default),
            lo: None,
            hi: None,
            choices: choices.to_vec(),
            maxlen: 8,
        }
    }
    pub fn text(default: &str, maxlen: usize) -> P {
        P {
            kind: Kind::Text,
            default: jstr(default),
            lo: None,
            hi: None,
            choices: vec![],
            maxlen,
        }
    }
    pub fn words(default: &str, maxlen: usize) -> P {
        P {
            kind: Kind::Words,
            ..P::text(default, maxlen)
        }
    }
    pub fn boolean(default: bool) -> P {
        P {
            kind: Kind::Bool,
            default: Json::Bool(default),
            lo: None,
            hi: None,
            choices: vec![],
            maxlen: 8,
        }
    }
    pub fn strlist(default: &[&str], choices: &[&'static str], maxlen: usize) -> P {
        P {
            kind: Kind::StrList,
            default: Json::Arr(default.iter().map(|s| jstr(s)).collect()),
            lo: None,
            hi: None,
            choices: choices.to_vec(),
            maxlen,
        }
    }
    /// A pair [a, b] within [lo, hi], or None (the default when `default` is None).
    pub fn pair(default: Option<(f64, f64)>, lo: f64, hi: f64) -> P {
        let d = match default {
            None => Json::Null,
            Some((a, b)) => Json::Arr(vec![Json::Float(a), Json::Float(b)]),
        };
        P {
            kind: Kind::Pair,
            default: d,
            lo: Some(Num::F(lo)),
            hi: Some(Num::F(hi)),
            choices: vec![],
            maxlen: 8,
        }
    }

    /// Annotation shapes (`draw.annotate`): at most `maxlen` of them, checked by `check_shapes`.
    pub fn shapes(maxlen: usize) -> P {
        P {
            kind: Kind::Shapes,
            default: Json::Arr(vec![]),
            lo: None,
            hi: None,
            choices: vec![],
            maxlen,
        }
    }

    /// A small object of named numbers (`args` of music.piece): at most `maxlen` names of at most 16 characters, each
    /// an int or a float of magnitude at most 10⁶ (NaN passes, as `abs(nan) > 1e6` is false in Python).
    pub fn numdict(maxlen: usize) -> P {
        P {
            kind: Kind::NumDict,
            default: Json::Obj(vec![]),
            lo: None,
            hi: None,
            choices: vec![],
            maxlen,
        }
    }

    fn in_range(&self, x: f64) -> bool {
        self.lo.unwrap().f() <= x && x <= self.hi.unwrap().f()
    }

    fn number_in_range(&self, v: &Json) -> bool {
        match v {
            Json::Int(t) => t.parse::<i64>().map(|i| self.in_range(i as f64)).unwrap_or(false),
            Json::Float(x) => self.in_range(*x),
            _ => false,
        }
    }

    /// `v` converted to this parameter's kind (ints accepted for floats), or the message of Python's ValueError
    /// (the value quoted as `ascii()` quotes it).
    pub fn check(&self, name: &str, v: &Json) -> Result<Json, String> {
        if self.kind == Kind::Shapes {
            check_shapes(name, v, self.maxlen)?;
            return Ok(v.clone());
        }
        let mut bad = format!(
            "param {}: {} is not a valid {}",
            py_str_repr(name),
            v.py_ascii(),
            self.kind.name()
        );
        if let (Some(lo), Some(hi)) = (self.lo, self.hi) {
            bad += &format!(" in [{}, {}]", lo.text(), hi.text());
        }
        if !self.choices.is_empty() {
            bad += &format!(
                " from [{}]",
                self.choices
                    .iter()
                    .map(|c| py_str_repr(c))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        let ok = match self.kind {
            Kind::Int => matches!(v, Json::Int(_)) && self.number_in_range(v),
            Kind::Float => self.number_in_range(v),
            Kind::Str => matches!(v, Json::Str(s) if self.choices.is_empty() || self.choices.contains(&s.as_str())),
            Kind::Text => matches!(v, Json::Str(s) if s.chars().count() <= self.maxlen && s.is_ascii()),
            Kind::Words => matches!(v, Json::Str(s) if s.chars().count() <= self.maxlen && !s.contains(unshown)),
            Kind::Bool => matches!(v, Json::Bool(_)),
            Kind::StrList => match v {
                Json::Arr(xs) => {
                    (1..=self.maxlen).contains(&xs.len())
                        && xs.iter().all(|x| match x {
                            Json::Str(s) => self.choices.is_empty() || self.choices.contains(&s.as_str()),
                            _ => false,
                        })
                }
                _ => false,
            },
            Kind::Shapes => unreachable!("checked above"),
            Kind::NumDict => match v {
                Json::Obj(kv) => {
                    kv.len() <= self.maxlen
                        && kv.iter().all(|(k, x)| {
                            k.chars().count() <= 16
                                && match x {
                                    Json::Int(t) => t.parse::<i64>().is_ok_and(|i| i.unsigned_abs() <= 1_000_000),
                                    Json::Float(f) => f.is_nan() || f.abs() <= 1e6,
                                    _ => false,
                                }
                        })
                }
                _ => false,
            },
            Kind::Pair => match v {
                // None only where it means something (julia's c); elsewhere it reached the generator as a crash
                Json::Null => matches!(self.default, Json::Null),
                Json::Arr(xs) => xs.len() == 2 && xs.iter().all(|x| self.number_in_range(x)),
                _ => false,
            },
        };
        if !ok {
            return Err(bad);
        }
        Ok(match (self.kind, v) {
            (Kind::Float, Json::Int(t)) => Json::Float(t.parse::<i64>().unwrap() as f64),
            _ => v.clone(),
        })
    }
}

/// Resolved parameters: every parameter of the schema, in schema order, defaults filled in.
#[derive(Debug, Clone)]
pub struct Params(pub Vec<(String, Json)>);

impl Params {
    pub fn get(&self, k: &str) -> &Json {
        &self
            .0
            .iter()
            .find(|(n, _)| n == k)
            .unwrap_or_else(|| panic!("no parameter {k}"))
            .1
    }
    /// The parameter `k`, if the generator has one.
    pub fn opt(&self, k: &str) -> Option<&Json> {
        self.0.iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }
    pub fn int(&self, k: &str) -> i64 {
        self.get(k).as_i64().expect("int parameter")
    }
    pub fn float(&self, k: &str) -> f64 {
        self.get(k).as_f64().expect("float parameter")
    }
    pub fn str(&self, k: &str) -> &str {
        self.get(k).as_str().expect("str parameter")
    }
    pub fn bool(&self, k: &str) -> bool {
        matches!(self.get(k), Json::Bool(true))
    }
    pub fn strlist(&self, k: &str) -> Vec<&str> {
        match self.get(k) {
            Json::Arr(v) => v.iter().map(|x| x.as_str().expect("str")).collect(),
            _ => panic!("strlist parameter"),
        }
    }
    pub fn pair(&self, k: &str) -> Option<(f64, f64)> {
        match self.get(k) {
            Json::Arr(v) => Some((v[0].as_f64().unwrap(), v[1].as_f64().unwrap())),
            _ => None,
        }
    }
}

pub type DrawFn = fn(&str, &Arc<Palette>, usize, usize, &Params) -> Result<Canvas, String>;
/// A generator that draws from a data file: it also receives the data, read and checked.
pub type DataDrawFn = fn(&str, &Arc<Palette>, usize, usize, &Params, &Data) -> Result<Canvas, String>;

/// An animation: its frames as (delay in milliseconds, canvas).
pub type AnimFn = fn(&str, &Arc<Palette>, usize, usize, &Params) -> Result<Frames, String>;
/// A MIDI file: its bytes, from the seed and the parameters.
pub type MidiFn = fn(&str, &Params) -> Result<Vec<u8>, String>;
/// An animation drawn from a data file.
pub type DataAnimFn = fn(&str, &Arc<Palette>, usize, usize, &Params, &Data) -> Result<Frames, String>;

/// How a generator draws: from its parameters alone, or from a data file of a shape ("grid", "points") as well; an
/// image or the frames of an animation.
#[derive(Clone, Copy)]
pub enum Draw {
    Plain(DrawFn),
    /// `compose`: the layers of the recipe, drawn and stacked by `render`.
    Compose,
    Data(&'static str, DataDrawFn),
    Anim(AnimFn),
    AnimData(&'static str, DataAnimFn),
    /// `music.piece`: a Standard MIDI File, no canvas.
    Midi(MidiFn),
}

pub struct Generator {
    pub name: &'static str,
    pub version: &'static str,
    pub kind: &'static str,
    /// One line on what it draws (`Generator.summary`); the default alternative text starts from it.
    pub summary: &'static str,
    /// The modules of the Python package its output depends on (`Generator.modules`): what `code_sha256` hashes.
    pub modules: &'static [&'static str],
    pub params: Vec<(&'static str, P)>,
    pub size: (usize, usize),
    pub max_size: usize,
    pub draw: Draw,
}

impl Generator {
    /// `Generator.code_sha256`: the hash of the source its output depends on (see `pysrc`).
    pub fn code_sha256(&self) -> String {
        crate::pysrc::code_sha256(self.modules)
    }

    /// The shape of data the generator reads from its input file, if it takes one.
    pub fn data(&self) -> Option<&'static str> {
        match self.draw {
            Draw::Data(shape, _) | Draw::AnimData(shape, _) => Some(shape),
            Draw::Plain(_) | Draw::Compose | Draw::Anim(_) | Draw::Midi(_) => None,
        }
    }

    /// Check the given parameters against the schema and return all of them, defaults filled in.
    pub fn resolve(&self, given: &Json) -> Result<Params, String> {
        let kv: &[(String, Json)] = match given {
            Json::Obj(kv) => kv,
            _ => return Err(format!("{}: params must be an object", self.name)),
        };
        let mut unknown: Vec<&str> = kv
            .iter()
            .map(|(k, _)| k.as_str())
            .filter(|k| !self.params.iter().any(|(n, _)| n == k))
            .collect();
        if !unknown.is_empty() {
            unknown.sort();
            let mut known: Vec<&str> = self.params.iter().map(|(n, _)| *n).collect();
            known.sort();
            let list = |v: &[&str]| format!("[{}]", v.iter().map(|s| py_ascii(s)).collect::<Vec<_>>().join(", "));
            return Err(format!(
                "{}: unknown params {} (known: {})",
                self.name,
                list(&unknown),
                list(&known)
            ));
        }
        let mut out = Vec::with_capacity(self.params.len());
        for (name, spec) in &self.params {
            let v = match kv.iter().find(|(k, _)| k == name) {
                Some((_, v)) => spec.check(name, v)?,
                None => spec.default.clone(),
            };
            out.push((name.to_string(), v));
        }
        Ok(Params(out))
    }
}

pub const RAMPS: [&str; 10] = [
    "stone", "moss", "sea", "ember", "sun", "dusk", "ink", "bone", "grey", "all",
];
/// RAMPS and the ramps of the scientific palette, in the order of DATA_RAMPS in registry.py.
pub const DATA_RAMPS: [&str; 16] = [
    "stone", "moss", "sea", "ember", "sun", "dusk", "ink", "bone", "grey", "all", "seq", "div", "cyc", "paper", "mark",
    "cat",
];
/// "" (transparent) and DATA_RAMPS: the choices of a `background`.
pub const BG_RAMPS: [&str; 17] = [
    "", "stone", "moss", "sea", "ember", "sun", "dusk", "ink", "bone", "grey", "all", "seq", "div", "cyc", "paper",
    "mark", "cat",
];

/// The generators of the Python package that the Rust port does not have yet (so the message can say so): none
/// since music.piece.
pub const NOT_PORTED: [&str; 0] = [];

/// The kind of a generator that is not ported yet ("image", "animation" or "midi"), so that a layer naming one is
/// refused as Python refuses it.
pub fn not_ported_kind(name: &str) -> Option<&'static str> {
    if !NOT_PORTED.contains(&name) {
        return None;
    }
    Some(if name.starts_with("anim.") {
        "animation"
    } else if name.starts_with("music.") {
        "midi"
    } else {
        "image"
    })
}

/// The shape types of `draw.annotate` and how many points each takes (`registry.SHAPE_TYPES`).
const SHAPE_TYPES: [(&str, usize, usize); 9] = [
    ("line", 2, 2),
    ("polyline", 2, 64),
    ("polygon", 3, 64),
    ("rect", 2, 2),
    ("circle", 1, 1),
    ("marker", 1, 64),
    ("arrow", 2, 2),
    ("text", 1, 1),
    ("scalebar", 1, 1),
];
const SHAPE_KEYS: [&str; 7] = ["type", "points", "r", "text", "ramp", "fill", "units"];

/// A JSON number (not a bool) with |x| ≤ lim, or in [0, lim] when `nonneg`.
fn small_number(v: &Json, lim: f64, nonneg: bool) -> bool {
    let x = match v {
        Json::Int(t) => match t.parse::<i64>() {
            Ok(i) => i as f64,
            Err(_) => return false,
        },
        Json::Float(x) => *x,
        _ => return false,
    };
    if nonneg {
        0.0 <= x && x <= lim
    } else {
        x.abs() <= lim
    }
}

/// `registry._check_shapes`: at most `maxlen` shapes, each with a known type, the right number of points (at most 64),
/// numbers within ±10⁴ and short ASCII text in the built-in font. Nothing here can hold an image.
fn check_shapes(name: &str, v: &Json, maxlen: usize) -> Result<(), String> {
    let name = py_str_repr(name);
    let shapes = match v {
        Json::Arr(s) if s.len() <= maxlen => s,
        _ => return Err(format!("param {name}: a list of at most {maxlen} shapes")),
    };
    let list = |v: &[&str]| {
        let mut v = v.to_vec();
        v.sort();
        format!("[{}]", v.iter().map(|s| py_str_repr(s)).collect::<Vec<_>>().join(", "))
    };
    for (k, s) in shapes.iter().enumerate() {
        let at = format!("param {name}, shape {k}");
        let kind = match s {
            Json::Obj(kv) if kv.iter().all(|(key, _)| SHAPE_KEYS.contains(&key.as_str())) => match s.get("type") {
                Some(Json::Str(t)) => SHAPE_TYPES.iter().find(|(n, _, _)| n == t),
                _ => None,
            },
            _ => None,
        };
        let Some(&(t, lo, hi)) = kind else {
            let types: Vec<&str> = SHAPE_TYPES.iter().map(|x| x.0).collect();
            return Err(format!(
                "{at}: keys among {}, type one of {}",
                list(&SHAPE_KEYS),
                list(&types)
            ));
        };
        let points_ok = match s.get("points") {
            Some(Json::Arr(q)) => {
                (lo..=hi).contains(&q.len())
                    && q.iter().all(|xy| match xy {
                        Json::Arr(c) => c.len() == 2 && c.iter().all(|x| small_number(x, 1e4, false)),
                        _ => false,
                    })
            }
            _ => false,
        };
        if !points_ok {
            return Err(format!("{at}: {t} takes {lo}..{hi} points [x, y] with |x|, |y| ≤ 10⁴"));
        }
        if s.get("r").is_some_and(|r| !small_number(r, 1e4, true)) {
            return Err(format!("{at}: r must be a number in [0, 10⁴]"));
        }
        let text_ok = match s.get("text") {
            None => true,
            Some(Json::Str(t)) => t.chars().count() <= 48 && t.chars().all(forge::annotate::in_font),
            Some(_) => false,
        };
        if !text_ok {
            return Err(format!(
                "{at}: text is at most 48 characters of the built-in font (A-Z, 0-9, punctuation)"
            ));
        }
        let ramp_ok = match s.get("ramp") {
            None => true,
            Some(Json::Str(r)) => DATA_RAMPS.contains(&r.as_str()),
            Some(_) => false,
        };
        let fill_ok = matches!(s.get("fill"), None | Some(Json::Bool(_)));
        let units_ok = matches!(s.get("units").map(|u| u.as_str()), None | Some(Some("pixel" | "unit")));
        if !(ramp_ok && fill_ok && units_ok) {
            return Err(format!(
                "{at}: ramp one of the palette ramps, fill true/false, units pixel or unit"
            ));
        }
    }
    Ok(())
}

/// Parameters shared by the data generators (`registry._data_params`), in schema order.
fn data_params() -> Vec<(&'static str, P)> {
    let d = &DATA_RAMPS;
    let mut nodata: Vec<&'static str> = vec![""];
    nodata.extend(DATA_RAMPS);
    vec![
        ("mode", P::str("value", &["value", "shade", "relief"])),
        ("ramp", P::str("seq", d)),
        ("dither", P::str("none", &["none", "bayer", "floyd", "atkinson"])),
        ("range", P::pair(None, -1e12, 1e12)),
        ("contours", P::int(0, 0, 64)),
        ("interval", P::float(0.0, 0.0, 1e12)),
        ("contour_ramp", P::str("ink", d)),
        ("azimuth", P::float(315.0, 0.0, 360.0)),
        ("altitude", P::float(45.0, 0.0, 90.0)),
        ("exaggeration", P::float(1.0, 0.0, 1e6)),
        ("cell", P::float(1.0, 1e-9, 1e12)),
        ("relief", P::float(2.0, 0.0, 8.0)),
        ("nodata_ramp", P::str("", &nodata)),
    ]
}

/// Every generator ported so far.
/// The generators in the order Python registers them (`registry.all_generators()`): what `list` and the message for an
/// unknown generator show.
pub const ORDER: [&str; 44] = [
    "forge.tile.stone",
    "forge.tile.terrain",
    "forge.tile.cave",
    "forge.sprite.critters",
    "forge.icon.gem",
    "forge.flora.tree",
    "forge.sky.gradient",
    "forge.fractal.julia",
    "data.field",
    "data.scatter",
    "anim.life",
    "anim.wave",
    "anim.lorenz",
    "anim.diffuse",
    "compose",
    "draw.annotate",
    "math.domain",
    "math.logistic",
    "math.ulam",
    "math.modmult",
    "data.image",
    "data.catalog",
    "data.dependent",
    "data.dependent3d",
    "anim.dependent3d",
    "data.coloring",
    "data.instances",
    "data.triangle",
    "data.rank",
    "data.pratt",
    "data.circuit",
    "data.circuit_refutation",
    "data.refutation",
    "data.sequence",
    "data.table",
    "data.bytes",
    "data.bits",
    "data.bounds",
    "data.enclosures",
    "math.sandpile",
    "math.fourier",
    "anim.epicycles",
    "anim.frames",
    "music.piece",
];

/// Every generator, in Python's order (`ORDER`).
pub fn all() -> Vec<Generator> {
    let mut gens = all_unordered();
    gens.sort_by_key(|g| ORDER.iter().position(|n| *n == g.name).unwrap_or(usize::MAX));
    gens
}

fn all_unordered() -> Vec<Generator> {
    let (r, d, bg) = (&RAMPS, &DATA_RAMPS, &BG_RAMPS);
    vec![
        Generator {
            name: "forge.tile.stone",
            version: "1",
            kind: "image",
            summary: "tileable Voronoi slabs with bevel, fBm grain and ridged cracks",
            modules: &["pixel", "forge/tiles.py"],
            params: vec![
                ("cells", P::int(4, 1, 32)),
                ("jitter", P::float(0.9, 0.0, 1.0)),
                ("mortar", P::float(0.10, 0.0, 0.6)),
                ("cracks", P::float(0.4, 0.0, 1.0)),
                ("ramp", P::str("stone", r)),
                ("joint_ramp", P::str("ink", r)),
            ],
            size: (32, 32),
            max_size: 512,
            draw: Draw::Plain(forge::tiles::stone),
        },
        Generator {
            name: "forge.tile.terrain",
            version: "1",
            kind: "image",
            summary: "fBm terrain in world coordinates (seamless across tiles), Bayer band edges",
            modules: &["pixel", "forge/tiles.py"],
            params: vec![
                ("world_x", P::int(0, -100000, 100000)),
                ("world_y", P::int(0, -100000, 100000)),
                ("scale", P::float(24.0, 2.0, 512.0)),
                ("water", P::float(0.40, 0.0, 1.0)),
                ("sand", P::float(0.04, 0.0, 0.3)),
                ("forest", P::float(0.62, 0.0, 1.0)),
                ("rock", P::float(0.78, 0.0, 1.0)),
            ],
            size: (32, 32),
            max_size: 512,
            draw: Draw::Plain(forge::tiles::terrain),
        },
        Generator {
            name: "forge.tile.cave",
            version: "1",
            kind: "image",
            summary: "tileable cellular-automaton caves with depth-shaded walls",
            modules: &["pixel", "forge/tiles.py"],
            params: vec![
                ("fill", P::float(0.53, 0.0, 1.0)),
                ("steps", P::int(4, 0, 12)),
                ("moss", P::float(0.35, 0.0, 1.0)),
                ("ramp", P::str("stone", r)),
                ("floor_ramp", P::str("stone", r)),
            ],
            size: (32, 32),
            max_size: 512,
            draw: Draw::Plain(forge::tiles::cave),
        },
        Generator {
            name: "forge.sprite.critters",
            version: "1",
            kind: "image",
            summary: "a sheet of symmetric critters: probability mask, automaton, volume shading",
            modules: &["pixel", "forge/sprites.py"],
            params: vec![
                ("cell", P::int(16, 8, 64)),
                ("cols", P::int(4, 1, 32)),
                ("count", P::int(8, 1, 256)),
                ("ramps", P::strlist(&["moss", "sea", "ember", "sun", "dusk"], r, 10)),
                ("variety", P::float(0.12, 0.0, 0.5)),
            ],
            size: (64, 32),
            max_size: 512,
            draw: Draw::Plain(forge::sprites::critters),
        },
        Generator {
            name: "forge.icon.gem",
            version: "1",
            kind: "image",
            summary: "SDF gem icon with angular facets",
            modules: &["pixel", "forge/icons.py"],
            params: vec![
                ("shape", P::str("round", &["round", "square", "diamond", "hex", "drop"])),
                ("facets", P::int(8, 3, 24)),
                ("table", P::float(0.45, 0.1, 0.9)),
                ("light_deg", P::float(225.0, 0.0, 360.0)),
                ("ramp", P::str("sea", r)),
            ],
            size: (16, 16),
            max_size: 512,
            draw: Draw::Plain(forge::icons::gem),
        },
        Generator {
            name: "forge.flora.tree",
            version: "2",
            kind: "image",
            summary: "stochastic L-system tree with Vogel-spiral leaf clumps",
            modules: &["pixel", "forge/flora.py"],
            params: vec![
                ("preset", P::str("bush", &forge::flora::PRESET_NAMES)),
                ("iterations", P::int(4, 1, 7)),
                ("angle", P::float(24.0, 1.0, 90.0)),
                ("sway", P::float(8.0, 0.0, 45.0)),
                ("leaf_size", P::float(3.0, 0.0, 12.0)),
                ("foliage", P::float(0.8, 0.0, 1.0)),
                ("wood_ramp", P::str("stone", r)),
                ("leaf_ramp", P::str("moss", r)),
            ],
            size: (48, 48),
            max_size: 512,
            draw: Draw::Plain(forge::flora::tree),
        },
        Generator {
            name: "forge.sky.gradient",
            version: "1",
            kind: "image",
            summary: "palette-locked gradient sky (error diffusion or Bayer) with Poisson-disc stars",
            modules: &["pixel", "forge/skies.py"],
            params: vec![
                ("ramps", P::strlist(&["dusk", "ember"], r, 4)),
                ("reverse", P::boolean(false)),
                ("gamma", P::float(1.0, 0.2, 5.0)),
                ("dither", P::str("floyd", &["floyd", "atkinson", "bayer"])),
                ("star_gap", P::float(6.0, 0.0, 64.0)),
                ("star_band", P::float(0.45, 0.0, 1.0)),
            ],
            size: (64, 32),
            max_size: 512,
            draw: Draw::Plain(forge::skies::sky),
        },
        Generator {
            name: "forge.fractal.julia",
            version: "1",
            kind: "image",
            summary: "Julia set, escape time to a ramp with Bayer 8×8",
            modules: &["pixel", "forge/skies.py"],
            params: vec![
                ("preset", P::int(0, 0, 63)),
                ("c", P::pair(None, -2.0, 2.0)),
                ("zoom", P::float(1.0, 0.1, 1000.0)),
                ("max_iter", P::int(32, 4, 512)),
                ("ramp", P::str("dusk", r)),
            ],
            size: (48, 48),
            max_size: 512,
            draw: Draw::Plain(forge::skies::julia),
        },
        Generator {
            name: "compose",
            version: "1",
            kind: "image",
            summary: "stack image layers (any image generator, data included) with over / under / mask",
            modules: &["render.py"],
            params: vec![],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Compose,
        },
        Generator {
            name: "draw.annotate",
            version: "1",
            kind: "image",
            summary: "vector annotations on a transparent canvas (the top layer of a figure)",
            modules: &["pixel", "forge/annotate.py"],
            params: vec![("shapes", P::shapes(64))],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Plain(forge::annotate::annotate),
        },
        Generator {
            name: "math.domain",
            version: "1",
            kind: "image",
            summary: "enhanced phase portrait of a complex function (Wegert)",
            modules: &["pixel", "data", "forge/mathviz.py"],
            params: vec![
                (
                    "function",
                    P::str("(z^2-1)(z-2-i)^2/(z^2+2+2i)", &forge::mathviz::FUNCTIONS),
                ),
                ("centre", P::pair(Some((0.0, 0.0)), -1e6, 1e6)),
                ("span", P::float(6.0, 1e-9, 1e6)),
                ("modulus_lines", P::boolean(true)),
                ("ramp", P::str("cyc", d)),
                ("line_ramp", P::str("ink", d)),
            ],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Plain(forge::mathviz::domain),
        },
        Generator {
            name: "math.logistic",
            version: "1",
            kind: "image",
            summary: "bifurcation diagram of the logistic map",
            modules: &["pixel", "data", "forge/mathviz.py"],
            params: vec![
                ("r", P::pair(Some((2.8, 4.0)), 0.0, 4.0)),
                ("x", P::pair(Some((0.0, 1.0)), 0.0, 1.0)),
                ("x0", P::float(0.5, 0.0, 1.0)),
                ("warmup", P::int(600, 0, 100000)),
                ("samples", P::int(400, 1, 100000)),
                ("ramp", P::str("seq", d)),
                ("background", P::str("ink", bg)),
            ],
            size: (320, 200),
            max_size: 2048,
            draw: Draw::Plain(forge::mathviz::logistic),
        },
        Generator {
            name: "math.ulam",
            version: "1",
            kind: "image",
            summary: "the Ulam spiral: primes, or residues mod m",
            modules: &["pixel", "data", "forge/mathviz.py"],
            params: vec![
                ("mode", P::str("primes", &["primes", "residue"])),
                ("modulus", P::int(6, 2, 64)),
                ("ramp", P::str("seq", d)),
                ("background", P::str("ink", bg)),
            ],
            size: (201, 201),
            max_size: 2048,
            draw: Draw::Plain(forge::mathviz::ulam),
        },
        Generator {
            name: "math.modmult",
            version: "1",
            kind: "image",
            summary: "chords j → k·j mod n on a circle (cardioid, nephroid, …)",
            modules: &["pixel", "data", "forge/mathviz.py"],
            params: vec![
                ("n", P::int(200, 2, 5000)),
                ("k", P::float(2.0, 0.0, 1000.0)),
                ("ramp", P::str("seq", d)),
                ("background", P::str("ink", bg)),
                ("circle_ramp", P::str("", bg)),
            ],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Plain(forge::mathviz::modmult),
        },
        Generator {
            name: "math.fourier",
            version: "1",
            kind: "image",
            summary: "Fourier partial sums of a square, sawtooth or triangle wave (Gibbs phenomenon)",
            modules: &["pixel", "data", "forge/mathviz.py"],
            params: vec![
                ("wave", P::str("square", &["square", "sawtooth", "triangle"])),
                ("orders", P::text("1,3,9,27", 64)),
                ("ramp", P::str("seq", d)),
                ("axis_ramp", P::str("grey", d)),
                ("background", P::str("ink", bg)),
            ],
            size: (320, 200),
            max_size: 2048,
            draw: Draw::Plain(forge::mathviz::fourier),
        },
        Generator {
            name: "math.sandpile",
            version: "1",
            kind: "image",
            summary: "the identity of the sandpile group on an n × n grid, checked: stable, e ⊕ e = e",
            modules: &["pixel", "forge/sandpile.py"],
            params: vec![
                ("n", P::int(64, 1, forge::sandpile::MAX_N)),
                ("order", P::text("", 400)),
                ("ramp", P::str("seq", d)),
                ("background", P::str("ink", bg)),
            ],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Plain(forge::sandpile::sandpile),
        },
        Generator {
            name: "data.field",
            version: "1",
            kind: "image",
            summary: "a grid of values: colour scale, hill-shading, iso-lines",
            modules: &["pixel", "data", "forge/datavis.py"],
            params: data_params()
                .into_iter()
                .chain([("resample", P::str("bilinear", &["bilinear", "nearest"]))])
                .collect(),
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Data("grid", forge::datavis::field),
        },
        Generator {
            name: "data.scatter",
            version: "1",
            kind: "image",
            summary: "scattered samples (x, y, value) reconstructed on the raster (exact Delaunay)",
            modules: &["pixel", "data", "forge/datavis.py"],
            params: data_params()
                .into_iter()
                .chain([
                    ("method", P::str("linear", &["linear", "nearest"])),
                    ("points", P::str("none", &["none", "dot", "cross"])),
                    ("point_ramp", P::str("mark", &DATA_RAMPS)),
                ])
                .collect(),
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Data("points", forge::datavis::scatter),
        },
        Generator {
            name: "data.image",
            version: "1",
            kind: "image",
            summary: "a true-colour picture (PNG, PPM) resampled and quantised to the palette",
            modules: &["pixel", "data", "forge/datavis.py"],
            params: vec![
                ("resample", P::str("area", &["area", "nearest"])),
                ("dither", P::str("floyd", &["none", "bayer", "floyd"])),
                ("spread", P::float(48.0, 0.0, 255.0)),
                ("ramp", P::str("all", &DATA_RAMPS)),
                ("edges", P::boolean(false)),
                ("edge_threshold", P::float(0.25, 0.0, 10.0)),
                ("edge_ramp", P::str("ink", &DATA_RAMPS)),
            ],
            size: (128, 128),
            max_size: 2048,
            draw: Draw::Data("image", forge::datavis::image),
        },
        Generator {
            name: "data.catalog",
            version: "1",
            kind: "image",
            summary: "a catalogue of cell patterns as a mosaic, checked first (still life / oscillator, population, count)",
            modules: &["pixel", "data", "forge/catalog.py", "forge/annotate.py", "forge/motion.py"],
            params: vec![
                ("rule", P::text("B3/S23", 24)),
                ("check", P::str("still", &["still", "oscillator", "ship", "none"])),
                ("period", P::int(2, 1, 1000)),
                ("shift", P::text("1,1", 24)),
                ("strict", P::boolean(false)),
                ("population", P::int(0, 0, 100_000)),
                ("count", P::int(0, 0, 100_000)),
                ("distinct", P::boolean(true)),
                ("columns", P::int(0, 0, 1000)),
                ("padding", P::int(1, 0, 64)),
                ("cell_gap", P::int(1, 0, 16)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("tone", P::float(0.75, 0.0, 1.0)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Data("patterns", forge::catalog::catalog),
        },
        Generator {
            name: "data.dependent",
            version: "1",
            kind: "image",
            summary: "boards of cells in which every point has at most k neighbours (kings graph, on the torus or the plane), checked first: k, the populations, distinct up to symmetry",
            modules: &["pixel", "data", "forge/dependent.py"],
            params: vec![
                ("k", P::int(4, 0, 8)),
                ("topology", P::str("torus", &["torus", "plane"])),
                ("population", P::int(0, 0, 1_000_000)),
                ("populations", P::text("", 4000)),
                ("count", P::int(0, 0, 100_000)),
                ("distinct", P::boolean(true)),
                ("columns", P::int(0, 0, 1000)),
                ("padding", P::int(2, 0, 64)),
                ("cell_gap", P::int(1, 0, 16)),
                ("frame", P::boolean(true)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("tone", P::float(0.75, 0.0, 1.0)),
                ("frame_ramp", P::str("grey", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Data("boards", forge::dependent::dependent),
        },
        Generator {
            name: "data.coloring",
            version: "1",
            kind: "image",
            summary: "colourings of 1..n (SAT witnesses), checked first: no monochromatic progression (van der Waerden) or sum (Schur)",
            modules: &["pixel", "data", "forge/coloring.py"],
            params: vec![
                ("check", P::str("ap", &["ap", "schur", "none"])),
                ("lengths", P::text("3", 200)),
                ("distinct", P::boolean(false)),
                ("colors", P::int(0, 0, 64)),
                ("length", P::int(0, 0, 5000)),
                ("count", P::int(0, 0, 100_000)),
                ("proof_sha256", P::text("", 64)),
                ("columns", P::int(0, 0, 5000)),
                ("separate", P::boolean(true)),
                ("cell_gap", P::int(1, 0, 16)),
                ("ramp", P::str("cyc", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (256, 64),
            max_size: 2048,
            draw: Draw::Data("colorings", forge::coloring::coloring),
        },
        Generator {
            name: "data.instances",
            version: "1",
            kind: "image",
            summary: "instance masks (COCO RLE) checked first: no empty mask, no overlap, one-to-one IoU > 1/2, exact PQ, captions",
            modules: &["pixel", "data", "forge/instances.py"],
            params: vec![
                ("mode", P::str("compare", &["compare", "instances"])),
                ("show", P::str("truth", &["truth", "prediction"])),
                ("partition", P::boolean(true)),
                ("tp", P::int(-1, -1, 1_000_000)),
                ("fp", P::int(-1, -1, 1_000_000)),
                ("fn", P::int(-1, -1, 1_000_000)),
                ("pq", P::text("", 40)),
                ("expect", P::text("", 400)),
                ("ramp", P::str("cyc", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Data("instances", forge::instances::instances),
        },
        Generator {
            name: "data.triangle",
            version: "1",
            kind: "image",
            summary: "right triangles with rational sides (congruent numbers), checked exactly: a² + b² = c², a·b/2 = n",
            modules: &["pixel", "data", "forge/triangle.py"],
            params: vec![
                ("squarefree", P::boolean(true)),
                ("distinct", P::boolean(true)),
                ("count", P::int(0, 0, 100_000)),
                ("columns", P::int(0, 0, 1000)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("edge_ramp", P::str("paper", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Data("triangles", forge::triangle::triangles),
        },
        Generator {
            name: "data.rank",
            version: "1",
            kind: "image",
            summary: "rank lower bounds (or exact ranks) for y² = x³ − n²x, checked first: points on the curve, every combination with the torsion outside 2E (a sign or a prime as witness), and the upper bound by 2-descent",
            modules: &["pixel", "data", "forge/rank.py", "forge/annotate.py", "forge/descent.py", "forge/triangle.py"],
            params: vec![
                ("rank", P::int(0, 0, 8)),
                ("curves", P::int(0, 0, 64)),
                ("squarefree", P::boolean(true)),
                ("exact", P::boolean(false)),
                ("max_prime", P::int(1000, 3, 100_000)),
                ("text_size", P::int(2, 1, 4)),
                ("legend", P::boolean(true)),
                ("ramp", P::str("cat", &DATA_RAMPS)),
                ("text_ramp", P::str("ink", &DATA_RAMPS)),
                ("label_ramp", P::str("paper", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (320, 320),
            max_size: 2048,
            draw: Draw::Data("curves", forge::rank::rank),
        },
        Generator {
            name: "data.table",
            version: "1",
            kind: "image",
            summary: "a chart of a table (measurements, logs): filtered, grouped in time, compared, its claims checked first",
            modules: &["pixel", "data", "forge/table.py", "forge/annotate.py"],
            params: vec![
                ("where", P::words("", 2000)),
                ("x", P::words("", 64)),
                ("y", P::words("", 1000)),
                ("by", P::words("", 64)),
                ("bin", P::float(0.0, 0.0, 1e15)),
                ("agg", P::str("mean", &["count", "sum", "mean", "min", "max"])),
                ("mark", P::str("line", &["line", "steps", "bars", "points"])),
                ("scale", P::str("linear", &["linear", "log"])),
                ("limits", P::text("", 400)),
                ("claims", P::words("", 4000)),
                ("marker", P::int(1, 0, 8)),
                ("legend", P::boolean(true)),
                ("grid", P::boolean(true)),
                ("text_size", P::int(1, 1, 8)),
                ("ramp", P::str("cat", &DATA_RAMPS)),
                ("limit_ramp", P::str("mark", &DATA_RAMPS)),
                ("axis_ramp", P::str("grey", &DATA_RAMPS)),
                ("text_ramp", P::str("ink", &DATA_RAMPS)),
                ("background", P::str("", &BG_RAMPS)),
            ],
            size: (480, 240),
            max_size: 2048,
            draw: Draw::Data("table", forge::table::table),
        },
        Generator {
            name: "data.bytes",
            version: "1",
            kind: "image",
            summary: "the bytes of any file (a cipher text, firmware, a capture): value, class or repeated blocks, with its entropy",
            modules: &["pixel", "data", "forge/rawbytes.py"],
            params: vec![
                ("color_by", P::str("value", &["value", "class", "repeat"])),
                ("order", P::str("hilbert", &["hilbert", "rows"])),
                ("offset", P::int(0, 0, 1_000_000_000)),
                ("length", P::int(0, 0, 1_000_000_000)),
                ("block", P::int(16, 1, 4096)),
                ("columns", P::int(0, 0, 2048)),
                ("cell", P::int(0, 0, 64)),
                ("claims", P::text("", 1000)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("plain_ramp", P::str("grey", &DATA_RAMPS)),
                ("background", P::str("", &BG_RAMPS)),
            ],
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Data("bytes", forge::rawbytes::rawbytes),
        },
        Generator {
            name: "data.circuit",
            version: "2",
            kind: "image",
            summary: "a Boolean circuit of two-input gates, checked first on every one of its 2^n inputs against the function",
            modules: &["pixel", "data", "forge/circuit.py"],
            params: vec![
                ("function", P::text("", 400)),
                ("inputs", P::int(0, 0, 20)),
                ("gates", P::int(0, 0, 100_000)),
                ("strict", P::boolean(true)),
                ("proof_sha256", P::text("", 64)),
                ("ramp", P::str("cyc", &DATA_RAMPS)),
                ("input_ramp", P::str("grey", &DATA_RAMPS)),
                ("edge_ramp", P::str("grey", &DATA_RAMPS)),
                ("mark_ramp", P::str("paper", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (480, 320),
            max_size: 2048,
            draw: Draw::Data("circuit", forge::circuit::circuit),
        },
        Generator {
            name: "data.circuit_refutation",
            version: "1",
            kind: "image",
            summary: "an LRAT proof that no circuit of s gates computes the function, checked first against a formula exactfig writes from the claim",
            modules: &["pixel", "data", "forge/circuit_refutation.py", "forge/circuit.py", "forge/refutation.py", "forge/coloring.py"],
            params: vec![
                ("function", P::text("", 400)),
                ("inputs", P::int(0, 0, 12)),
                ("gates", P::int(0, 0, 64)),
                ("steps", P::int(0, 0, 10_000_000)),
                ("ramp", P::str("cyc", &DATA_RAMPS)),
                ("mark_ramp", P::str("paper", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (512, 112),
            max_size: 2048,
            draw: Draw::Data("proof", forge::circuit_refutation::circuit_refutation),
        },
        Generator {
            name: "data.refutation",
            version: "1",
            kind: "image",
            summary: "an LRAT proof that 1..n cannot be coloured, checked first against a formula exactfig writes from the claim",
            modules: &["pixel", "data", "forge/refutation.py", "forge/coloring.py"],
            params: vec![
                ("check", P::str("ap", &["ap", "schur"])),
                ("lengths", P::text("3", 200)),
                ("distinct", P::boolean(false)),
                ("colors", P::int(0, 0, 64)),
                ("length", P::int(0, 0, 5000)),
                ("steps", P::int(0, 0, 10_000_000)),
                ("ramp", P::str("cyc", &DATA_RAMPS)),
                ("mark_ramp", P::str("paper", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (512, 112),
            max_size: 2048,
            draw: Draw::Data("proof", forge::refutation::refutation),
        },
        Generator {
            name: "data.pratt",
            version: "1",
            kind: "image",
            summary: "a Pratt certificate of primality as a tree, checked first: p − 1 factored, g of order p − 1, down to 2",
            modules: &["pixel", "data", "forge/pratt.py"],
            params: vec![
                ("prime", P::text("", 4000)),
                ("primes", P::int(0, 0, 100_000)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("edge_ramp", P::str("grey", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (256, 160),
            max_size: 2048,
            draw: Draw::Data("primes", forge::pratt::pratt),
        },
        Generator {
            name: "data.sequence",
            version: "1",
            kind: "image",
            summary: "the terms of an integer sequence (OEIS b-file) as bars, the new terms highlighted and checked",
            modules: &["pixel", "data", "forge/sequence.py"],
            params: vec![
                ("scale", P::str("log", &["log", "linear"])),
                ("new_from", P::int(-1, -1, 1_000_000_000)),
                ("terms", P::text("", 4000)),
                ("first", P::int(-1, -1, 1_000_000_000)),
                ("last", P::int(-1, -1, 1_000_000_000)),
                ("count", P::int(0, 0, 100_000)),
                ("nonneg", P::boolean(true)),
                ("ramp_old", P::str("grey", &DATA_RAMPS)),
                ("ramp_new", P::str("seq", &DATA_RAMPS)),
                ("axis_ramp", P::str("grey", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (480, 200),
            max_size: 2048,
            draw: Draw::Data("sequence", forge::sequence::sequence),
        },
        Generator {
            name: "data.bits",
            version: "1",
            kind: "image",
            summary: "the binary expansions of exact integers (OEIS b-file), the positions of their ones checked bit for bit",
            modules: &["pixel", "data", "forge/bits.py", "forge/annotate.py"],
            params: vec![
                ("combs", P::text("", 4000)),
                ("complete", P::boolean(true)),
                ("ones", P::text("", 4000)),
                ("first", P::int(-1, -1, 1_000_000_000)),
                ("last", P::int(-1, -1, 1_000_000_000)),
                ("count", P::int(0, 0, 256)),
                ("scale", P::str("each", &["each", "common"])),
                ("text_size", P::int(2, 1, 4)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("zero_ramp", P::str("grey", &DATA_RAMPS)),
                ("label_ramp", P::str("paper", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (480, 160),
            max_size: 2048,
            draw: Draw::Data("sequence", forge::bits::bits),
        },
        Generator {
            name: "data.bounds",
            version: "1",
            kind: "image",
            summary: "a table of exact values and bounds (Ramsey, van der Waerden numbers…), checked first: ranges non-empty, stated cells, order and symmetry",
            modules: &["pixel", "data", "forge/bounds.py", "forge/annotate.py"],
            params: vec![
                ("rows", P::int(0, 0, 64)),
                ("columns", P::int(0, 0, 64)),
                ("exact", P::int(-1, -1, 4096)),
                ("bounded", P::int(-1, -1, 4096)),
                ("monotone", P::str("none", &["none", "rows", "columns", "both"])),
                ("symmetric", P::boolean(false)),
                ("claims", P::text("", 4000)),
                ("text_size", P::int(2, 1, 4)),
                ("legend", P::boolean(true)),
                ("ramp", P::str("cat", &DATA_RAMPS)),
                ("grid_ramp", P::str("grey", &DATA_RAMPS)),
                ("text_ramp", P::str("ink", &DATA_RAMPS)),
                ("label_ramp", P::str("paper", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (320, 200),
            max_size: 2048,
            draw: Draw::Data("bounds", forge::bounds::bounds),
        },
        Generator {
            name: "data.enclosures",
            version: "1",
            kind: "image",
            summary: "certified enclosures (interval arithmetic) on a log10 axis, each ball checked exactly to exclude 0, with the bounds and published values it is quoted with",
            modules: &["pixel", "data", "forge/enclosures.py", "forge/annotate.py"],
            params: vec![
                ("rows", P::int(0, 0, 256)),
                ("min_digits", P::int(0, 0, 10000)),
                ("claims", P::text("", 4000)),
                ("agrees", P::text("", 4000)),
                ("text_size", P::int(2, 1, 4)),
                ("legend", P::boolean(true)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("grid_ramp", P::str("grey", &DATA_RAMPS)),
                ("label_ramp", P::str("paper", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (360, 120),
            max_size: 2048,
            draw: Draw::Data("enclosures", forge::enclosures::enclosures),
        },
        Generator {
            name: "data.dependent3d",
            version: "1",
            kind: "image",
            summary: "boxes of cubes in which every cube has at most k of its 26 neighbours (on the 3D torus or in the box), checked first, drawn in isometric view",
            modules: &["pixel", "data", "forge/dependent.py", "forge/dependent3d.py", "forge/annotate.py", "forge/motion.py"],
            params: box_params(vec![
                ("columns", P::int(0, 0, 1000)),
            ]),
            size: (256, 256),
            max_size: 2048,
            draw: Draw::Data("boxes", forge::dependent3d::dependent3d),
        },
        Generator {
            name: "anim.dependent3d",
            version: "1",
            kind: "animation",
            summary: "one box of a 3D k-dependent set (checked first) turning by quarter turns, built layer by layer",
            modules: &["pixel", "data", "forge/dependent.py", "forge/dependent3d.py", "forge/annotate.py", "forge/motion.py"],
            params: box_params(vec![
                ("box", P::int(1, 1, 100_000)),
                ("turns", P::int(4, 1, 4)),
                ("build", P::boolean(true)),
                ("hold", P::int(8, 1, 100)),
                ("delay", P::int(120, 20, 5000)),
            ]),
            size: (256, 256),
            max_size: 1024,
            draw: Draw::AnimData("boxes", forge::dependent3d::spin3d),
        },
        Generator {
            name: "anim.life",
            version: "1",
            kind: "animation",
            summary: "Life-like cellular automata, any B/S rule, coloured by age",
            modules: &["pixel", "data", "forge/annotate.py", "forge/motion.py"],
            params: vec![
                ("rule", P::text("B3/S23", 24)),
                (
                    "pattern",
                    P::str(
                        "random",
                        &["random", "glider", "r-pentomino", "acorn", "diehard", "blinker"],
                    ),
                ),
                ("fill", P::float(0.35, 0.0, 1.0)),
                ("box", P::float(0.5, 0.0, 1.0)),
                ("wrap", P::boolean(true)),
                ("frames", P::int(60, 1, 1000)),
                ("every", P::int(1, 1, 64)),
                ("delay", P::int(80, 20, 5000)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("age_step", P::int(2, 1, 1000)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (96, 64),
            max_size: 1024,
            draw: Draw::Anim(forge::motion::life),
        },
        Generator {
            name: "anim.wave",
            version: "1",
            kind: "animation",
            summary: "the 2-D wave equation (leapfrog): slits, diffraction, interference",
            modules: &["pixel", "data", "forge/annotate.py", "forge/motion.py"],
            params: vec![
                (
                    "scene",
                    P::str("double-slit", &["double-slit", "single-slit", "point", "two-sources"]),
                ),
                ("speed", P::float(0.5, 0.05, 0.7)),
                ("period", P::float(12.0, 3.0, 200.0)),
                ("separation", P::float(16.0, 1.0, 1000.0)),
                ("opening", P::float(4.0, 1.0, 1000.0)),
                ("sponge", P::int(10, 1, 200)),
                ("contrast", P::float(1.5, 0.1, 100.0)),
                ("frames", P::int(60, 1, 1000)),
                ("every", P::int(4, 1, 64)),
                ("delay", P::int(60, 20, 5000)),
                ("ramp", P::str("div", &DATA_RAMPS)),
                ("wall_ramp", P::str("ink", &DATA_RAMPS)),
            ],
            size: (128, 80),
            max_size: 1024,
            draw: Draw::Anim(forge::motion::wave),
        },
        Generator {
            name: "anim.lorenz",
            version: "1",
            kind: "animation",
            summary: "the Lorenz attractor by Runge-Kutta 4, drawn as a fading trail",
            modules: &["pixel", "data", "forge/annotate.py", "forge/motion.py"],
            params: vec![
                ("sigma", P::float(10.0, 0.0, 100.0)),
                ("rho", P::float(28.0, 0.0, 200.0)),
                ("beta", P::float(8.0 / 3.0, 0.0, 20.0)),
                ("start", P::pair(Some((1.0, 1.0)), -100.0, 100.0)),
                ("start_z", P::float(1.0, -100.0, 200.0)),
                ("dt", P::float(0.005, 1e-5, 0.05)),
                ("warmup", P::int(2600, 0, 1000000)),
                ("steps_per_frame", P::int(20, 1, 1000)),
                ("trail", P::int(2500, 2, 100000)),
                ("view", P::str("xz", &["xz", "xy", "yz"])),
                ("frames", P::int(120, 1, 1000)),
                ("delay", P::int(40, 20, 5000)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("head_ramp", P::str("mark", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (128, 128),
            max_size: 1024,
            draw: Draw::Anim(forge::motion::lorenz),
        },
        Generator {
            name: "anim.diffuse",
            version: "1",
            kind: "animation",
            summary: "the heat equation run on a data grid: its own diffusion, frame by frame",
            modules: &["pixel", "data", "forge/annotate.py", "forge/motion.py"],
            params: vec![
                ("alpha", P::float(0.2, 0.0, 0.25)),
                ("frames", P::int(40, 1, 1000)),
                ("every", P::int(10, 1, 1000)),
                ("delay", P::int(80, 20, 5000)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("range", P::pair(None, -1e12, 1e12)),
            ],
            size: (128, 128),
            max_size: 1024,
            draw: Draw::AnimData("grid", forge::motion::diffuse),
        },
        Generator {
            name: "anim.epicycles",
            version: "1",
            kind: "animation",
            summary: "a closed curve drawn by epicycles: its discrete Fourier transform, term by term",
            modules: &["pixel", "data", "forge/annotate.py", "forge/motion.py"],
            params: vec![
                ("curve", P::str("heart", &forge::motion::CURVES)),
                ("samples", P::int(256, 8, 1024)),
                ("terms", P::int(24, 1, 1024)),
                ("frames", P::int(120, 1, 1000)),
                ("delay", P::int(40, 20, 5000)),
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("circle_ramp", P::str("grey", &DATA_RAMPS)),
                ("curve_ramp", P::str("grey", &DATA_RAMPS)),
                ("background", P::str("ink", &nodata_ramps())),
            ],
            size: (192, 192),
            max_size: 1024,
            draw: Draw::Anim(forge::motion::epicycles),
        },
        Generator {
            name: "anim.frames",
            version: "1",
            kind: "animation",
            summary: "a sequence of grids computed elsewhere (e.g. by Lean), frame by frame",
            modules: &["pixel", "data", "forge/annotate.py", "forge/motion.py"],
            params: vec![
                ("ramp", P::str("seq", &DATA_RAMPS)),
                ("range", P::pair(None, -1e12, 1e12)),
                ("delay", P::int(100, 20, 5000)),
            ],
            size: (64, 64),
            max_size: 1024,
            draw: Draw::AnimData("frames", forge::motion::frames),
        },
        Generator {
            name: "music.piece",
            version: "1",
            kind: "midi",
            summary: "a looping piece from a mathematical sequence: harmonised by dynamic programming, optimal voice leading",
            modules: &["music"],
            params: vec![
                ("title", P::text("Untitled", 64)),
                ("text", P::text("", 200)),
                ("copyright", P::text("", 120)),
                ("source", P::str("pisano", &crate::music::sources::NAMES)),
                ("args", P::numdict(4)),
                ("mode", P::str("dorian", &crate::music::theory::MODE_NAMES)),
                ("tonic", P::int(62, 36, 84)),
                ("bpm", P::int(96, 30, 220)),
                ("meter", P::str("4/4", &["4/4", "3/4", "6/8"])),
                ("bars", P::int(16, 8, 64)),
                ("ensemble", P::str("forest", &crate::music::composer::ensemble_names())),
                ("density", P::str("flow", &["calm", "flow", "lively"])),
                ("lush", P::boolean(true)),
                ("perc", P::str("", &["", "hand"])),
                ("kind", P::str("day", &["day", "night", "combat"])),
            ],
            size: (32, 32),
            max_size: 512,
            draw: Draw::Midi(crate::music::piece),
        },
    ]
}

/// `("",) + DATA_RAMPS`: a ramp, or empty for transparent.
/// The parameters shared by the figures of k-dependent sets in boxes, still and turning, and then those of one of them.
fn box_params(own: Vec<(&'static str, P)>) -> Vec<(&'static str, P)> {
    let mut all = vec![
        ("k", P::int(4, 0, 26)),
        ("topology", P::str("torus", &["torus", "plane"])),
        ("population", P::int(0, 0, 1_000_000)),
        ("count", P::int(0, 0, 100_000)),
        ("distinct", P::boolean(true)),
        ("repeat", P::int(1, 1, 4)),
        ("explode", P::int(0, 0, 4)),
        ("padding", P::int(2, 0, 64)),
        ("max_unit", P::int(0, 0, 64)),
        ("color_by", P::str("height", &["height", "one"])),
        ("ramp", P::str("seq", &DATA_RAMPS)),
        ("tone", P::float(0.6, 0.0, 1.0)),
        ("edge_ramp", P::str("ink", &DATA_RAMPS)),
        ("floor", P::boolean(true)),
        ("frame_ramp", P::str("grey", &DATA_RAMPS)),
        ("background", P::str("ink", &nodata_ramps())),
    ];
    all.extend(own);
    all
}

fn nodata_ramps() -> Vec<&'static str> {
    let mut out = vec![""];
    out.extend(DATA_RAMPS);
    out
}

/// The generator called `name`.
pub fn get(name: &str) -> Result<Generator, String> {
    if let Some(g) = all().into_iter().find(|g| g.name == name) {
        return Ok(g);
    }
    if NOT_PORTED.contains(&name) {
        return Err(format!("generator {} is not ported to Rust yet", py_ascii(name)));
    }
    let names: Vec<&str> = all().iter().map(|g| g.name).collect();
    Err(format!(
        "unknown generator {} (known: {})",
        py_ascii(name),
        names.join(", ")
    ))
}
