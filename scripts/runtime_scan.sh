#!/usr/bin/env bash
# runtime_scan.sh — build a converted Qantara project and run each module's
# __qantara_entry() in isolation, reporting ok / panic / timeout / skipped.
#
# Usage:
#   scripts/runtime_scan.sh [options] <source-dir>
#
# Options:
#   --qantara <bin>     qantara executable (default: $QANTARA_BIN or ./target/release/qantara or `qantara` on PATH)
#   --out <dir>         output crate dir (default: <source-dir>.qantara-scan)
#   --timeout <sec>     per-module timeout (default: 5)
#   --limit <n>         only run the first n modules (debugging)
#   --no-python         skip the Python comparison
#   --allow-argv        do not skip modules that read sys.argv / input()
#   -h, --help
#
# Output: a human summary on stdout and a machine-readable <out>/scan-report.json.
set -u
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
QANTARA="${QANTARA_BIN:-}"
OUT=""
TIMEOUT=5
LIMIT=0
COMPARE_PY=1
ALLOW_ARGV=0
SRC=""
while [ $# -gt 0 ]; do
  case "$1" in
    --qantara) QANTARA="$2"; shift 2;;
    --out) OUT="$2"; shift 2;;
    --timeout) TIMEOUT="$2"; shift 2;;
    --limit) LIMIT="$2"; shift 2;;
    --no-python) COMPARE_PY=0; shift;;
    --allow-argv) ALLOW_ARGV=1; shift;;
    -h|--help) sed -n '2,20p' "$0"; exit 0;;
    -*) echo "unknown option: $1" >&2; exit 2;;
    *) SRC="$1"; shift;;
  esac
done
if [ -z "$SRC" ]; then echo "usage: $0 [options] <source-dir>" >&2; exit 2; fi
if [ ! -d "$SRC" ]; then echo "source dir not found: $SRC" >&2; exit 2; fi
SRC="$(cd "$SRC" && pwd)"
if [ -z "$QANTARA" ]; then
  if [ -x "$SCRIPT_DIR/../target/release/qantara" ]; then QANTARA="$SCRIPT_DIR/../target/release/qantara"
  elif command -v qantara >/dev/null 2>&1; then QANTARA="qantara"
  else echo "qantara binary not found (use --qantara <bin> or QANTARA_BIN)" >&2; exit 2; fi
fi
if [ -z "$OUT" ]; then OUT="${SRC%/}.qantara-scan"; fi
mkdir -p "$OUT"
echo "[scan] converting $SRC with $QANTARA"
"$QANTARA" build "$SRC" -o "$OUT" --lenient --quiet || { echo "qantara build failed" >&2; exit 1; }

# Inspect/edit generated sources (panic trace + one entry per process) with Python.
python3 - "$OUT" <<'PY'
import json, os, re, sys
out = sys.argv[1]
report = json.load(open(os.path.join(out, "report.json")))
# Patch generated modules: expose QError kind/message on stderr, and drop any
# global silent panic hook installed by an entry.
patched = 0
for root, _, files in os.walk(os.path.join(out, "src")):
    for fn in files:
        if not fn.endswith(".rs"):
            continue
        p = os.path.join(root, fn)
        s = open(p, encoding="utf-8").read()
        o = s
        s = s.replace("    std::panic::set_hook(std::boxed::Box::new(|_| {}));\n", "")
        s = s.replace("std::panic::set_hook(std::boxed::Box::new(|_| {}));", "")
        s = s.replace(
            "fn __qraise(kind: &str, msg: String) -> ! {\n    std::panic::panic_any(QError { kind: kind.to_string(), msg })\n}",
            "fn __qraise(kind: &str, msg: String) -> ! {\n    eprintln!(\"QERROR {}: {}\", kind, msg);\n    std::panic::panic_any(QError { kind: kind.to_string(), msg })\n}",
        )
        s = s.replace(
            "std::panic::panic_any(QError { kind: \"IndexError\".to_string(), msg: \"index out of range\".to_string() });",
            "{ eprintln!(\"QERROR IndexError: index out of range\"); std::panic::panic_any(QError { kind: \"IndexError\".to_string(), msg: \"index out of range\".to_string() }); }",
        )
        if s != o:
            open(p, "w", encoding="utf-8").write(s)
            patched += 1
main = os.path.join(out, "src", "main.rs")
ms = open(main, encoding="utf-8").read()
calls = []
seen = set()
for m in re.finditer(r"\b([a-z][a-z0-9_]*::[A-Za-z0-9_]+)::__qantara_entry\(\);", ms):
    c = m.group(1)
    if c not in seen:
        seen.add(c); calls.append(c)
