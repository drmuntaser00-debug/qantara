import os

def patch(path, old, new):
    s = open(path, encoding="utf-8").read()
    if new in s:
        return
    if old not in s:
        print(f"WARN skip (not found) {path}: {old[:80]!r}")
        return
    if s.count(old) != 1:
        raise SystemExit(f"AMBIGUOUS ({s.count(old)}) in {path}: {old[:120]!r}")
    open(path, "w", encoding="utf-8").write(s.replace(old, new, 1))

def put(path, text):
    if os.path.exists(path) and open(path, encoding="utf-8").read() == text:
        return
    d = os.path.dirname(path)
    if d:
        os.makedirs(d, exist_ok=True)
    open(path, "w", encoding="utf-8").write(text)
