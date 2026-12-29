//! Structured diagnostics: file, line, column, source line, caret span,
//! error code, message and optional help.
//!
//! The lexer, parser and type checker return plain error strings that often
//! start with `line N: `. This module turns such a string (plus the source
//! text and the file name) into a `Diagnostic` that the CLI can render as a
//! readable multi-line block or as one JSON object per error.

use crate::json::{to_json_string, Json};

#[derive(Debug, Clone, PartialEq)]
pub struct Diagnostic {
    pub file: String,
    pub line: usize,
    pub column: usize,
    pub end_column: usize,
    pub code: String,
    pub message: String,
    pub source_line: String,
    pub help: Option<String>,
}

/// Pick an error code from the message text.
pub fn classify(message: &str) -> &'static str {
    let m = message.to_ascii_lowercase();
    for kw in [
        "unknown variable",
        "unknown argument",
        "unknown method",
        "unknown function",
        "unknown attribute",
        "has no attribute",
        "no attribute",
        "cannot compare",
        "unsupported operation between",
        "unsupported argument",
        "cannot call",
        "needs a number",
        "needs two integers",
        "does not match type",
        "expects ",
        "class '",
        "attribute '",
    ] {
        if m.contains(kw) {
            return "E020";
        }
    }
    for kw in [
        "unexpected",
        "expected",
        "unterminated",
        "bad number",
        "inconsistent indentation",
        "tab indentation",
        "invalid",
        "missing",
        "unexpected character",
        "unexpected end",
        "unsupported expression starting",
        "unsupported statement starting",
    ] {
        if m.contains(kw) {
            return "E001";
        }
    }
    for kw in [
        "not supported",
        "unsupported",
        "does not support",
        "not in this subset",
        "not allowed",
        "not implemented",
        "is rejected",
    ] {
        if m.contains(kw) {
            return "E010";
        }
    }
    "E030"
}

fn help_for(message: &str, code: &str) -> Option<String> {
    let m = message.to_ascii_lowercase();
    if m.contains("unterminated") {
        return Some("close the string with a matching quote".to_string());
    }
    if m.contains("indentation") {
        return Some("indent with spaces only, one level at a time".to_string());
    }
    if m.contains("unexpected character") {
        return Some("remove the character or check for a typo".to_string());
    }
    if m.contains("does not fit in i64") {
        return Some("use a smaller integer literal; big integers are not supported yet".to_string());
    }
    if m.contains("circular local import") {
        return Some("break the import cycle between the local modules".to_string());
    }
    if m.contains("unknown variable") {
        return Some("define the variable before using it".to_string());
    }
    if code == "E010" {
        return Some("see the supported subset in README.md".to_string());
    }
    None
}

/// Find `line N:` anywhere in the error text; returns (N, rest after the colon).
fn find_line_prefix(s: &str) -> Option<(usize, &str)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i + 5 < bytes.len() {
        if &bytes[i..i + 5] == b"line " {
            let mut j = i + 5;
            let start = j;
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                j += 1;
            }
            if j > start && j < bytes.len() && bytes[j] == b':' {
                let n: usize = s[start..j].parse().unwrap_or(0);
                let mut k = j + 1;
                while k < bytes.len() && (bytes[k] == b' ' || bytes[k] == b'\t') {
                    k += 1;
                }
                return Some((n, &s[k..]));
            }
        }
        i += 1;
    }
    None
}


fn first_quoted(message: &str) -> Option<String> {
    let mchars: Vec<char> = message.chars().collect();
    let mut i = 0usize;
    while i < mchars.len() {
        let q = mchars[i];
        if q == '\'' || q == '"' {
            let start = i + 1;
            let mut j = start;
            while j < mchars.len() && mchars[j] != q {
                j += 1;
            }
            if j < mchars.len() && j > start {
                return Some(mchars[start..j].iter().collect());
            }
        }
        i += 1;
    }
    None
}

/// When the error text has no line number (type checker errors), find the
/// first quoted token of the message in the source.
fn locate_token(source: &str, message: &str) -> Option<(usize, usize, usize)> {
    let tok = first_quoted(message)?;
    for (i, line) in source.lines().enumerate() {
        if let Some(bpos) = line.find(&tok) {
            let cpos = line[..bpos].chars().count();
            let len = tok.chars().count().max(1);
            return Some((i + 1, cpos + 1, cpos + 1 + len));
        }
    }
    None
}

fn find_column(source_line: &str, message: &str) -> (usize, usize) {
    let chars: Vec<char> = source_line.chars().collect();
    let indent = chars
        .iter()
        .take_while(|c| **c == ' ' || **c == '\t')
        .count();
    // Look for the first quoted token in the message and point at it.
    let mchars: Vec<char> = message.chars().collect();
    let mut i = 0usize;
    while i < mchars.len() {
        let q = mchars[i];
        if q == '\'' || q == '"' {
            let start = i + 1;
            let mut j = start;
            while j < mchars.len() && mchars[j] != q {
                j += 1;
            }
            if j < mchars.len() && j > start {
                let tok: String = mchars[start..j].iter().collect();
                if let Some(bpos) = source_line.find(&tok) {
                    let cpos = source_line[..bpos].chars().count();
                    let len = tok.chars().count().max(1);
                    return (cpos + 1, cpos + 1 + len);
                }
            }
        }
        i += 1;
    }
    let col = indent + 1;
    (col, col + 1)
}