if not calls:
    print("[scan] no entry modules found", file=sys.stderr)
    sys.exit(1)
mods = []
for m in re.finditer(r"^mod\s+([A-Za-z_][A-Za-z0-9_]*)\s*;", ms, re.M):
    mods.append(m.group(1))
body = []
body.append("// generated runtime scanner dispatcher")
for md in mods:
    body.append(f"mod {md};")
body.append("fn main() {")
body.append("    let args: Vec<String> = std::env::args().collect();")
body.append("    if args.len() < 2 { eprintln!(\"usage: scan <module>\"); std::process::exit(2); }")
body.append("    match args[1].as_str() {")
for c in calls:
    body.append(f"        \"{c}\" => {{ let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{ {c}::__qantara_entry(); }})); if r.is_err() {{ std::process::exit(101); }} }},")
body.append("        other => { eprintln!(\"unknown module: {}\", other); std::process::exit(2); }")
body.append("    }")
body.append("}")
open(main, "w", encoding="utf-8").write("\n".join(body) + "\n")
open(os.path.join(out, ".scan_calls.txt"), "w").write("\n".join(calls) + "\n")
print(f"[scan] patched {patched} generated files, {len(calls)} entry modules")
PY
if [ $? -ne 0 ]; then exit 1; fi

echo "[scan] cargo build --release"
( cd "$OUT" && cargo build --release --quiet ) || { echo "cargo build failed" >&2; exit 1; }
BIN_NAME=$(python3 -c "import re,sys; s=open('$OUT/Cargo.toml').read(); print(re.search(r'name\\s*=\\s*\"([^\"]+)\"', s).group(1))")
BIN="$OUT/target/release/$BIN_NAME"

echo "[scan] running modules (timeout ${TIMEOUT}s)"
python3 - "$OUT" "$SRC" "$BIN" "$TIMEOUT" "$LIMIT" "$COMPARE_PY" "$ALLOW_ARGV" <<'PY'
import collections, concurrent.futures, json, os, re, subprocess, sys, time
out, src, binp, timeout, limit, compare_py, allow_argv = sys.argv[1:8]
timeout = float(timeout); limit = int(limit); compare_py = compare_py == "1"; allow_argv = allow_argv == "1"
calls = [l.strip() for l in open(os.path.join(out, ".scan_calls.txt")) if l.strip()]
report = json.load(open(os.path.join(out, "report.json")))
by_path = {f["path"]: f for f in report.get("files", [])}
# map rust module "py::a_b" back to path via report rust_module
mod_to_path = {}
for f in report.get("files", []):
    rm = f.get("rust_module")
    if rm and f.get("lang") == "py":
        mod_to_path[rm] = f["path"]
third = collections.defaultdict(set)
testonly = collections.defaultdict(set)
for t in report.get("third_party", []):
    if t.get("category") == "test-only":
        testonly[t["path"]].add(t.get("module", ""))
    else:
        third[t["path"]].add(t.get("module", ""))

SKIP_PY = re.compile(r"^\s*(?:import|from)\s+(socket|urllib|requests|httpx|http\.server|http\.client|ftplib|smtplib|telnetlib|xmlrpc)\b", re.M)
NET_USE = re.compile(r"\b(socket\.|urllib\.request|requests\.|httpx\.|http\.server)\b")

entries = []
skipped = []
skipped_reasons = collections.Counter()
for m in calls:
    rel = mod_to_path.get(m)
    if rel is None:
        continue
    p = os.path.join(src, rel)
    try:
        source = open(p, encoding="utf-8", errors="replace").read()
    except OSError:
        source = ""
    why = None
    if rel in third:
        why = "third-party import"
    elif NET_USE.search(source) or SKIP_PY.search(source):
        why = "network"
    elif not allow_argv and (re.search(r"\binput\s*\(", source) or "sys.stdin" in source or "sys.argv" in source):
        why = "stdin/argv"
    elif rel in testonly and re.search(r"\b(doctest|timeit|pytest|unittest|hypothesis|pprint|testmod)\b", source):
        # test harness in the entry path; modules whose entry calls it will stub
        why = None
    if why:
        skipped.append({"module": m, "path": rel, "reason": why})
        skipped_reasons[why] += 1
        continue
    entries.append((m, rel))
if limit > 0:
    entries = entries[:limit]

