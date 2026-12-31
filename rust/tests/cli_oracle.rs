//! The `exactfig` binary against the Python command line (fixtures/cli.txt, written by make_cli_fixture.py): for each
//! case, the same files in a fresh folder, the same arguments, and then the same stdout, stderr and exit code, and the
//! same bytes in the files the case writes. Cases whose message comes from the operating system are checked on Unix
//! only; on Windows the paths the program prints use backslashes, so both sides are compared with forward slashes.

mod common;

use common::b64;
use exactfig::json::{self, Json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn write_files(folder: &Path, files: &[(String, Json)]) {
    for (rel, data) in files {
        let p = folder.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b64(data.as_str().unwrap())).unwrap();
    }
}

fn obj(v: Option<&Json>) -> Vec<(String, Json)> {
    match v {
        Some(Json::Obj(kv)) => kv.clone(),
        _ => Vec::new(),
    }
}

/// The first line where two texts differ, with the line from each side.
fn first_difference(what: &str, want: &str, got: &str) -> String {
    let (w, g): (Vec<&str>, Vec<&str>) = (want.split('\n').collect(), got.split('\n').collect());
    let k = (0..w.len().max(g.len())).find(|&k| w.get(k) != g.get(k)).unwrap_or(0);
    format!(
        "{what}, line {}:\n  python: {:?}\n  rust:   {:?}",
        k + 1,
        w.get(k).unwrap_or(&"<end>"),
        g.get(k).unwrap_or(&"<end>")
    )
}

#[test]
fn the_command_line_matches_python() {
    let text = include_str!("fixtures/cli.txt");
    let mut lines = text.lines();
    let pristine = obj(json::parse(lines.next().unwrap()).unwrap().get("pristine"));
    let root: PathBuf = std::env::temp_dir().join(format!("exactfig-cli-{}", std::process::id()));
    let (mut n, mut bad) = (0, Vec::new());
    for line in lines {
        let case = json::parse(line).unwrap();
        let name = case.get("case").and_then(Json::as_str).unwrap().to_string();
        if cfg!(windows) && matches!(case.get("posix"), Some(Json::Bool(true))) {
            continue;
        }
        n += 1;
        let folder = root.join(format!("case-{name}")); // the folder name Python had: a crate is named after it
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        write_files(&folder, &pristine);
        if let Some(Json::Arr(gone)) = case.get("removed") {
            for g in gone {
                std::fs::remove_file(folder.join(g.as_str().unwrap())).unwrap();
            }
        }
        write_files(&folder, &obj(case.get("put")));
        let argv: Vec<String> = match case.get("argv") {
            Some(Json::Arr(a)) => a.iter().map(|x| x.as_str().unwrap().to_string()).collect(),
            _ => Vec::new(),
        };
        let given = b64(case.get("in").and_then(Json::as_str).unwrap_or(""));
        let mut child = Command::new(env!("CARGO_BIN_EXE_exactfig"))
            .args(&argv)
            .current_dir(&folder)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // the answers are far smaller than a pipe holds, so writing everything first cannot block; a program that does not
        // read its input closes the pipe, which is no error here
        let _ = child.stdin.take().unwrap().write_all(&given);
        let got = child.wait_with_output().unwrap();
        // the folder as the program may print it: canonical, or as given (on Windows the temporary folder can be an
        // 8.3 short name), each also with its backslashes doubled (inside JSON or Python's ascii())
        let canonical = folder.canonicalize().unwrap().to_string_lossy().into_owned();
        let canonical = canonical.strip_prefix(r"\\?\").unwrap_or(&canonical).to_string();
        let mut bases = vec![canonical, folder.to_string_lossy().into_owned()];
        bases.extend(bases.clone().iter().map(|b| b.replace('\\', "\\\\")));
        bases.sort_by_key(|b| std::cmp::Reverse(b.len()));
        let clean = |b: &[u8]| {
            let t = bases.iter().fold(String::from_utf8_lossy(b).into_owned(), |t, b| {
                t.replace(b.as_str(), "<BASE>")
            });
            if cfg!(windows) {
                t.replace("\\\\", "/").replace('\\', "/")
            } else {
                t
            }
        };
        let want = |k: &str| {
            let t = case.get(k).and_then(Json::as_str).unwrap_or("").to_string();
            if cfg!(windows) {
                t.replace("\\\\", "/").replace('\\', "/")
            } else {
                t
            }
        };
        let (out, err) = (clean(&got.stdout), clean(&got.stderr));
        let code = got.status.code().unwrap_or(-1) as i64;
        let mut why = Vec::new();
        if out != want("out") {
            why.push(first_difference("stdout", &want("out"), &out));
        }
        if err != want("err") {
            why.push(first_difference("stderr", &want("err"), &err));
        }
        if Some(code) != case.get("code").and_then(Json::as_i64) {
            why.push(format!("exit code {code}, python {:?}", case.get("code")));
        }
        for (rel, data) in obj(case.get("after")) {
            let mine = std::fs::read(folder.join(&rel)).unwrap_or_default();
            if mine != b64(data.as_str().unwrap()) {
                let theirs = b64(data.as_str().unwrap());
                why.push(first_difference(
                    &rel,
                    &String::from_utf8_lossy(&theirs),
                    &String::from_utf8_lossy(&mine),
                ));
            }
        }
        if why.is_empty() {
            let _ = std::fs::remove_dir_all(&folder);
        } else {
            bad.push(format!("== {name} {argv:?}\n{}", why.join("\n")));
        }
    }
    let _ = std::fs::remove_dir_all(&root);
    assert!(n >= 80, "only {n} cases");
    assert!(
        bad.is_empty(),
        "{} of {n} cases differ from Python:\n{}",
        bad.len(),
        bad.join("\n\n")
    );
}
