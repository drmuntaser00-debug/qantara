import os

def rd(p):
    with open(p, "r", encoding="utf-8") as f:
        return f.read()

def wr(p, s):
    with open(p, "w", encoding="utf-8") as f:
        f.write(s)

pl = rd("src/project_links.rs")
if "pub fn plan_go" not in pl:
    pl = pl + rd(".q36/go_ext.rs")
pl = pl.replace(
    "if inp.rust.is_none() || infos[idx].pkg.is_empty() {",
    "if infos[idx].pkg.is_empty() {",
)
pl = pl.replace(
    "            if !go_uses_name(&inp.source, &f.name) {\n                continue;\n            }\n",
    "",
)
pl = pl.replace(
    "            let stub_name = format!(\"__q_link_g{}\", count);\n            count += 1;\n",
    "            let stub_name = f.name.clone();\n",
)
wr("src/project_links.rs", pl)

pm = rd("src/project_mode.rs")
anchor = "    // Write modules, per-language mod.rs files and collect entry calls.\n"
if "crate::project_links::plan_go" not in pm:
    if anchor not in pm:
        raise SystemExit("project_mode.rs anchor missing")
    block = '''    // Go: link functions across files of the same package (v0.36.0).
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
        let plans = crate::project_links::plan_go(&inputs);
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

'''
    pm = pm.replace(anchor, block + anchor, 1)
    wr("src/project_mode.rs", pm)

tl = rd("tests/project_links.rs")
if "go_project_links_functions_in_same_package" not in tl:
    tl += '''
#[test]
fn go_project_links_functions_in_same_package() {
    let base = temp_dir("go");
    let proj = base.join("goproj");
    let out = base.join("out");

    write(
        &proj.join("a.go"),
        "package main\\n\\nfunc add(a int, b int) int {\\n    return a + b\\n}\\n",
    );
    write(
        &proj.join("b.go"),
        "package main\\n\\nimport \\"fmt\\"\\n\\nfunc main() {\\n    fmt.Println(add(2, 3))\\n}\\n",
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
    assert!(report.contains("\\"from_file\\": \\"b.go\\""), "{}", report);
    assert!(report.contains("\\"to_file\\": \\"a.go\\""), "{}", report);
    assert!(report.contains("\\"symbol\\": \\"add\\""), "{}", report);
    assert!(report.contains("\\"status\\": \\"linked\\""), "{}", report);
    let a_rs = fs::read_to_string(out.join("src/go/a.rs")).unwrap();
    assert!(a_rs.contains("pub fn add("), "{}", a_rs);
    let b_rs = fs::read_to_string(out.join("src/go/b.rs")).unwrap();
    assert!(b_rs.contains("crate::go::a::add("), "{}", b_rs);
    assert!(!b_rs.contains("\\nfn add("), "{}", b_rs);

    if let Some(stdout) = build_and_run(&out, "goproj") {
        assert!(stdout.contains("5"), "stdout: {}", stdout);
    }
}
'''
    wr("tests/project_links.rs", tl)

print("APPLIED_C")
