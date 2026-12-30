
// ---------------------------------------------------------------------------
// JavaScript / TypeScript linking (shared runtime + imported functions)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct JsFileInput {
    pub rel: String,
    pub full: String,
    pub lang: String,
    pub source: String,
    pub rust: Option<String>,
}

#[derive(Clone, Debug)]
pub struct JsRewrite {
    pub marker: String,
    pub target_full: String,
    pub target_id: usize,
}

#[derive(Clone, Debug, Default)]
pub struct JsFilePlan {
    pub rel: String,
    pub lang: String,
    pub new_source: Option<String>,
    pub rewrites: Vec<JsRewrite>,
    pub links: Vec<LinkEntry>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug)]
struct JsImport {
    spec: String,
    names: Vec<(String, String)>,
    ns_local: Option<String>,
    default_local: Option<String>,
}

fn strip_quote(s: &str) -> String {
    let t = s.trim().trim_end_matches(';').trim();
    let t = t.trim_matches('\'').trim_matches('"');
    t.to_string()
}

fn strip_export_js_line(line: &str) -> String {
    let t = line.trim_start();
    if !t.starts_with("export ") {
        return line.to_string();
    }
    let rest = t["export ".len()..].trim_start();
    if rest.starts_with('{') || rest.starts_with('*') {
        return String::new();
    }
    if let Some(r) = rest.strip_prefix("default function") {
        let lead: String = line.chars().take_while(|c| c.is_whitespace()).collect();
        return format!("{}function{}", lead, r);
    }
    if rest.starts_with("default ") {
        return String::new();
    }
    let lead: String = line.chars().take_while(|c| c.is_whitespace()).collect();
    format!("{}{}", lead, rest)
}

/// Project mode pre-pass for JS/TS: drop `export` markers so the frontend
/// accepts module files.
pub fn js_clean_source(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let cleaned = strip_export_js_line(line.trim_end_matches('\n'));
        if cleaned.is_empty() && line.trim_start().starts_with("export ") {
            continue;
        }
        out.push_str(&cleaned);
        if line.ends_with('\n') {
            out.push('\n');
        }
    }
    out
}

fn parse_names_list(inner: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for part in inner.split(',') {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let mut it = p.split(" as ");
        let imported = it.next().unwrap_or("").trim().to_string();
        let local = it.next().unwrap_or(&imported).trim().to_string();
        if !imported.is_empty() {
            out.push((imported, local));
        }
    }
    out
}

fn parse_js_import_stmt(stmt: &str) -> Option<JsImport> {
    let body = stmt.trim();
    let body = body.strip_prefix("import")?.trim();
    if body.is_empty() {
        return None;
    }
    if !body.contains("from") {
        let spec = strip_quote(body);
        if spec.is_empty() {
            return None;
        }
        return Some(JsImport {
            spec,
            names: Vec::new(),
            ns_local: None,
            default_local: None,
        });
    }
    let pos = body.rfind("from")?;
    let left = body[..pos].trim();
    let spec = strip_quote(&body[pos + 4..]);
    let mut imp = JsImport {
        spec,
        names: Vec::new(),
        ns_local: None,
        default_local: None,
    };
    if left.is_empty() {
        return Some(imp);
    }
    let mut left = left;
    if let Some(inner) = left.strip_prefix('{') {
        let inner = inner.trim_end().trim_end_matches('}');
        imp.names = parse_names_list(inner);
        return Some(imp);
    }
    if let Some(rest) = left.strip_prefix("* as ") {
        imp.ns_local = Some(rest.trim().to_string());
        return Some(imp);
    }
    if let Some(comma) = left.find(',') {
        imp.default_local = Some(left[..comma].trim().to_string());
        left = left[comma + 1..].trim();
        if let Some(inner) = left.strip_prefix('{') {
            let inner = inner.trim_end().trim_end_matches('}');
            imp.names = parse_names_list(inner);
        } else if let Some(rest) = left.strip_prefix("* as ") {
            imp.ns_local = Some(rest.trim().to_string());
        }
    } else {
        imp.default_local = Some(left.trim().to_string());
    }
    Some(imp)
}

