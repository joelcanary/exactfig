//! Recipes → PNG, GIF or APNG: the Rust port of `exactfig/render.py`, for the generators ported so far.
//!
//! Same stages and same messages as Python: normalize (closed schema, every default filled in), the size budget of
//! animations and simulations, draw, scale by an integer, then the file's bytes and the canonical content hash
//! (SHA-256 of the pixels, or of every frame for an animation, as `verify --strict` compares).
//! Data generators read their input file from `base` (the manifest folder when recording), after checking it against
//! its pinned SHA-256. A `compose` recipe stacks image layers, each a recipe without palette, size or scale.

use crate::anim;
use crate::canvas::Canvas;
use crate::dataio;
use crate::forge::describe;
use crate::forge::motion::Frames;
use crate::json::{self, Json};
use crate::palette::{self, Palette, Ramps};
use crate::png;
use crate::pystr::py_ascii;
use crate::registry::{self, Draw, Generator, Params};
use crate::sha256;
use crate::svg;
use std::sync::Arc;

pub const RECIPE_KEYS: [&str; 9] = [
    "generator",
    "seed",
    "palette",
    "size",
    "scale",
    "params",
    "output",
    "input",
    "layers",
];

/// A recipe in normal form.
#[derive(Debug, Clone)]
pub struct Normal {
    pub generator: String,
    /// `str(seed)`: what the generator receives.
    pub seed: String,
    /// The seed as the recipe gives it (a string or an integer): what the normal form keeps.
    pub seed_json: Json,
    pub params: Params,
    pub palette: Json,
    pub size: (usize, usize),
    pub scale: usize,
    pub input: Option<Input>,
    /// The layers of a `compose` recipe (empty for every other generator).
    pub layers: Vec<Layer>,
}

/// A layer of a `compose` recipe in normal form: a generator with its seed, parameters and input, and how it covers
/// the layers below.
#[derive(Debug, Clone)]
pub struct Layer {
    pub generator: String,
    pub seed: String,
    /// The layer's seed as given, or its parent's when it has none.
    pub seed_json: Json,
    pub params: Params,
    pub input: Option<Input>,
    pub blend: String,
}

pub const LAYER_KEYS: [&str; 5] = ["generator", "seed", "params", "input", "blend"];
pub const BLENDS: [&str; 3] = ["over", "under", "mask"];
pub const MAX_LAYERS: usize = 16;
/// Pixels of all the frames of an animation together, after scaling.
pub const MAX_ANIMATION_PIXELS: usize = 64_000_000;
/// Cells × generations a simulation may compute.
pub const MAX_SIMULATION_WORK: usize = 400_000_000;

/// The data file of a recipe in normal form: a relative path under the base folder, its format and its SHA-256.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub path: String,
    pub format: String,
    pub sha256: String,
}

