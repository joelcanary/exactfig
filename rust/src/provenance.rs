//! Provenance: record and verify, as `exactfig/provenance/__init__.py` does them.
//!
//! record   renders each recipe twice (they must agree), writes the file next to the manifest and stores its entry:
//!          the normal-form recipe and its hash, the generator's identity, the palette, the output's hashes and the
//!          input files; an entry that changes keeps what it was in its history.
//! verify   checks every entry against this code and the file on disk, and the manifest's own digest.
//!
//! A manifest written here is the file Python writes, byte for byte, and verify reports what Python reports, word for
//! word: one manifest serves both.

use crate::json::{self, Json};
use crate::render::{self, Rendered};
use crate::{anim, dataio, png, sha256, svg};
use std::path::{Component, Path, PathBuf};

/// How many earlier states of an entry its history keeps, newest first.
pub const MAX_HISTORY: usize = 20;

/// The manifest's `format`.
pub const FORMAT: &str = "exactfig.manifest/1";

/// The largest recipe file read (4 MiB): recipes are small, data go in input files.
const MAX_RECIPE_BYTES: usize = 4 * 1024 * 1024;

fn hex_sha256(b: &[u8]) -> String {
    sha256::hex(&sha256::sha256(b))
}

fn s(t: &str) -> Json {
    Json::Str(t.to_string())
}

fn int(n: usize) -> Json {
    Json::Int(n.to_string())
}

/// Python's `str()` of a value json.loads gave: a string as its text, anything else as its repr.
fn py_str(v: &Json) -> String {
    match v {
        Json::Str(t) => t.clone(),
        other => other.py_repr(),
    }
}

/// The first `n` characters of a string value, "" for anything else (`x[:n]` of a hash).
fn head(v: Option<&Json>, n: usize) -> String {
    v.and_then(Json::as_str)
        .map(|t| t.chars().take(n).collect())
        .unwrap_or_default()
}

/// Set `key` in an object, keeping its place if it is there (a Python dict assignment).
fn set(obj: &mut Json, key: &str, value: Json) {
    if let Json::Obj(kv) = obj {
        match kv.iter_mut().find(|(k, _)| k == key) {
            Some(slot) => slot.1 = value,
            None => kv.push((key.to_string(), value)),
        }
    }
}

/// An I/O error as Python's command line words it (`cli._plain`): "path: reason", the reason in lower case and
/// without Rust's "(os error N)".
pub fn io_msg(path: &str, e: &std::io::Error) -> String {
    let t = e.to_string();
    let reason = t.rfind(" (os error ").map_or(t.as_str(), |i| &t[..i]);
    format!("{path}: {}", reason.to_lowercase())
}