fn parse_js_require_line(t: &str) -> Option<JsImport> {
    let rpos = t.find("require(")?;
    let before = t[..rpos].trim();
    let eq = before.find('=')?;
    let lhs = before[..eq].trim();
    let after = &t[rpos + "require(".len()..];
    let q1 = after.find(|c| c == '\'' || c == '"')?;
    let quote = after.as_bytes()[q1] as char;
    let rest = &after[q1 + 1..];
    let q2 = rest.find(quote)?;
    let spec = rest[..q2].to_string();
    let mut imp = JsImport {
        spec,
        names: Vec::new(),
        ns_local: None,
        default_local: None,
    };
    let name_part = lhs
        .split_whitespace()
        .skip(1)
        .collect::<Vec<_>>()
        .join(" ");
    let name_part = name_part.trim();
    if let Some(rest) = name_part.strip_prefix('{') {
        let inner = rest.trim_end().trim_end_matches('}');
        for part in inner.split(',') {
            let p = part.trim();
            if p.is_empty() {
                continue;
            }
            let mut it = p.split(':');
            let imported = it.next().unwrap_or("").trim().to_string();
            let local = it.next().unwrap_or(&imported).trim().to_string();
            if !imported.is_empty() {
                imp.names.push((imported, local));
            }
        }
    } else if !name_part.is_empty() {
        imp.ns_local = Some(name_part.to_string());
    }
    Some(imp)
}

fn js_scan_source(src: &str) -> (String, Vec<JsImport>) {
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut out = String::with_capacity(src.len());
    let mut imports: Vec<JsImport> = Vec::new();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i];
        let t = line.trim_start();
        if t.starts_with("import ") || t == "import\n" || t == "import" {
            let mut stmt = line.to_string();
            let mut j = i;
            while !stmt.contains(" from ") && !stmt.contains("\tfrom ") {
                let trimmed = stmt.trim_end();
                if trimmed.ends_with(';') || trimmed.ends_with('\'') || trimmed.ends_with('"') {
                    break;
                }
                j += 1;
                if j >= lines.len() || j > i + 30 {
                    break;
                }
                stmt.push_str(lines[j]);
            }
            if let Some(imp) = parse_js_import_stmt(&stmt) {
                imports.push(imp);
            }
            i = j + 1;
            continue;
        }
        if (t.starts_with("const ") || t.starts_with("let ") || t.starts_with("var "))
            && t.contains("require(")
        {
            if let Some(imp) = parse_js_require_line(t) {
                imports.push(imp);
                i += 1;
                continue;
            }
        }
        let cleaned = strip_export_js_line(line.trim_end_matches('\n'));
        if cleaned.is_empty() && t.starts_with("export ") {
            i += 1;
            continue;
        }
        out.push_str(&cleaned);
        if line.ends_with('\n') {
            out.push('\n');
        }
        i += 1;
    }
    (out, imports)
}

fn resolve_js_spec(from_rel: &str, spec: &str) -> Option<String> {
    if !(spec.starts_with("./") || spec.starts_with("../")) {
        return None;
    }
    let mut base: Vec<String> = from_rel.split('/').map(|s| s.to_string()).collect();
    base.pop();
    for part in spec.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                base.pop();
            }
            p => base.push(p.to_string()),
        }
    }
    Some(base.join("/"))
}

fn parse_js_fn_ids(rust: &str) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    let line = match rust
        .lines()
        .find(|l| l.starts_with("pub fn __qantara_fn_ids()"))
    {
        Some(l) => l,
        None => return map,
    };
    let mut rest = line;
    while let Some(p) = rest.find("(\"") {
        let after = &rest[p + 2..];
        let endq = match after.find('"') {
            Some(e) => e,
            None => break,
        };
        let name = after[..endq].to_string();
        let tail = &after[endq + 1..];
        let cpos = match tail.find(',') {
            Some(c) => c,
            None => break,
        };
        let numpart = tail[cpos + 1..].trim_start();
        let digits: String = numpart.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(id) = digits.parse::<usize>() {
            map.insert(name, id);
        }
        rest = &tail[cpos + 1..];
    }
    map
}

