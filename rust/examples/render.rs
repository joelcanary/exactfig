//! Render one recipe with the Rust port: `cargo run --release --example render -- recipe.json [out.png] [--base DIR]`
//! (input files are read from DIR, by default the current folder).
//! Prints the content hash (SHA-256 of the canonical pixels, the one `exactfig verify` compares) and the size.

use exactfig::{json, render};
use std::process::ExitCode;

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut base = ".".to_string();
    if let Some(i) = args.iter().position(|a| a == "--base") {
        if i + 1 < args.len() {
            base = args.remove(i + 1);
        }
        args.remove(i);
    }
    if args.is_empty() || args.len() > 2 {
        eprintln!("usage: render <recipe.json> [out.png] [--base DIR]");
        return ExitCode::from(2);
    }
    let run = || -> Result<render::Rendered, String> {
        let raw = std::fs::read(&args[0]).map_err(|e| format!("{}: {e}", args[0]))?;
        let text = json::decode_text(&raw, &args[0]).map_err(|e| e.0)?;
        let recipe = json::parse(&text).map_err(|e| format!("{}: not valid JSON ({})", args[0], e.0))?;
        render::render(&recipe, &base)
    };
    match run() {
        Ok(r) => {
            if let Some(out) = args.get(1) {
                if let Err(e) = std::fs::write(out, &r.data) {
                    eprintln!("{out}: {e}");
                    return ExitCode::FAILURE;
                }
            }
            println!("{}  {}x{}", r.content_sha256, r.width, r.height);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