/// Characters a path may not hold (render.py `_UNSHOWN`): control characters, line and paragraph separators and
/// bidirectional formatting. A fixed list, not a Unicode property, so every version agrees.
pub(crate) fn unshown(c: char) -> bool {
    matches!(
        c,
        '\u{0}'..='\u{1f}'
            | '\u{7f}'..='\u{9f}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

/// `render._under`: posixpath.join(base, path) for a relative path, '/' on every system as in Python.
pub fn join(base: &str, path: &str) -> String {
    if base.is_empty() || base.ends_with('/') {
        format!("{base}{path}")
    } else {
        format!("{base}/{path}")
    }
}

fn sha256_file(path: &str) -> Result<String, String> {
    let raw = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    Ok(sha256::hex(&sha256::sha256(&raw)))
}

/// Python's truth value of a JSON value (for `if fmt:`).
fn truthy(v: &Json) -> bool {
    match v {
        Json::Null => false,
        Json::Bool(b) => *b,
        Json::Int(t) => t != "0",
        Json::Float(x) => *x != 0.0,
        Json::Str(s) => !s.is_empty(),
        Json::Arr(a) => !a.is_empty(),
        Json::Obj(o) => !o.is_empty(),
    }
}

/// `render._input`: the recipe's "input" checked and in normal form, its SHA-256 computed from the file when absent.
fn input_of(gen: &Generator, shape: &str, inp: Option<&Json>, base: Option<&str>) -> Result<Input, String> {
    let needs = || {
        format!(
            "{} needs \"input\": {{\"path\": …, \"format\": …, \"sha256\": …}}",
            gen.name
        )
    };
    let Some(Json::Obj(kv)) = inp else { return Err(needs()) };
    if kv
        .iter()
        .any(|(k, _)| !["path", "format", "sha256"].contains(&k.as_str()))
    {
        return Err(needs());
    }
    let Some(Json::Str(path)) = inp.unwrap().get("path") else {
        return Err(needs());
    };
    let parts: Vec<&str> = path.split('/').collect();
    if path.is_empty()
        || path.chars().count() > 256
        || path.starts_with('/')
        || path.contains('\\')
        || path.contains(':')
        || parts.iter().any(|s| ["", ".", ".."].contains(s))
    {
        return Err(format!(
            "input path {} must be relative, with '/', and stay inside its folder",
            py_ascii(path)
        ));
    }
    if path.chars().any(unshown) {
        return Err(format!(
            "input path {}: no control, line-separator or bidirectional characters",
            py_ascii(path)
        ));
    }
    let allowed = dataio::formats(shape);
    let format = match inp.unwrap().get("format") {
        Some(f) if truthy(f) => match f {
            Json::Str(s) if allowed.contains(&s.as_str()) => s.clone(),
            other => {
                return Err(format!(
                    "{}: format {} cannot hold {shape} data (use one of {})",
                    gen.name,
                    other.py_ascii(),
                    allowed.join(", ")
                ))
            }
        },
        _ => {
            let f = dataio::format_of(path)?;
            if !allowed.contains(&f) {
                return Err(format!(
                    "{}: format {} cannot hold {shape} data (use one of {})",
                    gen.name,
                    py_ascii(f),
                    allowed.join(", ")
                ));
            }
            f.to_string()
        }
    };
    let sha = match inp.unwrap().get("sha256") {
        None | Some(Json::Null) => {
            let Some(base) = base else {
                return Err(format!(
                    "input {}: give its sha256, or render it from the folder that holds it",
                    py_ascii(path)
                ));
            };
            let full = join(base, path);
            if !std::path::Path::new(&full).is_file() {
                return Err(format!("input {} not found under {}", py_ascii(path), py_ascii(base)));
            }
            sha256_file(&full)?
        }
        Some(Json::Str(s)) if s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) => {
            s.clone()
        }
        Some(_) => return Err("input sha256 must be 64 lowercase hex digits".into()),
    };
    Ok(Input {
        path: path.clone(),
        format,
        sha256: sha,
    })
}

/// `render._load`: the file of `inp` under `base`, checked against its pin, read as `shape` data.
pub fn load_input(inp: &Input, shape: &str, base: &str) -> Result<dataio::Data, String> {
    load_described(inp, shape, base).map(|(data, _)| data)
}

/// `render._load` with what it records: the data, and `{**inp, "bytes": size, **data.describe()}`.
pub fn load_described(inp: &Input, shape: &str, base: &str) -> Result<(dataio::Data, Json), String> {
    let path = join(base, &inp.path);
    if !std::path::Path::new(&path).is_file() {
        return Err(format!(
            "input {} not found under {}",
            py_ascii(&inp.path),
            py_ascii(base)
        ));
    }
    let got = sha256_file(&path)?;
    if got != inp.sha256 {
        return Err(format!(
            "input {} changed: sha256 {}…, the recipe pins {}…",
            py_ascii(&inp.path),
            &got[..16],
            &inp.sha256[..16]
        ));
    }
    let raw = dataio::read_file(&path)?;
    let data = dataio::load_bytes(&path, &raw, shape, &inp.format)?;
    let Json::Obj(mut info) = input_json(inp) else {
        unreachable!("an object")
    };
    info.push(("bytes".into(), Json::Int(raw.len().to_string())));
    for (k, v) in data.describe() {
        match info.iter_mut().find(|(key, _)| *key == k) {
            Some(slot) => slot.1 = v, // a later key replaces an earlier one, as {**a, **b} does
            None => info.push((k, v)),
        }
    }
    Ok((data, Json::Obj(info)))
}

/// The output of a recipe.
#[derive(Debug, Clone)]
pub struct Rendered {
    /// "image", "animation" or "midi".
    pub kind: &'static str,
    /// The file: PNG for an image, GIF or APNG for an animation, a Standard MIDI File for a piece.
    pub data: Vec<u8>,
    pub content_sha256: String,
    pub width: usize,
    pub height: usize,
    /// The palette's colours as "#rrggbb" (empty for a MIDI file), what verify holds the pixels to.
    pub palette: Vec<String>,
    /// Each input file as it was read, in order: the recipe's input (path, format, sha256), its size in bytes and
    /// what its data hold (`Data::describe`). Empty when the recipe reads no file.
    pub inputs: Vec<Json>,
    /// Frames and total duration of an animation (0 for an image).
    pub frames: usize,
    pub duration_ms: i64,
    /// The alternative text, exact (`forge::describe`); for a composition, each layer's in turn.
    pub alt: String,
}

/// The extension of a file name as `posixpath.splitext` gives it, lower-cased.
pub(crate) fn extension(name: &str) -> String {
    let base = &name[name.rfind('/').map_or(0, |i| i + 1)..];
    match base.rfind('.') {
        Some(dot) if base[..dot].chars().any(|c| c != '.') => base[dot..].to_lowercase(),
        _ => String::new(),
    }
}

/// The recipe's `output` as text ("" when absent or empty), or Python's message when it is not a file name.
fn output_text(output: Option<&Json>) -> Result<String, String> {
    match output {
        None | Some(Json::Null) => Ok(String::new()),
        Some(Json::Str(s)) => Ok(s.clone()),
        Some(_) => Err("output must be a file name".into()),
    }
}

/// `render.container_of`: the animation container from the output name, .gif (default) or .png / .apng (APNG).
pub fn container_of(output: Option<&Json>) -> Result<&'static str, String> {
    let ext = extension(&output_text(output)?);
    match ext.as_str() {
        ".png" | ".apng" => Ok("apng"),
        "" | ".gif" => Ok("gif"),
        _ => Err(format!("an animation is written as .gif or .png (APNG), not {ext}")),
    }
}