def run_one(entry):
    m, rel = entry
    env = dict(os.environ)
    env["QANTARA_PANIC_TRACE"] = "1"
    try:
        p = subprocess.run([binp, m], capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL, env=env)
        rc, out_s, err = p.returncode, p.stdout, p.stderr
        if rc == 0:
            return {"module": m, "path": rel, "status": "ok", "rc": 0, "reason": "", "stdout": out_s[-2000:]}
        qm = re.findall(r"QERROR ([^\n]+)", err)
        if qm:
            reason = qm[-1]
        else:
            mm = re.search(r"panicked at [^\n]*\n(.*?)(?:\nnote:|\Z)", err, re.S)
            reason = (mm.group(1) if mm else (err.strip().split("\n")[-1] if err.strip() else "unknown panic")).strip().split("\n")[0]
        return {"module": m, "path": rel, "status": "panic", "rc": rc, "reason": reason[:400], "stdout": out_s[-2000:]}
    except subprocess.TimeoutExpired:
        return {"module": m, "path": rel, "status": "timeout", "rc": -1, "reason": "", "stdout": ""}

t0 = time.time()
results = []
with concurrent.futures.ThreadPoolExecutor(max_workers=4) as ex:
    results = list(ex.map(run_one, entries))
elapsed = round(time.time() - t0, 2)

# classify stub panics separately in the summary while keeping status=panic
def is_stub(r):
    return "NotImplementedError: qantara" in r.get("reason", "") or "skipped class" in r.get("reason", "")

counts = collections.Counter()
status_counts = collections.Counter()
for r in results:
    if r["status"] == "ok": status_counts["ok"] += 1
    elif r["status"] == "timeout": status_counts["timeout"] += 1
    else:
        status_counts["panic"] += 1
        if is_stub(r): status_counts["panic_stub"] += 1
        else: status_counts["panic_runtime"] += 1
reasons = collections.Counter()
examples = {}
for r in results:
    if r["status"] == "panic":
        key = r["reason"]
        reasons[key] += 1
        examples.setdefault(key, r["module"])

# optional Python comparison on deterministic no-arg entries
py_summary = None
if compare_py:
    def run_py(entry):
        m, rel = entry
        p = os.path.join(src, rel)
        env = dict(os.environ)
        env["PYTHONDONTWRITEBYTECODE"] = "1"
        try:
            r = subprocess.run([sys.executable if False else "python3", p], cwd=src, capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL, env=env)
            return m, rel, r.returncode, r.stdout[-2000:], r.stderr[-600:]
        except subprocess.TimeoutExpired:
            return m, rel, "timeout", "", ""
        except FileNotFoundError:
            return m, rel, "nopy", "", ""
    ok_map = {r["module"]: r for r in results if r["status"] == "ok"}
    # compare only modules that looked deterministic: no obvious randomness/time/network
    deterministic = []
    for m, rel in entries:
        if m not in ok_map: continue
        try: s = open(os.path.join(src, rel), encoding="utf-8", errors="replace").read()
        except OSError: continue
        if re.search(r"\b(random|time|datetime\.now|perf_counter|uuid|os\.urandom)\b", s):
            continue
        deterministic.append((m, rel))
    same = 0; diff = []; py_fail = 0; py_other = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as ex:
        for m, rel, rc, pout, perr in ex.map(run_py, deterministic):
            if rc == "nopy": py_other += 1; continue
            if rc == "timeout": py_other += 1; continue
            if rc != 0: py_fail += 1; continue
            r = ok_map[m]
            if r["stdout"].strip() == pout.strip(): same += 1
            else: diff.append({"module": m, "path": rel})
    py_summary = {"checked": len(deterministic), "same_stdout": same, "different_stdout": len(diff), "python_failed": py_fail, "other": py_other, "different_examples": diff[:30]}

summary = {
    "source": src,
    "total_entry_modules": len(calls),
    "skipped": len(skipped),
    "skipped_by_reason": dict(skipped_reasons),
    "tried": len(results),
    "ok": status_counts["ok"],
    "panic": status_counts["panic"],
    "panic_stub": status_counts["panic_stub"],
    "panic_runtime": status_counts["panic_runtime"],
    "timeout": status_counts["timeout"],
    "elapsed_sec": elapsed,
    "top_panic_reasons": [{"reason": k, "count": v, "example": examples.get(k, "")} for k, v in reasons.most_common(20)],
    "python_compare": py_summary,
}
res = {"summary": summary, "skipped": skipped, "results": results}
json.dump(res, open(os.path.join(out, "scan-report.json"), "w"), ensure_ascii=False, indent=1)
print(json.dumps(summary, ensure_ascii=False, indent=2))
PY
