//! Click decorator desugaring (v0.39.0). Rewrites @click.command()/@click.option()/@click.argument()
//! into a plain Python argument parser in the supported subset (uses sys.argv + print).
use std::collections::HashSet;

#[derive(Clone, Debug)]
enum DVal { Str(String), Int(i64), Float(f64), Bool(bool), None, List(Vec<String>), Choice(Vec<String>), TypeName(String) }
struct DecArg { name: Option<String>, val: DVal }
#[derive(Clone, Debug)]
enum Tok { Str(String), Num(String), Name(String), LParen, RParen, LBracket, RBracket, Comma, Eq, Dot }

fn lex_args(s: &str) -> Result<Vec<Tok>, String> {
    let cs: Vec<char> = s.chars().collect();
    let mut out: Vec<Tok> = Vec::new();
    let mut i = 0usize;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() { i += 1; continue; }
        if c == '#' { break; }
        if c == '"' || c == '\'' {
            let q = c; i += 1; let mut val = String::new();
            while i < cs.len() && cs[i] != q {
                if cs[i] == '\\' && i + 1 < cs.len() {
                    i += 1;
                    match cs[i] { 'n' => val.push('\n'), 't' => val.push('\t'), 'r' => val.push('\r'), '\\' => val.push('\\'), '\'' => val.push('\''), '"' => val.push('"'), o => val.push(o) }
                    i += 1;
                } else { val.push(cs[i]); i += 1; }
            }
            if i >= cs.len() { return Err("click decorator: unterminated string".to_string()); }
            i += 1; out.push(Tok::Str(val));
        } else if c.is_ascii_digit() || (c == '-' && i + 1 < cs.len() && cs[i + 1].is_ascii_digit()) {
            let start = i; i += 1; let mut dot = false;
            while i < cs.len() && (cs[i].is_ascii_digit() || (cs[i] == '.' && !dot)) { if cs[i] == '.' { dot = true; } i += 1; }
            out.push(Tok::Num(cs[start..i].iter().collect()));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i; i += 1;
            while i < cs.len() && (cs[i].is_ascii_alphanumeric() || cs[i] == '_') { i += 1; }
            out.push(Tok::Name(cs[start..i].iter().collect()));
        } else {
            match c {
                '(' => out.push(Tok::LParen), ')' => out.push(Tok::RParen),
                '[' => out.push(Tok::LBracket), ']' => out.push(Tok::RBracket),
                ',' => out.push(Tok::Comma), '.' => out.push(Tok::Dot),
                '=' => { if i + 1 < cs.len() && cs[i + 1] == '=' { return Err("click decorator: '==' is not supported".to_string()); } out.push(Tok::Eq); }
                o => return Err(format!("click decorator: unexpected character '{}'", o)),
            }
            i += 1;
        }
    }
    Ok(out)
}