/// `render._pixel_budget`.
fn pixel_budget(frames: usize, w: usize, h: usize, scale: usize) -> Result<(), String> {
    if w * h * scale * scale * frames > MAX_ANIMATION_PIXELS {
        return Err(format!(
            "{frames} frames of {}×{} is more than {MAX_ANIMATION_PIXELS} pixels in all: use fewer frames, a smaller \
             size or a smaller scale",
            w * scale,
            h * scale
        ));
    }
    Ok(())
}

/// `render._budget`: refuse an animation or simulation that would be too large before computing it.
fn budget(gen: &Generator, p: &Params, scale: usize, w: usize, h: usize) -> Result<(), String> {
    let int = |k: &str| p.opt(k).and_then(|v| v.as_i64());
    let Some(frames) = int("frames") else {
        return Ok(());
    };
    let frames = frames as usize;
    if gen.kind == "animation" {
        pixel_budget(frames, w, h, scale)?;
    }
    if let Some(every) = int("every") {
        if w * h * frames * every as usize > MAX_SIMULATION_WORK {
            return Err(format!(
                "{w}×{h} cells for {frames}×{every} steps is more than {MAX_SIMULATION_WORK} cell-steps (it would run \
                 for a very long time): use fewer frames, fewer steps per frame or a smaller size"
            ));
        }
    }
    Ok(())
}

/// `render._animation`: the frames scaled, encoded as GIF or APNG, and hashed frame by frame.
fn animation(
    gen: &Generator,
    frames: Frames,
    pal: &Palette,
    scale: usize,
    w: usize,
    h: usize,
    container: &str,
) -> Result<Rendered, String> {
    if frames.is_empty() || frames.len() as u64 > anim::MAX_FRAMES {
        return Err(format!("{} made {} frames", gen.name, frames.len()));
    }
    if w * h * scale * scale * frames.len() > MAX_ANIMATION_PIXELS {
        return Err(format!(
            "{} frames of {}×{} is more than {MAX_ANIMATION_PIXELS} pixels in all",
            frames.len(),
            w * scale,
            h * scale
        ));
    }
    let mut idx = Vec::with_capacity(frames.len());
    let mut canon = Vec::with_capacity(frames.len());
    let mut duration = 0i64;
    for (delay, cv) in &frames {
        if (cv.w, cv.h) != (w, h) {
            return Err(format!("{} drew {}x{}, asked {}x{}", gen.name, cv.w, cv.h, w, h));
        }
        let cv = cv.scaled(scale).map_err(|e| e.0)?;
        idx.push((*delay, cv.px.iter().map(|c| c.map(|c| c as i64)).collect()));
        canon.push((*delay as u32, cv.to_rgba()));
        duration += delay;
    }
    let (ww, hh) = (w * scale, h * scale);
    let rgb: Vec<[i64; 3]> = pal
        .rgb
        .iter()
        .map(|c| [c[0] as i64, c[1] as i64, c[2] as i64])
        .collect();
    let data = if container == "gif" {
        anim::encode_gif(ww as i64, hh as i64, &idx, &rgb)?
    } else {
        anim::encode_apng(ww as i64, hh as i64, &idx, &rgb)?
    };
    Ok(Rendered {
        kind: "animation",
        data,
        content_sha256: anim::frames_sha256(ww as u32, hh as u32, &canon),
        width: ww,
        height: hh,
        palette: Vec::new(),
        inputs: Vec::new(),
        frames: frames.len(),
        duration_ms: duration,
        alt: String::new(),
    })
}

