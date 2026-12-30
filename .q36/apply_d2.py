import os

def rd(p):
    with open(p, "r", encoding="utf-8") as f:
        return f.read()

def wr(p, s):
    with open(p, "w", encoding="utf-8") as f:
        f.write(s)

cg = rd("src/js/codegen.rs")
if "pub fn set_project_links" not in cg:
    anchor = "pub fn generate(stmts: &[JsStmt], label: &str) -> Result<String, Vec<String>> {"
    if anchor not in cg:
        raise SystemExit("js codegen generate anchor missing")
    helper = '''thread_local! {
    static PROJECT_LINKS: std::cell::Cell<bool> = std::cell::Cell::new(false);
}

/// Project mode: emit `__qantara_fn_ids()` (function name -> dispatch id) so
/// cross-file linking can resolve imported functions.
pub fn set_project_links(v: bool) {
    PROJECT_LINKS.with(|c| c.set(v));
}

fn project_links_enabled() -> bool {
    PROJECT_LINKS.with(|c| c.get())
}

'''
    cg = cg.replace(anchor, helper + anchor, 1)
    emit_anchor = "    for i in 0..defs_len {\n        g.emit_function(i);\n    }\n"
    if emit_anchor not in cg:
        raise SystemExit("js codegen emit loop anchor missing")
    emit_block = '''    if project_links_enabled() {
        let mut ids: Vec<(String, usize)> = g
            .fn_ids
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        ids.sort();
        let parts: Vec<String> = ids
            .iter()
            .map(|(n, i)| format!("({}, {}usize)", rust_string(n), i))
            .collect();
        g.indent = 0;
        g.line(&format!(
            "pub fn __qantara_fn_ids() -> &'static [(&'static str, usize)] {{ &[{}] }}",
            parts.join(", ")
        ));
    }
    for i in 0..defs_len {
        g.emit_function(i);
    }
'''
    cg = cg.replace(emit_anchor, emit_block, 1)
    wr("src/js/codegen.rs", cg)

# Run the rest of apply_d; it skips its codegen block now that the helper exists.
exec(open(".q36/apply_d.py", encoding="utf-8").read())
