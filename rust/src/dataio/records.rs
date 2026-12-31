//! Tables of records (CSV with a header row, JSON Lines) and raw bytes. Port of `exactfig/data/readers/records.py`.

use super::common::{parse_json, text};
use crate::fmath::py_repr;
use crate::json::Json;
use crate::pystr::{lines, py_ascii, split_ws, strip};

pub const MAX_RECORDS: usize = 200_000;
pub const MAX_COLUMNS: usize = 256;
pub const MAX_TABLE_CELLS: usize = 4_000_000;
pub const MAX_COLUMN_NAME: usize = 64;
pub const MAX_RAW: usize = 4 * 1024 * 1024;

/// Column names and rows of text cells, each row as long as `columns` (`io.Table`).
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// What `_quoted` finds in a line: its cells, or the byte position of a quote that opens a cell with no end in it.
enum Split {
    Cells(Vec<String>),
    Open(usize),
}

fn quoted(line: &str, sep: char) -> Result<Split, String> {
    let b = line.as_bytes();
    let blank = |c: u8| c == b' ' || (c == b'\t' && sep != '\t');
    let (mut out, mut i, n) = (Vec::new(), 0, b.len());
    loop {
        if out.len() >= MAX_COLUMNS {
            return Err(format!("more than {MAX_COLUMNS} cells"));
        }
        while i < n && blank(b[i]) {
            i += 1;
        }
        if i < n && b[i] == b'"' {
            let opened = i;
            let mut cell = String::new();
            i += 1;
            loop {
                let Some(j) = line[i..].find('"') else {
                    return Ok(Split::Open(opened));
                };
                cell.push_str(&line[i..i + j]);
                i += j + 1;
                if i >= n || b[i] != b'"' {
                    break;
                }
                cell.push('"');
                i += 1;
            }
            while i < n && blank(b[i]) {
                i += 1;
            }
            if i < n && b[i] != sep as u8 {
                return Err("text after the closing quote of a cell".into());
            }
            out.push(cell);
        } else {
            let j = line[i..].find(sep).map_or(n, |j| i + j);
            out.push(strip(&line[i..j]).to_string());
            i = j;
        }
        if i >= n {
            return Ok(Split::Cells(out));
        }
        i += 1;
    }
}

fn check_columns(columns: &[String], path: &str) -> Result<(), String> {
    if columns.len() > MAX_COLUMNS {
        return Err(format!(
            "{path}: {} columns is more than the limit of {MAX_COLUMNS}",
            columns.len()
        ));
    }
    for c in columns {
        if c.is_empty() || c.chars().count() > MAX_COLUMN_NAME {
            let head: String = c.chars().take(20).collect();
            return Err(format!(
                "{path}: column name {}: a name has 1 to {MAX_COLUMN_NAME} characters",
                py_ascii(&head)
            ));
        }
    }
    match columns.iter().enumerate().find(|(i, c)| columns[..*i].contains(c)) {
        Some((_, twice)) => Err(format!("{path}: two columns are named {}", py_ascii(twice))),
        None => Ok(()),
    }
}

fn check_size(rows: usize, columns: usize, path: &str) -> Result<(), String> {
    if rows > MAX_RECORDS || rows * columns > MAX_TABLE_CELLS {
        return Err(format!(
            "{path}: more than {MAX_RECORDS} records or {MAX_TABLE_CELLS} cells"
        ));
    }
    Ok(())
}