fn parse_js_fn_table(rust: &str) -> HashMap<String, (usize, bool)> {
    let ids = parse_js_fn_ids(rust);
    let mut out = HashMap::new();
    if ids.is_empty() {
        return out;
    }
    for (name, id) in ids {
        let mut uses_env = false;
        let needle = format!("fn __f_{}(", id);
        let mut in_fn = false;
        let mut depth = 0i32;
        for line in rust.lines() {
            if !in_fn {
                if line.starts_with(&needle) {
                    in_fn = true;
                    depth = 0;
                } else {
                    continue;
                }
            }
            if line.contains("js_env_get(__env,") || line.contains("js_env_cell(__env,") {
                let mut ii = 0usize;
                while ii < line.len() {
                    let seg = &line[ii..];
                    let p = match seg.find("js_env_") {
                        Some(p) => p,
                        None => break,
                    };
                    let seg2 = &seg[p..];
                    if let Some(q) = seg2.find('"') {
                        let after = &seg2[q + 1..];
                        if let Some(e) = after.find('"') {
                            let n = &after[..e];
                            if n != "this" {
                                uses_env = true;
                            }
                        }
                    }
                    ii += p + 8;
                }
            }
            for ch in line.chars() {
                if ch == '{' {
                    depth += 1;
                } else if ch == '}' {
                    depth -= 1;
                }
            }
            if depth <= 0 && line == "}" {
                break;
            }
        }
        out.insert(name, (id, uses_env));
    }
    out
}

/// Normalized runtime prefix (everything before `fn __js_dispatch(`).
pub fn js_runtime_prefix(rust: &str) -> Option<String> {
    let marker = "\nfn __js_dispatch(";
    let idx = rust.find(marker)?;
    let prefix = &rust[..idx + 1];
    let mut out = String::with_capacity(prefix.len());
    for line in prefix.split_inclusive('\n') {
        if line.starts_with("// Generated by Qantara (JavaScript frontend) from ") {
            out.push_str("// Generated by Qantara (JavaScript frontend).\n");
        } else {
            out.push_str(line);
        }
    }
    Some(out)
}

/// Build the shared `rt.rs` module from a normalized runtime prefix.
pub fn js_make_runtime(prefix: &str) -> String {
    let mut out = String::with_capacity(prefix.len() + 64);
    for line in prefix.split_inclusive('\n') {
        if line.starts_with("// Generated by Qantara (JavaScript frontend).") {
            out.push_str("// Shared JavaScript runtime (generated by Qantara project mode).\n");
            continue;
        }
        if line.starts_with("fn ")
            || line.starts_with("enum ")
            || line.starts_with("struct ")
            || line.starts_with("type ")
            || line.starts_with("trait ")
            || line.starts_with("const ")
            || line.starts_with("static ")
            || line.starts_with("use ")
        {
            out.push_str("pub ");
            out.push_str(line);
        } else {
            out.push_str(line);
        }
    }
    out
}

fn js_split_module(rust: &str) -> Option<(String, String)> {
    let marker = "\nfn __js_dispatch(";
    let idx = rust.find(marker)?;
    let header = match rust.lines().next() {
        Some(h) => h.to_string(),
        None => return None,
    };
    let suffix = rust[idx + 1..].to_string();
    Some((header, suffix))
}

fn js_replace_stub_block(code: &str, marker: &str, forwarder: &str) -> Option<String> {
    let lines: Vec<&str> = code.split_inclusive('\n').collect();
    let mut i = 0usize;
    while i < lines.len() {
        if lines[i].starts_with("fn __f_") || lines[i].starts_with("pub fn __f_") {
            let mut j = i;
            let mut found = false;
            while j < lines.len() {
                if lines[i..=j].join("").contains(marker) {
                    found = true;
                }
                let t = lines[j].trim_end_matches(|c| c == '\n' || c == '\r');
                if t == "}" {
                    break;
                }
                j += 1;
            }
            if found && j < lines.len() {
                let mut out = String::with_capacity(code.len());
                for l in &lines[..i] {
                    out.push_str(l);
                }
                out.push_str(forwarder);
                if !forwarder.ends_with('\n') {
                    out.push('\n');
                }
                for l in &lines[j + 1..] {
                    out.push_str(l);
                }
                return Some(out);
            }
        }
        i += 1;
    }
    None
}

