//! Project mode (v0.31.0): convert a mixed-language project directory into a
//! single Cargo crate.
//!
//! `qantara build <dir> -o <outdir>` (alias: `qantara project <dir>`) walks
//! `<dir>`, converts every supported source file (`.py`, `.js`/`.mjs`,
//! `.ts`/`.mts`, `.go`) with the existing frontends into its own Rust module
//! (`src/<lang>/<module>.rs`), and writes a `Cargo.toml`, a `src/main.rs`
//! that calls each module's entry point, and a `report.json` with per-file
//! status. Unsupported files are listed as skipped with a reason.
//!
//! Cross-language calls are not generated yet (v0.31): every module is an
//! independent translation of one source file, but they all live in one
//! std-only crate that compiles with `cargo build`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::Options;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Py,
    Js,
    Ts,
    Go,
}

impl Lang {
    /// Directory name under `src/` for this language.
    pub fn dir(self) -> &'static str {
        match self {
            Lang::Py => "py",
            Lang::Js => "js",
            Lang::Ts => "ts",
            Lang::Go => "go",
        }
    }
}

/// Directories that are never walked in project mode.
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "build",
    "dist",
    "__pycache__",
    ".venv",
    "venv",
    "vendor",
    "testdata",
    "fixtures",
    "fixtures_js",
    "fixtures_ts",
    "fixtures_go",
    "coverage",
    ".tox",
    ".idea",
    ".vscode",
    ".next",
    "site-packages",
    ".mypy_cache",
    ".pytest_cache",
    ".cache",
    "qantara_out",
];

/// Extensions of other programming languages: reported as
/// `unsupported language (.ext)`.
const UNSUPPORTED_LANG_EXTS: &[&str] = &[
    "dart", "html", "htm", "css", "scss", "sass", "less", "java", "rb", "rs", "cs", "php",
    "swift", "kt", "kts", "c", "cc", "cpp", "cxx", "h", "hpp", "lua", "sh", "bash", "zsh",
    "sql", "xml", "vue", "svelte", "pl", "r", "scala", "ex", "exs", "erl", "hs", "clj", "zig",
    "nim", "groovy",
];

/// Classify a file by extension. `None` means the file is reported as skipped.
pub fn lang_of(path: &Path) -> Option<Lang> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "py" => Some(Lang::Py),
        "js" | "mjs" => Some(Lang::Js),
        "ts" | "mts" => Some(Lang::Ts),
        "go" => Some(Lang::Go),
        _ => None,
    }
}

fn is_rust_keyword(s: &str) -> bool {
    matches!(
        s,
        "as" | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "async"
            | "await"
            | "try"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
            | "gen"
    ) || s == "Self"
}

/// Turn a project-relative source path into a safe Rust module identifier:
/// lowercased, non-alphanumerics become `_`, leading digits get an `m_`
/// prefix and Rust keywords get an `_m` suffix.
pub fn module_ident(rel: &str) -> String {
    let stem = Path::new(rel).with_extension("").to_string_lossy().to_string();
    let mut s = String::new();
    let mut last_us = true;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch.to_ascii_lowercase());
            last_us = false;
        } else if !last_us {
            s.push('_');
            last_us = true;
        }
    }
    let mut s = s.trim_matches('_').to_string();
    if s.is_empty() {
        s = "module".to_string();
    }
    if s.as_bytes()[0].is_ascii_digit() {
        s.insert_str(0, "m_");
    }
    if is_rust_keyword(&s) {
        s.push_str("_m");
    }
    s
}

fn skip_reason(path: &Path) -> (String, String) {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext.is_empty() {
        return (
            "unknown".to_string(),
            "unsupported file type (no extension)".to_string(),
        );
    }
    if UNSUPPORTED_LANG_EXTS.contains(&ext.as_str()) {
        (ext.clone(), format!("unsupported language (.{})", ext))
    } else {
        (ext.clone(), format!("not a source file (.{})", ext))
    }
}

fn canon(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

fn same_path(a: &Path, b: &Path) -> bool {
    a == b || canon(a) == canon(b)
}

fn walk(dir: &Path, skip_out: Option<&PathBuf>, out: &mut Vec<PathBuf>) {
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return,
    };
    let mut entries: Vec<PathBuf> = Vec::new();
    for e in rd.flatten() {
        entries.push(e.path());
    }
    entries.sort();
    for p in entries {
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let meta = match fs::symlink_metadata(&p) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            if name.starts_with('.') || SKIP_DIRS.contains(&name.as_str()) {
                continue;
            }
            if let Some(so) = skip_out {
                if same_path(&p, so) {
                    continue;
                }
            }
            walk(&p, skip_out, out);
        } else if meta.is_file() {
            out.push(p);
        }
    }
}

fn rel_string(root: &Path, p: &Path) -> String {
    let rel = p.strip_prefix(root).unwrap_or(p);
    let mut parts: Vec<String> = Vec::new();
    for c in rel.components() {
        parts.push(c.as_os_str().to_string_lossy().to_string());
    }
    parts.join("/")
}

/// Rename the top-level `fn main() {` emitted by a frontend into the public
/// module entry `pub fn __qantara_entry() {`. Returns `None` when the code has
/// no top-level `main` (the module is then kept without an entry).
fn rewrite_entry(code: &str) -> Option<String> {
    let mut out = String::with_capacity(code.len() + 16);
    let mut done = false;
    for line in code.split_inclusive('\n') {
        if !done {
            let bare = line.trim_end_matches(|c| c == '\n' || c == '\r');
            if bare == "fn main() {" {
                out.push_str("pub fn __qantara_entry() {");
                if line.ends_with('\n') {
                    out.push('\n');
                }
                done = true;
                continue;
            }
        }
        out.push_str(line);
    }
    if done {
        let out = out.replace("    std::panic::set_hook(std::boxed::Box::new(|_| {}));\n", "");
        Some(out)
    } else {
        None
    }
}