/// Build a diagnostic from a raw error string, the source and the file name.
pub fn from_error(raw: &str, source: &str, file: &str) -> Diagnostic {
    let mut text = raw.trim();
    while let Some(rest) = text.strip_prefix("error: ") {
        text = rest;
    }
    let mut line = 0usize;
    let mut message = text.to_string();
    if let Some((n, rest)) = find_line_prefix(text) {
        line = n;
        message = rest.to_string();
    }
    let mut found_col: Option<(usize, usize)> = None;
    if line == 0 {
        if let Some((tok_line, c, e)) = locate_token(source, &message) {
            line = tok_line;
            found_col = Some((c, e));
        }
    }
    let code = classify(&message).to_string();
    let help = help_for(&message, &code);
    let source_line = if line > 0 {
        source
            .lines()
            .nth(line - 1)
            .unwrap_or("")
            .trim_end_matches('\r')
            .to_string()
    } else {
        String::new()
    };
    let (column, end_column) = if let Some((c, e)) = found_col {
        (c, e)
    } else if line > 0 {
        find_column(&source_line, &message)
    } else {
        (1, 2)
    };
    Diagnostic {
        file: file.to_string(),
        line,
        column,
        end_column,
        code,
        message,
        source_line,
        help,
    }
}

/// Render a diagnostic as a readable multi-line block.
pub fn render(d: &Diagnostic) -> String {
    let mut out = String::new();
    out.push_str(&format!("error[{}]: {}\n", d.code, d.message));
    if d.line > 0 {
        out.push_str(&format!(
            "   --> {}:{}:{} (line {}, column {})\n",
            d.file, d.line, d.column, d.line, d.column
        ));
        let num = d.line.to_string();
        let pad = " ".repeat(num.len());
        out.push_str(&format!("{} |\n", pad));
        out.push_str(&format!(" {} | {}\n", num, d.source_line));
        let caret_start = d.column.saturating_sub(1);
        let caret_len = if d.end_column > d.column {
            d.end_column - d.column
        } else {
            1
        };
        out.push_str(&format!(
            "{} | {}{}\n",
            pad,
            " ".repeat(caret_start),
            "^".repeat(caret_len)
        ));
        out.push_str(&format!("{} |\n", pad));
    }
    if let Some(h) = &d.help {
        out.push_str(&format!("   = help: {}\n", h));
    }
    out
}

/// Render a diagnostic as one JSON object (single line).
pub fn to_json(d: &Diagnostic) -> String {
    let obj = Json::Obj(vec![
        ("file".to_string(), Json::Str(d.file.clone())),
        ("line".to_string(), Json::Num(d.line as f64)),
        ("column".to_string(), Json::Num(d.column as f64)),
        ("end_column".to_string(), Json::Num(d.end_column as f64)),
        ("code".to_string(), Json::Str(d.code.clone())),
        ("message".to_string(), Json::Str(d.message.clone())),
        ("source_line".to_string(), Json::Str(d.source_line.clone())),
        (
            "help".to_string(),
            match &d.help {
                Some(h) => Json::Str(h.clone()),
                None => Json::Null,
            },
        ),
    ]);
    to_json_string(&obj)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_line_and_renders_caret() {
        let src = "x = 1\ny = (2 +\n";
        let d = from_error("line 2: expected ')'", src, "main.py");
        assert_eq!(d.line, 2);
        assert_eq!(d.code, "E001");
        let text = render(&d);
        assert!(text.contains("error[E001]"), "got: {}", text);
        assert!(text.contains("main.py:2:"), "got: {}", text);
        assert!(text.contains("y = (2 +"), "got: {}", text);
        assert!(text.contains("^"), "got: {}", text);
    }

    #[test]
    fn json_has_required_fields() {
        let src = "import numpy\n";
        let d = from_error("line 1: unsupported import 'numpy'", src, "a.py");
        assert_eq!(d.code, "E010");
        let j = to_json(&d);
        assert!(j.contains("\"line\":1"), "got: {}", j);
        assert!(j.contains("\"column\":8"), "got: {}", j);
        assert!(j.contains("\"code\":\"E010\""), "got: {}", j);
        assert!(j.contains("\"help\":"), "got: {}", j);
    }

    #[test]
    fn no_line_still_reports_code() {
        let d = from_error("circular local import involving 'a'", "", "a.py");
        assert_eq!(d.line, 0);
        assert_eq!(d.code, "E030");
        let text = render(&d);
        assert!(text.contains("error[E030]"), "got: {}", text);
    }
}
