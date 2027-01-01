//! Flask decorator desugaring (v0.50.0).
//!
//! Rewrites top-level `@app.route("/x", methods=[...])` (and `@app.get` / `@app.post`)
//! on zero-argument handlers into a plain registration call understood by the
//! minimal `flask` runtime shim. The decorated function is kept as-is and a
//! registration statement `app.route(rule, methods, endpoint, function_name)`
//! is inserted right after it.
//!
//! Only the subset the shim covers is rewritten; anything else is left alone so
//! strict mode reports the parser's usual decorator error and lenient mode keeps
//! its existing behaviour.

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

/// Parse a simple Python string literal (no prefixes); returns None if not one.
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
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !s.chars().next().unwrap().is_ascii_digit()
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
        let lit = parse_str_lit(p).ok_or_else(|| "methods= must contain only string literals".to_string())?;
        out.push(lit.to_uppercase());
    }
    if out.is_empty() {
        return Err("methods= list is empty".to_string());
    }
    Ok(out)
}

/// Parse a line like `@app.route("/x", methods=["GET"])` at column 0.
fn parse_flask_decorator(line: &str) -> Result<Option<FDec>, String> {
    let t = line.trim_end();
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
                    rule = Some(parse_str_lit(val).ok_or_else(|| "route rule must be a string literal".to_string())?);
                }
                "methods" => {
                    methods = Some(parse_methods_list(val)?.join(","));
                }
                other => return Err(format!("flask route decorator keyword '{}' is not supported", other)),
            }
        } else if idx == 0 {
            rule = Some(parse_str_lit(p).ok_or_else(|| "route rule must be a string literal".to_string())?);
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
    Ok(Some(FDec { app: app.to_string(), rule, methods }))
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

fn rewrite_inner(src: &str) -> Result<String, String> {
    let lines: Vec<&str> = src.lines().collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut triple: Option<char> = None;
    while i < lines.len() {
        let line = lines[i];
        if triple.is_none() && !line.starts_with(' ') && !line.starts_with('\t') && line.trim_start().starts_with('@') {
            let trimmed = line.trim_end();
            let dec = parse_flask_decorator(trimmed)?;
            if let Some(d) = dec {
                let j = i + 1;
                if j >= lines.len() {
                    return Err("flask route decorator must be followed by a top-level def".to_string());
                }
                let defline = lines[j];
                if defline.starts_with(' ') || defline.starts_with('\t') || !defline.starts_with("def ") {
                    return Err("flask route decorator must be followed by a top-level def".to_string());
                }
                let after = defline[4..].trim_start();
                let open = after.find('(').ok_or_else(|| "flask route: invalid def signature".to_string())?;
                let fname = after[..open].trim().to_string();
                let close = after.rfind(')').ok_or_else(|| "flask route: invalid def signature".to_string())?;
                if close <= open {
                    return Err("flask route: invalid def signature".to_string());
                }
                let params = after[open + 1..close].trim();
                if !params.is_empty() {
                    return Err("flask route handler must take no arguments (path parameters are not supported yet)".to_string());
                }
                if !ident_ok(&fname) || !ident_ok(&d.app) {
                    return Err("flask route: invalid name".to_string());
                }
                // copy the def and its body
                let mut k = j;
                while k < lines.len() {
                    let l = lines[k];
                    let boundary = !l.is_empty() && !l.starts_with(' ') && !l.starts_with('\t') && !l.starts_with('#');
                    if k > j && boundary {
                        break;
                    }
                    out.push(l.to_string());
                    if l.contains("\"\"\"") || l.contains("'''") {
                        for q in ['"', '\''] {
                            let pat = if q == '"' { "\"\"\"" } else { "'''" };
                            if l.matches(pat).count() % 2 == 1 {
                                triple = match triple {
                                    None => Some(q),
                                    Some(cur) if cur == q => None,
                                    Some(cur) => Some(cur),
                                };
                            }
                        }
                    }
                    k += 1;
                }
                out.push(format!(
                    "{}.route({}, {}, {}, {})",
                    d.app,
                    py_str_lit(&d.rule),
                    py_str_lit(&d.methods),
                    py_str_lit(&fname),
                    fname
                ));
                i = k;
                continue;
            }
        }
        out.push(line.to_string());
        if line.contains("\"\"\"") || line.contains("'''") {
            for q in ['"', '\''] {
                let pat = if q == '"' { "\"\"\"" } else { "'''" };
                if line.matches(pat).count() % 2 == 1 {
                    triple = match triple {
                        None => Some(q),
                        Some(cur) if cur == q => None,
                        Some(cur) => Some(cur),
                    };
                }
            }
        }
        i += 1;
    }
    let mut res = out.join("\n");
    if src.ends_with('\n') {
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