struct P { toks: Vec<Tok>, pos: usize }
impl P {
    fn new(toks: Vec<Tok>) -> P { P { toks, pos: 0 } }
    fn peek(&self) -> Option<&Tok> { self.toks.get(self.pos) }
    fn next(&mut self) -> Option<Tok> { let t = self.toks.get(self.pos).cloned(); if t.is_some() { self.pos += 1; } t }
    fn kw_here(&mut self) -> Option<String> {
        if let Some(Tok::Name(n)) = self.peek().cloned() {
            if matches!(self.toks.get(self.pos + 1), Some(Tok::Eq)) { self.pos += 2; return Some(n); }
        }
        None
    }
    fn parse_call_args(&mut self) -> Result<Vec<DecArg>, String> {
        let mut out = Vec::new();
        loop {
            while matches!(self.peek(), Some(Tok::Comma)) { self.next(); }
            if matches!(self.peek(), Some(Tok::RParen)) { self.next(); break; }
            if self.peek().is_none() { return Err("click decorator: missing ')'".to_string()); }
            let kw = self.kw_here();
            let val = self.parse_val()?;
            out.push(DecArg { name: kw, val });
            if matches!(self.peek(), Some(Tok::Comma)) { self.next(); }
        }
        Ok(out)
    }
    fn parse_list(&mut self) -> Result<Vec<String>, String> {
        let mut items = Vec::new();
        loop {
            while matches!(self.peek(), Some(Tok::Comma)) { self.next(); }
            if matches!(self.peek(), Some(Tok::RBracket)) { self.next(); break; }
            if self.peek().is_none() { return Err("click decorator: unterminated list".to_string()); }
            match self.parse_val()? {
                DVal::Str(s) => items.push(s),
                DVal::Int(i) => items.push(format!("{}", i)),
                _ => return Err("click decorator: list must contain strings".to_string()),
            }
        }
        Ok(items)
    }
    fn parse_val(&mut self) -> Result<DVal, String> {
        match self.next() {
            Some(Tok::Str(s)) => Ok(DVal::Str(s)),
            Some(Tok::Num(n)) => {
                if n.contains('.') { n.parse::<f64>().map(DVal::Float).map_err(|_| format!("click decorator: bad number '{}'", n)) }
                else { n.parse::<i64>().map(DVal::Int).map_err(|_| format!("click decorator: bad number '{}'", n)) }
            }
            Some(Tok::Name(n)) => {
                if n == "True" { return Ok(DVal::Bool(true)); }
                if n == "False" { return Ok(DVal::Bool(false)); }
                if n == "None" { return Ok(DVal::None); }
                let mut full = n;
                while matches!(self.peek(), Some(Tok::Dot)) {
                    self.next();
                    match self.next() { Some(Tok::Name(x)) => { full.push('.'); full.push_str(&x); } _ => return Err("click decorator: invalid attribute".to_string()) }
                }
                if matches!(self.peek(), Some(Tok::LParen)) {
                    self.next();
                    let args = self.parse_call_args()?;
                    let last = full.rsplit('.').next().unwrap_or("");
                    if last == "Choice" {
                        let mut opts = Vec::new();
                        for a in args { match a.val { DVal::Str(s) => opts.push(s), DVal::List(l) => opts.extend(l), _ => return Err("click.Choice needs string options".to_string()) } }
                        return Ok(DVal::Choice(opts));
                    }
                    if last == "Path" || last == "File" { return Ok(DVal::TypeName("str".to_string())); }
                    return Err(format!("click decorator: unsupported value {}(...)", full));
                }
                Ok(DVal::TypeName(full))
            }
            Some(Tok::LBracket) => Ok(DVal::List(self.parse_list()?)),
            other => Err(format!("click decorator: unsupported value ({:?})", other)),
        }
    }
}

fn parse_arg_list(toks: Vec<Tok>) -> Result<Vec<DecArg>, String> {
    let mut p = P::new(toks);
    let mut out = Vec::new();
    loop {
        while matches!(p.peek(), Some(Tok::Comma)) { p.next(); }
        if p.peek().is_none() { break; }
        let kw = p.kw_here();
        let val = p.parse_val()?;
        out.push(DecArg { name: kw, val });
        if matches!(p.peek(), Some(Tok::Comma)) { p.next(); }
    }
    Ok(out)
}

struct Decorator { kind: String, args: Vec<DecArg> }

fn parse_click_decorator(line: &str) -> Result<Option<Decorator>, String> {
    let t = line.trim();
    let rest = match t.strip_prefix('@') { Some(r) => r, None => return Ok(None) };
    let (name, args_s) = match rest.find('(') {
        Some(i) => {
            let name = rest[..i].trim().to_string();
            let after = &rest[i + 1..];
            let close = after.rfind(')').ok_or_else(|| format!("click: missing ')' in @{}", name))?;
            (name, after[..close].to_string())
        }
        None => (rest.trim().to_string(), String::new()),
    };
    if !name.starts_with("click.") { return Ok(None); }
    let short = name.strip_prefix("click.").unwrap_or("");
    match short {
        "command" | "option" | "argument" => {}
        "group" => return Err("@click.group is not supported (use @click.command with @click.option/@click.argument)".to_string()),
        o => return Err(format!("click decorator @{} is not supported in this subset", o)),
    }
    let args = parse_arg_list(lex_args(&args_s)?)?;
    Ok(Some(Decorator { kind: short.to_string(), args }))
}

fn kw<'a>(args: &'a [DecArg], name: &str) -> Option<&'a DVal> { args.iter().find(|a| a.name.as_deref() == Some(name)).map(|a| &a.val) }
fn kw_bool(args: &[DecArg], name: &str) -> Result<Option<bool>, String> {
    match kw(args, name) { Some(DVal::Bool(b)) => Ok(Some(*b)), Some(_) => Err(format!("click: {} must be True or False", name)), None => Ok(None) }
}
fn py_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c { '\\' => out.push_str("\\\\"), '"' => out.push_str("\\\""), '\n' => out.push_str("\\n"), '\r' => out.push_str("\\r"), '\t' => out.push_str("\\t"), o => out.push(o) }
    }
    out.push('"'); out
}

