//! Recipes in, figures out, one line at a time (`exactfig stream`). Port of `exactfig/stream.py`, whose docstring gives the
//! form of the lines.

use crate::dataio::{self, SHAPES};
use crate::json::{self, Json};
use crate::pystr::py_ascii;
use crate::render::{image_container, join, render};
use std::collections::HashMap;
use std::io::{BufRead, Read, Write};

const MAX_LINE: usize = 64 * 1024 * 1024;
/// Formats whose bytes are not text.
const BINARY: [&str; 3] = ["fits", "npy", "png"];

fn good_name(t: &str) -> bool {
    let b = t.as_bytes();
    (1..=64).contains(&b.len())
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(c))
}

/// A line of the input: the figure's name, its recipe and the text of its data file.
struct Job {
    name: String,
    recipe: Json,
    data: Option<String>,
}

fn job(text: &str, k: usize) -> Result<Job, String> {
    let obj = dataio::parse_json(text, &format!("line {k}"))?;
    let Json::Obj(kv) = &obj else {
        return Err(format!(
            "line {k}: a line is a recipe or {{\"name\", \"recipe\", \"data\"}}, a JSON object"
        ));
    };
    let Some(recipe) = obj.get("recipe") else {
        return Ok(Job {
            name: format!("{k:06}"),
            recipe: obj,
            data: None,
        });
    };
    let mut unknown: Vec<&String> = kv.iter().map(|(key, _)| key).collect();
    unknown.retain(|key| !["name", "recipe", "data"].contains(&key.as_str()));
    if !unknown.is_empty() {
        unknown.sort();
        let list: Vec<String> = unknown.iter().map(|key| py_ascii(key)).collect();
        return Err(format!(
            "line {k}: unknown keys [{}] (known: name, recipe, data)",
            list.join(", ")
        ));
    }
    let name = match obj.get("name") {
        None => format!("{k:06}"),
        Some(Json::Str(t)) if good_name(t) => t.clone(),
        Some(_) => {
            return Err(format!(
                "line {k}: a name has 1 to 64 letters, digits, '.', '-' or '_' and starts with a letter or digit"
            ))
        }
    };
    if !matches!(recipe, Json::Obj(_)) {
        return Err(format!("line {k}: recipe must be a JSON object"));
    }
    let data = match obj.get("data") {
        None | Some(Json::Null) => None,
        Some(Json::Str(t)) => Some(t.clone()),
        Some(_) => return Err(format!("line {k}: data must be a string, the text of the input file")),
    };
    Ok(Job {
        name,
        recipe: recipe.clone(),
        data,
    })
}

/// `stream._with_data`: write the data beside the figure and return the recipe reading it.
fn with_data(recipe: Json, name: &str, data: &str, out_dir: &str) -> Result<Json, String> {
    let fmt = match recipe.get("input") {
        Some(Json::Obj(kv)) if kv.len() == 1 => {
            recipe.get("input").and_then(|i| i.get("format")).and_then(Json::as_str)
        }
        _ => None,
    };
    let Some(fmt) = fmt.map(String::from) else {
        return Err(
            "a recipe with data needs \"input\": {\"format\": …} and no path (the stream writes the file)".into(),
        );
    };
    if BINARY.contains(&fmt.as_str()) || !SHAPES.iter().any(|s| dataio::formats(s).contains(&fmt.as_str())) {
        return Err(format!(
            "data cannot be given as text in the format {}: write the file and give its path",
            py_ascii(&fmt)
        ));
    }
    let file = format!("{name}.{fmt}");
    write(&join(out_dir, &file), data.as_bytes())?;
    let Json::Obj(mut kv) = recipe else {
        unreachable!("job checked it")
    };
    for (key, v) in kv.iter_mut().filter(|(key, _)| key == "input") {
        debug_assert_eq!(key, "input");
        *v = Json::Obj(vec![
            ("path".into(), Json::Str(file.clone())),
            ("format".into(), Json::Str(fmt.clone())),
        ]);
    }
    Ok(Json::Obj(kv))
}

