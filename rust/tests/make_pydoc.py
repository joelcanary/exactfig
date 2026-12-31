"""Write rust/src/pydoc.rs: each generator parameter's line of documentation (`P.doc`), as the Python package has it,
for `exactfig list`, and the command line's help and usage texts as argparse prints them at 80 columns. Like the
summaries (patch29), copied while Python is the reference; rust/tests/cli_oracle.rs compares the command line's output
with Python's, so a text changed on one side only is seen.

Run from the repository root:  python rust/tests/make_pydoc.py
"""
import contextlib
import io
import os
import sys

os.environ["COLUMNS"] = "80"     # argparse wraps to the terminal; the oracle and these texts are taken at 80 columns

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..")
sys.path.insert(0, ROOT)
from exactfig import cli, registry  # noqa: E402

COMMANDS = ["render", "record", "verify", "cvd", "alt", "crate", "palette", "edit", "video", "export", "bundle",
            "stream", "selftest", "list", "palettes"]


def help_text(argv):
    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        try:
            cli.main(argv)
        except SystemExit:
            pass
    return buf.getvalue()


def rs(s):
    return '"' + s.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"'


rows = [(g.name, k, p.doc) for g in registry.all_generators().values() for k, p in g.params.items() if p.doc]
out = ["//! Each generator parameter's line of documentation, as Python's `registry.P.doc` has it (written by",
       "//! rust/tests/make_pydoc.py; do not edit): what `exactfig list` prints after the default.", "",
       "/// (generator, parameter, doc), in Python's order.",
       f"pub const DOCS: [(&str, &str, &str); {len(rows)}] = ["]
out += [f"    ({rs(a)}, {rs(b)}, {rs(c)})," for a, b, c in rows]
helps = [("", help_text(["-h"]))] + [(c, help_text([c, "-h"])) for c in COMMANDS]
out += ["];", "", "/// What `-h` prints, for the whole program (\"\") and for each sub-command, as argparse writes it at 80 columns.",
        f"pub const HELP: [(&str, &str); {len(helps)}] = ["]
out += [f"    ({rs(c)}, {rs(t)})," for c, t in helps]
out += ["];", "", "/// The documentation of a parameter (\"\" if it has none).",
        "pub fn doc(generator: &str, param: &str) -> &'static str {",
        "    DOCS.iter()", "        .find(|(g, p, _)| *g == generator && *p == param)", "        .map_or(\"\", |d| d.2)",
        "}", "",
        "/// The help of a sub-command (\"\" for the program).",
        "pub fn help(cmd: &str) -> &'static str {",
        "    HELP.iter().find(|(c, _)| *c == cmd).map_or(\"\", |h| h.1)", "}", "",
        "/// Its usage lines: the help up to the first blank line.",
        "pub fn usage(cmd: &str) -> String {",
        "    let h = help(cmd);",
        "    format!(\"{}\\n\", h.split(\"\\n\\n\").next().unwrap_or(h))", "}", ""]
with open(os.path.join(ROOT, "rust", "src", "pydoc.rs"), "w", encoding="utf-8", newline="\n") as fh:
    fh.write("\n".join(out))
print(f"pydoc.rs: {len(rows)} docs, {len(helps)} help texts")
