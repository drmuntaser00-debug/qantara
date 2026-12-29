//! Structured diagnostics: file, line, column, source line, caret span,
//! error code, message, optional help and notes.
//!
//! The lexer, parser, symbol table and type checker return plain error
//! strings. Newer errors start with `line N:C: ` (1-based line and column);
//! older ones start with `line N: `. This module turns such a string (plus
//! the source text and the file name) into a `Diagnostic` that the CLI can
//! render as a readable multi-line block or as one JSON object per error.

use crate::json::{to_json_string, Json};
use crate::types::{SUPPORTED_MODULES, SUPPORTED_MODULES_TEXT};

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
    pub notes: Vec<String>,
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
        "changes type",
        "has type",
        "type mismatch",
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

fn levenshtein(a: &str, b: &str) -> usize {
    let aa: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=bb.len()).collect();
    let mut cur: Vec<usize> = vec![0; bb.len() + 1];
    for i in 1..=aa.len() {
        cur[0] = i;
        for j in 1..=bb.len() {
            let cost = if aa[i - 1] == bb[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[bb.len()]
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_keyword(w: &str) -> bool {
    matches!(
        w,
        "if" | "elif"
            | "else"
            | "while"
            | "for"
            | "in"
            | "def"
            | "return"
            | "pass"
            | "break"
            | "continue"
            | "and"
            | "or"
            | "not"
            | "True"
            | "False"
            | "None"
            | "class"
            | "import"
            | "from"
            | "as"
            | "try"
            | "except"
            | "with"
            | "lambda"
            | "global"
            | "nonlocal"
            | "is"
            | "yield"
            | "raise"
            | "assert"
            | "finally"
            | "print"
            | "len"
            | "range"
            | "str"
            | "int"
            | "float"
            | "bool"
            | "list"
            | "dict"
            | "set"
            | "tuple"
    )
}

/// Identifiers that appear as definitions (`name = ...`, `def name`, params).
fn source_identifiers(source: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in source.lines() {
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0usize;
        while i < chars.len() {
            if chars[i].is_alphabetic() || chars[i] == '_' {
                let start = i;
                while i < chars.len() && is_ident_char(chars[i]) {
                    i += 1;
                }
                let word: String = chars[start..i].iter().collect();
                if word.len() > 1 && !is_keyword(&word) && !out.contains(&word) {
                    out.push(word);
                }
            } else {
                i += 1;
            }
        }
    }
    out
}

fn did_you_mean(token: &str, source: &str) -> Option<String> {
    if token.is_empty() {
        return None;
    }
    let mut best: Option<(usize, String)> = None;
    for cand in source_identifiers(source) {
        if cand == token {
            continue;
        }
        let d = levenshtein(token, &cand);
        let max_d = if token.len() <= 4 { 2 } else { 3 };
        if d <= max_d {
            let better = match &best {
                Some((bd, bn)) => d < *bd || (d == *bd && cand < *bn),
                None => true,
            };
            if better {
                best = Some((d, cand));
            }
        }
    }
    best.map(|(_, s)| s)
}

fn did_you_mean_module(token: &str) -> Option<&'static str> {
    let mut best: Option<(usize, &'static str)> = None;
    for cand in SUPPORTED_MODULES {
        let d = levenshtein(token, cand);
        if d <= 3 {
            let better = match best {
                Some((bd, _)) => d < bd,
                None => true,
            };
            if better {
                best = Some((d, cand));
            }
        }
    }
    best.map(|(_, s)| s)
}

fn help_for(message: &str, code: &str, source: &str) -> Option<String> {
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
        if let Some(tok) = first_quoted(message) {
            if let Some(s) = did_you_mean(&tok, source) {
                return Some(format!(
                    "did you mean '{}'? define variables before using them",
                    s
                ));
            }
        }
        return Some("define the variable before using it".to_string());
    }
    if m.contains("unknown function") {
        if let Some(tok) = first_quoted(message) {
            if let Some(s) = did_you_mean(&tok, source) {
                return Some(format!(
                    "did you mean '{}'? check the function name or define it first",
                    s
                ));
            }
        }
        return Some("define the function before calling it, or check the spelling".to_string());
    }
    if m.contains("unsupported import") || m.contains("unknown module") {
        if let Some(tok) = first_quoted(message) {
            if let Some(module) = did_you_mean_module(&tok) {
                return Some(format!(
                    "did you mean module '{}'? supported modules: {}",
                    module, SUPPORTED_MODULES_TEXT
                ));
            }
        }
        return Some(format!("supported modules: {}", SUPPORTED_MODULES_TEXT));
    }
    if m.contains("decorator @") {
        return Some("use @staticmethod, @property, @dataclass or @lru_cache".to_string());
    }
    if m.contains("changes type")
        || m.contains("has type")
        || m.contains("cannot compare")
        || m.contains("does not match type")
        || m.contains("unsupported operation between")
        || m.contains("type mismatch")
    {
        return Some(
            "the two incompatible types are shown in the message; convert one side explicitly"
                .to_string(),
        );
    }
    if code == "E010" {
        return Some("see the supported subset in README.md".to_string());
    }
    None
}

/// Find `line N:` or `line N:C:` anywhere in the error text.
/// Returns (N, optional column, rest after the prefix).
fn find_line_prefix(s: &str) -> Option<(usize, Option<usize>, &str)> {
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
                let mut col: Option<usize> = None;
                let cstart = k;
                while k < bytes.len() && bytes[k].is_ascii_digit() {
                    k += 1;
                }
                if k > cstart && k < bytes.len() && bytes[k] == b':' {
                    col = s[cstart..k].parse().ok();
                    k += 1;
                } else {
                    k = j + 1;
                }
                while k < bytes.len() && (bytes[k] == b' ' || bytes[k] == b'\t') {
                    k += 1;
                }
                return Some((n, col, &s[k..]));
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

fn is_definition_line(line: &str, tok: &str) -> bool {
    let trimmed = line.trim_start();
    if let Some(rest) = trimmed.strip_prefix("def ") {
        return rest.trim_start().starts_with(tok);
    }
    if let Some(rest) = trimmed.strip_prefix("class ") {
        return rest.trim_start().starts_with(tok);
    }
    if let Some(rest) = trimmed.strip_prefix(tok) {
        let r = rest.trim_start();
        if r.starts_with('=') && !r.starts_with("==") {
            return true;
        }
    }
    false
}

fn find_word_occurrences(source: &str, tok: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    if tok.is_empty() {
        return out;
    }
    for (i, line) in source.lines().enumerate() {
        let chars: Vec<char> = line.chars().collect();
        let tchars: Vec<char> = tok.chars().collect();
        let mut pos = 0usize;
        while pos + tchars.len() <= chars.len() {
            if chars[pos..pos + tchars.len()] == tchars[..] {
                let before_ok = pos == 0 || !is_ident_char(chars[pos - 1]);
                let after = pos + tchars.len();
                let after_ok = after >= chars.len() || !is_ident_char(chars[after]);
                if before_ok && after_ok {
                    out.push((i + 1, pos + 1, line.to_string()));
                }
                pos += tchars.len().max(1);
            } else {
                pos += 1;
            }
        }
    }
    out
}

/// Locate the quoted token of a semantic error in the source.
/// Returns (line, column, end_column).
fn locate_token(source: &str, message: &str) -> Option<(usize, usize, usize)> {
    let tok = first_quoted(message)?;
    let occ = find_word_occurrences(source, &tok);
    if occ.is_empty() {
        // Fall back to a plain substring search (strings, dotted names).
        for (i, line) in source.lines().enumerate() {
            if let Some(bpos) = line.find(&tok) {
                let cpos = line[..bpos].chars().count();
                let len = tok.chars().count().max(1);
                return Some((i + 1, cpos + 1, cpos + 1 + len));
            }
        }
        return None;
    }
    let m = message.to_ascii_lowercase();
    let chosen = if m.contains("changes type") {
        occ.last()
    } else {
        occ.iter()
            .rev()
            .find(|(_, _, line)| !is_definition_line(line, &tok))
            .or_else(|| occ.last())
    }?;
    let len = tok.chars().count().max(1);
    Some((chosen.0, chosen.1, chosen.1 + len))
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

fn token_len_at(source_line: &str, col: usize) -> usize {
    let chars: Vec<char> = source_line.chars().collect();
    if col == 0 || col > chars.len() {
        return 1;
    }
    let mut i = col - 1;
    let first = chars[i];
    if !is_ident_char(first) {
        return 1;
    }
    let start = i;
    while i < chars.len() && is_ident_char(chars[i]) {
        i += 1;
    }
    (i - start).max(1)
}

/// Make Rust `Ty` debug names readable in error messages.
fn humanize_types(message: &str) -> String {
    let chars: Vec<char> = message.chars().collect();
    let mut out = String::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_alphabetic() || chars[i] == '_' {
            let start = i;
            while i < chars.len() && is_ident_char(chars[i]) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let mapped = match word.as_str() {
                "Int" => "int",
                "Float" => "float",
                "Str" => "str",
                "Bool" => "bool",
                "Unit" => "None",
                "List" => "list",
                "Dict" => "dict",
                "DefaultDict" => "dict",
                "Set" => "set",
                "Tuple" => "tuple",
                "Deque" => "deque",
                "Counter" => "Counter",
                _ => word.as_str(),
            };
            out.push_str(mapped);
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }
    out
}

/// Build a diagnostic from a raw error string, the source and the file name.
pub fn from_error(raw: &str, source: &str, file: &str) -> Diagnostic {
    let mut text = raw.trim();
    while let Some(rest) = text.strip_prefix("error: ") {
        text = rest;
    }
    let mut line = 0usize;
    let mut explicit_col: Option<usize> = None;
    let mut message_raw = text.to_string();
    if let Some((n, c, rest)) = find_line_prefix(text) {
        line = n;
        explicit_col = c;
        message_raw = rest.to_string();
    }
    let mut found_col: Option<(usize, usize)> = None;
    if line == 0 {
        if let Some((tok_line, c, e)) = locate_token(source, &message_raw) {
            line = tok_line;
            found_col = Some((c, e));
        }
    }
    let code = classify(&message_raw).to_string();
    let help = help_for(&message_raw, &code, source);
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
    let (column, end_column) = if let Some(c) = explicit_col {
        let len = token_len_at(&source_line, c);
        (c, c + len)
    } else if let Some((c, e)) = found_col {
        (c, e)
    } else if line > 0 {
        find_column(&source_line, &message_raw)
    } else {
        (1, 2)
    };
    let message = humanize_types(&message_raw);
    let mut notes: Vec<String> = Vec::new();
    if line > 0
        && (message_raw.contains(" has type")
            || message_raw.contains("changes type")
            || message_raw.contains("cannot compare")
            || message_raw.contains("does not match type")
            || message_raw.contains("unsupported operation between")
            || message_raw.contains("type mismatch"))
    {
        notes.push(format!(
            "expression at {}:{}:{}",
            file, line, column
        ));
    }
    if message_raw.to_ascii_lowercase().contains("unknown variable") {
        if let Some(tok) = first_quoted(&message_raw) {
            if let Some(s) = did_you_mean(&tok, source) {
                notes.push(format!("closest name in scope: '{}'", s));
            }
        }
    }
    Diagnostic {
        file: file.to_string(),
        line,
        column,
        end_column,
        code,
        message,
        source_line,
        help,
        notes,
    }
}

fn caret_string(d: &Diagnostic) -> String {
    let start = d.column.saturating_sub(1);
    let len = if d.end_column > d.column {
        d.end_column - d.column
    } else {
        1
    };
    format!("{}{}", " ".repeat(start), "^".repeat(len))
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
        out.push_str(&format!("{} | {}\n", pad, caret_string(d)));
        out.push_str(&format!("{} |\n", pad));
    }
    if let Some(h) = &d.help {
        out.push_str(&format!("   = help: {}\n", h));
    }
    for n in &d.notes {
        out.push_str(&format!("   = note: {}\n", n));
    }
    out
}

/// Render a diagnostic with ANSI colors (only when the caller asks for it).
pub fn render_colored(d: &Diagnostic, color: bool) -> String {
    if !color {
        return render(d);
    }
    let mut out = String::new();
    out.push_str(&format!(
        "\x1b[1;31merror[{}]\x1b[0m: \x1b[1m{}\x1b[0m\n",
        d.code, d.message
    ));
    if d.line > 0 {
        out.push_str(&format!(
            "   \x1b[36m-->\x1b[0m {}:{}:{}\n",
            d.file, d.line, d.column
        ));
        let num = d.line.to_string();
        let pad = " ".repeat(num.len());
        out.push_str(&format!("{} |\n", pad));
        out.push_str(&format!(" {} | {}\n", num, d.source_line));
        out.push_str(&format!("{} | \x1b[1;32m{}\x1b[0m\n", pad, caret_string(d)));
        out.push_str(&format!("{} |\n", pad));
    }
    if let Some(h) = &d.help {
        out.push_str(&format!("   \x1b[36m= help:\x1b[0m {}\n", h));
    }
    for n in &d.notes {
        out.push_str(&format!("   \x1b[36m= note:\x1b[0m {}\n", n));
    }
    out
}

/// Render a diagnostic as one compact line (used by --quiet).
pub fn render_compact(d: &Diagnostic) -> String {
    if d.line > 0 {
        format!(
            "{}:{}:{}: error[{}]: {}",
            d.file, d.line, d.column, d.code, d.message
        )
    } else {
        format!("error[{}]: {}", d.code, d.message)
    }
}

/// Render a diagnostic as one JSON object (single line).
pub fn to_json(d: &Diagnostic) -> String {
    let notes = Json::Arr(d.notes.iter().map(|n| Json::Str(n.clone())).collect());
    let obj = Json::Obj(vec![
        ("file".to_string(), Json::Str(d.file.clone())),
        ("line".to_string(), Json::Num(d.line as f64)),
        ("column".to_string(), Json::Num(d.column as f64)),
        ("end_column".to_string(), Json::Num(d.end_column as f64)),
        ("code".to_string(), Json::Str(d.code.clone())),
        ("message".to_string(), Json::Str(d.message.clone())),
        ("source_line".to_string(), Json::Str(d.source_line.clone())),
        ("caret".to_string(), Json::Str(caret_string(d))),
        ("notes".to_string(), notes),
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
        assert!(j.contains("\"caret\":"), "got: {}", j);
        assert!(j.contains("\"notes\":"), "got: {}", j);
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

    #[test]
    fn explicit_column_is_used() {
        let d = from_error("line 2:5: expected ')'", "x = 1\ny = (2 +\n", "a.py");
        assert_eq!(d.line, 2);
        assert_eq!(d.column, 5);
        assert!(d.end_column > d.column);
    }

    #[test]
    fn did_you_mean_for_unknown_variable() {
        let src = "total = 10\nprint(totl)\n";
        let d = from_error("unknown variable 'totl'", src, "a.py");
        let help = d.help.unwrap_or_default();
        assert!(help.contains("did you mean 'total'"), "got: {}", help);
    }
}