/// Decide whether a converted source file has a main-like entry point that
/// `src/main.rs` should call: Python `if __name__ == "__main__"` or a
/// top-level `main()` call, Go `func main()`, and (by definition) any JS/TS
/// file whose top-level code runs in order.
fn source_has_entry(src: &str, lang: Lang) -> bool {
    match lang {
        Lang::Py => {
            if src.contains("__name__") && src.contains("__main__") {
                return true;
            }
            src.lines().any(|l| {
                let t = l.trim_end();
                !l.starts_with(|c| c == ' ' || c == '\t')
                    && (t.starts_with("main()") || t.starts_with("main ()"))
            })
        }
        Lang::Go => src.contains("func main(") || src.contains("func main ("),
        Lang::Js | Lang::Ts => true,
    }
}

fn has_main_guard(src: &str) -> bool {
    for line in src.lines() {
        let t = line.trim_start();
        if !t.starts_with("if ") {
            continue;
        }
        let rest = &t[3..];
        if let Some(pos) = rest.find("__name__") {
            let after = &rest[pos + 8..];
            if after.contains("==") && after.contains("__main__") {
                return true;
            }
        }
    }
    false
}

fn entry_exclusion(rel: &str) -> Option<String> {
    let parts: Vec<&str> = rel.split('/').collect();
    for seg in &parts {
        if matches!(
            *seg,
            "extras" | "packaging" | "tools" | "benchmarks" | "build" | "vendor"
                | "docs" | "examples" | "scripts" | "tests" | "test"
        ) {
            return Some(format!("excluded path segment '{}'", seg));
        }
    }
    if let Some(name) = parts.last() {
        if matches!(*name, "setup.py" | "conftest.py") {
            return Some(format!("excluded entry file '{}'", name));
        }
    }
    None
}

fn decide_entry(rel: &str, lang: Lang, src: &str) -> (bool, Option<String>) {
    if let Some(why) = entry_exclusion(rel) {
        return (false, Some(why));
    }
    match lang {
        Lang::Py => {
            if has_main_guard(src) {
                return (true, None);
            }
            let fname = rel.rsplit('/').next().unwrap_or(rel);
            if matches!(fname, "main.py" | "__main__.py" | "app.py" | "cli.py") {
                return (true, None);
            }
            (
                false,
                Some(
                    "no if __name__ == \"__main__\" guard and not a main entry file (main.py/__main__.py/app.py/cli.py)"
                        .to_string(),
                ),
            )
        }
        Lang::Go => {
            if src.contains("func main(") || src.contains("func main (") {
                (true, None)
            } else {
                (false, Some("no func main()".to_string()))
            }
        }
        Lang::Js | Lang::Ts => (true, None),
    }
}

fn python_hint_calls(source: &str) -> String {
    let mut calls: Vec<String> = Vec::new();
    for line in source.lines() {
        if !line.starts_with("def ") {
            continue;
        }
        let rest = &line[4..];
        let open = match rest.find('(') {
            Some(o) => o,
            None => continue,
        };
        let name = rest[..open].trim();
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            continue;
        }
        let close = match rest.rfind(')') {
            Some(c) => c,
            None => continue,
        };
        if close <= open {
            continue;
        }
        let inside = &rest[open + 1..close];
        let mut parts: Vec<String> = Vec::new();
        let mut depth = 0i32;
        let mut cur = String::new();
        for ch in inside.chars() {
            match ch {
                '(' | '[' | '{' => {
                    depth += 1;
                    cur.push(ch);
                }
                ')' | ']' | '}' => {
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
        if parts.is_empty() {
            continue;
        }
        let mut lits: Vec<String> = Vec::new();
        let mut ok = true;
        let mut any = false;
        for part in parts {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            if p.starts_with('*') || p.starts_with('/') {
                ok = false;
                break;
            }
            let colon = match p.find(':') {
                Some(c) => c,
                None => {
                    ok = false;
                    break;
                }
            };
            let after = p[colon + 1..].trim();
            let annot = after.split('=').next().unwrap_or(after).trim();
            let lit = match annot {
                "int" => "0",
                "float" => "0.0",
                "str" => "\"\"",
                "bool" => "False",
                "list" | "List" => "[0]",
                _ => {
                    ok = false;
                    break;
                }
            };
            any = true;
            lits.push(lit.to_string());
        }
        if ok && any && !lits.is_empty() {
            calls.push(format!("    {}({})", name, lits.join(", ")));
        }
    }
    if calls.is_empty() {
        return source.to_string();
    }
    let mut out = source.to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("\nif False:\n");
    for c in calls {
        out.push_str(&c);
        out.push('\n');
    }
    out
}

fn stub_module(rel: &str, reason: &str) -> String {
    let first = reason.lines().next().unwrap_or("conversion failed");
    let msg = if first.is_empty() {
        format!("qantara: conversion failed for {}", rel)
    } else {
        format!("qantara: conversion failed for {}: {}", rel, first)
    };
    format!(
        "// Stub generated by Qantara project mode (--lenient): the source file failed to convert.\npub fn __qantara_entry() {{\n    panic!(\"{{}}\", {:?});\n}}\n",
        msg
    )
}

/// Category of an unsupported top-level import: `None` means the import is
/// ignored entirely (never recorded or counted), otherwise `"test-only"` or
/// `"third-party"`.
fn import_category(root: &str) -> Option<&'static str> {
    match root {
        "__future__" => None,
        "doctest" | "pytest" | "_pytest" | "unittest" | "timeit" | "pprint" | "hypothesis"
        | "mock" | "coverage" => Some("test-only"),
        _ => Some("third-party"),
    }
}

fn scan_third_party(source: &str, rel: &str, files: &HashSet<String>) -> Vec<(String, &'static str)> {
    let dir = match rel.rfind('/') { Some(i) => &rel[..i], None => "" };
    let local = |module: &str| -> bool {
        let parts: Vec<&str> = module.split('.').collect();
        if parts.is_empty() || parts.iter().any(|p| p.is_empty()) { return false; }
        let base = if dir.is_empty() { parts.join("/") } else { format!("{}/{}", dir, parts.join("/")) };
        files.contains(&format!("{}.py", base))
            || files.contains(&format!("{}/__init__.py", base))
            || files.contains(&format!("{}.py", parts.join("/")))
            || files.contains(&format!("{}/__init__.py", parts.join("/")))
    };
    let mut out: Vec<(String, &'static str)> = Vec::new();
    for line in source.lines() {
        let t = line.trim();
        let mut mods: Vec<String> = Vec::new();
        if let Some(rest) = t.strip_prefix("import ") {
            for part in rest.split(',') {
                let name = part.split(" as ").next().unwrap_or("").trim();
                if !name.is_empty() { mods.push(name.to_string()); }
            }
        } else if let Some(rest) = t.strip_prefix("from ") {
            let name = rest.split(" import ").next().unwrap_or("").trim();
            if !name.is_empty() { mods.push(name.to_string()); }
        } else { continue; }
        for m in mods {
            if m.starts_with('.') { continue; }
            let root = m.split('.').next().unwrap_or("").to_string();
            if root.is_empty() { continue; }
            if crate::types::SUPPORTED_MODULES.contains(&m.as_str())
                || crate::types::SUPPORTED_MODULES.contains(&root.as_str())
                || local(&m)
            { continue; }
            if let Some(cat) = import_category(&root) {
                if !out.iter().any(|(x, _)| x == &m) { out.push((m, cat)); }
            }
        }
    }
    out
}

fn crate_name_for(dir: &Path) -> String {
    let raw = dir
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            canon(dir)
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_string())
                .unwrap_or_else(|| "qantara_app".to_string())
        });
    let mut s = String::new();
    let mut last_us = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            s.push(ch.to_ascii_lowercase());
            last_us = false;
        } else if !last_us {
            s.push('_');
            last_us = true;
        }
    }
    let mut s = s.trim_matches('_').to_string();
    if s.is_empty() {
        s = "qantara_app".to_string();
    }
    if s.as_bytes()[0].is_ascii_digit() {
        s.insert_str(0, "app_");
    }
    if is_rust_keyword(&s) {
        s.push_str("_app");
    }
    s
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: String,
    pub lang: String,
    /// `converted`, `skipped` or `error`.
    pub status: String,
    pub rust_module: Option<String>,
    pub reason: Option<String>,
    /// Whether src/main.rs calls this module's entry point.
    pub entry: bool,
    /// Why this file was not selected as an entry point.
    pub entry_reason: Option<String>,
}

