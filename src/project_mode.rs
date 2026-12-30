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

use std::collections::{BTreeMap, HashMap};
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
}

#[derive(Clone, Debug)]
pub struct ProjectResult {
    pub root: String,
    pub out_dir: PathBuf,
    pub files: Vec<FileEntry>,
    pub converted: usize,
    pub skipped: usize,
    pub errors: usize,
}

fn render_report(
    root_label: &str,
    entries: &[FileEntry],
    converted: usize,
    skipped: usize,
    errors: usize,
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
            Some(m) => s.push_str(&format!(
                "      \"rust_module\": \"{}\",\n",
                json_escape(m)
            )),
            None => s.push_str("      \"rust_module\": null,\n"),
        }
        match &e.reason {
            Some(r) => s.push_str(&format!("      \"reason\": \"{}\"\n", json_escape(r))),
            None => s.push_str("      \"reason\": null\n"),
        }
        s.push_str("    }");
        if i + 1 < entries.len() {
            s.push(',');
        }
        s.push('\n');
    }
    s.push_str("  ],\n");
    s.push_str("  \"summary\": {\n");
    s.push_str(&format!("    \"total\": {},\n", entries.len()));
    s.push_str(&format!("    \"converted\": {},\n", converted));
    s.push_str(&format!("    \"skipped\": {},\n", skipped));
    s.push_str(&format!("    \"error\": {},\n", errors));
    let mut parts: Vec<String> = Vec::new();
    for (k, v) in by_lang {
        parts.push(format!("\"{}\": {}", k, v));
    }
    s.push_str(&format!("    \"by_lang\": {{{}}}\n", parts.join(", ")));
    s.push_str("  }\n");
    s.push_str("}\n");
    s
}