fn resolve_type(ty_kw: Option<&DVal>, default: Option<&DVal>, is_flag: bool, choice: &mut Option<Vec<String>>) -> Result<String, String> {
    if let Some(t) = ty_kw {
        match t {
            DVal::Choice(opts) => { *choice = Some(opts.clone()); return Ok("choice".to_string()); }
            DVal::TypeName(n) => match n.as_str() {
                "int" | "float" | "str" | "bool" => return Ok(n.clone()),
                "click.Choice" | "Choice" => return Err("click.Choice needs a list of options".to_string()),
                o => return Err(format!("click: type={} is not supported (supported: str, int, float, bool, click.Choice)", o)),
            },
            _ => return Err("click: unsupported type= value".to_string()),
        }
    }
    if is_flag { return Ok("bool".to_string()); }
    match default { Some(DVal::Int(_)) => Ok("int".to_string()), Some(DVal::Float(_)) => Ok("float".to_string()), Some(DVal::Bool(_)) => Ok("bool".to_string()), _ => Ok("str".to_string()) }
}

fn default_literal(dval: Option<&DVal>, ty: &str, choice: Option<&Vec<String>>) -> Result<String, String> {
    match dval {
        Some(DVal::Str(s)) => Ok(py_str(s)),
        Some(DVal::Int(i)) => Ok(format!("{}", i)),
        Some(DVal::Float(f)) => { let s = format!("{:?}", f); if s.contains('.') { Ok(s) } else { Ok(format!("{}.0", s)) } }
        Some(DVal::Bool(b)) => Ok(if *b { "True".to_string() } else { "False".to_string() }),
        Some(DVal::List(l)) => Ok(format!("[{}]", l.iter().map(|x| py_str(x)).collect::<Vec<_>>().join(", "))),
        Some(_) => Err("click: invalid default value".to_string()),
        None => match ty {
            "bool" => Ok("False".to_string()), "int" => Ok("0".to_string()), "float" => Ok("0.0".to_string()),
            "choice" => { let opts = choice.ok_or_else(|| "click: Choice needs options".to_string())?; if opts.is_empty() { return Err("click: Choice needs at least one option".to_string()); } Ok(py_str(&opts[0])) }
            _ => Ok("\"\"".to_string()),
        },
    }
}
fn convert_code(ty: &str, raw: &str) -> String { match ty { "int" => format!("int({})", raw), "float" => format!("float({})", raw), _ => raw.to_string() } }

#[derive(Clone)]
struct OptSpec { flags: Vec<String>, dest: String, default: Option<DVal>, is_flag: bool, required: bool, ty: String, choice: Option<Vec<String>> }
#[derive(Clone)]
struct PosSpec { dest: String, default: Option<DVal>, required: bool, ty: String, choice: Option<Vec<String>> }

fn emit(out: &mut String, ind: usize, text: &str) { for _ in 0..ind { out.push_str("    "); } out.push_str(text); out.push('\n'); }

