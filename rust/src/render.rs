//! Recipes → PNG: the Rust port of the image path of `exactfig/render.py`, for the generators ported so far.
//!
//! Same stages and same messages as Python: normalize (closed schema, every default filled in), draw, scale by an
//! integer, then the PNG bytes and the canonical content hash (SHA-256 of the pixels, as `verify --strict` compares).
//! Recipes with layers or with an input file belong to generators that are not ported yet.

use crate::json::{py_str_repr, Json};
use crate::palette::{self, Palette, Ramps};
use crate::png;
use crate::registry::{self, Params};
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
    pub params: Params,
    pub palette: Json,
    pub size: (usize, usize),
    pub scale: usize,
}

/// The output of a recipe.
#[derive(Debug, Clone)]
pub struct Rendered {
    pub png: Vec<u8>,
    pub content_sha256: String,
    pub width: usize,
    pub height: usize,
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
                let list = extra.iter().map(|s| py_str_repr(s)).collect::<Vec<_>>().join(", ");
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

/// Validate a recipe and return it in normal form, with the checks of render.normalize in the same order.
pub fn normalize(recipe: &Json) -> Result<Normal, String> {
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
        let list = unknown.iter().map(|s| py_str_repr(s)).collect::<Vec<_>>().join(", ");
        return Err(format!("unknown recipe keys [{list}]"));
    }
    let gen = match recipe.get("generator") {
        None => registry::get("")?,
        Some(Json::Str(name)) => registry::get(name)?,
        Some(other) => return Err(format!("unknown generator {}", other.py_repr())),
    };
    let seed = seed_text(recipe.get("seed"))?;
    if recipe.get("layers").is_some() {
        return Err(format!("{} does not take layers (use the compose generator)", gen.name));
    }
    let empty = Json::Obj(vec![]);
    let params = gen.resolve(recipe.get("params").unwrap_or(&empty))?;
    if recipe.get("input").is_some() {
        return Err(format!("{} does not take an input file", gen.name));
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
    Ok(Normal {
        generator: gen.name.to_string(),
        seed,
        params,
        palette: pal,
        size,
        scale,
    })
}

/// Draw a recipe and encode it: the PNG bytes and the canonical content hash.
pub fn render(recipe: &Json) -> Result<Rendered, String> {
    let n = normalize(recipe)?;
    let gen = registry::get(&n.generator)?;
    let pal = Arc::new(palette_of(&n.palette)?);
    let (w, h) = n.size;
    let out = (gen.draw)(&n.seed, &pal, w, h, &n.params)?;
    if (out.w, out.h) != (w, h) {
        return Err(format!("{} drew {}x{}, asked {}x{}", gen.name, out.w, out.h, w, h));
    }
    let cv = out.scaled(n.scale).map_err(|e| e.0)?;
    let content_sha256 = png::pixels_sha256(cv.w as u32, cv.h as u32, &cv.to_rgba());
    let png = cv.to_png().map_err(|e| e.0)?;
    Ok(Rendered {
        png,
        content_sha256,
        width: cv.w,
        height: cv.h,
    })
}