/// `io.read_table_csv`: delimited text with a header row.
pub fn read_table_csv(path: &str, raw: &[u8]) -> Result<Table, String> {
    let text = text(raw, path)?;
    let (mut columns, mut rows): (Vec<String>, Vec<Vec<String>>) = (vec![], vec![]);
    let mut sep = None;
    // the text of a record whose quoted cell is still open, the quotes after the one that opened it, its first line
    let (mut held, mut quotes, mut first): (Option<String>, usize, usize) = (None, 0, 0);
    for (n, ln) in lines(&text).enumerate() {
        let joined;
        let ln = match held.take() {
            Some(mut h) => {
                h.push('\n');
                h.push_str(ln);
                quotes += ln.matches('"').count();
                if quotes % 2 == 0 {
                    held = Some(h);
                    continue;
                }
                joined = h;
                joined.as_str()
            }
            None if strip(ln).is_empty() || ln.starts_with('#') => continue,
            None => {
                first = n + 1;
                if columns.is_empty() {
                    sep = [',', ';', '\t', '|'].into_iter().find(|s| ln.contains(*s));
                }
                ln
            }
        };
        let cells: Vec<String> = match sep {
            Some(s) if ln.contains('"') => match quoted(ln, s).map_err(|e| format!("{path}:{first}: {e}"))? {
                Split::Cells(c) => c,
                Split::Open(at) => {
                    quotes = ln[at + 1..].matches('"').count();
                    held = Some(ln.to_string());
                    continue;
                }
            },
            Some(s) => ln.split(s).map(|t| strip(t).to_string()).collect(),
            None => split_ws(ln).into_iter().map(String::from).collect(),
        };
        if columns.is_empty() {
            check_columns(&cells, path)?;
            columns = cells;
            continue;
        }
        if cells.len() != columns.len() {
            return Err(format!(
                "{path}:{first}: {} cells, the header names {} columns",
                cells.len(),
                columns.len()
            ));
        }
        rows.push(cells);
        check_size(rows.len(), columns.len(), path)?;
    }
    if held.is_some() {
        return Err(format!("{path}:{first}: a quoted cell is never closed"));
    }
    if rows.is_empty() {
        return Err(format!("{path}: a table needs a header row and at least one record"));
    }
    Ok(Table { columns, rows })
}

/// `io.read_table_jsonl`: one flat object per line, the columns in the order in which the keys first appear.
pub fn read_table_jsonl(path: &str, raw: &[u8]) -> Result<Table, String> {
    let text = text(raw, path)?;
    let mut columns: Vec<String> = vec![];
    let mut records: Vec<Vec<(usize, String)>> = vec![];
    for (n, ln) in lines(&text).enumerate() {
        if strip(ln).is_empty() {
            continue;
        }
        let at = format!("{path}:{}", n + 1);
        let Json::Obj(kv) = parse_json(ln, &at)? else {
            return Err(format!("{at}: a record is a JSON object"));
        };
        let mut rec = Vec::with_capacity(kv.len());
        for (k, v) in kv {
            let c = match columns.iter().position(|c| *c == k) {
                Some(c) => c,
                None => {
                    columns.push(k.clone());
                    check_columns(&columns, path)?;
                    columns.len() - 1
                }
            };
            let cell = match v {
                Json::Null => String::new(),
                Json::Bool(b) => b.to_string(),
                Json::Int(t) if t == "-0" => "0".into(),
                Json::Int(t) => t,
                Json::Float(x) => py_repr(x),
                Json::Str(s) => s,
                _ => {
                    return Err(format!(
                        "{at}: {} holds a list or an object: a record is flat",
                        py_ascii(&k)
                    ))
                }
            };
            rec.push((c, cell));
        }
        records.push(rec);
        check_size(records.len(), columns.len(), path)?;
    }
    if records.is_empty() || columns.is_empty() {
        return Err(format!("{path}: no records"));
    }
    let rows = records
        .into_iter()
        .map(|rec| {
            let mut row = vec![String::new(); columns.len()];
            for (c, cell) in rec {
                row[c] = cell;
            }
            row
        })
        .collect();
    Ok(Table { columns, rows })
}

/// `io.read_raw`: the bytes of a file, 1 to MAX_RAW of them.
pub fn read_raw(path: &str, raw: &[u8]) -> Result<Vec<u8>, String> {
    if raw.is_empty() || raw.len() > MAX_RAW {
        return Err(format!("{path}: {} bytes; 1 to {MAX_RAW} can be drawn", raw.len()));
    }
    Ok(raw.to_vec())
}
