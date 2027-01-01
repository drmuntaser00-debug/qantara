//! v0.52.0: shared runtime module for project mode.
//!
//! Project mode converts each Python source file into its own Rust module.
//! Before v0.52 every module embedded its own copy of the runtime helpers
//! (`QVal`, `QFlask`, `QSqlConn`, ...), so the same type had a different
//! identity in each module and cross-module calls taking or returning those
//! types could not be linked. Now the union of the helpers every module needs
//! is emitted once as `src/__qrt.rs` (all items public) and every module
//! imports it with `use crate::__qrt::*;`; all modules share one type identity.

use super::runtime2;

pub(crate) fn parts_helpers(body: &str) -> String {
    let extra_req = runtime2::extra_requirements(body);
    let mut scan_body = body.to_string();
    scan_body.push_str(&extra_req);
    let mut helpers_txt = super::helpers::select_helpers(&scan_body);
    helpers_txt.push_str(&runtime2::select_extra_helpers(body));
    helpers_txt
}

pub(crate) fn body_uses_external_http(body: &str) -> bool {
    body.contains("__qreq_")
        || body.contains("QResp")
        || body.contains("QSession")
        || body.contains("__qurlopen")
        || body.contains("QUrlResp")
}

/// Build the shared runtime module text (`src/__qrt.rs`) from every Python
/// module body in the project. The selection matches single-file codegen
/// exactly, applied to the concatenation of all module bodies, and every
/// top-level item, struct field and inherent method is made `pub` so modules
/// can use it through `use crate::__qrt::*;`.
pub fn shared_runtime(bodies: &[String]) -> String {
    let joined = bodies.join("\n");
    let helpers_txt = parts_helpers(&joined);
    let runtime = pubify_runtime(&helpers_txt);
    let mut out = String::new();
    out.push_str("#![allow(unused_mut, unused_variables, dead_code, unused_imports, non_snake_case, unreachable_patterns, unused_parens)]\n\n");
    out.push_str("use std::collections::{HashMap, BTreeSet, VecDeque};\n");
    out.push_str("use std::rc::Rc;\nuse std::cell::RefCell;\n");
    out.push_str("use std::io::Write;\n\n");
    out.push_str(&runtime);
    out
}