/// Rewrite a converted JS/TS module to use the shared runtime and forward
/// imported stub functions to their real targets.
pub fn js_rewrite_module(rust: &str, rewrites: &[JsRewrite]) -> Option<String> {
    let (header, suffix) = js_split_module(rust)?;
    let mut out = String::with_capacity(rust.len() + 128);
    out.push_str(&header);
    out.push('\n');
    out.push_str("use super::rt::*;\n\n");
    for line in suffix.split_inclusive('\n') {
        if line.starts_with("fn __f_") {
            out.push_str("pub ");
        }
        out.push_str(line);
    }
    let mut cur = out;
    for rw in rewrites {
        let quoted = format!("\"{}\"", rw.marker);
        let mut stub_id: Option<usize> = None;
        {
            let lines: Vec<&str> = cur.split_inclusive('\n').collect();
            let mut i = 0usize;
            while i < lines.len() {
                if lines[i].starts_with("fn __f_") || lines[i].starts_with("pub fn __f_") {
                    let open = match lines[i].find("__f_") {
                        Some(p) => p + 4,
                        None => break,
                    };
                    let digits: String = lines[i][open..]
                        .chars()
                        .take_while(|c| c.is_ascii_digit())
                        .collect();
                    let mut j = i;
                    let mut has = false;
                    while j < lines.len() {
                        if lines[j].contains(&quoted) {
                            has = true;
                        }
                        let t = lines[j].trim_end_matches(|c| c == '\n' || c == '\r');
                        if t == "}" {
                            break;
                        }
                        j += 1;
                    }
                    if has {
                        if let Ok(id) = digits.parse::<usize>() {
                            stub_id = Some(id);
                        }
                        break;
                    }
                }
                i += 1;
            }
        }
        let sid = stub_id?;
        let forwarder = format!(
            "pub fn __f_{}(__env: &[(String, EnvEntry)], __args: &[JsVal]) -> JsVal {{\n    {}::__f_{}(__env, __args)\n}}\n",
            sid, rw.target_full, rw.target_id
        );
        cur = js_replace_stub_block(&cur, &quoted, &forwarder)?;
    }
    Some(cur)
}

fn js_local_defined(src: &str, name: &str) -> bool {
    for pat in [
        format!("function {}(", name),
        format!("function {} (", name),
        format!("const {} ", name),
        format!("let {} ", name),
        format!("var {} ", name),
    ] {
        if src.contains(&pat) {
            return true;
        }
    }
    false
}

fn js_find_target(inputs: &[JsFileInput], from_rel: &str, spec: &str, lang: &str) -> Option<usize> {
    let base = resolve_js_spec(from_rel, spec)?;
    let candidates = [
        base.clone(),
        format!("{}.js", base),
        format!("{}.mjs", base),
        format!("{}.ts", base),
        format!("{}.mts", base),
        format!("{}/index.js", base),
        format!("{}/index.ts", base),
    ];
    for c in candidates.iter() {
        if let Some(j) = inputs.iter().position(|x| x.rel == *c && x.lang == lang) {
            return Some(j);
        }
    }
    None
}

