import os, shutil

def rd(p):
    with open(p, "r", encoding="utf-8") as f:
        return f.read()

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

# stage b commit removes the .q36 helper directory itself
print("APPLIED_B")