/// `os.path.abspath`: the path joined to the current folder and normalised without touching the disk.
pub fn abspath(path: &str) -> PathBuf {
    let p = Path::new(path);
    let full = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(p)
    };
    let mut out = PathBuf::new();
    for c in full.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(
                    out.components().next_back(),
                    Some(Component::RootDir | Component::Prefix(_)) | None
                ) {
                    out.pop();
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `os.path.dirname(os.path.abspath(path))`, as text: the folder files of a manifest are relative to.
pub fn base_of(manifest_path: &str) -> String {
    let full = abspath(manifest_path);
    full.parent().unwrap_or(&full).to_string_lossy().into_owned()
}

/// `render.load_recipe`: a recipe file, a JSON object in UTF-8 (with or without a BOM) or UTF-16 with a BOM.
pub fn load_recipe(path: &str) -> Result<Json, String> {
    let raw = std::fs::read(path).map_err(|e| io_msg(path, &e))?;
    if raw.len() > MAX_RECIPE_BYTES {
        return Err(format!(
            "{path}: a recipe of more than 4 MiB (recipes are small; data goes in input files)"
        ));
    }
    let text = json::decode_text(&raw, path).map_err(|e| e.0)?;
    let recipe = dataio::parse_json(&text, path)?;
    if !matches!(recipe, Json::Obj(_)) {
        return Err(format!("{path}: a recipe is a JSON object {{\"generator\": …}}"));
    }
    Ok(recipe)
}

/// A manifest with no assets.
pub fn empty() -> Json {
    Json::Obj(vec![
        ("format".into(), s(FORMAT)),
        ("assets".into(), Json::Obj(Vec::new())),
        (
            "manifest_sha256".into(),
            s(&hex_sha256(&json::canonical(&Json::Obj(Vec::new())))),
        ),
    ])
}

/// Read a manifest (an empty one if the file does not exist); an error for another format or a damaged one.
pub fn load(path: &str) -> Result<Json, String> {
    if !Path::new(path).exists() {
        return Ok(empty());
    }
    let raw = std::fs::read(path).map_err(|e| io_msg(path, &e))?;
    let text = json::decode_text(&raw, path).map_err(|e| e.0)?;
    let man = dataio::parse_json(&text, path)?;
    if man.get("format") != Some(&s(FORMAT)) || !matches!(man, Json::Obj(_)) {
        return Err(format!("{path}: not a {FORMAT} file"));
    }
    let good = match man.get("assets") {
        Some(Json::Obj(kv)) => kv
            .iter()
            .all(|(_, e)| matches!(e, Json::Obj(_)) && matches!(e.get("output"), Some(Json::Obj(_)))),
        _ => false,
    };
    if !good {
        return Err(format!(
            "{path}: damaged manifest (\"assets\" must map each file to its entry)"
        ));
    }
    Ok(man)
}

/// The manifest's text: entries sorted, `manifest_sha256` recomputed, as `json.dumps(indent=1)` writes it.
pub fn dumps(man: &mut Json) -> String {
    if let Some(Json::Obj(kv)) = man.get("assets") {
        let mut kv = kv.clone();
        kv.sort_by(|a, b| a.0.cmp(&b.0));
        let digest = hex_sha256(&json::canonical(&Json::Obj(kv.clone())));
        set(man, "assets", Json::Obj(kv));
        set(man, "manifest_sha256", s(&digest));
    }
    json::dumps_indent(man, 1) + "\n"
}

/// Write a manifest (`provenance.save`).
pub fn save(path: &str, man: &mut Json) -> Result<(), String> {
    let text = dumps(man);
    if let Some(dir) = abspath(path).parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("{path}: {e}"))
}

/// The manifest entry for a recipe and its rendered output (`provenance.entry_for`).
pub fn entry_for(recipe: &Json, out: &Rendered, base: Option<&str>) -> Result<Json, String> {
    let n = render::normalize(recipe, base)?;
    let r = render::normal_json(&n)?;
    let recipe_bytes = json::canonical(&r);
    let mut output = vec![
        ("file_sha256".to_string(), s(&hex_sha256(&out.data))),
        ("content_sha256".to_string(), s(&out.content_sha256)),
        ("bytes".to_string(), int(out.data.len())),
    ];
    let mut budget = vec![("recipe_bytes".to_string(), int(recipe_bytes.len()))];
    let palette = Json::Arr(out.palette.iter().map(|h| s(h)).collect());
    let mut tail = Vec::new();
    match out.kind {
        "animation" => {
            output.push(("width".into(), int(out.width)));
            output.push(("height".into(), int(out.height)));
            output.push(("frames".into(), int(out.frames)));
            output.push(("duration_ms".into(), Json::Int(out.duration_ms.to_string())));
            tail.push(("palette".to_string(), palette));
            budget.push((
                "pixels".into(),
                int(out.width * out.height * out.frames / (n.scale * n.scale)),
            ));
        }
        "image" => {
            output.push(("width".into(), int(out.width)));
            output.push(("height".into(), int(out.height)));
            tail.push(("palette".to_string(), palette));
            budget.push(("pixels".into(), int(out.width * out.height / (n.scale * n.scale))));
        }
        _ => {}
    }
    if !out.inputs.is_empty() {
        let bytes: u128 = out
            .inputs
            .iter()
            .map(|i| i.get("bytes").and_then(Json::as_i64).unwrap_or(0) as u128)
            .sum();
        tail.push(("inputs".to_string(), Json::Arr(out.inputs.clone())));
        budget.push(("input_bytes".into(), Json::Int(bytes.to_string())));
    }
    if !out.alt.is_empty() {
        tail.push(("alt".to_string(), s(&out.alt)));
    }
    let mut e = vec![
        ("kind".to_string(), s(out.kind)),
        ("generator".to_string(), render::identity(&n)?),
        (
            "tool".to_string(),
            Json::Obj(vec![
                ("name".into(), s("exactfig")),
                ("version".into(), s(crate::pysrc::VERSION)),
            ]),
        ),
        ("recipe".to_string(), r),
        ("recipe_sha256".to_string(), s(&hex_sha256(&recipe_bytes))),
        ("output".to_string(), Json::Obj(output)),
        ("budget".to_string(), Json::Obj(budget)),
    ];
    e.extend(tail);
    Ok(Json::Obj(e))
}

