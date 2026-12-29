#!/usr/bin/env python3
import pathlib, subprocess, tempfile

root = pathlib.Path(__file__).resolve().parent.parent
index = root / "tests" / "golden" / "INDEX.md"
text = index.read_text(encoding="utf-8")
have = set()
for line in text.splitlines():
    t = line.strip()
    if not t or t.startswith("#"):
        continue
    have.add(t.split()[0])

adds = []
fixdir = root / "fixtures"
with tempfile.TemporaryDirectory() as td:
    for f in sorted(fixdir.glob("*.py")):
        name = f.stem
        if name in have:
            continue
        out = subprocess.run(["python3", str(f)], cwd=td, capture_output=True)
        if out.returncode != 0:
            raise SystemExit("golden: fixture %s failed in python: %s" % (name, out.stderr.decode()))
        data = out.stdout
        h = 0xcbf29ce484222325
        for b in data:
            h ^= b
            h = (h * 0x100000001b3) & 0xFFFFFFFFFFFFFFFF
        adds.append("%s %016x %d" % (name, h, len(data)))
if adds:
    if not text.endswith("\n"):
        text += "\n"
    index.write_text(text + "\n".join(adds) + "\n", encoding="utf-8")
    print("golden: added entries", adds)
else:
    print("golden: up to date")