/// `render._body`: the parameters and the input file of a recipe or a layer, in normal form.
fn body(gen: &Generator, recipe: &Json, base: Option<&str>) -> Result<(Params, Option<Input>), String> {
    let empty = Json::Obj(vec![]);
    let params = gen.resolve(recipe.get("params").unwrap_or(&empty))?;
    let input = match gen.data() {
        Some(shape) => Some(input_of(gen, shape, recipe.get("input"), base)?),
        None if recipe.get("input").is_some() => return Err(format!("{} does not take an input file", gen.name)),
        None => None,
    };
    Ok((params, input))
}

/// `render._layers`: the layers of a `compose` recipe, checked in order, each in normal form.
fn layers_of(layers: Option<&Json>, base: Option<&str>, parent_seed: Option<&Json>) -> Result<Vec<Layer>, String> {
    let list = match layers {
        Some(Json::Arr(v)) if (1..=MAX_LAYERS).contains(&v.len()) => v,
        _ => {
            return Err(format!(
                "compose needs \"layers\": a list of 1..{MAX_LAYERS} layer recipes"
            ))
        }
    };
    let mut out = Vec::with_capacity(list.len());
    for (k, layer) in list.iter().enumerate() {
        let keys_ok = match layer {
            Json::Obj(kv) => kv.iter().all(|(key, _)| LAYER_KEYS.contains(&key.as_str())),
            _ => false,
        };
        if !keys_ok {
            let mut keys = LAYER_KEYS.to_vec();
            keys.sort();
            let keys = keys.iter().map(|s| py_ascii(s)).collect::<Vec<_>>().join(", ");
            return Err(format!(
                "layer {k}: keys must be among [{keys}] (palette, size and scale come from the parent)"
            ));
        }
        let name = match layer.get("generator") {
            None => "",
            Some(Json::Str(name)) => name.as_str(),
            Some(other) => return Err(format!("unknown generator {}", other.py_ascii())),
        };
        let not_image = || format!("layer {k}: {name} is not an image generator");
        let gen = match registry::get(name) {
            Ok(gen) => gen,
            Err(e) => match registry::not_ported_kind(name) {
                Some(kind) if kind != "image" => return Err(not_image()),
                _ => return Err(e),
            },
        };
        if gen.kind != "image" || gen.name == "compose" {
            return Err(not_image());
        }
        let blend = match layer.get("blend") {
            None => "over",
            Some(Json::Str(b)) if BLENDS.contains(&b.as_str()) => b.as_str(),
            Some(_) => return Err(format!("layer {k}: blend must be one of {}", BLENDS.join(", "))),
        };
        let seed_json = layer.get("seed").or(parent_seed);
        let seed = seed_text(seed_json)?;
        let (params, input) = body(&gen, layer, base)?;
        out.push(Layer {
            generator: gen.name.to_string(),
            seed,
            seed_json: seed_json.cloned().expect("seed_text refused a missing seed"),
            params,
            input,
            blend: blend.to_string(),
        });
    }
    Ok(out)
}

fn seed_text(seed: Option<&Json>) -> Result<String, String> {
    let bad = || "seed must be a string or integer (at most 64 characters)".to_string();
    let s = match seed {
        Some(Json::Str(s)) => s.clone(),
        // a JSON integer has no leading zeros, so its text is Python's str(int) except for "-0"
        Some(Json::Int(t)) => {
            if t == "-0" {
                "0".to_string()
            } else {
                t.clone()
            }
        }
        _ => return Err(bad()),
    };
    if s.chars().count() > 64 {
        return Err(bad());
    }
    Ok(s)
}