/// `render.output_name`: a recipe's `output` checked: a relative path with '/', inside its folder, with an extension
/// that matches the kind.
pub fn output_name(name: &Json, kind: &str) -> Result<String, String> {
    let Some(name) = name.as_str() else {
        return Err("output must be a file name".into());
    };
    let bad_part = name.split('/').any(|p| p.is_empty() || p == "." || p == "..");
    if name.is_empty()
        || name.chars().count() > 256
        || name.starts_with('/')
        || name.contains('\\')
        || name.contains(':')
        || bad_part
    {
        return Err(format!(
            "output {} must be relative, with '/', and stay inside its folder",
            crate::pystr::py_ascii(name)
        ));
    }
    if name.chars().any(dataio::values::unshown) {
        return Err(format!(
            "output {}: no control, line-separator or bidirectional characters",
            crate::pystr::py_ascii(name)
        ));
    }
    let ext = render::extension(name);
    let (allowed, what): (&[&str], &str) = match kind {
        "image" => (&[".png", ".svg"], "an image"),
        "animation" => (&[".gif", ".png", ".apng"], "an animation"),
        _ => (&[".mid", ".midi"], "a MIDI file"),
    };
    if !allowed.contains(&ext.as_str()) {
        return Err(format!(
            "output {}: {what} is written as {}",
            crate::pystr::py_ascii(name),
            allowed.join(" or ")
        ));
    }
    Ok(name.to_string())
}

