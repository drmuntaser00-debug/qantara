//! Deterministic planner: goal text -> capabilities -> ordered Rust project.

use crate::plan::knowledge::{
    capabilities, catalogue_index, find_capability, matches_keyword, normalize,
};
use crate::plan::params::{self, Params};
use std::path::Path;

#[derive(Clone, Debug)]
pub struct Chosen {
    pub id: String,
    pub reason: String,
    pub matched_keywords: Vec<String>,
    pub required_by: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Excluded {
    pub id: String,
    pub reason: String,
    pub matched_keywords: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Plan {
    pub goal: String,
    pub crate_name: String,
    pub mode: String,
    pub chosen: Vec<Chosen>,
    pub excluded: Vec<Excluded>,
    pub order: Vec<String>,
    pub conflicts: Vec<(String, String)>,
    pub files: Vec<String>,
    pub params: Params,
    pub composition: Vec<Composition>,
}

#[derive(Clone, Debug)]
pub struct Composition {
    pub component: String,
    pub attaches_to: String,
    pub rule: String,
}

fn refusal(goal: &str) -> String {
    let mut s = String::new();
    if goal.trim().is_empty() {
        s.push_str("error: the goal is empty\n");
    } else {
        s.push_str(&format!(
            "error: cannot plan a project from goal \"{}\": no supported capability matched\n",
            goal.trim()
        ));
    }
    s.push_str("supported capabilities:\n");
    for cap in capabilities() {
        let sample: Vec<&str> = cap.keywords.iter().take(3).cloned().collect();
        s.push_str(&format!(
            "  - {}: {} (keywords: {})\n",
            cap.id,
            cap.summary,
            sample.join(", ")
        ));
    }
    s.push_str("try: qantara new \"todo cli app\"\n");
    s
}

fn topo_order(chosen_ids: &[String]) -> Vec<String> {
    fn visit(id: &str, chosen_ids: &[String], order: &mut Vec<String>) {
        if order.iter().any(|x| x == id) {
            return;
        }
        if !chosen_ids.iter().any(|x| x == id) {
            return;
        }
        if let Some(cap) = find_capability(id) {
            for &req in cap.requires {
                if chosen_ids.iter().any(|x| x == req) {
                    visit(req, chosen_ids, order);
                }
            }
        }
        order.push(id.to_string());
    }
    let mut by_cat: Vec<String> = chosen_ids.to_vec();
    by_cat.sort_by_key(|id| catalogue_index(id));
    let mut order: Vec<String> = Vec::new();
    for id in &by_cat {
        visit(id, chosen_ids, &mut order);
    }
    order
}

fn default_crate_name(plan: &Plan) -> String {
    let has = |id: &str| plan.chosen.iter().any(|c| c.id == id);
    if has("todo_cli") {
        "todo_app".to_string()
    } else if has("calculator") {
        "calc_app".to_string()
    } else if has("rest_api") {
        "rest_api".to_string()
    } else if has("http_server") {
        "web_server".to_string()
    } else if has("crud") {
        "crud_app".to_string()
    } else if has("cli_app") {
        "cli_app".to_string()
    } else if has("auth") {
        "auth_lib".to_string()
    } else if has("file_store") {
        "file_store".to_string()
    } else {
        "qantara_app".to_string()
    }
}

pub fn planned_files(plan: &Plan) -> Vec<String> {
    let mut files = vec!["Cargo.toml".to_string()];
    let has_unit_tests = plan.chosen.iter().any(|c| c.id == "unit_tests");
    if plan.mode == "lib" || has_unit_tests {
        files.push("src/lib.rs".to_string());
    }
    if plan.mode == "binary" {
        files.push("src/main.rs".to_string());
    }
    for id in &plan.order {
        if let Some(cap) = find_capability(id) {
            for &f in cap.files {
                files.push(f.to_string());
            }
        }
    }
    files.push("plan.json".to_string());
    files
}

pub fn plan_goal(goal: &str) -> Result<Plan, String> {
    plan_goal_with_params(goal, &[])
}

pub fn plan_goal_with_params(
    goal: &str,
    cli_pairs: &[(String, String)],
) -> Result<Plan, String> {
    let (goal_only, inline_pairs) = params::split_inline(goal);
    let mut all_pairs = inline_pairs;
    for pair in cli_pairs {
        all_pairs.push(pair.clone());
    }
    let mut resolved = params::resolve(&all_pairs)?;
    let goal_trim = goal_only.trim();
    if goal_trim.is_empty() {
        return Err(refusal(goal_trim));
    }
    let norm = normalize(goal_trim);
    let mut candidates: Vec<Chosen> = Vec::new();
    for cap in capabilities() {
        let mut matched: Vec<String> = Vec::new();
        for &kw in cap.keywords {
            if matches_keyword(&norm, kw) && !matched.iter().any(|m| m == kw) {
                matched.push(kw.to_string());
            }
        }
        if !matched.is_empty() {
            candidates.push(Chosen {
                id: cap.id.to_string(),
                reason: format!("matched keyword \"{}\"", matched[0]),
                matched_keywords: matched,
                required_by: Vec::new(),
            });
        }
    }
    if candidates.is_empty() {
        return Err(refusal(goal_trim));
    }

    let mut chosen: Vec<Chosen> = Vec::new();
    let mut excluded: Vec<Excluded> = Vec::new();
    let mut conflicts: Vec<(String, String)> = Vec::new();
    for cand in candidates {
        let cap = match find_capability(&cand.id) {
            Some(c) => c,
            None => continue,
        };
        let mut clash: Option<String> = None;
        for other in &chosen {
            let other_cap = match find_capability(&other.id) {
                Some(c) => c,
                None => continue,
            };
            if cap.conflicts.contains(&other.id.as_str()) || other_cap.conflicts.contains(&cap.id) {
                clash = Some(other.id.clone());
                break;
            }
        }
        if let Some(winner) = clash {
            conflicts.push((winner.clone(), cand.id.clone()));
            excluded.push(Excluded {
                id: cand.id.clone(),
                reason: format!("conflicts with {}", winner),
                matched_keywords: cand.matched_keywords.clone(),
            });
        } else {
            chosen.push(cand);
        }
    }

    let theme_configured = resolved
        .explicit
        .iter()
        .any(|k| params::theme_related_key(k));
    if theme_configured && !chosen.iter().any(|c| c.id == "theme") {
        let key = resolved
            .explicit
            .iter()
            .find(|k| params::theme_related_key(k))
            .cloned()
            .unwrap_or_else(|| "theme".to_string());
        chosen.push(Chosen {
            id: "theme".to_string(),
            reason: format!("configured by parameter {}", key),
            matched_keywords: Vec::new(),
            required_by: Vec::new(),
        });
    }
    if resolved.sidebar && !chosen.iter().any(|c| c.id == "web_ui") {
        if let Some(blocker) = chosen.iter().find(|c| c.id == "todo_cli" || c.id == "calculator") {
            return Err(format!(
                "error: sidebar=true requires web_ui (http_server), which conflicts with {}",
                blocker.id
            ));
        }
        chosen.push(Chosen {
            id: "web_ui".to_string(),
            reason: "required by sidebar=true".to_string(),
            matched_keywords: Vec::new(),
            required_by: Vec::new(),
        });
    }

    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0usize;
        while i < chosen.len() {
            let cap_id = chosen[i].id.clone();
            let reqs: &'static [&'static str] = match find_capability(&cap_id) {
                Some(c) => c.requires,
                None => &[],
            };
            for &req in reqs {
                let existing_idx = chosen.iter().position(|c| c.id == req);
                if let Some(idx) = existing_idx {
                    if !chosen[idx].required_by.iter().any(|r| r == &cap_id) {
                        chosen[idx].required_by.push(cap_id.clone());
                        changed = true;
                    }
                } else {
                    let req_cap = match find_capability(req) {
                        Some(c) => c,
                        None => continue,
                    };
                    let mut clash: Option<String> = None;
                    for other in &chosen {
                        let other_cap = match find_capability(&other.id) {
                            Some(c) => c,
                            None => continue,
                        };
                        if req_cap.conflicts.contains(&other.id.as_str())
                            || other_cap.conflicts.contains(&req)
                        {
                            clash = Some(other.id.clone());
                            break;
                        }
                    }
                    if let Some(winner) = clash {
                        return Err(format!(
                            "cannot satisfy {}: it requires {} which conflicts with {}",
                            cap_id, req, winner
                        ));
                    }
                    chosen.push(Chosen {
                        id: req.to_string(),
                        reason: format!("required by {}", cap_id),
                        matched_keywords: Vec::new(),
                        required_by: vec![cap_id.clone()],
                    });
                    changed = true;
                }
            }
            i += 1;
        }
    }

