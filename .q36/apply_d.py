import os

def rd(p):
    with open(p, "r", encoding="utf-8") as f:
        return f.read()

def wr(p, s):
    with open(p, "w", encoding="utf-8") as f:
        f.write(s)

# 1. js/codegen.rs: project-mode fn table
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
    emit_anchor = "    g.out.push('\\n');
    for i in 0..defs_len {
        g.emit_function(i);
    }
"
    if emit_anchor not in cg:
        raise SystemExit("js codegen emit anchor missing")
    emit_block = '''    g.out.push('\\n');
    if project_links_enabled() {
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

# 2. project_links.rs: append JS extension and fix helper call
pl = rd("src/project_links.rs")
if "pub fn plan_js" not in pl:
    pl = pl + rd(".q36/js_ext.rs")
pl = pl.replace(
    "stub_link(&mut plan0(&mut plan), &inp.rel, &inp.rel, \"*\", &why);",
    "js_stub_link(&mut plan, &inp.rel, &inp.rel, \"*\", &why);",
)
wr("src/project_links.rs", pl)

# 3. project_mode.rs edits
pm = rd("src/project_mode.rs")
old_phase1 = '''    // Phase 1: standalone conversion of every file.
    for j in jobs.iter_mut() {
        let mut fopts = opts.clone();
        fopts.standalone = true;
        match crate::convert_file_opts(&j.source, &j.abs, &fopts) {
'''
new_phase1 = '''    // Phase 1: standalone conversion of every file. JS/TS sources get their
    // `export` markers stripped and the project link table enabled.
    for j in jobs.iter_mut() {
        let mut fopts = opts.clone();
        fopts.standalone = true;
        let mut conv_src = j.source.clone();
        let is_js = j.lang == Lang::Js || j.lang == Lang::Ts;
        if is_js {
            conv_src = crate::project_links::js_clean_source(&j.source);
            crate::js::codegen::set_project_links(true);
        }
        let phase1_res = crate::convert_file_opts(&conv_src, &j.abs, &fopts);
        if is_js {
            crate::js::codegen::set_project_links(false);
        }
        match phase1_res {
'''
if "js_clean_source" not in pm:
    if old_phase1 not in pm:
        raise SystemExit("phase1 anchor missing")
    pm = pm.replace(old_phase1, new_phase1, 1)

js_anchor = "    // Write modules, per-language mod.rs files and collect entry calls.\n"
if "plan_js" not in pm:
    if js_anchor not in pm:
        raise SystemExit("write modules anchor missing")
    js_block = '''    // JS/TS: link imported functions across modules via a shared runtime (v0.36.0).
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
        let plans = crate::project_links::plan_js(&inputs);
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
            if idxs.len() < 2 {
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
    }

'''
    pm = pm.replace(js_anchor, js_block + js_anchor, 1)

old_mod = '''        let lang_dir = src_root.join(ld);
        fs::create_dir_all(&lang_dir)
            .map_err(|e| format!("cannot create {}: {}", lang_dir.display(), e))?;
        fs::write(lang_dir.join("mod.rs"), m)
'''
new_mod = '''        let lang_dir = src_root.join(ld);
        fs::create_dir_all(&lang_dir)
            .map_err(|e| format!("cannot create {}: {}", lang_dir.display(), e))?;
        if let Some(rt) = js_rt.get(*ld) {
            fs::write(lang_dir.join("rt.rs"), rt)
                .map_err(|e| format!("cannot write {}/rt.rs: {}", lang_dir.display(), e))?;
            m.push_str("pub mod rt;\\n");
        }
        fs::write(lang_dir.join("mod.rs"), m)
'''
if "pub mod rt;" not in pm:
    if old_mod not in pm:
        raise SystemExit("mod.rs write anchor missing")
    pm = pm.replace(old_mod, new_mod, 1)
wr("src/project_mode.rs", pm)

# 4. tests
import shutil
tl = rd("tests/project_links.rs")
if "js_project_links_imported_function" not in tl:
    tl += '''
#[test]
fn js_project_links_imported_function() {
    let base = temp_dir("js");
    let proj = base.join("jsproj");
    let out = base.join("out");

    write(
        &proj.join("a.js"),
        "export function add(a, b) {\\n  return a + b;\\n}\\n",
    );
    write(
        &proj.join("b.js"),
        "import { add } from \\"./a.js\\";\\nconsole.log(add(2, 3));\\n",
    );

    let res = Command::new(bin())
        .arg("build")
        .arg(&proj)
        .arg("-o")
        .arg(&out)
        .output()
        .unwrap();
    assert!(
        res.status.success(),
        "qantara build failed:\\nstdout: {}\\nstderr: {}",
        String::from_utf8_lossy(&res.stdout),
        String::from_utf8_lossy(&res.stderr)
    );
    let report = fs::read_to_string(out.join("report.json")).unwrap();
    assert!(report.contains("\\"from_file\\": \\"b.js\\""), "{}", report);
    assert!(report.contains("\\"to_file\\": \\"a.js\\""), "{}", report);
    assert!(report.contains("\\"symbol\\": \\"add\\""), "{}", report);
    assert!(report.contains("\\"status\\": \\"linked\\""), "{}", report);
    let b_rs = fs::read_to_string(out.join("src/js/b.rs")).unwrap();
    assert!(b_rs.contains("crate::js::a::__f_"), "{}", b_rs);
    assert!(b_rs.contains("use super::rt::*;"), "{}", b_rs);

    if let Some(stdout) = build_and_run(&out, "jsproj") {
        assert!(stdout.contains("5"), "stdout: {}", stdout);
    }
}
'''
    wr("tests/project_links.rs", tl)

print("APPLIED_D")