/// `provenance.record`: render each recipe twice (they must agree), write the file under the manifest's folder and
/// record its entry; an entry that changes keeps the previous recipe and content hashes in its history. `log` gets
/// one line per file.
pub fn record(recipe_files: &[String], manifest_path: &str, log: &mut dyn FnMut(&str)) -> Result<Json, String> {
    let mut man = load(manifest_path)?;
    let base = base_of(manifest_path);
    for rf in recipe_files {
        let recipe = load_recipe(rf)?;
        let Some(output) = recipe.get("output") else {
            return Err(format!("{rf}: the recipe needs an 'output' file name"));
        };
        let a = render::render(&recipe, &base)?;
        let b = render::render(&recipe, &base)?;
        let rel = output_name(output, a.kind)?;
        if a.data != b.data || a.content_sha256 != b.content_sha256 {
            return Err(format!("{rf}: two renders differ: the generator is not deterministic"));
        }
        let target = Path::new(&base).join(&rel);
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&target, &a.data).map_err(|e| format!("{}: {e}", target.display()))?;
        let mut new = entry_for(&recipe, &a, Some(&base))?;
        let old = man.get("assets").and_then(|x| x.get(&rel)).cloned();
        if let Some(old) = old {
            let out_of = |e: &Json| e.get("output").and_then(|o| o.get("content_sha256")).cloned();
            let changed = !(json_opt_eq(old.get("recipe_sha256"), new.get("recipe_sha256"))
                && json_opt_eq(out_of(&old).as_ref(), out_of(&new).as_ref()));
            let history = match old.get("history") {
                Some(Json::Arr(h)) => h.clone(),
                _ => Vec::new(),
            };
            if changed {
                let g = old.get("generator");
                let was = Json::Obj(vec![
                    (
                        "recipe_sha256".into(),
                        old.get("recipe_sha256").cloned().unwrap_or(Json::Null),
                    ),
                    ("content_sha256".into(), out_of(&old).unwrap_or(Json::Null)),
                    (
                        "generator".into(),
                        Json::Obj(
                            ["name", "version"]
                                .iter()
                                .map(|k| (k.to_string(), g.and_then(|g| g.get(k)).cloned().unwrap_or(Json::Null)))
                                .collect(),
                        ),
                    ),
                ]);
                let mut h = vec![was];
                h.extend(history);
                h.truncate(MAX_HISTORY);
                set(&mut new, "history", Json::Arr(h));
            } else if !history.is_empty() {
                set(&mut new, "history", Json::Arr(history));
            }
        }
        if let Some(assets) = man_assets(&mut man) {
            match assets.iter_mut().find(|(k, _)| *k == rel) {
                Some(slot) => slot.1 = new,
                None => assets.push((rel.clone(), new)),
            }
        }
        log(&format!(
            "recorded {rel}  {}  ({} bytes)",
            &a.content_sha256[..16],
            a.data.len()
        ));
    }
    save(manifest_path, &mut man)?;
    Ok(man)
}

/// Two optional values equal as Python's `==` (None equal to None).
fn json_opt_eq(a: Option<&Json>, b: Option<&Json>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(x), Some(y)) => json::py_eq(x, y),
        (Some(Json::Null), None) | (None, Some(Json::Null)) => true,
        _ => false,
    }
}

fn man_assets(man: &mut Json) -> Option<&mut Vec<(String, Json)>> {
    match man {
        Json::Obj(kv) => kv.iter_mut().find(|(k, _)| k == "assets").and_then(|(_, v)| match v {
            Json::Obj(a) => Some(a),
            _ => None,
        }),
        _ => None,
    }
}

// ------------------------------------------------------------------------------------------------ verify

/// The result of verifying one entry: ok, the problems that make it fail and the warnings.
#[derive(Debug, Clone, PartialEq)]
pub struct Check {
    pub path: String,
    pub ok: bool,
    pub problems: Vec<String>,
    pub warnings: Vec<String>,
}

impl Check {
    fn new(path: &str) -> Check {
        Check {
            path: path.to_string(),
            ok: true,
            problems: Vec::new(),
            warnings: Vec::new(),
        }
    }

    fn fail(&mut self, msg: String) {
        self.ok = false;
        self.problems.push(msg);
    }

    /// A fault that fails under --strict and only warns otherwise.
    fn strict(&mut self, strict: bool, msg: String) {
        if strict {
            self.fail(msg)
        } else {
            self.warnings.push(msg)
        }
    }

    fn to_json(&self) -> Json {
        let strs = |v: &[String]| Json::Arr(v.iter().map(|t| s(t)).collect());
        Json::Obj(vec![
            ("path".into(), s(&self.path)),
            ("ok".into(), Json::Bool(self.ok)),
            ("problems".into(), strs(&self.problems)),
            ("warnings".into(), strs(&self.warnings)),
        ])
    }
}

