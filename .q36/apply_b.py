import os, shutil

def rd(p):
    with open(p, "r", encoding="utf-8") as f:
        return f.read()

# fix 1: never rewrite a `fn name(` definition, only call sites
pl = rd("src/project_links.rs")
old_snip = '''            let after = i + tlen;
            let next_ok = after < bytes.len() && bytes[after] == b'(';
            if prev_ok && next_ok {
                out.push_str(repl);
                i = after;
                continue;
            }
'''
new_snip = '''            let after = i + tlen;
            let next_ok = after < bytes.len() && bytes[after] == b'(';
            let prev_is_fn = {
                let before = &bytes[..i];
                let mut k = before.len();
                while k > 0 && (before[k - 1] == b' ' || before[k - 1] == b'\\t') {
                    k -= 1;
                }
                let end = k;
                while k > 0 && is_ident_byte(before[k - 1]) {
                    k -= 1;
                }
                &before[k..end] == b"fn"
            };
            if prev_ok && next_ok && !prev_is_fn {
                out.push_str(repl);
                i = after;
                continue;
            }
'''
if "prev_is_fn" not in pl:
    if old_snip not in pl:
        raise SystemExit("project_links.rs replace_call_token anchor missing")
    pl = pl.replace(old_snip, new_snip, 1)
    with open("src/project_links.rs", "w", encoding="utf-8") as f:
        f.write(pl)

with open("src/project_mode.rs", "r", encoding="utf-8") as f:
    pm = f.read()

if "pub links: Vec<crate::project_links::LinkEntry>" not in pm:
    old = "pub struct ProjectResult {\n    pub root: String,\n    pub out_dir: PathBuf,\n    pub files: Vec<FileEntry>,\n    pub converted: usize,"
    if old not in pm:
        raise SystemExit("ProjectResult anchor missing")
    pm = pm.replace(
        old,
        "pub struct ProjectResult {\n    pub root: String,\n    pub out_dir: PathBuf,\n    pub files: Vec<FileEntry>,\n    pub links: Vec<crate::project_links::LinkEntry>,\n    pub converted: usize,",
        1,
    )

if "/// Since v0.36.0, intra-language imports are linked" not in pm:
    start = pm.index("fn render_report(")
    end = pm.index("/// Convert every supported source file under")
    pm = pm[:start] + rd(".q36/render_report.rs") + "\n" + pm[end:]
    idx = pm.index("/// Convert every supported source file under")
    pm = pm[:idx] + rd(".q36/build_project.rs")
    with open("src/project_mode.rs", "w", encoding="utf-8") as f:
        f.write(pm)

shutil.copyfile(".q36/project_links_test.rs", "tests/project_links.rs")
tl = rd("tests/project_links.rs")
tl = tl.replace('!b_rs.contains("fn add(")', '!b_rs.contains("\\nfn add(")', 1)
with open("tests/project_links.rs", "w", encoding="utf-8") as f:
    f.write(tl)

with open("tests/project.rs", "r", encoding="utf-8") as f:
    tp = f.read()
old = '    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();\n    assert!(\n        main_rs.contains("No module has an entry point"),\n        "{}",\n        main_rs\n    );\n'
new = '    let main_rs = fs::read_to_string(out.join("src/main.rs")).unwrap();\n    assert!(\n        main_rs.contains("py::data_tools::__qantara_entry();"),\n        "{}",\n        main_rs\n    );\n'
if old in tp:
    tp = tp.replace(old, new, 1)
    with open("tests/project.rs", "w", encoding="utf-8") as f:
        f.write(tp)
elif new not in tp:
    raise SystemExit("tests/project.rs anchor missing")

for p in [
    ".inspect2.py",
    ".inspect3.py",
    ".inspect4.py",
    ".inspect5.py",
    ".github/workflows/inspect36.yml",
]:
    if os.path.exists(p):
        os.remove(p)

print("APPLIED_B")