/// The palette of a recipe: a built-in name or {"name", "colors": ["#rrggbb", …], "ramps": {…}} (`palette.get`).
pub fn palette_of(spec: &Json) -> Result<Palette, String> {
    match spec {
        Json::Str(name) => palette::builtin(name).map_err(|e| e.0),
        Json::Obj(kv) => {
            let mut extra: Vec<&str> = kv
                .iter()
                .map(|(k, _)| k.as_str())
                .filter(|k| !["name", "colors", "ramps"].contains(k))
                .collect();
            if !extra.is_empty() {
                extra.sort();
                let list = extra.iter().map(|s| py_ascii(s)).collect::<Vec<_>>().join(", ");
                return Err(format!(
                    "palette object: unknown keys [{list}] (it takes name, colors and ramps)"
                ));
            }
            let colors: Vec<String> = match spec.get("colors") {
                Some(Json::Arr(v)) if v.iter().all(|c| matches!(c, Json::Str(_))) => {
                    v.iter().map(|c| c.as_str().unwrap().to_string()).collect()
                }
                _ => return Err("palette object needs \"colors\": [\"#rrggbb\", …]".into()),
            };
            let bad_ramps = || "palette \"ramps\" must be {\"name\": [colour indices], …}".to_string();
            let ramps: Option<Ramps> = match spec.get("ramps") {
                None | Some(Json::Null) => None,
                Some(Json::Obj(rs)) => {
                    let mut out = Vec::with_capacity(rs.len());
                    for (k, v) in rs {
                        let Json::Arr(xs) = v else { return Err(bad_ramps()) };
                        let mut idx = Vec::with_capacity(xs.len());
                        for x in xs {
                            let Json::Int(t) = x else { return Err(bad_ramps()) };
                            // a negative or huge index is out of range: Palette::new refuses it
                            idx.push(t.parse::<usize>().unwrap_or(usize::MAX));
                        }
                        out.push((k.clone(), idx));
                    }
                    Some(out)
                }
                Some(_) => return Err(bad_ramps()),
            };
            let name = match spec.get("name") {
                None => "custom",
                Some(Json::Str(s)) => s.as_str(),
                Some(_) => return Err("palette name must be a string".into()),
            };
            Palette::new(name, &colors, ramps).map_err(|e| e.0)
        }
        _ => Err("palette must be a built-in name or {colors: [...]} ".into()),
    }
}

/// Validate a recipe and return it in normal form, with the checks of render.normalize in the same order. `base` is
/// the folder input files are read from when their sha256 has to be computed (None: it must be given).
pub fn normalize(recipe: &Json, base: Option<&str>) -> Result<Normal, String> {
    let Json::Obj(kv) = recipe else {
        return Err("a recipe is a JSON object".into());
    };
    let mut unknown: Vec<&str> = kv
        .iter()
        .map(|(k, _)| k.as_str())
        .filter(|k| !RECIPE_KEYS.contains(k))
        .collect();
    if !unknown.is_empty() {
        unknown.sort();
        let list = unknown.iter().map(|s| py_ascii(s)).collect::<Vec<_>>().join(", ");
        return Err(format!("unknown recipe keys [{list}]"));
    }
    let gen = match recipe.get("generator") {
        None => registry::get("")?,
        Some(Json::Str(name)) => registry::get(name)?,
        Some(other) => return Err(format!("unknown generator {}", other.py_ascii())),
    };
    let seed = seed_text(recipe.get("seed"))?;
    let (params, input, layers) = if gen.name == "compose" {
        if recipe.get("input").is_some() {
            return Err("compose does not take an input file (give it to the layer that reads it)".into());
        }
        let empty = Json::Obj(vec![]);
        let params = gen.resolve(recipe.get("params").unwrap_or(&empty))?;
        (params, None, layers_of(recipe.get("layers"), base, recipe.get("seed"))?)
    } else {
        if recipe.get("layers").is_some() {
            return Err(format!("{} does not take layers (use the compose generator)", gen.name));
        }
        let (params, input) = body(&gen, recipe, base)?;
        (params, input, vec![])
    };
    if !matches!(gen.kind, "image" | "animation") {
        // a MIDI file has no palette, size or scale: naming one is refused, not ignored
        for k in ["palette", "size", "scale"] {
            if recipe.get(k).is_some() {
                return Err(format!("{} does not take {}", gen.name, py_ascii(k)));
            }
        }
    }
    let pal = recipe
        .get("palette")
        .cloned()
        .unwrap_or_else(|| Json::Str("mf32".into()));
    palette_of(&pal)?;
    let bad_size = || format!("size must be [w, h] with 1..{}", gen.max_size);
    let size = match recipe.get("size") {
        None => gen.size,
        Some(Json::Arr(v)) if v.len() == 2 => {
            let mut wh = [0usize; 2];
            for (k, x) in v.iter().enumerate() {
                match x.as_i64() {
                    Some(i) if matches!(x, Json::Int(_)) && 1 <= i && i <= gen.max_size as i64 => wh[k] = i as usize,
                    _ => return Err(bad_size()),
                }
            }
            (wh[0], wh[1])
        }
        Some(_) => return Err(bad_size()),
    };
    let scale = match recipe.get("scale") {
        None => 1,
        Some(x @ Json::Int(_)) => match x.as_i64() {
            Some(i) if (1..=16).contains(&i) => i as usize,
            _ => return Err("scale must be an integer 1..16 (nearest neighbour)".into()),
        },
        Some(_) => return Err("scale must be an integer 1..16 (nearest neighbour)".into()),
    };
    for (k, layer) in layers.iter().enumerate() {
        // a layer drew past its own generator's limit (forge.* stop at 512)
        let cap = registry::get(&layer.generator)?.max_size;
        if size.0.max(size.1) > cap {
            return Err(format!(
                "layer {k}: {} draws at most {cap}x{cap}, the figure is {}x{}",
                layer.generator, size.0, size.1
            ));
        }
    }
    Ok(Normal {
        generator: gen.name.to_string(),
        seed,
        seed_json: recipe.get("seed").cloned().expect("seed_text refused a missing seed"),
        params,
        palette: pal,
        size,
        scale,
        input,
        layers,
    })
}