/// `provenance._pixel_diff`: how many pixels differ, and the first (x, y), between two RGBA images of width `w`.
fn pixel_diff(w: usize, a: &[u8], b: &[u8]) -> (usize, Option<(usize, usize)>) {
    let (a, b) = (png::canonical_rgba(a), png::canonical_rgba(b));
    let chunk = |v: &[u8], i: usize| v[i.min(v.len())..(i + 4).min(v.len())].to_vec();
    let diff: Vec<usize> = (0..a.len())
        .step_by(4)
        .filter(|&i| chunk(&a, i) != chunk(&b, i))
        .map(|i| i / 4)
        .collect();
    match diff.first() {
        None => (0, None),
        Some(&d) => (diff.len(), Some((d % w.max(1), d / w.max(1)))),
    }
}

/// `provenance._palette_problems`: the colours of an RGBA image not in the entry's palette, and partial alpha.
fn palette_problems(e: &Json, rgba: &[u8]) -> Vec<String> {
    let allowed: std::collections::BTreeSet<[u8; 3]> = match e.get("palette") {
        Some(Json::Arr(p)) => p
            .iter()
            .filter_map(|c| {
                let t = c.as_str()?;
                let byte = |k: usize| u8::from_str_radix(t.get(k..k + 2)?, 16).ok();
                Some([byte(1)?, byte(3)?, byte(5)?])
            })
            .collect(),
        _ => Default::default(),
    };
    let off: std::collections::BTreeSet<[u8; 3]> = rgba
        .chunks_exact(4)
        .filter(|p| p[3] != 0 && !allowed.contains(&[p[0], p[1], p[2]]))
        .map(|p| [p[0], p[1], p[2]])
        .collect();
    let mut probs = Vec::new();
    if let Some(first) = off.iter().next() {
        probs.push(format!(
            "palette lock broken: {} colour(s) not in the palette, e.g. #{:02x}{:02x}{:02x}",
            off.len(),
            first[0],
            first[1],
            first[2]
        ));
    }
    if rgba.chunks_exact(4).any(|p| 0 < p[3] && p[3] < 255) {
        probs.push("palette lock broken: semi-transparent pixels".into());
    }
    probs
}

fn verify_animation(c: &mut Check, e: &Json, out: &Json, data: &[u8], again: &Rendered) {
    let (w0, h0) = (dim(out, "width"), dim(out, "height"));
    let (w, h, frames) = match anim::decode(data, Some(w0 * h0)) {
        Ok(d) => d,
        Err(ex) => return c.fail(format!("cannot read the animation: {ex}")),
    };
    let recorded = (Some(w as i64), Some(h as i64), Some(frames.len() as i64));
    let wanted = (
        out.get("width").and_then(Json::as_i64),
        out.get("height").and_then(Json::as_i64),
        out.get("frames").and_then(Json::as_i64),
    );
    if recorded != wanted {
        return c.fail(format!(
            "{w}x{h}, {} frames; recorded {}x{}, {} frames",
            frames.len(),
            py_str(out.get("width").unwrap_or(&Json::Null)),
            py_str(out.get("height").unwrap_or(&Json::Null)),
            py_str(out.get("frames").unwrap_or(&Json::Null))
        ));
    }
    if Some(anim::frames_sha256(w, h, &frames).as_str()) != out.get("content_sha256").and_then(Json::as_str) {
        let mine = anim::decode(&again.data, None).map(|d| d.2).unwrap_or_default();
        let mut found = false;
        for (k, ((d1, a), (d2, b))) in mine.iter().zip(&frames).enumerate() {
            if d1 != d2 {
                c.fail(format!("frame {k}: delay {d2} ms, the recipe gives {d1} ms"));
                found = true;
                break;
            }
            let (n, first) = pixel_diff(w as usize, a, b);
            if n > 0 {
                let (x, y) = first.expect("a first");
                c.fail(format!(
                    "frame {k}: {n} pixel(s) differ from what the recipe produces (first at x={x}, y={y})"
                ));
                found = true;
                break;
            }
        }
        if !found {
            c.fail("frame hash mismatch".into());
        }
    }
    for (k, (_, rgba)) in frames.iter().enumerate() {
        for p in palette_problems(e, rgba) {
            c.fail(format!("frame {k}: {p}"));
        }
        if !c.ok {
            break;
        }
    }
}