fn line_depths(lines: &[&str]) -> Vec<usize> {
    let mut out = Vec::with_capacity(lines.len());
    let mut depth: i32 = 0;
    let mut in_block = false;
    for line in lines {
        out.push(if depth < 0 { 0 } else { depth as usize });
        let chars: Vec<char> = line.chars().collect();
        let n = chars.len();
        let mut i = 0usize;
        while i < n {
            let c = chars[i];
            if in_block {
                if c == '*' && i + 1 < n && chars[i + 1] == '/' {
                    in_block = false;
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if c == '/' && i + 1 < n && chars[i + 1] == '/' {
                break;
            }
            if c == '/' && i + 1 < n && chars[i + 1] == '*' {
                in_block = true;
                i += 2;
                continue;
            }
            if c == '"' {
                i += 1;
                while i < n {
                    if chars[i] == '\\' {
                        i += 2;
                        continue;
                    }
                    if chars[i] == '"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            if c == 'r' && (i == 0 || !(chars[i - 1].is_alphanumeric() || chars[i - 1] == '_')) {
                let mut j = i + 1;
                let mut hashes = 0usize;
                while j < n && chars[j] == '#' {
                    hashes += 1;
                    j += 1;
                }
                if j < n && chars[j] == '"' {
                    let mut close = String::from('"');
                    for _ in 0..hashes {
                        close.push('#');
                    }
                    let rest: String = chars[j + 1..].iter().collect();
                    if let Some(pos) = rest.find(close.as_str()) {
                        i = j + 1 + rest[..pos].chars().count() + close.chars().count();
                    } else {
                        i = n;
                    }
                    continue;
                }
            }
            if c == '\'' {
                if i + 2 < n && chars[i + 2] == '\'' && chars[i + 1] != '\\' {
                    i += 3;
                    continue;
                }
                if i + 1 < n && chars[i + 1] == '\\' {
                    let mut k = i + 2;
                    let lim = (i + 12).min(n);
                    while k < lim && chars[k] != '\'' {
                        k += 1;
                    }
                    if k < n && chars[k] == '\'' {
                        i = k + 1;
                        continue;
                    }
                }
                i += 1;
                continue;
            }
            if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
            }
            i += 1;
        }
    }
    out
}

fn with_pub(line: &str, indent: usize) -> String {
    let mut out = String::with_capacity(line.len() + 4);
    out.push_str(&line[..indent]);
    if !line[indent..].starts_with("pub ") {
        out.push_str("pub ");
    }
    out.push_str(&line[indent..]);
    out
}

fn pubify_inline_fns(line: &str) -> String {
    let bytes = line.as_bytes();
    let mut out = String::with_capacity(line.len() + 16);
    let mut i = 0usize;
    while i < bytes.len() {
        if line[i..].starts_with("fn ")
            && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
        {
            let mut j = i;
            while j > 0 && bytes[j - 1] == b' ' {
                j -= 1;
            }
            let end = j;
            while j > 0 && (bytes[j - 1].is_ascii_alphanumeric() || bytes[j - 1] == b'_') {
                j -= 1;
            }
            let prev = &line[j..end];
            if prev == "pub" {
                out.push_str("fn ");
            } else {
                out.push_str("pub fn ");
            }
            i += 3;
            continue;
        }
        let ch = line[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn pubify_struct_inline(line: &str) -> String {
    let brace = match line.find('{') {
        Some(b) => b,
        None => return line.to_string(),
    };
    let close = match line.rfind('}') {
        Some(c) if c > brace => c,
        _ => return line.to_string(),
    };
    let head = &line[..brace + 1];
    let fields = &line[brace + 1..close];
    let tail = &line[close..];
    let mut parts: Vec<String> = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in fields.chars() {
        match ch {
            '<' | '(' | '[' | '{' => {
                depth += 1;
                cur.push(ch);
            }
            '>' | ')' | ']' | '}' => {
                depth -= 1;
                cur.push(ch);
            }
            ',' if depth == 0 => {
                parts.push(cur.clone());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    let mut out_parts: Vec<String> = Vec::new();
    for p in parts {
        let t = p.trim();
        if t.is_empty() {
            continue;
        }
        if t.starts_with("pub ") {
            out_parts.push(t.to_string());
        } else {
            out_parts.push(format!("pub {}", t));
        }
    }
    if out_parts.is_empty() {
        return line.to_string();
    }
    format!("{} {} {}", head, out_parts.join(", "), tail)
}

fn pubify_runtime(text: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let depths = line_depths(&lines);
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut in_impl = false;
    let mut in_struct = false;
    for (idx, line) in lines.iter().enumerate() {
        let d = depths[idx];
        let trimmed = line.trim_start();
        let indent = line.len() - trimmed.len();
        if (in_impl || in_struct) && d == 1 && trimmed.starts_with('}') {
            in_impl = false;
            in_struct = false;
            out.push(line.to_string());
            continue;
        }
        if d == 0 && trimmed.starts_with('}') {
            in_impl = false;
            in_struct = false;
            out.push(line.to_string());
            continue;
        }
        if d == 0 && (trimmed.starts_with("impl ") || trimmed.starts_with("impl<")) {
            let header = trimmed.split('{').next().unwrap_or(trimmed);
            let inherent = !header.contains(" for ");
            if trimmed.contains('{') && trimmed.contains('}') {
                if inherent {
                    out.push(pubify_inline_fns(line));
                } else {
                    out.push(line.to_string());
                }
            } else {
                if inherent {
                    in_impl = true;
                }
                out.push(line.to_string());
            }
            continue;
        }
        if d == 0 && (trimmed.starts_with("struct ") || trimmed.starts_with("pub struct ")) {
            let has_brace = trimmed.contains('{');
            let has_close = trimmed.contains('}');
            if has_brace && has_close {
                let with_p = with_pub(line, indent);
                out.push(pubify_struct_inline(&with_p));
            } else {
                if has_brace {
                    in_struct = true;
                }
                out.push(with_pub(line, indent));
            }
            continue;
        }
        if d == 0
            && [
                "enum ", "union ", "trait ", "type ", "const ", "static ", "fn ",
            ]
            .iter()
            .any(|k| trimmed.starts_with(k))
        {
            out.push(with_pub(line, indent));
            continue;
        }
        if in_struct && d == 1 {
            let t = trimmed.trim();
            if !t.is_empty()
                && !t.starts_with("//")
                && !t.starts_with("pub ")
                && !t.starts_with("#[")
                && t.contains(':')
            {
                out.push(with_pub(line, indent));
                continue;
            }
        }
        if in_impl && d == 1 {
            let t = trimmed.trim();
            if ["fn ", "const ", "static ", "type "]
                .iter()
                .any(|k| t.starts_with(k))
                && !t.starts_with("pub ")
            {
                out.push(with_pub(line, indent));
                continue;
            }
        }
        out.push(line.to_string());
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pubify_makes_types_fields_and_inherent_methods_public() {
        let src = "#[derive(Clone)]\nstruct Foo { a: i64, b: Vec<(i64, i64)> }\nimpl Foo {\n    fn new() -> Foo { Foo { a: 0, b: Vec::new() } }\n}\nimpl QRepr for Foo { fn qrepr(&self) -> String { String::new() } }\nfn free() -> i64 { 1 }\n";
        let out = pubify_runtime(src);
        assert!(
            out.contains("pub struct Foo { pub a: i64, pub b: Vec<(i64, i64)> }"),
            "{}",
            out
        );
        assert!(out.contains("    pub fn new() -> Foo"), "{}", out);
        assert!(out.contains("impl QRepr for Foo { fn qrepr"), "{}", out);
        assert!(out.contains("pub fn free()"), "{}", out);
    }

    #[test]
    fn shared_runtime_pulls_qval_once() {
        let bodies = vec![
            "fn main() { let x: QVal = qint(1); print!(\"{}\", __qval_str(&x)); }".to_string(),
            "fn helper() -> QFlask { __qflask_new() }".to_string(),
        ];
        let rt = shared_runtime(&bodies);
        assert_eq!(rt.matches("pub enum QVal").count(), 1, "{}", rt);
        assert!(rt.contains("pub struct QFlask"), "{}", rt);
        assert!(rt.contains("pub fn __qflask_new"), "{}", rt);
    }
}
