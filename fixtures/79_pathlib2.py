from pathlib import Path

p = Path("data/report.tar.gz")
print(p.name)
print(p.suffix)
print(p.with_suffix(".md"))
print(p.with_name("summary.txt"))
print(Path("data/report.txt").relative_to(Path("data")))
print(list(Path("/a/b/c.txt").parts))
print(Path("notes.txt").with_suffix(""))
f = Path("sample.txt")
f.write_text("hello world")
print(f.stat().st_size)
print(f.exists())