/// A recorded width or height as a pixel limit (0 when it is not a non-negative integer).
fn dim(out: &Json, key: &str) -> i64 {
    out.get(key).and_then(Json::as_i64).unwrap_or(0).max(0)
}

/// `provenance._gained`: the parameters (`generator.parameter`) that the normal form `now` of a recorded recipe has and
/// the recipe has not: those its generators have gained since. None when the two differ in anything else.
fn gained(old: &Json, now: &Json) -> Option<Vec<String>> {
    fn without(a: &Json, b: &Json, gained: &mut Vec<String>) -> Json {
        let (Some(Json::Obj(have)), Json::Obj(kv)) = (a.get("params"), b) else {
            return b.clone();
        };
        let name = b.get("generator").and_then(Json::as_str).unwrap_or("");
        let mut kv = kv.clone();
        for (_, v) in kv.iter_mut().filter(|(k, _)| k == "params") {
            if let Json::Obj(params) = v {
                params.retain(|(k, _)| {
                    let kept = have.iter().any(|(h, _)| h == k);
                    if !kept {
                        gained.push(format!("{name}.{k}"));
                    }
                    kept
                });
            }
        }
        Json::Obj(kv)
    }
    let mut out = Vec::new();
    let mut now = without(old, now, &mut out);
    if let (Some(Json::Arr(before)), Json::Obj(kv)) = (old.get("layers"), &mut now) {
        for (_, v) in kv.iter_mut().filter(|(k, _)| k == "layers") {
            if let Json::Arr(layers) = v {
                if layers.len() == before.len() {
                    for (a, b) in before.iter().zip(layers) {
                        *b = without(a, b, &mut out);
                    }
                }
            }
        }
    }
    json::py_eq(&now, old).then_some(out)
}

