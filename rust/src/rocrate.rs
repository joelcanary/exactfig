//! A manifest as an RO-Crate, as `exactfig/provenance/crate.py` writes it: `ro-crate-metadata.json` beside the
//! manifest, so the folder (figures, input data, manifest) is an RO-Crate 1.3 with each recorded file described as a
//! run in the Process Run Crate profile 0.6. Every file named is checked on disk first (size and SHA-256), so the crate
//! never describes a file that is missing or changed. Deterministic: the same manifest and files, date, licence,
//! author and name give the same bytes.

use crate::json::{self, Json};
use crate::provenance::{base_of, io_msg, load};
use crate::sha256;
use std::path::Path;

pub const RO_CRATE: &str = "https://w3id.org/ro/crate/1.3";
pub const PROFILE: &str = "https://w3id.org/ro/wfrun/process/0.6";
pub const HOME: &str = "https://github.com/joelcanary/exactfig";
pub const METADATA: &str = "ro-crate-metadata.json";

fn s(t: &str) -> Json {
    Json::Str(t.to_string())
}

fn id(t: &str) -> Json {
    Json::Obj(vec![("@id".into(), s(t))])
}

fn obj(kv: Vec<(&str, Json)>) -> Json {
    Json::Obj(kv.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn mime(path: &str) -> &'static str {
    match crate::render::extension(path).as_str() {
        ".png" => "image/png",
        ".svg" => "image/svg+xml",
        ".gif" => "image/gif",
        ".apng" => "image/apng",
        ".mid" => "audio/midi",
        ".json" => "application/json",
        ".csv" => "text/csv",
        ".npy" => "application/octet-stream",
        ".pgm" => "image/x-portable-graymap",
        ".ppm" => "image/x-portable-pixmap",
        _ => "text/plain",
    }
}

/// `urllib.parse.quote(path, safe)`: letters, digits, `_.-~` and the `safe` characters kept, every other byte of the
/// UTF-8 text percent-encoded in capitals.
pub fn quote(path: &str, safe: &str) -> String {
    let mut out = String::new();
    for b in path.bytes() {
        let c = b as char;
        if b.is_ascii_alphanumeric() || "_.-~".contains(c) || (b < 0x80 && safe.contains(c)) {
            out.push(c);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn rel_id(path: &str) -> String {
    quote(&path.replace(std::path::MAIN_SEPARATOR, "/"), "/")
}

/// Refuse a file that is missing or whose bytes are not the recorded ones.
fn on_disk(base: &str, rel: &str, size: Option<&Json>, sha: Option<&Json>, what: &str) -> Result<(), String> {
    let path = Path::new(base).join(rel);
    if !path.is_file() {
        return Err(format!(
            "{rel}: {what} recorded in the manifest is not on disk; the crate would describe a file that is not there"
        ));
    }
    let raw = std::fs::read(&path).map_err(|e| io_msg(&path.to_string_lossy(), &e))?;
    let same_size = size.and_then(Json::as_i64) == Some(raw.len() as i64);
    if !same_size || sha.and_then(Json::as_str) != Some(sha256::hex(&sha256::sha256(&raw)).as_str()) {
        return Err(format!(
            "{rel}: the file on disk is not the one the manifest records (size or SHA-256 differ); run `exactfig verify --strict` and record again"
        ));
    }
    Ok(())
}

/// Whether `t` is an ISO date YYYY-MM-DD that exists.
fn iso_date(t: &str) -> bool {
    let b = t.as_bytes();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let num = |r: std::ops::Range<usize>| {
        t.get(r)
            .filter(|x| x.bytes().all(|c| c.is_ascii_digit()))
            .and_then(|x| x.parse::<u32>().ok())
    };
    let (Some(y), Some(m), Some(d)) = (num(0..4), num(5..7), num(8..10)) else {
        return false;
    };
    let leap = (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    y >= 1 && (1..=12).contains(&m) && d >= 1 && d <= days[(m - 1) as usize]
}

/// Today's date, YYYY-MM-DD, in UTC, as Python takes it.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs()) as i64;
    // days since 1970-01-01 to a civil date (Howard Hinnant's algorithm)
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}")
}

fn spdx_ok(t: &str) -> bool {
    let b = t.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_alphanumeric()
        && b.iter().all(|&c| c.is_ascii_alphanumeric() || b".+-".contains(&c))
}

fn orcid_ok(t: &str) -> bool {
    let Some(rest) = t.strip_prefix("https://orcid.org/") else {
        return false;
    };
    let b = rest.as_bytes();
    b.len() == 19
        && [4, 9, 14].iter().all(|&i| b[i] == b'-')
        && b.iter()
            .enumerate()
            .all(|(i, &c)| [4, 9, 14].contains(&i) || c.is_ascii_digit() || (i == 18 && c == b'X'))
}

/// The options of `exactfig crate`.
#[derive(Default)]
pub struct Options {
    pub date: Option<String>,
    pub license: Option<String>,
    pub name: Option<String>,
    pub author: Option<String>,
}

/// `crate.build`: the RO-Crate metadata of the folder that holds `manifest_path`.
pub fn build(manifest_path: &str, o: &Options) -> Result<Json, String> {
    let man = load(manifest_path)?;
    let assets = match man.get("assets") {
        Some(Json::Obj(kv)) => kv.clone(),
        _ => Vec::new(),
    };
    if assets.is_empty() {
        return Err(format!(
            "{manifest_path}: the manifest records no file; nothing to describe"
        ));
    }
    let date = o.date.clone().filter(|d| !d.is_empty()).unwrap_or_else(today);
    if !iso_date(&date) {
        return Err(format!(
            "--date {} is not an ISO 8601 date (YYYY-MM-DD)",
            crate::pystr::py_ascii(&date)
        ));
    }
    if let Some(l) = o.license.as_deref().filter(|l| !l.is_empty()) {
        if !spdx_ok(l) {
            return Err(format!(
                "--license {} is not an SPDX identifier (e.g. Apache-2.0, CC-BY-4.0)",
                crate::pystr::py_ascii(l)
            ));
        }
    }
    if let Some(a) = &o.author {
        if a.trim().is_empty() || a.chars().count() > 200 || a.contains('\n') {
            return Err("--author: a name (one line, up to 200 characters) or an ORCID URL".into());
        }
    }
    let base = base_of(manifest_path);
    let man_rel = Path::new(manifest_path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut graph: Vec<Json> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let (mut files, mut runs): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    let add = |e: Json, graph: &mut Vec<Json>, seen: &mut Vec<String>| {
        let k = e.get("@id").and_then(Json::as_str).unwrap_or("").to_string();
        if !seen.contains(&k) {
            seen.push(k);
            graph.push(e);
        }
    };
    let person = o.author.as_deref().filter(|a| !a.is_empty()).map(|a| {
        let p = if orcid_ok(a) {
            a.to_string()
        } else {
            "#author".to_string()
        };
        (p, a.to_string())
    });
    if let Some((p, a)) = &person {
        add(
            obj(vec![("@id", s(p)), ("@type", s("Person")), ("name", s(a))]),
            &mut graph,
            &mut seen,
        );
    }
    let mut sorted = assets.clone();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let str_of = |v: Option<&Json>| v.and_then(Json::as_str).unwrap_or("").to_string();
    for (rel, e) in &sorted {
        let tool = e
            .get("tool")
            .and_then(|t| t.get("version"))
            .and_then(Json::as_str)
            .unwrap_or("unknown")
            .to_string();
        let app = format!("{HOME}/releases/tag/v{tool}");
        add(
            obj(vec![
                ("@id", s(&app)),
                ("@type", s("SoftwareApplication")),
                ("name", s("exactfig")),
                ("softwareVersion", s(&tool)),
                ("url", s(HOME)),
            ]),
            &mut graph,
            &mut seen,
        );
        let g = e.get("generator");
        let (gname, gver, gcode) = (
            str_of(g.and_then(|g| g.get("name"))),
            str_of(g.and_then(|g| g.get("version"))),
            str_of(g.and_then(|g| g.get("code_sha256"))),
        );
        let gen_id = format!(
            "#generator-{}-{}-{}",
            quote(&gname, "/"),
            quote(&gver, "/"),
            gcode.chars().take(12).collect::<String>()
        );
        add(
            obj(vec![
                ("@id", s(&gen_id)),
                ("@type", s("SoftwareApplication")),
                ("name", s(&format!("exactfig generator {gname}"))),
                ("softwareVersion", s(&gver)),
                ("url", s(HOME)),
                ("isPartOf", id(&app)),
                ("description", s(&format!("source code SHA-256 {gcode}"))),
            ]),
            &mut graph,
            &mut seen,
        );
        let out = e.get("output").cloned().unwrap_or(Json::Obj(Vec::new()));
        on_disk(&base, rel, out.get("bytes"), out.get("file_sha256"), "the output")?;
        let bytes = out.get("bytes").map(Json::py_repr).unwrap_or_default();
        let mut fig = vec![
            ("@id", s(&rel_id(rel))),
            ("@type", s("File")),
            ("name", s(rel)),
            ("encodingFormat", s(mime(rel))),
            ("contentSize", s(&bytes)),
            ("sha256", s(&str_of(out.get("file_sha256")))),
        ];
        if let Some(alt) = e.get("alt").and_then(Json::as_str).filter(|a| !a.is_empty()) {
            fig.push(("description", s(alt)));
        }
        add(obj(fig), &mut graph, &mut seen);
        files.push(rel_id(rel));
        let mut objects = Vec::new();
        if let Some(Json::Arr(inputs)) = e.get("inputs") {
            for inp in inputs {
                let p = str_of(inp.get("path"));
                let iid = rel_id(&p);
                if !seen.contains(&iid) {
                    on_disk(&base, &p, inp.get("bytes"), inp.get("sha256"), "an input")?;
                }
                add(
                    obj(vec![
                        ("@id", s(&iid)),
                        ("@type", s("File")),
                        ("name", s(&p)),
                        ("encodingFormat", s(mime(&p))),
                        (
                            "contentSize",
                            s(&inp.get("bytes").map(Json::py_repr).unwrap_or_default()),
                        ),
                        ("sha256", s(&str_of(inp.get("sha256")))),
                        (
                            "description",
                            s(&format!("exactfig input format {}", str_of(inp.get("format")))),
                        ),
                    ]),
                    &mut graph,
                    &mut seen,
                );
                if !files.contains(&iid) {
                    files.push(iid.clone());
                }
                objects.push(id(&iid));
            }
        }
        let r = e.get("recipe").cloned().unwrap_or(Json::Obj(Vec::new()));
        let mut values: Vec<(String, Json)> = vec![
            ("seed".into(), r.get("seed").cloned().unwrap_or(s(""))),
            ("palette".into(), r.get("palette").cloned().unwrap_or(s(""))),
            ("size".into(), r.get("size").cloned().unwrap_or(Json::Null)),
        ];
        if let Some(Json::Obj(params)) = r.get("params") {
            let mut p = params.clone();
            p.sort_by(|a, b| a.0.cmp(&b.0));
            values.extend(p);
        }
        for (key, val) in values {
            let pid = format!("#run-{}-{}", rel_id(rel), quote(&key, "/"));
            let value = match val {
                Json::Str(_) | Json::Int(_) | Json::Float(_) | Json::Bool(_) => val,
                other => s(&json::dumps_py(&other, true, true)),
            };
            add(
                obj(vec![
                    ("@id", s(&pid)),
                    ("@type", s("PropertyValue")),
                    ("name", s(&key)),
                    ("value", value),
                ]),
                &mut graph,
                &mut seen,
            );
            objects.push(id(&pid));
        }
        let run = format!("#run-{}", rel_id(rel));
        let mut action = vec![
            ("@id", s(&run)),
            ("@type", s("CreateAction")),
            ("name", s(&format!("exactfig record {rel}"))),
            (
                "description",
                s(&format!(
                    "recipe SHA-256 {}; content SHA-256 {}",
                    str_of(e.get("recipe_sha256")),
                    str_of(out.get("content_sha256"))
                )),
            ),
            ("instrument", id(&gen_id)),
            ("object", Json::Arr(objects)),
            ("result", Json::Arr(vec![id(&rel_id(rel))])),
            ("actionStatus", id("http://schema.org/CompletedActionStatus")),
        ];
        if let Some((p, _)) = &person {
            action.push(("agent", id(p)));
        }
        add(obj(action), &mut graph, &mut seen);
        runs.push(run);
    }
    let raw = std::fs::read(manifest_path).map_err(|e| io_msg(manifest_path, &e))?;
    add(
        obj(vec![
            ("@id", s(&rel_id(&man_rel))),
            ("@type", s("File")),
            ("name", s("exactfig manifest")),
            ("encodingFormat", s("application/json")),
            ("contentSize", s(&raw.len().to_string())),
            ("sha256", s(&sha256::hex(&sha256::sha256(&raw)))),
            (
                "description",
                s(&format!(
                    "exactfig.manifest/1; manifest_sha256 {}; `exactfig verify` re-makes every file from it and compares bit for bit",
                    str_of(man.get("manifest_sha256"))
                )),
            ),
        ]),
        &mut graph,
        &mut seen,
    );
    let folder = Path::new(&base)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.is_empty());
    let name = o
        .name
        .clone()
        .filter(|n| !n.is_empty())
        .or(folder)
        .unwrap_or_else(|| "exactfig figures".into());
    let mut has_part = vec![id(&rel_id(&man_rel))];
    has_part.extend(files.iter().map(|f| id(f)));
    let mut root = vec![
        ("@id", s("./")),
        ("@type", s("Dataset")),
        ("name", s(&name)),
        (
            "description",
            s(&format!(
                "{} files (figures, animations or pieces) made by exactfig from recipes recorded in {man_rel}; each one can be re-made and compared bit for bit with `exactfig verify`.",
                assets.len()
            )),
        ),
        ("datePublished", s(&date)),
        ("conformsTo", Json::Arr(vec![id(PROFILE)])),
        ("hasPart", Json::Arr(has_part)),
        ("mentions", Json::Arr(runs.iter().map(|r| id(r)).collect())),
    ];
    if let Some((p, _)) = &person {
        root.push(("author", id(p)));
    }
    let mut extra = vec![obj(vec![
        ("@id", s(PROFILE)),
        ("@type", s("CreativeWork")),
        ("name", s("Process Run Crate")),
        ("version", s("0.6")),
    ])];
    if let Some(l) = o.license.as_deref().filter(|l| !l.is_empty()) {
        let lic = format!("https://spdx.org/licenses/{l}");
        root.push(("license", id(&lic)));
        extra.push(obj(vec![
            ("@id", s(&lic)),
            ("@type", s("CreativeWork")),
            ("name", s(l)),
            ("description", s(&format!("SPDX licence {l}"))),
        ]));
    }
    let descriptor = obj(vec![
        ("@id", s(METADATA)),
        ("@type", s("CreativeWork")),
        ("conformsTo", id(RO_CRATE)),
        ("about", id("./")),
    ]);
    let mut all = vec![descriptor, obj(root)];
    all.extend(extra);
    all.extend(graph);
    Ok(obj(vec![
        (
            "@context",
            Json::Arr(vec![
                s(&format!("{RO_CRATE}/context")),
                s("https://w3id.org/ro/terms/workflow-run/context"),
            ]),
        ),
        ("@graph", Json::Arr(all)),
    ]))
}

/// `crate.write`: ro-crate-metadata.json beside the manifest; returns its path.
pub fn write(manifest_path: &str, o: &Options) -> Result<String, String> {
    let c = build(manifest_path, o)?;
    let out = Path::new(&base_of(manifest_path)).join(METADATA);
    let p = out.to_string_lossy().into_owned();
    std::fs::write(&out, json::dumps_indent(&c, 1) + "\n").map_err(|e| io_msg(&p, &e))?;
    Ok(p)
}