#[derive(Clone, Debug)]
pub struct ThirdPartyEntry {
    pub path: String,
    pub module: String,
    /// `"third-party"` or `"test-only"`.
    pub category: String,
}

#[derive(Clone, Debug)]
pub struct ProjectResult {
    pub root: String,
    pub out_dir: PathBuf,
    pub files: Vec<FileEntry>,
    pub links: Vec<crate::project_links::LinkEntry>,
    pub third_party: Vec<ThirdPartyEntry>,
    pub dependencies: Vec<String>,
    pub converted: usize,
    pub skipped: usize,
    pub errors: usize,
    pub stubs: usize,
}

fn render_report(
    root_label: &str,
    entries: &[FileEntry],
    links: &[crate::project_links::LinkEntry],
    third_party: &[ThirdPartyEntry],
    dependencies: &[String],
    converted: usize,
    skipped: usize,
    errors: usize,
    stubs: usize,
    by_lang: &BTreeMap<&'static str, usize>,
) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str(&format!("  \"root\": \"{}\",\n", json_escape(root_label)));
    s.push_str("  \"files\": [\n");
    for (i, e) in entries.iter().enumerate() {
        s.push_str("    {\n");
        s.push_str(&format!("      \"path\": \"{}\",\n", json_escape(&e.path)));
        s.push_str(&format!("      \"lang\": \"{}\",\n", json_escape(&e.lang)));
        s.push_str(&format!("      \"status\": \"{}\",\n", json_escape(&e.status)));
        match &e.rust_module {
            Some(m) => s.push_str(&format!("      \"rust_module\": \"{}\",\n", json_escape(m))),
            None => s.push_str("      \"rust_module\": null,\n"),
        }
        match &e.reason {
            Some(r) => s.push_str(&format!("      \"reason\": \"{}\",\n", json_escape(r))),
            None => s.push_str("      \"reason\": null,\n"),
        }
        s.push_str(&format!("      \"entry\": {},\n", if e.entry { "true" } else { "false" }));
        match &e.entry_reason {
            Some(r) => s.push_str(&format!("      \"entry_reason\": \"{}\"\n", json_escape(r))),
            None => s.push_str("      \"entry_reason\": null\n"),
        }
        s.push_str("    }");
        if i + 1 < entries.len() { s.push(','); }
        s.push('\n');
    }
    s.push_str("  ],\n");
    s.push_str("  \"links\": [\n");
    for (i, l) in links.iter().enumerate() {
        s.push_str("    {\n");
        s.push_str(&format!("      \"from_file\": \"{}\",\n", json_escape(&l.from_file)));
        s.push_str(&format!("      \"to_file\": \"{}\",\n", json_escape(&l.to_file)));
        s.push_str(&format!("      \"from_lang\": \"{}\",\n", json_escape(&l.from_lang)));
        s.push_str(&format!("      \"to_lang\": \"{}\",\n", json_escape(&l.to_lang)));
        s.push_str(&format!("      \"symbol\": \"{}\",\n", json_escape(&l.symbol)));
        s.push_str(&format!("      \"status\": \"{}\",\n", json_escape(&l.status)));
        match &l.reason {
            Some(r) => s.push_str(&format!("      \"reason\": \"{}\"\n", json_escape(r))),
            None => s.push_str("      \"reason\": null\n"),
        }
        s.push_str("    }");
        if i + 1 < links.len() { s.push(','); }
        s.push('\n');
    }
    s.push_str("  ],\n");
    s.push_str("  \"third_party\": [\n");
    for (i, t) in third_party.iter().enumerate() {
        let reason = if t.category == "test-only" {
            "test-only import (skipped; not needed by the translated program)"
        } else {
            "third-party library not supported"
        };
        s.push_str(&format!("    {{\"path\": \"{}\", \"module\": \"{}\", \"category\": \"{}\", \"reason\": \"{}\"}}", json_escape(&t.path), json_escape(&t.module), json_escape(&t.category), reason));
        if i + 1 < third_party.len() { s.push(','); }
        s.push('\n');
    }
    s.push_str("  ],\n");
    s.push_str("  \"dependencies\": [");
    for (i, d) in dependencies.iter().enumerate() {
        if i > 0 { s.push_str(", "); }
        s.push_str(&format!("\"{}\"", json_escape(d)));
    }
    s.push_str("],\n");
    s.push_str("  \"summary\": {\n");
    s.push_str(&format!("    \"total\": {},\n", entries.len()));
    s.push_str(&format!("    \"converted\": {},\n", converted));
    s.push_str(&format!("    \"skipped\": {},\n", skipped));
    s.push_str(&format!("    \"error\": {},\n", errors));
    s.push_str(&format!("    \"stubs\": {},\n", stubs));
    let third_only = third_party.iter().filter(|t| t.category == "third-party").count();
    let test_only = third_party.iter().filter(|t| t.category == "test-only").count();
    s.push_str(&format!("    \"third_party\": {},\n", third_only));
    s.push_str(&format!("    \"third_party_test_only\": {},\n", test_only));
    let mut parts: Vec<String> = Vec::new();
    for (k, v) in by_lang { parts.push(format!("\"{}\": {}", k, v)); }
    s.push_str(&format!("    \"by_lang\": {{{}}}\n", parts.join(", ")));
    s.push_str("  }\n");
    s.push_str("}\n");
    s
}