fn write(path: &str, data: &[u8]) -> Result<(), String> {
    std::fs::write(path, data).map_err(|e| crate::provenance::io_msg(path, &e))
}

/// The answer to line k: the keys after "ok" and whether the figure was drawn.
fn answer(
    raw: &[u8],
    k: usize,
    dirs: (&str, &str),
    seen: &mut HashMap<String, usize>,
    name: &mut Json,
) -> Result<Vec<(String, Json)>, String> {
    let (out_dir, data_dir) = dirs;
    let s = |t: &str| Json::Str(t.to_string());
    let text = json::decode_text(raw, &format!("line {k}")).map_err(|e| e.0)?;
    let job = job(&text, k)?;
    *name = s(&job.name);
    let first = *seen.entry(job.name.to_lowercase()).or_insert(k);
    if first != k {
        return Err(format!(
            "line {k}: the name {} is already that of line {first}",
            job.name
        ));
    }
    let (recipe, base) = match &job.data {
        Some(d) => (with_data(job.recipe, &job.name, d, out_dir)?, out_dir),
        None => (job.recipe, data_dir),
    };
    let out = render(&recipe, base)?;
    let ext = match out.kind {
        "image" => image_container(recipe.get("output"))?,
        "animation" if out.data.starts_with(b"GIF") => "gif",
        "animation" => "png",
        _ => "mid",
    };
    let file = format!("{}.{ext}", job.name);
    write(&join(out_dir, &file), &out.data)?;
    let mut done = vec![
        ("file".to_string(), s(&file)),
        ("content_sha256".to_string(), s(&out.content_sha256)),
    ];
    if let Some(info) = out.inputs.first() {
        let keys = ["path", "format", "sha256"];
        let kept = keys.map(|key| (key.to_string(), info.get(key).cloned().expect("an input's key")));
        done.push(("input".into(), Json::Obj(kept.to_vec())));
    }
    done.push(("alt".into(), Json::Str(out.alt)));
    Ok(done)
}

/// `stream.run`: answer every line of `src` on `dst`, each flushed at once. 0 when every recipe was drawn, else 1.
pub fn run(src: &mut dyn BufRead, dst: &mut dyn Write, out_dir: &str, data_dir: &str) -> Result<i32, String> {
    let dir = std::path::Path::new(out_dir);
    if dir.exists() && !dir.is_dir() {
        return Err(format!("--out-dir {} is a file, not a folder", py_ascii(out_dir)));
    }
    std::fs::create_dir_all(dir).map_err(|e| crate::provenance::io_msg(out_dir, &e))?;
    let mut seen = HashMap::new();
    let (mut k, mut failed) = (0, false);
    loop {
        let mut raw = Vec::new();
        let limit = MAX_LINE as u64 + 1;
        src.take(limit)
            .read_until(b'\n', &mut raw)
            .map_err(|e| crate::provenance::io_msg("<stdin>", &e))?;
        if raw.is_empty() {
            return Ok(failed as i32);
        }
        k += 1;
        if raw.len() > MAX_LINE {
            return Err(format!(
                "line {k} is longer than {MAX_LINE} bytes: write the data to a file and give its path"
            ));
        }
        if raw.iter().all(|b| matches!(b, b' ' | 9..=13)) {
            continue;
        }
        let mut name = Json::Null;
        let got = answer(&raw, k, (out_dir, data_dir), &mut seen, &mut name);
        failed |= got.is_err();
        let mut line = vec![
            ("line".to_string(), Json::Int(k.to_string())),
            ("name".to_string(), name),
            ("ok".to_string(), Json::Bool(got.is_ok())),
        ];
        line.extend(got.unwrap_or_else(|why| vec![("error".into(), Json::Str(why))]));
        let text = json::dumps_py(&Json::Obj(line), false, false) + "\n";
        if dst.write_all(text.as_bytes()).and_then(|_| dst.flush()).is_err() {
            return Ok(failed as i32); // whoever was reading has gone
        }
    }
}
