import os, shutil
if not os.path.exists(".q36/project_links.rs"):
    raise SystemExit("missing .q36/project_links.rs")
shutil.copyfile(".q36/project_links.rs", "src/project_links.rs")
with open("src/lib.rs") as f:
    lib = f.read()
if "pub mod project_links;" not in lib:
    old = "pub mod project_mode;\npub mod raw;\n"
    if old not in lib:
        raise SystemExit("lib.rs anchor missing")
    lib = lib.replace(old, "pub mod project_mode;\npub mod project_links;\npub mod raw;\n", 1)
    with open("src/lib.rs", "w") as f:
        f.write(lib)
print("APPLIED_A")