fn build_runner(fname: &str, params: &[String], decs: &[Decorator]) -> Result<(String, String), String> {
    let mut has_command = false;
    let mut opts: Vec<OptSpec> = Vec::new();
    let mut argspecs: Vec<PosSpec> = Vec::new();
    for d in decs {
        match d.kind.as_str() {
            "command" => { if has_command { return Err("click: multiple @click.command decorators".to_string()); } has_command = true; }
            "option" => {
                let mut flags: Vec<String> = Vec::new();
                for a in &d.args {
                    if a.name.is_none() {
                        match &a.val {
                            DVal::Str(s) => { if s.starts_with('-') { flags.push(s.clone()); } else { flags.push(format!("--{}", s)); } }
                            _ => return Err("click.option: flags must be strings".to_string()),
                        }
                    }
                }
                if flags.is_empty() { return Err("click.option needs at least one flag like \"--name\"".to_string()); }
                let dest = flags.iter().rev().find(|f| f.starts_with("--")).map(|f| f.trim_start_matches('-').replace('-', "_")).unwrap_or_else(|| flags[0].trim_start_matches('-').replace('-', "_"));
                let is_flag = kw_bool(&d.args, "is_flag")?.unwrap_or(false);
                let required = kw_bool(&d.args, "required")?.unwrap_or(false);
                for a in &d.args {
                    if let Some(n) = a.name.as_deref() {
                        match n {
                            "default" | "help" | "type" | "is_flag" | "required" | "show_default" | "metavar" => {}
                            "multiple" | "count" | "prompt" | "confirmation_prompt" | "nargs" | "flag_value" => return Err(format!("click.option: keyword '{}' is not supported in this subset", n)),
                            _ => {}
                        }
                    }
                }
                let mut choice: Option<Vec<String>> = None;
                let ty = resolve_type(kw(&d.args, "type"), kw(&d.args, "default"), is_flag, &mut choice)?;
                let default = if is_flag && kw(&d.args, "default").is_none() { Some(DVal::Bool(false)) } else { kw(&d.args, "default").cloned() };
                opts.push(OptSpec { flags, dest, default, is_flag, required, ty, choice });
            }
            "argument" => {
                let name = d.args.iter().find(|a| a.name.is_none()).and_then(|a| match &a.val { DVal::Str(s) => Some(s.clone()), _ => None }).ok_or_else(|| "click.argument needs a name string".to_string())?;
                let dest = name.replace('-', "_");
                let req = kw_bool(&d.args, "required")?.unwrap_or(true);
                let mut choice: Option<Vec<String>> = None;
                let ty = resolve_type(kw(&d.args, "type"), kw(&d.args, "default"), false, &mut choice)?;
                let default = kw(&d.args, "default").cloned();
                let required = if default.is_some() { false } else { req };
                argspecs.push(PosSpec { dest, default, required, ty, choice });
            }
            _ => {}
        }
    }
    if !has_command { return Err("click: @click.option/@click.argument require @click.command()".to_string()); }
    let mut known: HashSet<String> = HashSet::new();
    for o in &opts { known.insert(o.dest.clone()); }
    for a in &argspecs { known.insert(a.dest.clone()); }
    for p in params { if !known.contains(p) { return Err(format!("click: parameter '{}' has no @click.option or @click.argument", p)); } }
    for o in &opts { if !params.iter().any(|p| p == &o.dest) { return Err(format!("click: option '{}' does not match any function parameter", o.flags[0])); } }
    for a in &argspecs { if !params.iter().any(|p| p == &a.dest) { return Err(format!("click: argument '{}' does not match any function parameter", a.dest)); } }
    let rname = format!("__qantara_click_runner_{}", fname);
    let mut code = String::new();
    emit(&mut code, 0, &format!("def {}():", rname));
    emit(&mut code, 1, "__qc_argv = sys.argv[1:]");
    emit(&mut code, 1, "__qc_pos = 0");
    emit(&mut code, 1, "__qc_i = 0");
    for o in &opts {
        let lit = default_literal(o.default.as_ref(), &o.ty, o.choice.as_ref())?;
        emit(&mut code, 1, &format!("__qc_{} = {}", o.dest, lit));
        if o.required { emit(&mut code, 1, &format!("__qc_has_{} = False", o.dest)); }
    }
    for a in &argspecs {
        let lit = default_literal(a.default.as_ref(), &a.ty, a.choice.as_ref())?;
        emit(&mut code, 1, &format!("__qc_{} = {}", a.dest, lit));
    }
    let mut usage = format!("Usage: {}", fname);
    if !opts.is_empty() { usage.push_str(" [OPTIONS]"); }
    for a in &argspecs { usage.push(' '); usage.push_str(&a.dest.to_uppercase()); }
    emit(&mut code, 1, "while __qc_i < len(__qc_argv):");
    emit(&mut code, 2, "__qc_a = __qc_argv[__qc_i]");
    emit(&mut code, 2, "if __qc_a == \"--help\" or __qc_a == \"-h\":");
    emit(&mut code, 3, &format!("print({})", py_str(&usage)));
    emit(&mut code, 3, "return");
    for o in &opts {
        let cond = o.flags.iter().map(|f| format!("__qc_a == {}", py_str(f))).collect::<Vec<_>>().join(" or ");
        emit(&mut code, 2, &format!("elif {}:", cond));
        if o.is_flag {
            emit(&mut code, 3, &format!("__qc_{} = True", o.dest));
            if o.required { emit(&mut code, 3, &format!("__qc_has_{} = True", o.dest)); }
            emit(&mut code, 3, "__qc_i += 1");
        } else {
            let label = o.flags.iter().find(|f| f.starts_with("--")).cloned().unwrap_or_else(|| o.flags[0].clone());
            emit(&mut code, 3, "__qc_i += 1");
            emit(&mut code, 3, "if __qc_i >= len(__qc_argv):");
            emit(&mut code, 4, &format!("print({})", py_str(&format!("Error: Option '{}' requires an argument.", label))));
            emit(&mut code, 4, "return");
            emit(&mut code, 3, &format!("__qc_{} = {}", o.dest, convert_code(&o.ty, "__qc_argv[__qc_i]")));
            if o.required { emit(&mut code, 3, &format!("__qc_has_{} = True", o.dest)); }
            emit(&mut code, 3, "__qc_i += 1");
        }
    }
    emit(&mut code, 2, "else:");
    if argspecs.is_empty() {
        emit(&mut code, 3, "print(\"Error: Got unexpected extra argument.\")");
        emit(&mut code, 3, "return");
        emit(&mut code, 3, "__qc_i += 1");
    } else {
        for (i, a) in argspecs.iter().enumerate() {
            let kwd = if i == 0 { "if" } else { "elif" };
            emit(&mut code, 3, &format!("{} __qc_pos == {}:", kwd, i));
            emit(&mut code, 4, &format!("__qc_{} = {}", a.dest, convert_code(&a.ty, "__qc_a")));
        }
        emit(&mut code, 3, "else:");
        emit(&mut code, 4, "print(\"Error: Got unexpected extra argument.\")");
        emit(&mut code, 4, "return");
        emit(&mut code, 3, "__qc_pos += 1");
        emit(&mut code, 3, "__qc_i += 1");
    }
    for o in &opts {
        if o.required {
            let label = o.flags.iter().find(|f| f.starts_with("--")).cloned().unwrap_or_else(|| o.flags[0].clone());
            emit(&mut code, 1, &format!("if not __qc_has_{}:", o.dest));
            emit(&mut code, 2, &format!("print({})", py_str(&format!("Error: Missing option '{}'.", label))));
            emit(&mut code, 2, "return");
        }
    }
    for (i, a) in argspecs.iter().enumerate() {
        if a.required {
            emit(&mut code, 1, &format!("if __qc_pos < {}:", i + 1));
            emit(&mut code, 2, &format!("print({})", py_str(&format!("Error: Missing argument '{}'.", a.dest.to_uppercase()))));
            emit(&mut code, 2, "return");
        }
    }
    for o in &opts {
        if let Some(choices) = &o.choice {
            let list = choices.iter().map(|c| py_str(c)).collect::<Vec<_>>().join(", ");
            let label = o.flags.iter().find(|f| f.starts_with("--")).cloned().unwrap_or_else(|| o.flags[0].clone());
            emit(&mut code, 1, &format!("if __qc_{} not in [{}]:", o.dest, list));
            emit(&mut code, 2, &format!("print({})", py_str(&format!("Error: Invalid value for '{}'.", label))));
            emit(&mut code, 2, "return");
        }
    }
    for a in &argspecs {
        if let Some(choices) = &a.choice {
            let list = choices.iter().map(|c| py_str(c)).collect::<Vec<_>>().join(", ");
            emit(&mut code, 1, &format!("if __qc_{} not in [{}]:", a.dest, list));
            emit(&mut code, 2, &format!("print({})", py_str(&format!("Error: Invalid value for '{}'.", a.dest.to_uppercase()))));
            emit(&mut code, 2, "return");
        }
    }
    let call_args: Vec<String> = params.iter().map(|p| format!("__qc_{}", p)).collect();
    emit(&mut code, 1, &format!("{}({})", fname, call_args.join(", ")));
    Ok((rname, code))
}

