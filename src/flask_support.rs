//! Flask decorator desugaring (v0.50.0, extended in v0.51.0).
//!
//! Rewrites `@app.route("/x", methods=[...])` (and `@app.get` / `@app.post`)
//! on zero-argument handlers into a plain registration call understood by the
//! minimal `flask` runtime shim. Top-level decorated handlers keep their name
//! and get a registration statement right after them; handlers nested inside
//! another function (the `def register_routes(app):` pattern) are hoisted to
//! module level under a unique name and the enclosing block gets a
//! registration statement instead.
//!
//! Also resolves `app.config.from_object("mod.Class")` when the target class
//! is available as source, turning it into `app.config.update({...})` with the
//! class attributes as written.

use std::collections::HashMap;

struct FDec {
    app: String,
    rule: String,
    methods: String,
}

fn split_top_commas(s: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut esc = false;
    for c in s.chars() {
        if let Some(q) = quote {
            cur.push(c);
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => {
                quote = Some(c);
                cur.push(c);
            }
            '(' | '[' | '{' => {
                depth += 1;
                cur.push(c);
            }
            ')' | ']' | '}' => {
                depth -= 1;
                cur.push(c);
            }
            ',' if depth == 0 => {
                parts.push(cur.clone());
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        parts.push(cur);
    }
    parts
}

fn parse_str_lit(s: &str) -> Option<String> {
    let t = s.trim();
    let mut chars = t.chars();
    let q = chars.next()?;
    if q != '"' && q != '\'' {
        return None;
    }
    if t.len() < 2 || !t.ends_with(q) {
        return None;
    }
    let inner: String = t[1..t.len() - 1].to_string();
    let mut out = String::new();
    let mut esc = false;
    for c in inner.chars() {
        if esc {
            match c {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                '\\' => out.push('\\'),
                '\'' => out.push('\''),
                '"' => out.push('"'),
                o => out.push(o),
            }
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == q {
            return None;
        } else {
            out.push(c);
        }
    }
    if esc {
        return None;
    }
    Some(out)
}

fn ident_ok(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !s.chars().next().unwrap().is_ascii_digit()
}

fn parse_methods_list(s: &str) -> Result<Vec<String>, String> {
    let t = s.trim();
    if !t.starts_with('[') || !t.ends_with(']') {
        return Err("methods= must be a list of strings".to_string());
    }
    let inner = &t[1..t.len() - 1];
    let mut out = Vec::new();
    for part in split_top_commas(inner) {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let lit = parse_str_lit(p)
            .ok_or_else(|| "methods= must contain only string literals".to_string())?;
        out.push(lit.to_uppercase());
    }
    if out.is_empty() {
        return Err("methods= list is empty".to_string());
    }
    Ok(out)
}

fn parse_flask_decorator(line: &str) -> Result<Option<FDec>, String> {
    let t = line.trim();
    if !t.starts_with('@') {
        return Ok(None);
    }
    let body = &t[1..];
    let open = match body.find('(') {
        Some(i) => i,
        None => return Ok(None),
    };
    if !body.ends_with(')') {
        return Ok(None);
    }
    let head = body[..open].trim();
    let (app, kind) = match head.rsplit_once('.') {
        Some(x) => x,
        None => return Ok(None),
    };
    if !matches!(kind, "route" | "get" | "post") {
        return Ok(None);
    }
    if !ident_ok(app) {
        return Ok(None);
    }
    let args_str = &body[open + 1..body.len() - 1];
    let parts = split_top_commas(args_str);
    let mut rule: Option<String> = None;
    let mut methods: Option<String> = None;
    for (idx, raw) in parts.iter().enumerate() {
        let p = raw.trim();
        if p.is_empty() {
            continue;
        }
        if let Some(eq) = find_top_eq(p) {
            let key = p[..eq].trim();
            let val = p[eq + 1..].trim();
            match key {
                "rule" => {
                    rule = Some(
                        parse_str_lit(val)
                            .ok_or_else(|| "route rule must be a string literal".to_string())?,
                    );
                }
                "methods" => {
                    methods = Some(parse_methods_list(val)?.join(","));
                }
                other => {
                    return Err(format!(
                        "flask route decorator keyword '{}' is not supported",
                        other
                    ))
                }
            }
        } else if idx == 0 {
            rule = Some(
                parse_str_lit(p)
                    .ok_or_else(|| "route rule must be a string literal".to_string())?,
            );
        } else {
            return Err("flask route decorator: unexpected positional argument".to_string());
        }
    }
    let rule = rule.ok_or_else(|| "route decorator is missing the rule string".to_string())?;
    let methods = match kind {
        "get" => "GET".to_string(),
        "post" => "POST".to_string(),
        _ => methods.unwrap_or_else(|| "GET".to_string()),
    };
    Ok(Some(FDec {
        app: app.to_string(),
        rule,
        methods,
    }))
}

fn find_top_eq(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut esc = false;
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            '=' if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

fn leading_ws(line: &str) -> usize {
    line.chars().take_while(|c| *c == ' ' || *c == '\t').count()
}

fn parse_def_sig(defline: &str, indent: usize) -> Option<(String, bool)> {
    if leading_ws(defline) != indent {
        return None;
    }
    let rest = &defline[indent..];
    if !rest.starts_with("def ") {
        return None;
    }
    let after = rest[4..].trim_start();
    let open = after.find('(')?;
    let fname = after[..open].trim().to_string();
    let close = after.rfind(')')?;
    if close <= open {
        return None;
    }
    let params = after[open + 1..close].trim();
    Some((fname, params.is_empty()))
}

fn update_triple(triple: &mut Option<char>, l: &str) {
    if l.contains("\"\"\"") || l.contains("'''") {
        for q in ['"', '\''] {
            let pat = if q == '"' { "\"\"\"" } else { "'''" };
            if l.matches(pat).count() % 2 == 1 {
                *triple = match *triple {
                    None => Some(q),
                    Some(cur) if cur == q => None,
                    Some(cur) => Some(cur),
                };
            }
        }
    }
}

fn rewrite_inner(src: &str) -> Result<String, String> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut hoisted: Vec<Vec<String>> = Vec::new();
    let mut counter = 0usize;
    let mut i = 0usize;
    let mut triple: Option<char> = None;
    while i < lines.len() {
        let line = lines[i];
        if triple.is_none() && line.trim_start().starts_with('@') {
            let ind = leading_ws(line);
            let dec = parse_flask_decorator(line)?;
            if let Some(d) = dec {
                let j = i + 1;
                if j >= lines.len() {
                    return Err("flask route decorator must be followed by a def".to_string());
                }
                let defline = lines[j];
                let (fname, no_params) = match parse_def_sig(defline, ind) {
                    Some(x) => x,
                    None => {
                        return Err("flask route decorator must be followed by a def".to_string())
                    }
                };
                if !no_params {
                    return Err(
                        "flask route handler must take no arguments (path parameters are not supported yet)"
                            .to_string(),
                    );
                }
                if !ident_ok(&fname) || !ident_ok(&d.app) {
                    return Err("flask route: invalid name".to_string());
                }
                let mut k = j + 1;
                while k < lines.len() {
                    let l = lines[k];
                    if l.trim().is_empty() {
                        k += 1;
                        continue;
                    }
                    if leading_ws(l) <= ind {
                        break;
                    }
                    k += 1;
                }
                while k > j + 1 && lines[k - 1].trim().is_empty() {
                    k -= 1;
                }
                if ind == 0 {
                    for l in &lines[j..k] {
                        out.push(l.to_string());
                        update_triple(&mut triple, l);
                    }
                    out.push(format!(
                        "{}.route({}, {}, {}, {})",
                        d.app,
                        py_str_lit(&d.rule),
                        py_str_lit(&d.methods),
                        py_str_lit(&fname),
                        fname
                    ));
                } else {
                    let mut body_indent: Option<usize> = None;
                    for l in &lines[j + 1..k] {
                        if !l.trim().is_empty() {
                            let li = leading_ws(l);
                            body_indent = Some(match body_indent {
                                Some(m) => m.min(li),
                                None => li,
                            });
                        }
                    }
                    let bi = body_indent.unwrap_or(ind + 4);
                    let hoist_name = format!("__qflask_{}_{}", counter, fname);
                    counter += 1;
                    let mut h: Vec<String> = Vec::new();
                    h.push(format!("def {}():", hoist_name));
                    if k == j + 1 {
                        h.push("    pass".to_string());
                    }
                    for l in &lines[j + 1..k] {
                        if l.trim().is_empty() {
                            h.push(String::new());
                        } else {
                            let cut = bi.min(l.len());
                            h.push(format!("    {}", &l[cut..]));
                        }
                    }
                    hoisted.push(h);
                    out.push(format!(
                        "{}{}.route({}, {}, {}, {})",
                        " ".repeat(ind),
                        d.app,
                        py_str_lit(&d.rule),
                        py_str_lit(&d.methods),
                        py_str_lit(&fname),
                        hoist_name
                    ));
                }
                i = k;
                continue;
            }
        }
        out.push(line.to_string());
        if triple.is_some() || line.contains("\"\"\"") || line.contains("'''") {
            update_triple(&mut triple, line);
        }
        i += 1;
    }
    if !hoisted.is_empty() {
        if !out.is_empty() && !out.last().map(|l| l.trim().is_empty()).unwrap_or(true) {
            out.push(String::new());
        }
        for h in hoisted {
            out.extend(h);
            out.push(String::new());
        }
    }
    let mut res = out.join("\n");
    if src.ends_with('\n') && !res.ends_with('\n') {
        res.push('\n');
    }
    Ok(res)
}

fn py_str_lit(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            o => out.push(o),
        }
    }
    out.push('"');
    out
}

pub fn rewrite_source(src: &str, lenient: bool) -> Result<String, String> {
    let resolved = rewrite_from_object(src, &HashMap::new(), "");
    let src: &str = &resolved;
    match rewrite_inner(src) {
        Ok(s) => Ok(s),
        Err(e) => {
            if lenient {
                eprintln!("warning[E010]: flask decorators skipped: {}", e);
                Ok(src.to_string())
            } else {
                Err(e)
            }
        }
    }
}

fn find_call_end(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut esc = false;
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                if c == ')' && depth == 0 {
                    return Some(i);
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    None
}

fn class_consts(src: &str, cls: &str) -> Option<Vec<(String, String)>> {
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let l = lines[i];
        let t = l.trim_start();
        if t.starts_with("class ") {
            let rest = &t[6..];
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if name == cls {
                let cind = leading_ws(l);
                let mut out: Vec<(String, String)> = Vec::new();
                let mut k = i + 1;
                while k < lines.len() {
                    let b = lines[k];
                    if b.trim().is_empty() {
                        k += 1;
                        continue;
                    }
                    if leading_ws(b) <= cind {
                        break;
                    }
                    let bt = b.trim();
                    if !bt.starts_with("def ")
                        && !bt.starts_with("class ")
                        && !bt.starts_with("if ")
                        && !bt.starts_with("for ")
                        && !bt.starts_with("@")
                    {
                        if let Some(eq) = find_top_eq(bt) {
                            let key = bt[..eq].trim().to_string();
                            let val = bt[eq + 1..].trim().to_string();
                            if ident_ok(&key) && !val.is_empty() {
                                out.push((key, val));
                            }
                        }
                    }
                    k += 1;
                }
                return Some(out);
            }
        }
        i += 1;
    }
    None
}

pub fn rewrite_from_object(
    src: &str,
    modules: &HashMap<String, String>,
    current_module: &str,
) -> String {
    let needle = ".config.from_object(";
    let mut out = String::new();
    let mut extra_imports: Vec<String> = Vec::new();
    let mut rest = src;
    loop {
        match rest.find(needle) {
            None => {
                out.push_str(rest);
                break;
            }
            Some(pos) => {
                let arg_start = pos + needle.len();
                match find_call_end(&rest[arg_start..]) {
                    None => {
                        out.push_str(rest);
                        break;
                    }
                    Some(rel_end) => {
                        let arg = rest[arg_start..arg_start + rel_end].trim();
                        let call_end = arg_start + rel_end + 1;
                        let mut replaced = false;
                        if let Some(path) = parse_str_lit(arg) {
                            let (modname, cls) = match path.rsplit_once('.') {
                                Some((m, c)) => (m.to_string(), c.to_string()),
                                None => (current_module.to_string(), path.clone()),
                            };
                            let msrc: Option<&str> = if let Some(s) = modules.get(&modname) {
                                Some(s.as_str())
                            } else if modname == current_module || modules.is_empty() {
                                Some(src)
                            } else {
                                None
                            };
                            if let Some(ms) = msrc {
                                if let Some(consts) = class_consts(ms, &cls) {
                                    if !consts.is_empty() {
                                        let dict = format!(
                                            "{{{}}}",
                                            consts
                                                .iter()
                                                .map(|(k, v)| format!("{:?}: {}", k, v))
                                                .collect::<Vec<_>>()
                                                .join(", ")
                                        );
                                        for il in ms.lines() {
                                            let t = il.trim();
                                            if t.starts_with("import ")
                                                && !src.lines().any(|l| l.trim() == t)
                                                && !extra_imports.iter().any(|x| x == t)
                                            {
                                                extra_imports.push(t.to_string());
                                            }
                                        }
                                        out.push_str(&rest[..pos]);
                                        out.push_str(".config.update(");
                                        out.push_str(&dict);
                                        out.push(')');
                                        rest = &rest[call_end..];
                                        replaced = true;
                                    }
                                }
                            }
                        }
                        if !replaced {
                            out.push_str(&rest[..call_end]);
                            rest = &rest[call_end..];
                        }
                    }
                }
            }
        }
    }
    if !extra_imports.is_empty() {
        let mut prefix = extra_imports.join("\n");
        prefix.push('\n');
        if out.starts_with("from __future__") {
            if let Some(nl) = out.find('\n') {
                out.insert_str(nl + 1, &prefix);
            } else {
                out.push('\n');
                out.push_str(&prefix);
            }
        } else {
            out = prefix + &out;
        }
    }
    out
}
