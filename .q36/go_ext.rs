
// ---------------------------------------------------------------------------
// Go linking (files of the same package in one directory)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct GoFileInput {
    pub rel: String,
    pub full: String,
    pub source: String,
    pub rust: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct GoFilePlan {
    pub rel: String,
    pub new_source: Option<String>,
    pub delete_fns: Vec<String>,
    pub call_rewrites: Vec<(String, String)>,
    pub links: Vec<LinkEntry>,
    pub warnings: Vec<String>,
}

fn go_stub_link(plan: &mut GoFilePlan, from: &str, to: &str, symbol: &str, why: &str) {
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

#[derive(Clone, Debug)]
struct GoFunc {
    name: String,
    params: String,
    ret: String,
}

fn parse_go_pkg(src: &str) -> (String, Vec<GoFunc>) {
    let mut pkg = String::new();
    let mut funcs: Vec<GoFunc> = Vec::new();
    for line in src.lines() {
        let t = line.trim_start();
        if pkg.is_empty() && t.starts_with("package ") {
            pkg = t["package ".len()..].trim().to_string();
            continue;
        }
        if line.starts_with("func ") {
            let rest = &line[5..];
            if rest.starts_with('(') {
                continue;
            }
            let open = match rest.find('(') {
                Some(o) => o,
                None => continue,
            };
            let name = rest[..open].trim().to_string();
            if name.is_empty() {
                continue;
            }
            let close = match find_matching_paren(rest, open) {
                Some(c) => c,
                None => continue,
            };
            let params = rest[open + 1..close].trim().to_string();
            let after = rest[close + 1..].trim();
            if !after.ends_with('{') {
                continue;
            }
            let ret = after[..after.len() - 1].trim().to_string();
            funcs.push(GoFunc { name, params, ret });
        }
    }
    (pkg, funcs)
}

fn go_zero_lit(ret: &str) -> Option<&'static str> {
    match ret {
        "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint64" => Some("0"),
        "float64" | "float32" => Some("0.0"),
        "string" => Some("\"\""),
        "bool" => Some("false"),
        _ => None,
    }
}

fn go_dir(rel: &str) -> String {
    match rel.rfind('/') {
        Some(i) => rel[..i].to_string(),
        None => String::new(),
    }
}

fn go_uses_name(src: &str, name: &str) -> bool {
    let needle = format!("{}(", name);
    let bytes = src.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || bytes.len() < nb.len() {
        return false;
    }
    let mut i = 0usize;
    while i + nb.len() <= bytes.len() {
        if &bytes[i..i + nb.len()] == nb {
            let prev_ok = i == 0 || !(is_ident_byte(bytes[i - 1]) || bytes[i - 1] == b'.');
            if prev_ok {
                let before = &bytes[..i];
                let mut k = before.len();
                while k > 0 && (before[k - 1] == b' ' || before[k - 1] == b'\t') {
                    k -= 1;
                }
                let end = k;
                while k > 0 && is_ident_byte(before[k - 1]) {
                    k -= 1;
                }
                if &before[k..end] != b"func" {
                    return true;
                }
            }
        }
        i += 1;
    }
    false
}

pub fn plan_go(inputs: &[GoFileInput]) -> Vec<GoFilePlan> {
    struct GInfo {
        rel: String,
        full: String,
        dir: String,
        pkg: String,
        funcs: Vec<GoFunc>,
    }
    let mut infos: Vec<GInfo> = Vec::new();
    for inp in inputs {
        let (pkg, funcs) = parse_go_pkg(&inp.source);
        infos.push(GInfo {
            rel: inp.rel.clone(),
            full: inp.full.clone(),
            dir: go_dir(&inp.rel),
            pkg,
            funcs,
        });
    }
    let mut plans: Vec<GoFilePlan> = Vec::new();
    for (idx, inp) in inputs.iter().enumerate() {
        let mut plan = GoFilePlan {
            rel: inp.rel.clone(),
            ..Default::default()
        };
        if inp.rust.is_none() || infos[idx].pkg.is_empty() {
            plans.push(plan);
            continue;
        }
        let own: HashSet<String> = infos[idx].funcs.iter().map(|f| f.name.clone()).collect();
        let mut sibling: Vec<(usize, GoFunc)> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        for (j, inf) in infos.iter().enumerate() {
            if j == idx {
                continue;
            }
            if inf.dir != infos[idx].dir || inf.pkg != infos[idx].pkg {
                continue;
            }
            if inputs[j].rust.is_none() {
                continue;
            }
            for f in &inf.funcs {
                if f.name == "main" || f.name == "init" {
                    continue;
                }
                if own.contains(&f.name) {
                    continue;
                }
                if seen.insert(f.name.clone()) {
                    sibling.push((j, f.clone()));
                }
            }
        }
        sibling.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        let mut stubs = String::new();
        let mut count = 0usize;
        for (j, f) in sibling {
            if !go_uses_name(&inp.source, &f.name) {
                continue;
            }
            let zero = match go_zero_lit(&f.ret) {
                Some(z) => z,
                None => {
                    let why = format!("Go return type '{}' is not linkable yet", f.ret);
                    go_stub_link(&mut plan, &inp.rel, &infos[j].rel, &f.name, &why);
                    continue;
                }
            };
            let stub_name = format!("__q_link_g{}", count);
            count += 1;
            stubs.push_str("\nfunc ");
            stubs.push_str(&stub_name);
            stubs.push('(');
            stubs.push_str(&f.params);
            stubs.push_str(") ");
            stubs.push_str(&f.ret);
            stubs.push_str(" {\n    return ");
            stubs.push_str(zero);
            stubs.push_str("\n}\n");
            plan.delete_fns.push(stub_name.clone());
            plan.call_rewrites.push((
                stub_name.clone(),
                format!("crate::{}::{}", infos[j].full, f.name),
            ));
            plan.links.push(LinkEntry {
                from_file: inp.rel.clone(),
                to_file: infos[j].rel.clone(),
                symbol: f.name.clone(),
                status: "linked".to_string(),
                reason: None,
            });
        }
        if !stubs.is_empty() {
            let mut src = inp.source.clone();
            if !src.ends_with('\n') {
                src.push('\n');
            }
            src.push_str(&stubs);
            plan.new_source = Some(src);
        }
        plans.push(plan);
    }
    plans
}

pub fn apply_go_plan(rust: &str, plan: &GoFilePlan) -> String {
    let mut s = rust.to_string();
    for f in &plan.delete_fns {
        s = delete_top_fn(&s, f);
    }
    for (tok, repl) in &plan.call_rewrites {
        s = replace_call_token(&s, tok, repl);
    }
    make_top_fns_pub(&s)
}