fn paren_balanced(s: &str) -> bool {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            if c == '\\' { i += 2; continue; }
            if c == q { quote = None; }
        } else if c == '"' || c == '\'' { quote = Some(c); }
        else if c == '(' { depth += 1; }
        else if c == ')' { depth -= 1; }
        i += 1;
    }
    depth <= 0
}

fn split_top_commas(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        let c = chars[i];
        if let Some(q) = quote {
            cur.push(c);
            if c == '\\' && i + 1 < chars.len() { i += 1; cur.push(chars[i]); }
            else if c == q { quote = None; }
            i += 1; continue;
        }
        match c {
            '"' | '\'' => { quote = Some(c); cur.push(c); }
            '(' | '[' | '{' => { depth += 1; cur.push(c); }
            ')' | ']' | '}' => { depth -= 1; cur.push(c); }
            ',' if depth == 0 => { out.push(cur.clone()); cur.clear(); }
            _ => cur.push(c),
        }
        i += 1;
    }
    if !cur.trim().is_empty() { out.push(cur); }
    out
}

fn triple_state(line: &str, state: &mut Option<char>) {
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0usize;
    while i + 2 < chars.len() {
        let c = chars[i];
        if chars[i + 1] == c && chars[i + 2] == c && (c == '"' || c == '\'') {
            match *state { Some(q) if q == c => *state = None, None => *state = Some(c), _ => {} }
            i += 3; continue;
        }
        i += 1;
    }
}