struct Job {
    rel: String,
    abs: PathBuf,
    lang: Lang,
    ld: &'static str,
    ident: String,
    full: String,
    source: String,
    rust: Option<String>,
    status: String,
    error: Option<String>,
    entry: bool,
    entry_reason: Option<String>,
}

enum Slot {
    Entry(FileEntry),
    Job(usize),
}

const MAIN_HEADER: &str = "// Generated by Qantara project mode (qantara build).\n";

/// Convert every supported source file under `dir` into one Cargo crate in
/// `out_dir`. Writes `Cargo.toml`, `src/main.rs`, `src/<lang>/mod.rs`,
/// `src/<lang>/<module>.rs` and `report.json`. With `lenient`, a file that
/// fails conversion gets a panicking stub module instead of an error; in
/// strict mode the report still records the error and the crate skips it.
///
/// Since v0.36.0, intra-language imports are linked: Python files importing a
/// sibling module call the generated Rust function in that module. `links` in
/// report.json records every linked or stubbed symbol.
pub fn build_project(
    dir: &Path,
    out_dir: &Path,
    opts: &Options,
    lenient: bool,
) -> Result<ProjectResult, String> {
    if !dir.is_dir() {
        return Err(format!("project directory not found: {}", dir.display()));
    }
    let out_canon = canon(out_dir);
    let mut paths: Vec<PathBuf> = Vec::new();
    walk(dir, Some(&out_canon), &mut paths);
    let mut items: Vec<(String, PathBuf)> = paths
        .into_iter()
        .map(|p| (rel_string(dir, &p), p))
        .collect();
    items.sort_by(|a, b| a.0.cmp(&b.0));
    let file_set: HashSet<String> = items.iter().map(|(rel, _)| rel.clone()).collect();

    let src_root = out_dir.join("src");
    fs::create_dir_all(&src_root)
        .map_err(|e| format!("cannot create {}: {}", src_root.display(), e))?;

    let mut used: HashMap<String, usize> = HashMap::new();
    let mut slots: Vec<Slot> = Vec::new();
    let mut jobs: Vec<Job> = Vec::new();
    let mut skipped = 0usize;
    let mut errors = 0usize;
    let mut stubs = 0usize;
    let mut third_party: Vec<ThirdPartyEntry> = Vec::new();

    for (rel, abs) in items {
        let lang = match lang_of(&abs) {
            Some(l) => l,
            None => {
                let (lname, reason) = skip_reason(&abs);
                slots.push(Slot::Entry(FileEntry {
                    path: rel,
                    lang: lname,
                    status: "skipped".to_string(),
                    rust_module: None,
                    reason: Some(reason),
                    entry: false,
                    entry_reason: None,
                }));
                skipped += 1;
                continue;
            }
        };
        let ld = lang.dir();
        let base = module_ident(&rel);
        let n = {
            let counter = used.entry(format!("{}::{}", ld, base)).or_insert(0);
            *counter += 1;
            *counter
        };
        let ident = if n == 1 { base } else { format!("{}_{}", base, n) };
        let full = format!("{}::{}", ld, ident);
        let source = match fs::read_to_string(&abs) {
            Ok(s) => s,
            Err(e) => {
                slots.push(Slot::Entry(FileEntry {
                    path: rel,
                    lang: ld.to_string(),
                    status: "error".to_string(),
                    rust_module: None,
                    reason: Some(format!("cannot read file: {}", e)),
                    entry: false,
                    entry_reason: None,
                }));
                errors += 1;
                continue;
            }
        };
        if lenient && lang == Lang::Py {
            for (m, cat) in scan_third_party(&source, &rel, &file_set) {
                if cat == "test-only" {
                    eprintln!("{}: note: test-only import '{}' skipped (not needed by the translated program)", rel, m);
                } else {
                    eprintln!("{}: warning: third-party library not supported: {} (stubbed in lenient mode)", rel, m);
                }
                third_party.push(ThirdPartyEntry { path: rel.clone(), module: m, category: cat.to_string() });
            }
        }
        let (entry, entry_reason) = decide_entry(&rel, lang, &source);
        let idx = jobs.len();
        jobs.push(Job {
            rel,
            abs,
            lang,
            ld,
            ident,
            full,
            source,
            rust: None,
            status: "error".to_string(),
            error: None,
            entry,
            entry_reason,
        });
        slots.push(Slot::Job(idx));
    }

    // Python module path -> source, for resolved `app.config.from_object("mod.Class")`.
    let py_sources: HashMap<String, String> = jobs
        .iter()
        .filter(|j| j.lang == Lang::Py)
        .map(|j| {
            let mut m = j.rel.strip_suffix(".py").unwrap_or(&j.rel).replace('/', ".");
            if m.ends_with(".__init__") {
                m.truncate(m.len() - ".__init__".len());
            }
            (m, j.source.clone())
        })
        .collect();

    // Phase 1: standalone conversion of every file. JS/TS sources get their
    // `export` markers stripped and the project link table enabled.
    for j in jobs.iter_mut() {
        let mut fopts = opts.clone();
        fopts.standalone = true;
        let mut conv_src = j.source.clone();
        if j.lang == Lang::Py {
            let mut cur_mod = j.rel.strip_suffix(".py").unwrap_or(&j.rel).replace('/', ".");
            if cur_mod.ends_with(".__init__") {
                cur_mod.truncate(cur_mod.len() - ".__init__".len());
            }
            conv_src = crate::flask_support::rewrite_from_object(&conv_src, &py_sources, &cur_mod);
            conv_src = python_hint_calls(&conv_src);
        }
        let is_js = j.lang == Lang::Js || j.lang == Lang::Ts;
        if is_js {
            conv_src = crate::project_links::js_clean_source(&j.source);
            crate::js::codegen::set_project_links(true);
        }
        let phase1_res = if j.lang == Lang::Py {
            crate::convert_py_module_opts(&conv_src, &j.abs, &fopts)
        } else {
            crate::convert_file_opts(&conv_src, &j.abs, &fopts)
        };
        if is_js {
            crate::js::codegen::set_project_links(false);
        }
        match phase1_res {
            Ok(rust) => {
                j.rust = Some(rust);
                j.status = "converted".to_string();
            }
            Err(errs) => {
                let reason = if errs.is_empty() {
                    "conversion failed".to_string()
                } else {
                    errs.join("; ")
                };
                j.error = Some(reason);
                j.status = "error".to_string();
            }
        }
    }

    // Phase 2: cross-file linking (v0.36.0). Python imports that resolve to a
    // sibling module are linked to the real Rust functions in that module.
    let mut links: Vec<crate::project_links::LinkEntry> = Vec::new();
    let mut py_deps: HashMap<String, Vec<String>> = HashMap::new();
    let js_targets: Vec<crate::project_links::JsCrossTarget> = {
        let idxs: Vec<usize> = (0..jobs.len())
            .filter(|&i| jobs[i].lang == Lang::Js || jobs[i].lang == Lang::Ts)
            .collect();
        let inputs: Vec<crate::project_links::JsFileInput> = idxs
            .iter()
            .map(|&i| crate::project_links::JsFileInput {
                rel: jobs[i].rel.clone(),
                full: jobs[i].full.clone(),
                lang: jobs[i].lang.dir().to_string(),
                source: jobs[i].source.clone(),
                rust: jobs[i].rust.clone(),
            })
            .collect();
        crate::project_links::build_js_targets(&inputs)
    };
    let mut __prev_py_linked = 0usize;
    for __round in 0..4 {
        let py_idx: Vec<usize> = (0..jobs.len())
            .filter(|&i| jobs[i].lang == Lang::Py)
            .collect();
        let inputs: Vec<crate::project_links::PyFileInput> = py_idx
            .iter()
            .map(|&i| crate::project_links::PyFileInput {
                rel: jobs[i].rel.clone(),
                abs: jobs[i].abs.clone(),
                full: jobs[i].full.clone(),
                source: jobs[i].source.clone(),
                rust: jobs[i].rust.clone(),
            })
            .collect();
        let plans = crate::project_links::plan_python(&inputs, &js_targets);
        for (k, &ji) in py_idx.iter().enumerate() {
            let plan = &plans[k];
            for w in &plan.warnings {
                eprintln!("qantara project: {}", w);
            }
            links.extend(plan.links.iter().cloned());
            py_deps.insert(jobs[ji].full.clone(), plan.deps.clone());
            if let Some(new_src) = &plan.new_source {
                let mut fopts = opts.clone();
                fopts.standalone = true;
                let mut cur_mod = jobs[ji].rel.strip_suffix(".py").unwrap_or(&jobs[ji].rel).replace('/', ".");
                if cur_mod.ends_with(".__init__") {
                    cur_mod.truncate(cur_mod.len() - ".__init__".len());
                }
                let rw = crate::flask_support::rewrite_from_object(new_src, &py_sources, &cur_mod);
                let hinted = python_hint_calls(&rw);
                match crate::convert_py_module_opts(&hinted, &jobs[ji].abs, &fopts) {
                    Ok(rust) => {
                        jobs[ji].rust = Some(rust);
                        jobs[ji].status = "converted".to_string();
                        jobs[ji].error = None;
                    }
                    Err(errs) => {
                        let reason = if errs.is_empty() {
                            "conversion failed".to_string()
                        } else {
                            errs.join("; ")
                        };
                        jobs[ji].rust = None;
                        jobs[ji].error = Some(reason);
                        jobs[ji].status = "error".to_string();
                    }
                }
            }
            if let Some(rust) = jobs[ji].rust.take() {
                let rewritten = match rewrite_entry(&rust) {
                    Some(r) => r,
                    None => rust,
                };
                let final_rust = crate::project_links::apply_python_plan(&rewritten, plan);
                jobs[ji].rust = Some(final_rust);
            }
        }
        {
            let mut merged: Vec<crate::project_links::LinkEntry> = Vec::new();
            for l in links.into_iter() {
                if let Some(e) = merged.iter_mut().find(|x| x.from_file == l.from_file && x.to_file == l.to_file && x.symbol == l.symbol) {
                    if e.status != "linked" && l.status == "linked" {
                        *e = l;
                    }
                } else {
                    merged.push(l);
                }
            }
            links = merged;
        }
        let __after_linked = links.iter().filter(|l| l.status == "linked").count();
        if __round > 0 && __after_linked <= __prev_py_linked {
            break;
        }
        __prev_py_linked = __after_linked;
    }
    {
        let mut merged: Vec<crate::project_links::LinkEntry> = Vec::new();
        for l in links.into_iter() {
            if let Some(e) = merged.iter_mut().find(|x| x.from_file == l.from_file && x.to_file == l.to_file && x.symbol == l.symbol) {
                if e.status != "linked" && l.status == "linked" {
                    *e = l;
                }
            } else {
                merged.push(l);
            }
        }
        links = merged;
    }

    let py_targets: Vec<crate::project_links::PyCrossTarget> = {
        let idxs: Vec<usize> = (0..jobs.len())
            .filter(|&i| jobs[i].lang == Lang::Py)
            .collect();
        let inputs: Vec<crate::project_links::PyFileInput> = idxs
            .iter()
            .map(|&i| crate::project_links::PyFileInput {
                rel: jobs[i].rel.clone(),
                abs: jobs[i].abs.clone(),
                full: jobs[i].full.clone(),
                source: jobs[i].source.clone(),
                rust: jobs[i].rust.clone(),
            })
            .collect();
        crate::project_links::build_py_targets(&inputs)
    };
    // Go: link functions across files of the same package (v0.36.0).
    {
        let go_idx: Vec<usize> = (0..jobs.len())
            .filter(|&i| jobs[i].lang == Lang::Go)
            .collect();
        let inputs: Vec<crate::project_links::GoFileInput> = go_idx
            .iter()
            .map(|&i| crate::project_links::GoFileInput {
                rel: jobs[i].rel.clone(),
                full: jobs[i].full.clone(),
                source: jobs[i].source.clone(),
                rust: jobs[i].rust.clone(),
            })
            .collect();
        let plans = crate::project_links::plan_go(&inputs, &py_targets);
        for (k, &ji) in go_idx.iter().enumerate() {
            let plan = &plans[k];
            for w in &plan.warnings {
                eprintln!("qantara project: {}", w);
            }
            links.extend(plan.links.iter().cloned());
            if let Some(new_src) = &plan.new_source {
                let mut fopts = opts.clone();
                fopts.standalone = true;
                match crate::convert_file_opts(new_src, &jobs[ji].abs, &fopts) {
                    Ok(rust) => {
                        jobs[ji].rust = Some(rust);
                        jobs[ji].error = None;
                    }
                    Err(errs) => {
                        let reason = if errs.is_empty() {
                            "conversion failed".to_string()
                        } else {
                            errs.join("; ")
                        };
                        jobs[ji].rust = None;
                        jobs[ji].error = Some(reason);
                    }
                }
            }
            if let Some(rust) = jobs[ji].rust.take() {
                let rewritten = match rewrite_entry(&rust) {
                    Some(r) => r,
                    None => rust,
                };
                jobs[ji].rust = Some(crate::project_links::apply_go_plan(&rewritten, plan));
            }
        }
    }

    // JS/TS: link imported functions across modules via a shared runtime (v0.36.0).
    let mut js_rt: HashMap<String, String> = HashMap::new();
    {
        let js_idx: Vec<usize> = (0..jobs.len())
            .filter(|&i| jobs[i].lang == Lang::Js || jobs[i].lang == Lang::Ts)
            .collect();
        let inputs: Vec<crate::project_links::JsFileInput> = js_idx
            .iter()
            .map(|&i| crate::project_links::JsFileInput {
                rel: jobs[i].rel.clone(),
                full: jobs[i].full.clone(),
                lang: jobs[i].lang.dir().to_string(),
                source: jobs[i].source.clone(),
                rust: jobs[i].rust.clone(),
            })
            .collect();
        let plans = crate::project_links::plan_js(&inputs, &py_targets);
        for (k, &ji) in js_idx.iter().enumerate() {
            let plan = &plans[k];
            for w in &plan.warnings {
                eprintln!("qantara project: {}", w);
            }
            links.extend(plan.links.iter().cloned());
            if let Some(new_src) = &plan.new_source {
                let mut fopts = opts.clone();
                fopts.standalone = true;
                crate::js::codegen::set_project_links(true);
                let res = crate::convert_file_opts(new_src, &jobs[ji].abs, &fopts);
                crate::js::codegen::set_project_links(false);
                match res {
                    Ok(rust) => {
                        jobs[ji].rust = Some(rust);
                        jobs[ji].error = None;
                    }
                    Err(errs) => {
                        let reason = if errs.is_empty() {
                            "conversion failed".to_string()
                        } else {
                            errs.join("; ")
                        };
                        jobs[ji].rust = None;
                        jobs[ji].error = Some(reason);
                    }
                }
            }
        }
        for lang in [Lang::Js, Lang::Ts] {
            let ld = lang.dir();
            let idxs: Vec<usize> = js_idx
                .iter()
                .cloned()
                .filter(|&i| jobs[i].lang == lang && jobs[i].rust.is_some())
                .collect();
            if idxs.is_empty() {
                continue;
            }
            if idxs.len() < 2 {
                let ji = idxs[0];
                if let Some(k) = js_idx.iter().position(|&x| x == ji) {
                    if let Some(rust) = jobs[ji].rust.take() {
                        match crate::project_links::js_apply_rewrites_single(&rust, &plans[k].rewrites) {
                            Some(newr) => jobs[ji].rust = Some(newr),
                            None => jobs[ji].rust = Some(rust),
                        }
                    }
                }
                continue;
            }
            let mut prefix: Option<String> = None;
            let mut ok = true;
            for &i in &idxs {
                let code = jobs[i].rust.as_deref().unwrap_or("");
                match crate::project_links::js_runtime_prefix(code) {
                    Some(p) => match &prefix {
                        None => prefix = Some(p),
                        Some(q) => {
                            if *q != p {
                                ok = false;
                            }
                        }
                    },
                    None => ok = false,
                }
            }
            if !ok {
                continue;
            }
            let p = match prefix {
                Some(p) => p,
                None => continue,
            };
            let rt = crate::project_links::js_make_runtime(&p);
            let mut any = false;
            for (k, &ji) in js_idx.iter().enumerate() {
                if jobs[ji].lang != lang {
                    continue;
                }
                if let Some(rust) = jobs[ji].rust.take() {
                    match crate::project_links::js_rewrite_module(&rust, &plans[k].rewrites) {
                        Some(newr) => {
                            jobs[ji].rust = Some(newr);
                            any = true;
                        }
                        None => {
                            jobs[ji].rust = Some(rust);
                        }
                    }
                }
            }
            if any {
                js_rt.insert(ld.to_string(), rt);
            }
        }
        let mut needed: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for l in &links {
            if l.from_lang == "py"
                && l.status == "linked"
                && (l.to_lang == "js" || l.to_lang == "ts")
            {
                let e = needed.entry(l.to_file.clone()).or_default();
                if !e.contains(&l.symbol) {
                    e.push(l.symbol.clone());
                }
            }
        }
        for (rel, syms) in needed {
            if let Some(ji) = jobs.iter().position(|j| j.rel == rel) {
                if let Some(rust) = jobs[ji].rust.take() {
                    let mut newr = rust;
                    if let Some(target) = js_targets.iter().find(|t| t.rel == rel) {
                        for sym in syms {
                            if let Some(f) = target.funcs.get(&sym) {
                                if f.linkable {
                                    newr.push_str(&crate::project_links::js_adapter_code(
                                        &sym,
                                        f.fn_id,
                                        &f.params,
                                        f.ret,
                                    ));
                                }
                            }
                        }
                    }
                    jobs[ji].rust = Some(newr);
                }
            }
        }
    }

    // Write modules, per-language mod.rs files and collect entry calls.
    let mut lang_mods: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    let mut by_lang: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut converted = 0usize;
    let mut uses_ureq = false;
    let mut uses_sqlite = false;
    let mut calls: Vec<(String, Lang)> = Vec::new();
    let mut job_entries: Vec<FileEntry> = Vec::new();
    let mut stub_paths: Vec<String> = Vec::new();

    // v0.52.0: Python modules share one runtime module (src/__qrt.rs) so
    // QVal, QFlask, QSqlConn, ... keep one type identity across modules.
    let shared_py_rt: Option<String> = {
        let py_bodies: Vec<String> = jobs
            .iter()
            .filter(|j| j.lang == Lang::Py)
            .filter_map(|j| j.rust.clone())
            .collect();
        if py_bodies.is_empty() {
            None
        } else {
            Some(crate::codegen::shared_runtime_for_bodies(&py_bodies))
        }
    };
    if let Some(rt) = &shared_py_rt {
        if rt.contains("ureq::") || rt.contains("__qreq_") || rt.contains("QResp") || rt.contains("QSession") || rt.contains("__qurlopen") || rt.contains("QUrlResp") { uses_ureq = true; }
        if rt.contains("__qsql_") || rt.contains("QSql") || rt.contains("rusqlite::") { uses_sqlite = true; }
        fs::write(src_root.join("__qrt.rs"), rt)
            .map_err(|e| format!("cannot write src/__qrt.rs: {}", e))?;
    }

    for j in jobs.iter_mut() {
        let lang_dir = src_root.join(j.ld);
        let module_file = lang_dir.join(format!("{}.rs", j.ident));
        let rust = j.rust.take();
        match rust {
            Some(rust) => {
                let code = match rewrite_entry(&rust) {
                    Some(r) => r,
                    None => rust,
                };
                fs::create_dir_all(&lang_dir)
                    .map_err(|e| format!("cannot create {}: {}", lang_dir.display(), e))?;
                if code.contains("ureq::") || code.contains("__qreq_") || code.contains("__qurlopen") || code.contains("QUrlResp") { uses_ureq = true; }
                if code.contains("__qsql_") || code.contains("QSql") { uses_sqlite = true; }
                fs::write(&module_file, code)
                    .map_err(|e| format!("cannot write {}: {}", module_file.display(), e))?;
                lang_mods.entry(j.ld).or_default().push(j.ident.clone());
                if j.entry {
                    calls.push((j.full.clone(), j.lang));
                }
                converted += 1;
                *by_lang.entry(j.ld).or_insert(0) += 1;
                j.status = "converted".to_string();
                job_entries.push(FileEntry {
                    path: j.rel.clone(),
                    lang: j.ld.to_string(),
                    status: "converted".to_string(),
                    rust_module: Some(j.full.clone()),
                    reason: None,
                    entry: j.entry,
                    entry_reason: j.entry_reason.clone(),
                });
            }
            None => {
                let reason = j
                    .error
                    .clone()
                    .unwrap_or_else(|| "conversion failed".to_string());
                errors += 1;
                if lenient {
                    fs::create_dir_all(&lang_dir)
                        .map_err(|e| format!("cannot create {}: {}", lang_dir.display(), e))?;
                    fs::write(&module_file, stub_module(&j.rel, &reason))
                        .map_err(|e| format!("cannot write {}: {}", module_file.display(), e))?;
                    lang_mods.entry(j.ld).or_default().push(j.ident.clone());
                    stubs += 1;
                    stub_paths.push(j.rel.clone());
                    job_entries.push(FileEntry {
                        path: j.rel.clone(),
                        lang: j.ld.to_string(),
                        status: "error".to_string(),
                        rust_module: Some(j.full.clone()),
                        reason: Some(format!("stubbed: {}", reason)),
                        entry: false,
                        entry_reason: Some("stub module not run from main".to_string()),
                    });
                } else {
                    job_entries.push(FileEntry {
                        path: j.rel.clone(),
                        lang: j.ld.to_string(),
                        status: "error".to_string(),
                        rust_module: None,
                        reason: Some(reason),
                        entry: false,
                        entry_reason: Some("conversion failed".to_string()),
                    });
                }
            }
        }
    }

    // Entries run in dependency order for Python (imports before importers)
    // while other languages keep source-path order.
    let py_calls: Vec<String> = calls
        .iter()
        .filter(|(_, l)| *l == Lang::Py)
        .map(|(f, _)| f.clone())
        .collect();
    let ordered_py = crate::project_links::topo_order(&py_calls, &py_deps);
    let mut it = ordered_py.into_iter();
    for c in calls.iter_mut() {
        if c.1 == Lang::Py {
            if let Some(next) = it.next() {
                c.0 = next;
            }
        }
    }

    // Assemble file entries in original (sorted path) order.
    let mut entries: Vec<FileEntry> = Vec::new();
    for s in slots {
        match s {
            Slot::Entry(e) => entries.push(e),
            Slot::Job(i) => entries.push(job_entries[i].clone()),
        }
    }

    // Per-language mod.rs files + top-level module declarations.
    let mut mod_decls = String::new();
    if shared_py_rt.is_some() {
        mod_decls.push_str("mod __qrt;\n");
    }
    for (ld, mods) in &lang_mods {
        let mut m = String::new();
        m.push_str("// Generated by Qantara project mode.\n");
        for name in mods {
            m.push_str(&format!("pub mod {};\n", name));
        }
        let lang_dir = src_root.join(ld);
        fs::create_dir_all(&lang_dir)
            .map_err(|e| format!("cannot create {}: {}", lang_dir.display(), e))?;
        if let Some(rt) = js_rt.get(*ld) {
            fs::write(lang_dir.join("rt.rs"), rt)
                .map_err(|e| format!("cannot write {}/rt.rs: {}", lang_dir.display(), e))?;
            m.push_str("pub mod rt;\n");
        }
        fs::write(lang_dir.join("mod.rs"), m)
            .map_err(|e| format!("cannot write {}/mod.rs: {}", lang_dir.display(), e))?;
        mod_decls.push_str(&format!("mod {};\n", ld));
    }

    // src/main.rs
    let mut main_rs = String::new();
    main_rs.push_str(MAIN_HEADER);
    main_rs.push_str("// Modules call each other inside the same language (linked imports);\n");
    main_rs.push_str("// cross-language calls are not generated yet. Python entries run in import\n");
    main_rs.push_str("// dependency order, other languages in source-path order.\n\n");
    main_rs.push_str(&mod_decls);
    main_rs.push('\n');
    main_rs.push_str("fn main() {\n");
    if !stub_paths.is_empty() {
        let list = stub_paths.join(", ");
        let msg = format!(
            "warning: {} stub module(s) were not run (conversion failed in --lenient mode): {}",
            stub_paths.len(),
            list
        );
        main_rs.push_str(&format!("    eprintln!({:?});\n", msg));
    }
    if calls.is_empty() {
        main_rs.push_str("    // No module has an entry point.\n");
    } else {
        main_rs.push_str("    let mut __failed: usize = 0;\n");
        for (full, _) in &calls {
            main_rs.push_str(&format!("    let __r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{\n        {}::__qantara_entry();\n    }}));\n", full));
            main_rs.push_str(&format!("    if __r.is_err() {{ eprintln!(\"qantara: module {{}} failed\", \"{}\"); __failed += 1; }}\n", full));
        }
        main_rs.push_str("    if __failed > 0 { eprintln!(\"qantara: {} module(s) failed\", __failed); std::process::exit(1); }\n");
    }
    main_rs.push_str("}\n");
    fs::write(src_root.join("main.rs"), main_rs)
        .map_err(|e| format!("cannot write src/main.rs: {}", e))?;

    // Cargo.toml
    let crate_name = crate_name_for(dir);
    let mut dep_lines: Vec<String> = Vec::new();
    if uses_ureq { dep_lines.push("ureq = { version = \"2\", default-features = false, features = [\"tls\"] }".to_string()); }
    if uses_sqlite { dep_lines.push("rusqlite = { version = \"0.32\", features = [\"bundled\"] }".to_string()); }
    let cargo_toml = if dep_lines.is_empty() {
        format!(
            "# Generated by Qantara project mode. Do not edit by hand.\n[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
            crate_name
        )
    } else {
        format!(
            "# Generated by Qantara project mode. Do not edit by hand.\n# Note: this generated crate uses external crates from the generated shims (ureq for urllib.request/requests, rusqlite for sqlite3).\n# Qantara itself stays std-only; only this generated crate carries the dependencies.\n[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n[dependencies]\n{}\n",
            crate_name, dep_lines.join("\n")
        )
    };
    fs::write(out_dir.join("Cargo.toml"), cargo_toml)
        .map_err(|e| format!("cannot write Cargo.toml: {}", e))?;

    // report.json
    let root_label = dir.display().to_string();
    let dependencies: Vec<String> = dep_lines.clone();
    let report = render_report(
        &root_label,
        &entries,
        &links,
        &third_party,
        &dependencies,
        converted,
        skipped,
        errors,
        stubs,
        &by_lang,
    );
    fs::write(out_dir.join("report.json"), report)
        .map_err(|e| format!("cannot write report.json: {}", e))?;

    Ok(ProjectResult {
        root: root_label,
        out_dir: out_dir.to_path_buf(),
        files: entries,
        links,
        third_party,
        dependencies,
        converted,
        skipped,
        errors,
        stubs,
    })
}