pub fn plan_js(inputs: &[JsFileInput]) -> Vec<JsFilePlan> {
    let mut tables: HashMap<usize, HashMap<String, (usize, bool)>> = HashMap::new();
    let mut prefixes: HashMap<String, Option<String>> = HashMap::new();
    let mut lang_ok: HashMap<String, bool> = HashMap::new();
    for (i, inp) in inputs.iter().enumerate() {
        let rust = match &inp.rust {
            Some(r) => r,
            None => continue,
        };
        let tbl = parse_js_fn_table(rust);
        tables.insert(i, tbl);
        let p = js_runtime_prefix(rust);
        match prefixes.get_mut(&inp.lang) {
            None => {
                prefixes.insert(inp.lang.clone(), p);
            }
            Some(existing) => match (existing.clone(), p) {
                (Some(a), Some(b)) => {
                    if a != b {
                        lang_ok.insert(inp.lang.clone(), false);
                    }
                }
                _ => {
                    lang_ok.insert(inp.lang.clone(), false);
                }
            },
        }
    }
    let keys: Vec<String> = prefixes.keys().cloned().collect();
    for l in keys {
        let ok = *lang_ok.get(&l).unwrap_or(&true)
            && prefixes.get(&l).map(|p| p.is_some()).unwrap_or(false);
        lang_ok.insert(l.clone(), ok);
    }

    let mut plans: Vec<JsFilePlan> = Vec::new();
    for (i, inp) in inputs.iter().enumerate() {
        let mut plan = JsFilePlan {
            rel: inp.rel.clone(),
            lang: inp.lang.clone(),
            ..Default::default()
        };
        let (stripped, imports) = js_scan_source(&inp.source);
        if imports.is_empty() {
            plans.push(plan);
            continue;
        }
        let share = *lang_ok.get(&inp.lang).unwrap_or(&false);
        if !share {
            let why = "shared JS runtime is not available for this project".to_string();
            let _ = i;
            stub_link(&mut plan0(&mut plan), &inp.rel, &inp.rel, "*", &why);
            plans.push(plan);
            continue;
        }
        let mut stubs = String::new();
        let mut rewrites: Vec<JsRewrite> = Vec::new();
        let mut marker_n = 0usize;
        for imp in &imports {
            let target_idx = js_find_target(inputs, &inp.rel, &imp.spec, &inp.lang);
            let target = match target_idx {
                Some(t) => t,
                None => {
                    js_stub_link(
                        &mut plan,
                        &inp.rel,
                        &imp.spec,
                        &imp.spec,
                        "module not found in project",
                    );
                    continue;
                }
            };
            if let Some(ns) = &imp.ns_local {
                js_stub_link(
                    &mut plan,
                    &inp.rel,
                    &inputs[target].rel,
                    ns,
                    "namespace import (require/import *) is not linked yet",
                );
            }
            if let Some(def) = &imp.default_local {
                js_stub_link(
                    &mut plan,
                    &inp.rel,
                    &inputs[target].rel,
                    def,
                    "default export is not linked yet",
                );
            }
            let table = match tables.get(&target) {
                Some(t) => t.clone(),
                None => {
                    js_stub_link(
                        &mut plan,
                        &inp.rel,
                        &inputs[target].rel,
                        &imp.spec,
                        "target module did not convert",
                    );
                    continue;
                }
            };
            for (imported, local) in &imp.names {
                if js_local_defined(&stripped, local) {
                    js_stub_link(
                        &mut plan,
                        &inp.rel,
                        &inputs[target].rel,
                        local,
                        "shadowed by a local definition",
                    );
                    continue;
                }
                match table.get(imported) {
                    Some((id, uses_env)) => {
                        if *uses_env {
                            js_stub_link(
                                &mut plan,
                                &inp.rel,
                                &inputs[target].rel,
                                imported,
                                "function captures top-level variables",
                            );
                            continue;
                        }
                        let marker = format!("__QANTARA_LINK_{}__", marker_n);
                        marker_n += 1;
                        stubs.push_str("\nfunction ");
                        stubs.push_str(local);
                        stubs.push_str("(__a0, __a1, __a2, __a3) {\n  return \"");
                        stubs.push_str(&marker);
                        stubs.push_str("\";\n}\n");
                        rewrites.push(JsRewrite {
                            marker,
                            target_full: format!("crate::{}", inputs[target].full),
                            target_id: *id,
                        });
                        plan.links.push(LinkEntry {
                            from_file: inp.rel.clone(),
                            to_file: inputs[target].rel.clone(),
                            symbol: imported.clone(),
                            status: "linked".to_string(),
                            reason: None,
                        });
                    }
                    None => {
                        let why = format!(
                            "function '{}' is not exported by a top-level declaration",
                            imported
                        );
                        js_stub_link(&mut plan, &inp.rel, &inputs[target].rel, imported, &why);
                    }
                }
            }
        }
        let mut new_src = stripped;
        if !new_src.ends_with('\n') {
            new_src.push('\n');
        }
        new_src.push_str(&stubs);
        plan.new_source = Some(new_src);
        plan.rewrites = rewrites;
        plans.push(plan);
    }
    plans
}

fn plan0(p: &mut JsFilePlan) -> JsFilePlan {
    let mut x = JsFilePlan::default();
    x.rel = p.rel.clone();
    x
}

fn js_stub_link(plan: &mut JsFilePlan, from: &str, to: &str, symbol: &str, why: &str) {
    plan.warnings.push(format!(
        "{}: link {} -> {}: {} not linked ({})",
        from, from, to, symbol, why
    ));
    plan.links.push(LinkEntry {
        from_file: from.to_string(),
        to_file: to.to_string(),
        symbol: symbol.to_string(),
        status: "stub".to_string(),
        reason: Some(why.to_string()),
    });
}
