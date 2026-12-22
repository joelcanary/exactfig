//! JSON as Python's `json.loads` reads it, without dependencies: integers stay integers (kept as their decimal text, so
//! any size survives), numbers with a fraction or an exponent are floats (correctly rounded, as `float()`), `NaN`,
//! `Infinity` and `-Infinity` are accepted, and a repeated key keeps its first place with its last value.

use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// An integer, as its canonical decimal text (Python's `str(int)`: no "+", no leading zeros, "-0" is "0").
    Int(String),
    Float(f64),
    Str(String),
    Arr(Vec<Json>),
    /// Key order is the order of first appearance, as a Python dict keeps it.
    Obj(Vec<(String, Json)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct JsonError(pub String);

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for JsonError {}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Obj(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    /// The value as an i64, when it is an integer that fits.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Int(t) => t.parse().ok(),
            _ => None,
        }
    }

    /// The value as a float when it is a number (an int converted as Python's `float()` does; None if it overflows).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Float(x) => Some(*x),
            Json::Int(t) => t.parse::<f64>().ok().filter(|x| x.is_finite()),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Python's `ascii()` of the value json.loads would give: its repr with non-ASCII characters escaped.
    pub fn py_ascii(&self) -> String {
        match self {
            Json::Str(s) => crate::pystr::py_ascii(s),
            Json::Arr(v) => format!("[{}]", v.iter().map(|x| x.py_ascii()).collect::<Vec<_>>().join(", ")),
            Json::Obj(kv) => format!(
                "{{{}}}",
                kv.iter()
                    .map(|(k, v)| format!("{}: {}", crate::pystr::py_ascii(k), v.py_ascii()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            other => other.py_repr(),
        }
    }

    /// Python's `repr()` of the value json.loads would give (for error messages).
    pub fn py_repr(&self) -> String {
        match self {
            Json::Null => "None".into(),
            Json::Bool(b) => (if *b { "True" } else { "False" }).into(),
            Json::Int(t) => t.clone(),
            Json::Float(x) => crate::fmath::py_repr(*x),
            Json::Str(s) => py_str_repr(s),
            Json::Arr(v) => format!("[{}]", v.iter().map(|x| x.py_repr()).collect::<Vec<_>>().join(", ")),
            Json::Obj(kv) => format!(
                "{{{}}}",
                kv.iter()
                    .map(|(k, v)| format!("{}: {}", py_str_repr(k), v.py_repr()))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        }
    }
}

/// Python's `json.dumps(v, separators=(",", ":"), ensure_ascii=False, sort_keys=sort_keys)`: no spaces, characters
/// beyond ASCII as they are, `"`, `\` and the control characters below U+0020 escaped (\b \f \n \r \t by name, the
/// others as \u00xx), floats as Python's `repr` (NaN, Infinity and -Infinity as json.dumps writes them), an integer
/// as its decimal text ("-0" as "0"). `render.canonical` refuses the non-finite floats; no normal form holds one.
pub fn dumps(v: &Json, sort_keys: bool) -> String {
    fn string(s: &str, out: &mut String) {
        out.push('"');
        for c in s.chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\u{8}' => out.push_str("\\b"),
                '\u{c}' => out.push_str("\\f"),
                c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }
    fn go(v: &Json, sort_keys: bool, out: &mut String) {
        match v {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Int(t) => out.push_str(if t == "-0" { "0" } else { t }),
            Json::Float(x) if x.is_nan() => out.push_str("NaN"),
            Json::Float(x) if x.is_infinite() => out.push_str(if *x > 0.0 { "Infinity" } else { "-Infinity" }),
            Json::Float(x) => out.push_str(&crate::fmath::py_repr(*x)),
            Json::Str(s) => string(s, out),
            Json::Arr(items) => {
                out.push('[');
                for (k, x) in items.iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    go(x, sort_keys, out);
                }
                out.push(']');
            }
            Json::Obj(kv) => {
                let mut pairs: Vec<&(String, Json)> = kv.iter().collect();
                if sort_keys {
                    pairs.sort_by(|a, b| a.0.cmp(&b.0)); // UTF-8 byte order is code point order, as Python sorts
                }
                out.push('{');
                for (k, (key, x)) in pairs.into_iter().enumerate() {
                    if k > 0 {
                        out.push(',');
                    }
                    string(key, out);
                    out.push(':');
                    go(x, sort_keys, out);
                }
                out.push('}');
            }
        }
    }
    let mut out = String::new();
    go(v, sort_keys, &mut out);
    out
}

/// `render.canonical`: the canonical JSON of a value (sorted keys, no spaces, UTF-8), which is what gets hashed.
pub fn canonical(v: &Json) -> Vec<u8> {
    dumps(v, true).into_bytes()
}

/// Python's `repr()` of a str: single quotes unless the text holds a single quote and no double quote.
pub fn py_str_repr(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut out = String::with_capacity(s.len() + 2);
    out.push(q);
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c if (0x80..0xa0).contains(&(c as u32)) => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

/// Why a text is not JSON, in the parts of Python's JSONDecodeError (msg, lineno, colno, pos in characters), or an
/// integer longer than the limit given to `parse_limited` (its digit count).
#[derive(Debug, Clone, PartialEq)]
pub enum ParseError {
    Syntax {
        msg: String,
        line: usize,
        col: usize,
        pos: usize,
    },
    LongInt(usize),
    /// A \uXXXX escape gave a lone surrogate (`io.LONE_SURROGATE`).
    LoneSurrogate,
}

/// `io.LONE_SURROGATE`.
pub const LONE_SURROGATE: &str = "a \\uXXXX escape gives a lone surrogate, which is not a character";

/// Parse a JSON text.
pub fn parse(text: &str) -> Result<Json, JsonError> {
    parse_limited(text, None).map_err(|e| match e {
        ParseError::Syntax { msg, line, col, pos } => {
            JsonError(format!("{msg}: line {line} column {col} (char {pos})"))
        }
        ParseError::LongInt(n) => JsonError(format!("an integer of {n} digits")),
        ParseError::LoneSurrogate => JsonError(LONE_SURROGATE.into()),
    })
}

/// Parse a JSON text, refusing an integer of more than `max_digits` digits at the point where json.loads hands it to
/// `parse_int` (so an earlier syntax error is reported first, and a later one not at all).
pub fn parse_limited(text: &str, max_digits: Option<usize>) -> Result<Json, ParseError> {
    let mut p = Parser {
        s: text.as_bytes(),
        i: 0,
        max_digits,
        lone: false,
    };
    p.ws();
    let v = p.value(0)?;
    p.ws();
    if p.i != p.s.len() {
        return p.fail("Extra data");
    }
    if p.lone {
        // json.loads keeps a lone surrogate and reads on; exactfig refuses a text with one once the rest is valid
        // (io.parse_json), so an error after it is the one Python reports
        return Err(ParseError::LoneSurrogate);
    }
    Ok(v)
}

/// The deepest nesting of [ and { outside strings (`exactfig.data.io._json_depth`).
pub fn depth(text: &str) -> usize {
    let (mut d, mut deepest, mut in_str, mut esc) = (0i64, 0i64, false, false);
    for ch in text.chars() {
        if in_str {
            if esc {
                esc = false;
            } else if ch == '\\' {
                esc = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else if ch == '"' {
            in_str = true;
        } else if ch == '[' || ch == '{' {
            d += 1;
            deepest = deepest.max(d);
        } else if ch == ']' || ch == '}' {
            d -= 1;
        }
    }
    deepest as usize
}

/// The text of a file's bytes: UTF-8 with or without a BOM, or UTF-16 with its BOM (`exactfig.data.io.decode_text`).
pub fn decode_text(raw: &[u8], path: &str) -> Result<String, JsonError> {
    if raw.starts_with(&[0xff, 0xfe]) || raw.starts_with(&[0xfe, 0xff]) {
        let le = raw[0] == 0xff;
        let body = &raw[2..];
        if body.len() % 2 != 0 {
            return Err(JsonError(format!("{path}: damaged UTF-16 text; save it as UTF-8")));
        }
        let units: Vec<u16> = body
            .chunks_exact(2)
            .map(|c| {
                if le {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        return String::from_utf16(&units)
            .map_err(|_| JsonError(format!("{path}: damaged UTF-16 text; save it as UTF-8")));
    }
    let body = raw.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(raw);
    std::str::from_utf8(body).map(|s| s.to_string()).map_err(|e| {
        let at = e.valid_up_to() + (raw.len() - body.len());
        JsonError(format!(
            "{path}: not UTF-8 text (byte {at} is 0x{:02x}); save it as UTF-8",
            raw[at]
        ))
    })
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
    max_digits: Option<usize>,
    /// Whether a \uXXXX escape gave a lone surrogate.
    lone: bool,
}

const MAX_DEPTH: usize = 512;

impl Parser<'_> {
    fn fail<T>(&self, msg: &str) -> Result<T, ParseError> {
        // positions count characters, as Python's do (the parser stops only on character boundaries)
        let before = &self.s[..self.i.min(self.s.len())];
        let chars = |b: &[u8]| b.iter().filter(|&&c| c & 0xc0 != 0x80).count();
        let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
        let col = match before.iter().rposition(|&b| b == b'\n') {
            Some(nl) => chars(&before[nl + 1..]) + 1,
            None => chars(before) + 1,
        };
        Err(ParseError::Syntax {
            msg: msg.to_string(),
            line,
            col,
            pos: chars(before),
        })
    }

    fn ws(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn eat(&mut self, lit: &str) -> bool {
        if self.s[self.i..].starts_with(lit.as_bytes()) {
            self.i += lit.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json, ParseError> {
        if depth > MAX_DEPTH {
            return self.fail("Too deeply nested");
        }
        match self.s.get(self.i) {
            None => self.fail("Expecting value"),
            Some(b'{') => self.object(depth),
            Some(b'[') => self.array(depth),
            Some(b'"') => Ok(Json::Str(self.string()?)),
            Some(_) => {
                if self.eat("null") {
                    Ok(Json::Null)
                } else if self.eat("true") {
                    Ok(Json::Bool(true))
                } else if self.eat("false") {
                    Ok(Json::Bool(false))
                } else if self.eat("NaN") {
                    Ok(Json::Float(f64::NAN))
                } else if self.eat("Infinity") {
                    Ok(Json::Float(f64::INFINITY))
                } else if self.eat("-Infinity") {
                    Ok(Json::Float(f64::NEG_INFINITY))
                } else {
                    self.number()
                }
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json, ParseError> {
        self.i += 1;
        let mut kv: Vec<(String, Json)> = Vec::new();
        self.ws();
        if self.s.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Ok(Json::Obj(kv));
        }
        loop {
            self.ws();
            if self.s.get(self.i) != Some(&b'"') {
                return self.fail("Expecting property name enclosed in double quotes");
            }
            let k = self.string()?;
            self.ws();
            if self.s.get(self.i) != Some(&b':') {
                return self.fail("Expecting ':' delimiter");
            }
            self.i += 1;
            self.ws();
            let v = self.value(depth + 1)?;
            match kv.iter_mut().find(|(kk, _)| *kk == k) {
                Some(slot) => slot.1 = v,
                None => kv.push((k, v)),
            }
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => {
                    // Python 3.13+ names a trailing comma (3.12 said "Expecting value" at the bracket);
                    // exactfig gives the newer message on every Python
                    let comma = self.i;
                    self.i += 1;
                    self.ws();
                    if self.s.get(self.i) == Some(&b'}') {
                        self.i = comma;
                        return self.fail("Illegal trailing comma before end of object");
                    }
                }
                Some(b'}') => {
                    self.i += 1;
                    return Ok(Json::Obj(kv));
                }
                _ => return self.fail("Expecting ',' delimiter"),
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Json, ParseError> {
        self.i += 1;
        let mut v = Vec::new();
        self.ws();
        if self.s.get(self.i) == Some(&b']') {
            self.i += 1;
            return Ok(Json::Arr(v));
        }
        loop {
            self.ws();
            v.push(self.value(depth + 1)?);
            self.ws();
            match self.s.get(self.i) {
                Some(b',') => {
                    // Python 3.13+ names a trailing comma (3.12 said "Expecting value" at the bracket);
                    // exactfig gives the newer message on every Python
                    let comma = self.i;
                    self.i += 1;
                    self.ws();
                    if self.s.get(self.i) == Some(&b']') {
                        self.i = comma;
                        return self.fail("Illegal trailing comma before end of array");
                    }
                }
                Some(b']') => {
                    self.i += 1;
                    return Ok(Json::Arr(v));
                }
                _ => return self.fail("Expecting ',' delimiter"),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, ParseError> {
        let h = self.s.get(self.i..self.i + 4).and_then(|b| std::str::from_utf8(b).ok());
        match h.and_then(|t| {
            if t.bytes().all(|c| c.is_ascii_hexdigit()) {
                u32::from_str_radix(t, 16).ok()
            } else {
                None
            }
        }) {
            Some(v) => {
                self.i += 4;
                Ok(v)
            }
            None => {
                // json's C scanner names the 'u' of the escape
                self.i -= 1;
                self.fail("Invalid \\uXXXX escape")
            }
        }
    }

    fn string(&mut self) -> Result<String, ParseError> {
        let start = self.i;
        self.i += 1;
        let mut out = String::new();
        loop {
            let Some(&c) = self.s.get(self.i) else {
                self.i = start;
                return self.fail("Unterminated string starting at");
            };
            match c {
                b'"' => {
                    self.i += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.i += 1;
                    let e = self.s.get(self.i).copied();
                    self.i += 1;
                    match e {
                        None => {
                            self.i = start;
                            return self.fail("Unterminated string starting at");
                        }
                        Some(b'"') => out.push('"'),
                        Some(b'\\') => out.push('\\'),
                        Some(b'/') => out.push('/'),
                        Some(b'b') => out.push('\u{8}'),
                        Some(b'f') => out.push('\u{c}'),
                        Some(b'n') => out.push('\n'),
                        Some(b'r') => out.push('\r'),
                        Some(b't') => out.push('\t'),
                        Some(b'u') => {
                            let mut u = self.hex4()?;
                            if (0xD800..0xDC00).contains(&u) && self.s[self.i..].starts_with(b"\\u") {
                                let save = self.i;
                                self.i += 2;
                                let lo = self.hex4()?;
                                if (0xDC00..0xE000).contains(&lo) {
                                    u = 0x10000 + ((u - 0xD800) << 10) + (lo - 0xDC00);
                                } else {
                                    self.i = save;
                                }
                            }
                            match char::from_u32(u) {
                                Some(ch) => out.push(ch),
                                None => {
                                    out.push('\u{fffd}');
                                    self.lone = true;
                                }
                            }
                        }
                        _ => {
                            // json's C scanner names the backslash
                            self.i -= 2;
                            return self.fail("Invalid \\escape");
                        }
                    }
                }
                c if c < 0x20 => return self.fail("Invalid control character at"),
                _ => {
                    // copy one UTF-8 character (the input is a &str, so it is valid UTF-8)
                    let len = match c {
                        0x00..=0x7f => 1,
                        0xc0..=0xdf => 2,
                        0xe0..=0xef => 3,
                        _ => 4,
                    };
                    out.push_str(std::str::from_utf8(&self.s[self.i..self.i + len]).unwrap());
                    self.i += len;
                }
            }
        }
    }

    fn number(&mut self) -> Result<Json, ParseError> {
        let start = self.i;
        let s = self.s;
        let mut j = self.i;
        if s.get(j) == Some(&b'-') {
            j += 1;
        }
        match s.get(j) {
            Some(b'0') => j += 1,
            Some(b'1'..=b'9') => {
                while matches!(s.get(j), Some(b'0'..=b'9')) {
                    j += 1;
                }
            }
            _ => return self.fail("Expecting value"),
        }
        let int_end = j;
        let mut is_float = false;
        if s.get(j) == Some(&b'.') && matches!(s.get(j + 1), Some(b'0'..=b'9')) {
            is_float = true;
            j += 1;
            while matches!(s.get(j), Some(b'0'..=b'9')) {
                j += 1;
            }
        }
        if matches!(s.get(j), Some(b'e' | b'E')) {
            let mut k = j + 1;
            if matches!(s.get(k), Some(b'+' | b'-')) {
                k += 1;
            }
            if matches!(s.get(k), Some(b'0'..=b'9')) {
                is_float = true;
                while matches!(s.get(k), Some(b'0'..=b'9')) {
                    k += 1;
                }
                j = k;
            }
        }
        self.i = j;
        let text = std::str::from_utf8(&s[start..j]).unwrap();
        if is_float {
            return Ok(Json::Float(text.parse::<f64>().unwrap()));
        }
        let t = &s[start..int_end];
        let (neg, digits) = if t[0] == b'-' { (true, &t[1..]) } else { (false, t) };
        if self.max_digits.is_some_and(|max| digits.len() > max) {
            return Err(ParseError::LongInt(digits.len()));
        }
        let digits = std::str::from_utf8(digits).unwrap();
        Ok(Json::Int(if neg && digits != "0" {
            format!("-{digits}")
        } else {
            digits.to_string()
        }))
    }
}

/// Python's `int(s)` in base 10 for a str: ASCII whitespace around (space, \t, \n, \x0b, \x0c, \r), an optional sign,
/// digits with single underscores between them. Ok(None) when the value is valid but does not fit an i64; Err with
/// Python's message when it is not an integer literal.
pub fn py_int(s: &str) -> Result<Option<i64>, String> {
    let (neg, digits) = py_int_digits(s)?;
    let mut v: Option<i64> = Some(0);
    for c in digits.bytes() {
        let d = (c - b'0') as i64;
        v = v
            .and_then(|x| x.checked_mul(10))
            .and_then(|x| if neg { x.checked_sub(d) } else { x.checked_add(d) });
    }
    Ok(v)
}

/// Python's `int(s)` as an integer of any size.
pub fn py_int_big(s: &str) -> Result<crate::bigint::BigInt, String> {
    let (neg, digits) = py_int_digits(s)?;
    Ok(crate::bigint::BigInt::from_decimal(neg, &digits))
}

/// The sign and the decimal digits (underscores removed) of a literal that Python's `int()` accepts, or its message.
fn py_int_digits(s: &str) -> Result<(bool, String), String> {
    let bad = || format!("invalid literal for int() with base 10: {}", py_str_repr(s));
    let t = s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\x0b' | '\x0c' | '\r'));
    let (neg, body) = match t.as_bytes().first() {
        Some(b'-') => (true, &t[1..]),
        Some(b'+') => (false, &t[1..]),
        _ => (false, t),
    };
    let b = body.as_bytes();
    if b.is_empty() || !b[0].is_ascii_digit() || !b[b.len() - 1].is_ascii_digit() {
        return Err(bad());
    }
    let mut digits = String::with_capacity(b.len());
    let mut prev_us = false;
    for &c in b {
        if c == b'_' {
            if prev_us {
                return Err(bad());
            }
            prev_us = true;
            continue;
        }
        prev_us = false;
        if !c.is_ascii_digit() {
            return Err(bad());
        }
        digits.push(c as char);
    }
    Ok((neg, digits))
}

/// Python's `json.dumps(v, ensure_ascii=False, indent=indent)`: as `dumps` (keys in their order), each item of a
/// non-empty array or object on its own line, `indent` more spaces per level, ", " never written, ": " after a key.
pub fn dumps_indent(v: &Json, indent: usize) -> String {
    fn go(v: &Json, indent: usize, level: usize, out: &mut String) {
        let pad = |n: usize| " ".repeat(indent * n);
        match v {
            Json::Arr(items) if !items.is_empty() => {
                out.push_str("[\n");
                for (k, x) in items.iter().enumerate() {
                    if k > 0 {
                        out.push_str(",\n");
                    }
                    out.push_str(&pad(level + 1));
                    go(x, indent, level + 1, out);
                }
                out.push('\n');
                out.push_str(&pad(level));
                out.push(']');
            }
            Json::Obj(kv) if !kv.is_empty() => {
                out.push_str("{\n");
                for (k, (key, x)) in kv.iter().enumerate() {
                    if k > 0 {
                        out.push_str(",\n");
                    }
                    out.push_str(&pad(level + 1));
                    out.push_str(&dumps(&Json::Str(key.clone()), false));
                    out.push_str(": ");
                    go(x, indent, level + 1, out);
                }
                out.push('\n');
                out.push_str(&pad(level));
                out.push('}');
            }
            other => out.push_str(&dumps(other, false)),
        }
    }
    let mut out = String::new();
    go(v, indent, 0, &mut out);
    out
}

/// Python's `==` between two values `json.loads` gave: objects equal as dicts (key order ignored), arrays item by
/// item, numbers by value whatever their type (1 == 1.0, True == 1), strings by text.
pub fn py_eq(a: &Json, b: &Json) -> bool {
    /// A number as Python compares it: an integer exactly (when it fits in 128 bits) or a float.
    enum Num {
        I(i128),
        F(f64),
        Big(String),
    }
    fn num(v: &Json) -> Option<Num> {
        match v {
            Json::Bool(x) => Some(Num::I(*x as i128)),
            Json::Int(t) => Some(t.parse::<i128>().map(Num::I).unwrap_or_else(|_| Num::Big(t.clone()))),
            Json::Float(x) => Some(Num::F(*x)),
            _ => None,
        }
    }
    fn int_float(i: i128, f: f64) -> bool {
        // exact: the float must be a whole number in range, and equal as integers
        f.is_finite() && f.fract() == 0.0 && f.abs() < 1.7e38 && (f as i128) == i
    }
    if let (Some(x), Some(y)) = (num(a), num(b)) {
        return match (x, y) {
            (Num::I(p), Num::I(q)) => p == q,
            (Num::F(p), Num::F(q)) => p == q,
            (Num::I(p), Num::F(q)) | (Num::F(q), Num::I(p)) => int_float(p, q),
            (Num::Big(p), Num::Big(q)) => p == q,
            // an integer beyond 128 bits is never equal to one within, and a float that large is not compared here
            _ => false,
        };
    }
    match (a, b) {
        (Json::Null, Json::Null) => true,
        (Json::Str(p), Json::Str(q)) => p == q,
        (Json::Arr(p), Json::Arr(q)) => p.len() == q.len() && p.iter().zip(q).all(|(x, y)| py_eq(x, y)),
        (Json::Obj(p), Json::Obj(q)) => {
            p.len() == q.len()
                && p.iter()
                    .all(|(k, x)| q.iter().find(|(kk, _)| kk == k).is_some_and(|(_, y)| py_eq(x, y)))
        }
        _ => false,
    }
}

/// Python's `json.dumps(v, ensure_ascii=ensure_ascii)` with its default separators (", " and ": "), or with
/// `separators=(",", ":")` when `compact`: keys in their order. With `ensure_ascii` every character beyond ASCII is
/// written \uxxxx (a surrogate pair beyond the BMP), as json.dumps does by default.
pub fn dumps_py(v: &Json, ensure_ascii: bool, compact: bool) -> String {
    fn string(s: &str, ascii: bool, out: &mut String) {
        let plain = dumps(&Json::Str(s.to_string()), false);
        if !ascii {
            out.push_str(&plain);
            return;
        }
        for c in plain.chars() {
            if (c as u32) < 0x80 {
                out.push(c);
            } else {
                let mut buf = [0u16; 2];
                for u in c.encode_utf16(&mut buf) {
                    out.push_str(&format!("\\u{:04x}", u));
                }
            }
        }
    }
    fn go(v: &Json, ascii: bool, compact: bool, out: &mut String) {
        let (item, key) = if compact { (",", ":") } else { (", ", ": ") };
        match v {
            Json::Str(s) => string(s, ascii, out),
            Json::Arr(items) => {
                out.push('[');
                for (k, x) in items.iter().enumerate() {
                    if k > 0 {
                        out.push_str(item);
                    }
                    go(x, ascii, compact, out);
                }
                out.push(']');
            }
            Json::Obj(kv) => {
                out.push('{');
                for (k, (name, x)) in kv.iter().enumerate() {
                    if k > 0 {
                        out.push_str(item);
                    }
                    string(name, ascii, out);
                    out.push_str(key);
                    go(x, ascii, compact, out);
                }
                out.push('}');
            }
            other => out.push_str(&dumps(other, false)),
        }
    }
    let mut out = String::new();
    go(v, ensure_ascii, compact, &mut out);
    out
}