fn input_json(inp: &Input) -> Json {
    Json::Obj(vec![
        ("path".into(), Json::Str(inp.path.clone())),
        ("format".into(), Json::Str(inp.format.clone())),
        ("sha256".into(), Json::Str(inp.sha256.clone())),
    ])
}

/// generator, seed, params and input of a recipe or a layer, in the order `render._body` puts them.
fn body_json(generator: &str, seed: &Json, params: &Params, input: Option<&Input>) -> Vec<(String, Json)> {
    let mut out = vec![
        ("generator".to_string(), Json::Str(generator.to_string())),
        ("seed".to_string(), seed.clone()),
        ("params".to_string(), Json::Obj(params.0.clone())),
    ];
    if let Some(inp) = input {
        out.push(("input".into(), input_json(inp)));
    }
    out
}

/// The dict `render.normalize` returns, with its keys in the same order (a manifest keeps that order): what gets
/// recorded, and hashed (through `json::canonical`) as `recipe_sha256`.
pub fn normal_json(n: &Normal) -> Result<Json, String> {
    let gen = registry::get(&n.generator)?;
    let mut out = body_json(&n.generator, &n.seed_json, &n.params, n.input.as_ref());
    if gen.name == "compose" {
        let layers = n
            .layers
            .iter()
            .map(|l| {
                let mut kv = body_json(&l.generator, &l.seed_json, &l.params, l.input.as_ref());
                kv.push(("blend".into(), Json::Str(l.blend.clone())));
                Json::Obj(kv)
            })
            .collect();
        out.push(("layers".into(), Json::Arr(layers)));
    }
    if matches!(gen.kind, "image" | "animation") {
        out.push(("palette".into(), n.palette.clone()));
        let int = |v: usize| Json::Int(v.to_string());
        out.push(("size".into(), Json::Arr(vec![int(n.size.0), int(n.size.1)])));
        out.push(("scale".into(), int(n.scale)));
    }
    Ok(Json::Obj(out))
}

/// `render.sha256(render.canonical(r))` of a normal-form recipe.
pub fn recipe_sha256(n: &Normal) -> Result<String, String> {
    Ok(sha256::hex(&sha256::sha256(&json::canonical(&normal_json(n)?))))
}

/// `render.identity`: the generator's name, version and source hash. A composition's version and hash cover every
/// layer's generator, so changing any of them is seen by verify.
pub fn identity(n: &Normal) -> Result<Json, String> {
    let gen = registry::get(&n.generator)?;
    let obj = |name: &str, version: String, code: String| {
        Json::Obj(vec![
            ("name".into(), Json::Str(name.into())),
            ("version".into(), Json::Str(version)),
            ("code_sha256".into(), Json::Str(code)),
        ])
    };
    if gen.name != "compose" {
        return Ok(obj(gen.name, gen.version.to_string(), gen.code_sha256()));
    }
    let used: std::collections::BTreeSet<&str> = n.layers.iter().map(|l| l.generator.as_str()).collect();
    let mut parts = Vec::new();
    for name in used {
        parts.push(registry::get(name)?);
    }
    let version = format!(
        "{}+{}",
        gen.version,
        parts
            .iter()
            .map(|g| format!("{}@{}", g.name, g.version))
            .collect::<Vec<_>>()
            .join("+")
    );
    let codes: Vec<String> = std::iter::once(gen.code_sha256())
        .chain(parts.iter().map(|g| g.code_sha256()))
        .collect();
    let code = sha256::hex(&sha256::sha256(codes.join("\0").as_bytes()));
    Ok(obj("compose", version, code))
}