fn rewrite_inner(src: &str) -> Result<String, String> {
    let lines: Vec<&str> = src.split_inclusive('\n').collect();
    let mut out = String::new();
    let mut runners: Vec<(String, String)> = Vec::new();
    let mut i = 0usize;
    let mut triple: Option<char> = None;
    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start_matches(|c| c == ' ' || c == '\t');
        let indent = line.len() - trimmed.len();
        if triple.is_none() && indent == 0 && trimmed.starts_with('@') {
            let mut decs: Vec<Decorator> = Vec::new();
            let mut j = i;
            while j < lines.len() {
                let l = lines[j];
                let t = l.trim_start_matches(|c| c == ' ' || c == '\t');
                if l.len() == t.len() && t.starts_with('@') {
                    match parse_click_decorator(t)? { Some(d) => { decs.push(d); j += 1; } None => break }
                } else { break; }
            }
            if !decs.is_empty() {
                if j >= lines.len() { return Err("click decorator must be followed by a def".to_string()); }
                let dl = lines[j];
                let dt = dl.trim_start_matches(|c| c == ' ' || c == '\t');
                if dl.len() != dt.len() || !dt.starts_with("def ") { return Err("click decorator must be followed by a top-level def".to_string()); }
                let mut sig = String::new();
                let mut k = j;
                while k < lines.len() {
                    sig.push_str(lines[k]);
                    if sig.trim_end().ends_with(':') && paren_balanced(&sig) { k += 1; break; }
                    k += 1;
                }
                let sig_trim = sig.trim();
                let after_def = sig_trim.strip_prefix("def ").unwrap_or(sig_trim).trim_start();
                let open = after_def.find('(').ok_or_else(|| "click: invalid def signature".to_string())?;
                let fname = after_def[..open].trim().to_string();
                let close = after_def.rfind(')').ok_or_else(|| "click: invalid def signature".to_string())?;
                if close <= open { return Err("click: invalid def signature".to_string()); }
                let params_str = &after_def[open + 1..close];
                let mut params: Vec<String> = Vec::new();
                for part in split_top_commas(params_str) {
                    let p = part.trim();
                    if p.is_empty() { continue; }
                    if p.starts_with('*') { return Err("click: *args/**kwargs parameters are not supported".to_string()); }
                    let pname = p.split(':').next().unwrap_or("").split('=').next().unwrap_or("").trim().to_string();
                    if pname.is_empty() { return Err("click: invalid parameter in def".to_string()); }
                    params.push(pname);
                }
                let (rname, code) = build_runner(&fname, &params, &decs)?;
                if !runners.is_empty() { return Err("click: multiple @click.command functions in one file are not supported".to_string()); }
                runners.push((rname, code));
                out.push_str(&sig);
                i = k;
                continue;
            }
        }
        out.push_str(line);
        if triple.is_some() || line.contains("\"\"\"") || line.contains("'''") { triple_state(line, &mut triple); }
        i += 1;
    }
    if runners.is_empty() { return Ok(src.to_string()); }
    let mut body = out.replace("click.echo(", "print(");
    if !body.lines().any(|l| l.trim() == "import sys") { body = format!("import sys\n{}", body); }
    for (rname, code) in runners {
        body.push('\n');
        body.push_str(&code);
        body.push_str(&format!("\nif __name__ == \"__main__\":\n    {}()\n", rname));
    }
    Ok(body)
}

pub fn rewrite_source(src: &str, lenient: bool) -> Result<String, String> {
    match rewrite_inner(src) {
        Ok(s) => Ok(s),
        Err(e) => {
            if lenient { eprintln!("warning[E010]: click decorators skipped: {}", e); Ok(src.to_string()) }
            else { Err(e) }
        }
    }
}
