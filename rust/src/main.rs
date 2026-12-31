//! The `exactfig` program: the command line of `exactfig::cli`, its output written out and its exit code returned. A
//! reader that goes away (`exactfig list | head`) ends it quietly.

use std::io::Write;

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let (mut out, mut err) = (String::new(), String::new());
    let (mut input, mut live) = (std::io::stdin().lock(), std::io::stdout());
    let code = exactfig::cli::run_io(&argv, &mut input, &mut live, &mut out, &mut err);
    let _ = std::io::stdout().lock().write_all(out.as_bytes());
    let _ = std::io::stderr().lock().write_all(err.as_bytes());
    std::process::exit(code);
}