/// `provenance.verify_entry`: one manifest entry checked against this code and the file on disk.
pub fn verify_entry(rel: &str, e: &Json, base: &str, strict: bool) -> Check {
    let mut c = Check::new(rel);
    let r = e.get("recipe").cloned().unwrap_or(Json::Obj(Vec::new()));
    if Some(hex_sha256(&json::canonical(&r)).as_str()) != e.get("recipe_sha256").and_then(Json::as_str) {
        c.fail("the recipe was edited after recording (recipe_sha256 mismatch)".into());
        return c;
    }
    let n = match render::normalize(&r, None).and_then(|n| Ok((render::normal_json(&n)?, n))) {
        Ok((again, n)) => {
            let Some(gained) = gained(&r, &again) else {
                c.fail("the recorded recipe is not in normal form for this version of its generator".into());
                return c;
            };
            if !gained.is_empty() {
                c.strict(
                    strict,
                    format!(
                        "recorded before these parameters existed: {}; record again",
                        gained.join(", ")
                    ),
                );
            }
            n
        }
        Err(ex) => {
            c.fail(ex);
            return c;
        }
    };
    let now = match render::identity(&n) {
        Ok(i) => i,
        Err(ex) => {
            c.fail(ex);
            return c;
        }
    };
    let empty = Json::Obj(Vec::new());
    let g = e.get("generator").unwrap_or(&empty);
    let now_str = |k: &str| now.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    if !json_opt_eq(g.get("version"), now.get("version")) {
        c.fail(format!(
            "generator {} is version {}, the asset was made with {}",
            now_str("name"),
            now_str("version"),
            py_str(g.get("version").unwrap_or(&Json::Null))
        ));
        return c;
    }
    if !json_opt_eq(g.get("code_sha256"), now.get("code_sha256")) {
        let old = head(g.get("code_sha256"), 12);
        let new = head(now.get("code_sha256"), 12);
        c.strict(
            strict,
            format!("generator source changed since recording ({old} → {new})"),
        );
    }
    let out = e.get("output").cloned().unwrap_or(Json::Obj(Vec::new()));
    let name = s(rel);
    let container = if e.get("kind") == Some(&s("animation")) {
        render::container_of(Some(&name))
    } else {
        render::image_container(Some(&name))
    };
    let again = match container.and_then(|k| render::render_as(&r, base, Some(k))) {
        Ok(a) => a,
        Err(ex) => {
            c.fail(ex);
            return c;
        }
    };
    let recorded_content = out.get("content_sha256").and_then(Json::as_str);
    if Some(again.content_sha256.as_str()) != recorded_content {
        c.fail(format!(
            "re-running {} gives different content ({} ≠ {})",
            now_str("name"),
            &again.content_sha256[..16],
            head(out.get("content_sha256"), 16)
        ));
    }
    if let Some(alt) = e.get("alt") {
        if alt != &s(&again.alt) {
            c.strict(
                strict,
                "the alternative text this version writes differs from the recorded one; record again".into(),
            );
        }
    }
    let path = Path::new(base).join(rel);
    let data = match std::fs::read(&path) {
        Ok(d) if path.exists() => d,
        _ => {
            c.fail("file missing".into());
            return c;
        }
    };
    match e.get("kind").and_then(Json::as_str) {
        Some("animation") => verify_animation(&mut c, e, &out, &data, &again),
        Some("image") => {
            let is_svg = render::image_container(Some(&name)) == Ok("svg");
            let read = if is_svg {
                svg::decode(&data).map(|d| (d.width as usize, d.height as usize, d.rgba, Some(d.meta)))
            } else {
                png::decode(&data, Some((dim(&out, "width") * dim(&out, "height")) as u64))
                    .map(|(w, h, rgba)| (w as usize, h as usize, rgba, None))
                    .map_err(|e| e.0)
            };
            let (w, h, rgba, meta) = match read {
                Ok(x) => x,
                Err(ex) => {
                    c.fail(format!("cannot read the {}: {ex}", if is_svg { "SVG" } else { "PNG" }));
                    return c;
                }
            };
            if let Some(meta) = meta {
                if !json_opt_eq(meta.get("recipe_sha256"), e.get("recipe_sha256"))
                    || !json_opt_eq(meta.get("generator"), e.get("generator"))
                {
                    c.fail(
                        "the provenance inside the SVG is not this manifest entry's (recipe or generator differ)"
                            .into(),
                    );
                }
                if !json_opt_eq(meta.get("content_sha256"), out.get("content_sha256")) {
                    c.fail("the SVG's embedded content hash is not the recorded one".into());
                }
            }
            if !json_opt_eq(Some(&int(w)), out.get("width")) || !json_opt_eq(Some(&int(h)), out.get("height")) {
                c.fail(format!(
                    "size {w}x{h}, recorded {}x{}",
                    py_str(out.get("width").unwrap_or(&Json::Null)),
                    py_str(out.get("height").unwrap_or(&Json::Null))
                ));
                return c;
            }
            if Some(png::pixels_sha256(w as u32, h as u32, &rgba).as_str()) != recorded_content {
                let mine = if is_svg {
                    svg::decode(&again.data).map(|d| d.rgba).unwrap_or_default()
                } else {
                    png::decode(&again.data, None).map(|d| d.2).unwrap_or_default()
                };
                let (n, first) = pixel_diff(w, &mine, &rgba);
                c.fail(match first {
                    Some((x, y)) => {
                        format!("{n} pixel(s) differ from what the recipe produces (first at x={x}, y={y})")
                    }
                    None => "pixel hash mismatch".into(),
                });
            }
            for p in palette_problems(e, &rgba) {
                c.fail(p);
            }
        }
        _ => {
            if Some(hex_sha256(&data).as_str()) != recorded_content {
                let first = data
                    .iter()
                    .zip(&again.data)
                    .position(|(x, y)| x != y)
                    .unwrap_or(data.len().min(again.data.len()));
                c.fail(format!(
                    "MIDI bytes differ from what the recipe produces (first difference at byte {first}; {} vs {} bytes)",
                    data.len(),
                    again.data.len()
                ));
            }
        }
    }
    if Some(hex_sha256(&data).as_str()) != out.get("file_sha256").and_then(Json::as_str) && c.ok {
        c.strict(
            strict,
            "file bytes re-encoded (same pixels, different compression)".into(),
        );
    }
    c
}