    chosen.sort_by_key(|c| catalogue_index(&c.id));
    let substantive = chosen.iter().any(|c| match find_capability(&c.id) {
        Some(cap) => {
            cap.binary
                || cap.id == "auth"
                || cap.id == "file_store"
                || cap.id == "theme"
                || cap.id == "web_ui"
        }
        None => false,
    });
    if !substantive {
        return Err(refusal(goal_trim));
    }
    let mode = if chosen.iter().any(|c| {
        find_capability(&c.id)
            .map(|cap| cap.binary)
            .unwrap_or(false)
    }) {
        "binary".to_string()
    } else {
        "lib".to_string()
    };
    let chosen_ids: Vec<String> = chosen.iter().map(|c| c.id.clone()).collect();
    let order = topo_order(&chosen_ids);
    let mut plan = Plan {
        goal: goal_trim.to_string(),
        crate_name: String::new(),
        mode,
        chosen,
        excluded,
        order,
        conflicts,
        files: Vec::new(),
        params: resolved,
        composition: Vec::new(),
    };
    plan.crate_name = default_crate_name(&plan);
    plan.params.set_app_name_default(&plan.crate_name);
    plan.composition = build_composition(&plan);
    plan.files = planned_files(&plan);
    Ok(plan)
}

fn build_composition(plan: &Plan) -> Vec<Composition> {
    let mut out: Vec<Composition> = Vec::new();
    let has = |id: &str| plan.chosen.iter().any(|c| c.id == id);
    if has("theme") && has("cli_app") {
        out.push(Composition {
            component: "theme".to_string(),
            attaches_to: "cli_app".to_string(),
            rule: "ANSI 24-bit colors in CLI output".to_string(),
        });
    }
    if has("theme") && has("web_ui") {
        out.push(Composition {
            component: "theme".to_string(),
            attaches_to: "web_ui".to_string(),
            rule: "CSS variables in HTML pages and /static/app.css".to_string(),
        });
    }
    if plan.params.sidebar && has("web_ui") {
        out.push(Composition {
            component: "sidebar".to_string(),
            attaches_to: "web_ui".to_string(),
            rule: "sidebar only valid with web_ui; items become pages".to_string(),
        });
    }
    if has("web_ui") && has("http_server") {
        out.push(Composition {
            component: "web_ui".to_string(),
            attaches_to: "http_server".to_string(),
            rule: "serves /, /page/<name> and /static/app.css".to_string(),
        });
    }
    if has("theme") && !has("cli_app") && !has("web_ui") {
        out.push(Composition {
            component: "theme".to_string(),
            attaches_to: "lib".to_string(),
            rule: "standalone theme tokens".to_string(),
        });
    }
    out
}