/// `render._draw`: one generator drawn at w × h, its input file read from `base` first.
#[allow(clippy::too_many_arguments)]
fn draw_one(
    gen: &Generator,
    seed: &str,
    params: &Params,
    input: Option<&Input>,
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    base: &str,
    inputs: &mut Vec<Json>,
) -> Result<(Canvas, String), String> {
    // the alternative text is written after the generator has drawn, and so after its data have passed their checks
    let (out, alt) = match gen.draw {
        Draw::Plain(draw) => (draw(seed, pal, w, h, params)?, describe::text(gen, params, None, w, h)?),
        Draw::Data(shape, draw) => {
            let (data, info) = load_described(input.expect("normalize gave the input"), shape, base)?;
            inputs.push(info);
            let out = draw(seed, pal, w, h, params, &data)?;
            (out, describe::text(gen, params, Some(&data), w, h)?)
        }
        Draw::Compose => unreachable!("a layer is never compose"),
        Draw::Anim(_) | Draw::AnimData(..) => unreachable!("an animation is drawn by render"),
        Draw::Midi(_) => unreachable!("a MIDI file is written by render"),
    };
    if (out.w, out.h) != (w, h) {
        return Err(format!("{} drew {}x{}, asked {}x{}", gen.name, out.w, out.h, w, h));
    }
    Ok((out, alt))
}

/// `render._compose`: the layers stacked in order. `over`: the layer's opaque pixels cover what is below; `under`: they
/// only fill what is still transparent; `mask`: what is below survives only where the layer is opaque.
fn compose(
    layers: &[Layer],
    pal: &Arc<Palette>,
    w: usize,
    h: usize,
    base: &str,
    alts: &mut Vec<String>,
    inputs: &mut Vec<Json>,
) -> Result<Canvas, String> {
    let mut out = Canvas::new(w, h, Arc::clone(pal)).map_err(|e| e.0)?;
    for layer in layers {
        let gen = registry::get(&layer.generator)?;
        let (top, alt) = draw_one(
            &gen,
            &layer.seed,
            &layer.params,
            layer.input.as_ref(),
            pal,
            w,
            h,
            base,
            inputs,
        )?;
        alts.push(alt);
        for (o, &c) in out.px.iter_mut().zip(&top.px) {
            match layer.blend.as_str() {
                "over" if c.is_some() => *o = c,
                "under" if o.is_none() => *o = c,
                "mask" if c.is_none() => *o = None,
                _ => {}
            }
        }
    }
    Ok(out)
}

/// `render.image_container`: the image container from the output name, .png (default) or .svg (the same pixels, with
/// the provenance inside).
pub fn image_container(output: Option<&Json>) -> Result<&'static str, String> {
    Ok(if extension(&output_text(output)?) == ".svg" {
        "svg"
    } else {
        "png"
    })
}

/// The provenance an SVG carries (`render.render`): the normal-form recipe and its hash, the generator's identity, the
/// exactfig version, the content hash and every input file's path and SHA-256, in the order they were read.
fn svg_meta(n: &Normal, content_sha256: &str) -> Result<Json, String> {
    let s = |t: &str| Json::Str(t.to_string());
    let inputs = n
        .input
        .iter()
        .chain(n.layers.iter().filter_map(|l| l.input.as_ref()))
        .map(|i| Json::Obj(vec![("path".into(), s(&i.path)), ("sha256".into(), s(&i.sha256))]))
        .collect();
    Ok(Json::Obj(vec![
        ("recipe".into(), normal_json(n)?),
        ("recipe_sha256".into(), s(&recipe_sha256(n)?)),
        ("generator".into(), identity(n)?),
        (
            "tool".into(),
            Json::Obj(vec![
                ("name".into(), s("exactfig")),
                ("version".into(), s(crate::pysrc::VERSION)),
            ]),
        ),
        ("content_sha256".into(), s(content_sha256)),
        ("inputs".into(), Json::Arr(inputs)),
    ]))
}