/// `provenance.verify`: every entry (or only the paths given) and the manifest's digest. A manifest that does not
/// exist, or a path that is not in it, is an error: verifying nothing must never look like a pass.
pub fn verify(manifest_path: &str, strict: bool, only: &[String]) -> Result<(Vec<Check>, Vec<String>), String> {
    if !Path::new(manifest_path).is_file() {
        return Err(format!(
            "{manifest_path}: no such manifest (verify needs one; record creates it)"
        ));
    }
    let man = load(manifest_path)?;
    let assets = match man.get("assets") {
        Some(Json::Obj(kv)) => kv.clone(),
        _ => Vec::new(),
    };
    let mut missing: Vec<&String> = only.iter().filter(|p| !assets.iter().any(|(k, _)| k == *p)).collect();
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        let list: Vec<&str> = missing.iter().map(|p| p.as_str()).collect();
        return Err(format!("not in {manifest_path}: {}", list.join(", ")));
    }
    let base = base_of(manifest_path);
    let mut top = Vec::new();
    let digest = hex_sha256(&json::canonical(&Json::Obj(assets.clone())));
    if man.get("manifest_sha256").and_then(Json::as_str) != Some(digest.as_str()) {
        top.push("manifest_sha256 does not match its entries (the manifest was edited by hand)".to_string());
    }
    let mut sorted = assets;
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let checks = sorted
        .iter()
        .filter(|(rel, _)| only.is_empty() || only.contains(rel))
        .map(|(rel, e)| verify_entry(rel, e, &base, strict))
        .collect();
    Ok((checks, top))
}

/// `provenance.main_verify`: the report of the `verify` command (text, or JSON with `as_json`) and its exit status,
/// 0 when everything passes.
pub fn main_verify(manifest_path: &str, strict: bool, as_json: bool, only: &[String]) -> Result<(String, i32), String> {
    let (checks, top) = verify(manifest_path, strict, only)?;
    let bad = checks.iter().filter(|c| !c.ok).count();
    let mut text = String::new();
    if as_json {
        let doc = Json::Obj(vec![
            ("manifest".into(), s(manifest_path)),
            ("ok".into(), Json::Bool(bad == 0 && top.is_empty())),
            ("problems".into(), Json::Arr(top.iter().map(|t| s(t)).collect())),
            ("assets".into(), Json::Arr(checks.iter().map(Check::to_json).collect())),
        ]);
        text.push_str(&json::dumps_indent(&doc, 1));
        text.push('\n');
    } else {
        for c in &checks {
            text.push_str(&format!("{} {}\n", if c.ok { "ok  " } else { "FAIL" }, c.path));
            for p in &c.problems {
                text.push_str(&format!("     ✗ {p}\n"));
            }
            for w in &c.warnings {
                text.push_str(&format!("     ! {w}\n"));
            }
        }
        for p in &top {
            text.push_str(&format!("FAIL {p}\n"));
        }
        text.push_str(&format!(
            "{}/{} assets reproduced exactly{}\n",
            checks.len() - bad,
            checks.len(),
            if top.is_empty() { "" } else { "; manifest digest broken" }
        ));
    }
    Ok((text, if bad > 0 || !top.is_empty() { 1 } else { 0 }))
}