fn json_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => {
                out.push('\\');
                out.push('"');
            }
            '\\' => {
                out.push('\\');
                out.push('\\');
            }
            '\n' => {
                out.push('\\');
                out.push('n');
            }
            '\r' => {
                out.push('\\');
                out.push('r');
            }
            '\t' => {
                out.push('\\');
                out.push('t');
            }
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            other => out.push(other),
        }
    }
    out
}

fn json_str_array(items: &[String]) -> String {
    let mut out = String::from("[");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push('"');
        out.push_str(&json_escape(item));
        out.push('"');
    }
    out.push(']');
    out
}

impl Plan {
    pub fn to_json(&self) -> String {
        let mut s = String::new();
        s.push_str("{\n");
        s.push_str(&format!(
            "  \"qantara_version\": \"{}\",\n",
            json_escape(env!("CARGO_PKG_VERSION"))
        ));
        s.push_str(&format!("  \"goal\": \"{}\",\n", json_escape(&self.goal)));
        s.push_str(&format!(
            "  \"crate_name\": \"{}\",\n",
            json_escape(&self.crate_name)
        ));
        s.push_str(&format!("  \"mode\": \"{}\",\n", json_escape(&self.mode)));
        s.push_str("  \"order\": ");
        s.push_str(&json_str_array(&self.order));
        s.push_str(",\n");
        s.push_str("  \"capabilities\": [\n");
        for (i, c) in self.chosen.iter().enumerate() {
            let files: Vec<String> = match find_capability(&c.id) {
                Some(cap) => cap.files.iter().map(|f| f.to_string()).collect(),
                None => Vec::new(),
            };
            s.push_str("    {\n");
            s.push_str(&format!("      \"id\": \"{}\",\n", json_escape(&c.id)));
            s.push_str(&format!(
                "      \"reason\": \"{}\",\n",
                json_escape(&c.reason)
            ));
            s.push_str(&format!(
                "      \"matched_keywords\": {},\n",
                json_str_array(&c.matched_keywords)
            ));
            s.push_str(&format!(
                "      \"required_by\": {},\n",
                json_str_array(&c.required_by)
            ));
            s.push_str(&format!("      \"files\": {}\n", json_str_array(&files)));
            s.push_str("    }");
            if i + 1 < self.chosen.len() {
                s.push(',');
            }
            s.push('\n');
        }
        s.push_str("  ],\n");
        s.push_str("  \"excluded\": [\n");
        for (i, e) in self.excluded.iter().enumerate() {
            s.push_str("    {\n");
            s.push_str(&format!("      \"id\": \"{}\",\n", json_escape(&e.id)));
            s.push_str(&format!(
                "      \"reason\": \"{}\",\n",
                json_escape(&e.reason)
            ));
            s.push_str(&format!(
                "      \"matched_keywords\": {}\n",
                json_str_array(&e.matched_keywords)
            ));
            s.push_str("    }");
            if i + 1 < self.excluded.len() {
                s.push(',');
            }
            s.push('\n');
        }
        s.push_str("  ],\n");
        s.push_str("  \"conflicts\": [");
        for (i, (winner, loser)) in self.conflicts.iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            s.push_str(&format!(
                "{{\"kept\": \"{}\", \"excluded\": \"{}\"}}",
                json_escape(winner),
                json_escape(loser)
            ));
        }
        s.push_str("],\n");
        s.push_str("  \"params\": ");
        s.push_str(&self.params.to_json());
        s.push_str(",\n");
        s.push_str("  \"composition\": [");
        for (i, edge) in self.composition.iter().enumerate() {
            if i > 0 {
                s.push_str(", ");
            }
            s.push_str(&format!(
                "{{\"component\": \"{}\", \"attaches_to\": \"{}\", \"rule\": \"{}\"}}",
                json_escape(&edge.component),
                json_escape(&edge.attaches_to),
                json_escape(&edge.rule)
            ));
        }
        s.push_str("],\n");
        s.push_str(&format!("  \"files\": {}\n", json_str_array(&self.files)));
        s.push_str("}\n");
        s
    }
}