/// Convert every supported source file under `dir` into one Cargo crate in
/// `out_dir`. Writes `Cargo.toml`, `src/main.rs`, `src/<lang>/mod.rs`,
/// `src/<lang>/<module>.rs` and `report.json`. With `lenient`, a file that
/// fails conversion gets a panicking stub module instead of an error; in
/// strict mode the report still records the error and the crate skips it.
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

    let src_root = out_dir.join("src");
    fs::create_dir_all(&src_root)
        .map_err(|e| format!("cannot create {}: {}", src_root.display(), e))?;

    let mut used: HashMap<String, usize> = HashMap::new();
    let mut lang_mods: BTreeMap<&'static str, Vec<String>> = BTreeMap::new();
    let mut by_lang: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut calls: Vec<String> = Vec::new();
    let mut entries: Vec<FileEntry> = Vec::new();
    let mut converted = 0usize;
    let mut skipped = 0usize;
    let mut errors = 0usize;

    for (rel, abs) in items {
        let lang = match lang_of(&abs) {
            Some(l) => l,
            None => {
                let (lname, reason) = skip_reason(&abs);
                entries.push(FileEntry {
                    path: rel,
                    lang: lname,
                    status: "skipped".to_string(),
                    rust_module: None,
                    reason: Some(reason),
                });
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
        let ident = if n == 1 {
            base
        } else {
            format!("{}_{}", base, n)
        };
        let full = format!("{}::{}", ld, ident);

        let source = match fs::read_to_string(&abs) {
            Ok(s) => s,
            Err(e) => {
                entries.push(FileEntry {
                    path: rel,
                    lang: ld.to_string(),
                    status: "error".to_string(),
                    rust_module: None,
                    reason: Some(format!("cannot read file: {}", e)),
                });
                errors += 1;
                continue;
            }
        };

        let lang_dir = src_root.join(ld);
        let module_file = lang_dir.join(format!("{}.rs", ident));

        let mut fopts = opts.clone();
        fopts.standalone = true;
        match crate::convert_file_opts(&source, &abs, &fopts) {
            Ok(rust) => {
                let has_entry = source_has_entry(&source, lang);
                let code = match rewrite_entry(&rust) {
                    Some(rewritten) => rewritten,
                    None => rust,
                };
                fs::create_dir_all(&lang_dir)
                    .map_err(|e| format!("cannot create {}: {}", lang_dir.display(), e))?;
                fs::write(&module_file, code)
                    .map_err(|e| format!("cannot write {}: {}", module_file.display(), e))?;
                lang_mods.entry(ld).or_default().push(ident.clone());
                if has_entry {
                    calls.push(full.clone());
                }
                converted += 1;
                *by_lang.entry(ld).or_insert(0) += 1;
                entries.push(FileEntry {
                    path: rel,
                    lang: ld.to_string(),
                    status: "converted".to_string(),
                    rust_module: Some(full),
                    reason: None,
                });
            }
            Err(errs) => {
                let reason = if errs.is_empty() {
                    "conversion failed".to_string()
                } else {
                    errs.join("; ")
                };
                errors += 1;
                if lenient {
                    fs::create_dir_all(&lang_dir)
                        .map_err(|e| format!("cannot create {}: {}", lang_dir.display(), e))?;
                    fs::write(&module_file, stub_module(&rel, &reason)).map_err(|e| {
                        format!("cannot write {}: {}", module_file.display(), e)
                    })?;
                    lang_mods.entry(ld).or_default().push(ident.clone());
                    calls.push(full.clone());
                    entries.push(FileEntry {
                        path: rel,
                        lang: ld.to_string(),
                        status: "error".to_string(),
                        rust_module: Some(full),
                        reason: Some(format!("stubbed: {}", reason)),
                    });
                } else {
                    entries.push(FileEntry {
                        path: rel,
                        lang: ld.to_string(),
                        status: "error".to_string(),
                        rust_module: None,
                        reason: Some(reason),
                    });
                }
            }
        }
    }

    // Per-language mod.rs files + top-level module declarations.
    let mut mod_decls = String::new();
    for (ld, mods) in &lang_mods {
        let mut m = String::new();
        m.push_str("// Generated by Qantara project mode.\n");
        for name in mods {
            m.push_str(&format!("pub mod {};\n", name));
        }
        let lang_dir = src_root.join(ld);
        fs::create_dir_all(&lang_dir)
            .map_err(|e| format!("cannot create {}: {}", lang_dir.display(), e))?;
        fs::write(lang_dir.join("mod.rs"), m)
            .map_err(|e| format!("cannot write {}/mod.rs: {}", lang_dir.display(), e))?;
        mod_decls.push_str(&format!("mod {};\n", ld));
    }

    // src/main.rs
    let mut main_rs = String::new();
    main_rs.push_str("// Generated by Qantara project mode (qantara build).\n");
    main_rs.push_str("// Each module is an independent translation of one source file; cross-language\n");
    main_rs.push_str("// calls are not generated yet. Entries are called in source-path order.\n\n");
    main_rs.push_str(&mod_decls);
    main_rs.push('\n');
    main_rs.push_str("fn main() {\n");
    if calls.is_empty() {
        main_rs.push_str("    // No module has an entry point.\n");
    } else {
        for full in &calls {
            main_rs.push_str(&format!("    {}::__qantara_entry();\n", full));
        }
    }
    main_rs.push_str("}\n");
    fs::write(src_root.join("main.rs"), main_rs)
        .map_err(|e| format!("cannot write src/main.rs: {}", e))?;

    // Cargo.toml
    let crate_name = crate_name_for(dir);
    let cargo_toml = format!(
        "# Generated by Qantara project mode. Do not edit by hand.\n[package]\nname = \"{}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        crate_name
    );
    fs::write(out_dir.join("Cargo.toml"), cargo_toml)
        .map_err(|e| format!("cannot write Cargo.toml: {}", e))?;

    // report.json
    let root_label = dir.display().to_string();
    let report = render_report(
        &root_label,
        &entries,
        converted,
        skipped,
        errors,
        &by_lang,
    );
    fs::write(out_dir.join("report.json"), report)
        .map_err(|e| format!("cannot write report.json: {}", e))?;

    Ok(ProjectResult {
        root: root_label,
        out_dir: out_dir.to_path_buf(),
        files: entries,
        converted,
        skipped,
        errors,
    })
}
