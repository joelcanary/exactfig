//! Python's text semantics where exactfig depends on them: `str.isspace`, `strip`, `split()`, `splitlines`, `float()` of
//! ASCII text, and `ascii()` of a string. The data readers split and parse text exactly as these do, so a file gives the
//! same tokens and the same doubles in both ports.

/// `str.isspace()` for one character: the characters Python treats as whitespace (bidirectional class WS, B or S, or
/// general category Zs). This set has been stable across Unicode versions.
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n'
            | '\x0b'
            | '\x0c'
            | '\r'
            | '\x1c'
            | '\x1d'
            | '\x1e'
            | '\x1f'
            | ' '
            | '\u{85}'
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// `s.strip()`.
pub fn strip(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// `s.split()`: runs of whitespace separate, none at the ends.
pub fn split_ws(s: &str) -> Vec<&str> {
    s.split(is_space).filter(|t| !t.is_empty()).collect()
}

/// `s.splitlines()`: lines end at \n, \r, \r\n, \v, \f, \x1c, \x1d, \x1e, \x85, U+2028 or U+2029; no empty last line.
pub fn splitlines(s: &str) -> Vec<&str> {
    lines(s).collect()
}

/// `s.splitlines()`, one line at a time (a file of millions of lines need not be listed whole).
pub fn lines(s: &str) -> Lines<'_> {
    Lines { s, pos: 0 }
}

/// The iterator of [`lines`].
pub struct Lines<'a> {
    s: &'a str,
    pos: usize,
}

impl<'a> Iterator for Lines<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let rest = &self.s[self.pos..];
        if rest.is_empty() {
            return None;
        }
        for (i, c) in rest.char_indices() {
            let len = match c {
                '\r' if rest[i + 1..].starts_with('\n') => 2,
                '\r' | '\n' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}' => {
                    c.len_utf8()
                }
                _ => continue,
            };
            self.pos += i + len;
            return Some(&rest[..i]);
        }
        self.pos = self.s.len();
        Some(rest)
    }
}

/// Digits with single underscores between them (Python's numeric literal rule); the digits without the underscores.
fn digit_part(b: &[u8], i: &mut usize, out: &mut String) -> bool {
    let start = *i;
    while *i < b.len() {
        let c = b[*i];
        if c.is_ascii_digit() {
            out.push(c as char);
            *i += 1;
        } else if c == b'_'
            && *i > start
            && b[*i - 1].is_ascii_digit()
            && b.get(*i + 1).is_some_and(|d| d.is_ascii_digit())
        {
            *i += 1;
        } else {
            break;
        }
    }
    *i > start
}

/// Python's `float(t)` for an ASCII string: None where Python raises ValueError. Python strips the ASCII whitespace
/// around, takes a sign, `inf`, `infinity` or `nan` in any case, or a decimal literal with underscores between digits;
/// the value is correctly rounded, as Rust's parser rounds.
pub fn py_float(t: &str) -> Option<f64> {
    if !t.is_ascii() {
        return None;
    }
    let t = t.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r'));
    let (neg, body) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let lower = body.to_ascii_lowercase();
    if lower == "inf" || lower == "infinity" {
        return Some(if neg { f64::NEG_INFINITY } else { f64::INFINITY });
    }
    if lower == "nan" {
        return Some(f64::NAN);
    }
    let b = body.as_bytes();
    let mut i = 0;
    let (mut int, mut frac, mut exp) = (String::new(), String::new(), String::new());
    let has_int = digit_part(b, &mut i, &mut int);
    let mut has_frac = false;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        has_frac = digit_part(b, &mut i, &mut frac);
    }
    if !has_int && !has_frac {
        return None;
    }
    let mut eneg = false;
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        i += 1;
        if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
            eneg = b[i] == b'-';
            i += 1;
        }
        if !digit_part(b, &mut i, &mut exp) {
            return None;
        }
    }
    if i != b.len() {
        return None;
    }
    let text = format!(
        "{}{}.{}e{}{}",
        if neg { "-" } else { "" },
        if int.is_empty() { "0" } else { &int },
        if frac.is_empty() { "0" } else { &frac },
        if eneg { "-" } else { "" },
        if exp.is_empty() { "0" } else { &exp }
    );
    text.parse::<f64>().ok()
}

/// Python's `ascii()` of a str: `repr()` with every non-ASCII character escaped (\xhh, \uhhhh, \Uhhhhhhhh), which,
/// unlike `repr()`, does not depend on the Unicode version of the Python that prints it.
pub fn py_ascii(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for ch in s.chars() {
        let u = ch as u32;
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            _ if u < 0x20 || u == 0x7f || (0x80..0x100).contains(&u) => out.push_str(&format!("\\x{u:02x}")),
            _ if u >= 0x10000 => out.push_str(&format!("\\U{u:08x}")),
            _ if u >= 0x100 => out.push_str(&format!("\\u{u:04x}")),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_like_python() {
        let ok = [
            ("1_0", 10.0),
            ("1e5_0", 1e50),
            (".5", 0.5),
            ("5.", 5.0),
            ("1.e5", 1e5),
            ("-.5e-3", -0.0005),
            (" 1 ", 1.0),
            ("00", 0.0),
            ("1_000.000_1", 1000.0001),
            ("+iNf", f64::INFINITY),
            ("-infinity", f64::NEG_INFINITY),
        ];
        for (t, v) in ok {
            assert_eq!(py_float(t), Some(v), "{t:?}");
        }
        assert!(py_float("nAn").unwrap().is_nan() && py_float("-nan").unwrap().is_nan());
        for t in [
            "_1", "1__0", "1_.5", "1._5", "1e_5", "1_e5", ".", "in", "infinit", "nan(1)", "0x10", "1e", "1e+", "+-1",
            "1 2", "", "\x1c1", "1\0", "\u{661}",
        ] {
            assert_eq!(py_float(t), None, "{t:?}");
        }
    }

    #[test]
    fn lines_and_spaces() {
        assert_eq!(
            splitlines("a\r\nb\rc\n\nd\u{2028}e\x1cf\n"),
            ["a", "b", "c", "", "d", "e", "f"]
        );
        assert_eq!(splitlines(""), Vec::<&str>::new());
        assert_eq!(split_ws(" a\u{a0}b\x1fc  "), ["a", "b", "c"]);
        assert_eq!(strip("\u{3000} x \u{85}"), "x");
        assert_eq!(py_ascii("a'\u{e9}\u{661}\u{16d71}"), "\"a'\\xe9\\u0661\\U00016d71\"");
    }
}