pub fn summary(plan: &Plan) -> String {
    let mut s = String::new();
    s.push_str(&format!(
        "qantara plan: \"{}\" -> {} crate `{}`\n",
        plan.goal, plan.mode, plan.crate_name
    ));
    for c in &plan.chosen {
        s.push_str(&format!("  + {} ({})\n", c.id, c.reason));
    }
    for e in &plan.excluded {
        s.push_str(&format!("  - {} ({})\n", e.id, e.reason));
    }
    s.push_str(&format!("  order: {}\n", plan.order.join(" -> ")));
    if !plan.params.explicit.is_empty() {
        let pairs: Vec<String> = plan
            .params
            .resolved_pairs()
            .into_iter()
            .filter(|(k, _)| plan.params.is_explicit(k))
            .map(|(k, v)| format!("{}={}", k, v))
            .collect();
        s.push_str(&format!("  params: {}\n", pairs.join(" ")));
    }
    s
}

pub fn render_text(plan: &Plan) -> String {
    let mut s = summary(plan);
    s.push_str("  files:\n");
    for f in &plan.files {
        s.push_str(&format!("    {}\n", f));
    }
    s
}

pub fn generate_project(plan: &Plan, dir: &Path) -> Result<Vec<String>, String> {
    let files = crate::plan::templates::generate_files(plan);
    let mut written: Vec<String> = Vec::new();
    for f in files {
        let path = dir.join(&f.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {}", parent.display(), e))?;
        }
        std::fs::write(&path, &f.content)
            .map_err(|e| format!("cannot write {}: {}", path.display(), e))?;
        written.push(f.path);
    }
    Ok(written)
}

pub fn verify_project(plan: &Plan, dir: &Path) -> Result<String, String> {
    let target = dir.join("target");
    let build = std::process::Command::new("cargo")
        .arg("build")
        .current_dir(dir)
        .env("CARGO_TARGET_DIR", &target)
        .output()
        .map_err(|e| format!("could not run cargo build: {}", e))?;
    if !build.status.success() {
        let mut msg = String::from("cargo build failed\n");
        msg.push_str(&String::from_utf8_lossy(&build.stderr));
        msg.push_str(&String::from_utf8_lossy(&build.stdout));
        return Err(msg);
    }
    let mut report = String::from("cargo build ok");
    if plan.chosen.iter().any(|c| c.id == "unit_tests") {
        let test = std::process::Command::new("cargo")
            .arg("test")
            .current_dir(dir)
            .env("CARGO_TARGET_DIR", &target)
            .output()
            .map_err(|e| format!("could not run cargo test: {}", e))?;
        if !test.status.success() {
            let mut msg = String::from("cargo test failed\n");
            msg.push_str(&String::from_utf8_lossy(&test.stderr));
            msg.push_str(&String::from_utf8_lossy(&test.stdout));
            return Err(msg);
        }
        report.push_str(" and cargo test ok");
    }
    Ok(report)
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false",
    "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while", "async", "await", "dyn", "abstract",
    "become", "box", "do", "final", "macro", "override", "priv", "typeof", "unsized",
    "virtual", "yield", "try",
];

pub fn sanitize_crate_name(input: &str) -> Option<String> {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if ch == '_' || ch == '-' || ch == ' ' {
            out.push('_');
        } else {
            return None;
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() || trimmed.as_bytes()[0].is_ascii_digit() {
        return None;
    }
    if RUST_KEYWORDS.contains(&trimmed) {
        return None;
    }
    Some(trimmed.to_string())
}