/// Draw a recipe and encode it: the file's bytes and the canonical content hash. Input files are read from `base`;
/// the container is the recipe's `output` extension (an image .png or .svg, an animation .gif, .png or .apng).
pub fn render(recipe: &Json, base: &str) -> Result<Rendered, String> {
    render_as(recipe, base, None)
}

/// `render.render(recipe, base, container)`: as `render`, in the container given ("png" or "svg" for an image, "gif"
/// or "apng" for an animation) instead of the one the output name implies.
pub fn render_as(recipe: &Json, base: &str, container: Option<&str>) -> Result<Rendered, String> {
    let n = normalize(recipe, Some(base))?;
    let gen = registry::get(&n.generator)?;
    if let Draw::Midi(write) = gen.draw {
        // no canvas, no budget, no output check: the bytes are the content
        let data = write(&n.seed, &n.params)?;
        return Ok(Rendered {
            kind: "midi",
            content_sha256: sha256::hex(&sha256::sha256(&data)),
            data,
            width: 0,
            height: 0,
            palette: Vec::new(),
            inputs: Vec::new(),
            frames: 0,
            duration_ms: 0,
            alt: describe::text(&gen, &n.params, None, 0, 0)?,
        });
    }
    let pal = Arc::new(palette_of(&n.palette)?);
    let (w, h) = n.size;
    budget(&gen, &n.params, n.scale, w, h)?;
    let mut inputs = Vec::new();
    let frames = match gen.draw {
        Draw::Anim(draw) => {
            let frames = draw(&n.seed, &pal, w, h, &n.params)?;
            Some((frames, describe::text(&gen, &n.params, None, w, h)?))
        }
        Draw::AnimData(shape, draw) => {
            let (data, info) = load_described(n.input.as_ref().expect("normalize gave the input"), shape, base)?;
            inputs.push(info);
            // the frame count comes from the file, known only now (`Generator.frames_of` in Python)
            let frames = match &data {
                dataio::Data::Frames(grids) => Some(grids.len()),
                _ if gen.name == "anim.dependent3d" => crate::forge::dependent3d::spin_frames(&n.params, &data),
                _ => None,
            };
            if let Some(frames) = frames {
                pixel_budget(frames, w, h, n.scale)?;
            }
            let frames = draw(&n.seed, &pal, w, h, &n.params, &data)?;
            Some((frames, describe::text(&gen, &n.params, Some(&data), w, h)?))
        }
        _ => None,
    };
    if let Some((frames, alt)) = frames {
        let container = match container {
            Some(c) => c,
            None => container_of(recipe.get("output"))?,
        };
        let mut out = animation(&gen, frames, &pal, n.scale, w, h, container)?;
        out.alt = alt;
        out.palette = pal.hex.clone();
        out.inputs = inputs;
        return Ok(out);
    }
    let mut alts = Vec::new();
    let out = match gen.draw {
        Draw::Compose => compose(&n.layers, &pal, w, h, base, &mut alts, &mut inputs)?,
        _ => {
            let (out, alt) = draw_one(
                &gen,
                &n.seed,
                &n.params,
                n.input.as_ref(),
                &pal,
                w,
                h,
                base,
                &mut inputs,
            )?;
            alts.push(alt);
            out
        }
    };
    let alt = if alts.len() == 1 {
        alts.pop().expect("one")
    } else {
        let each: Vec<String> = alts
            .iter()
            .enumerate()
            .map(|(i, a)| format!("Layer {}: {a}", i + 1))
            .collect();
        each.join(" ")
    };
    let cv = out.scaled(n.scale).map_err(|e| e.0)?;
    let content_sha256 = png::pixels_sha256(cv.w as u32, cv.h as u32, &cv.to_rgba());
    let container = match container {
        Some(c) => c,
        None => image_container(recipe.get("output"))?,
    };
    let data = if container == "svg" {
        let meta = svg_meta(&n, &content_sha256)?;
        svg::encode(out.w, out.h, &out.px, &pal.hex, n.scale, &alt, &meta)
    } else {
        cv.to_png().map_err(|e| e.0)?
    };
    Ok(Rendered {
        kind: "image",
        data,
        content_sha256,
        width: cv.w,
        height: cv.h,
        palette: pal.hex.clone(),
        inputs,
        frames: 0,
        duration_ms: 0,
        alt,
    })
}
