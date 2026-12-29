#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
QANTARA_BIN="${QANTARA_BIN:-$ROOT/target/release/qantara}"
if [ ! -x "$QANTARA_BIN" ]; then
  echo "qantara binary not found at $QANTARA_BIN (run: cargo build --release)" >&2
  exit 1
fi
export QANTARA_BIN ROOT
export BENCH_DATE_UTC="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
export BENCH_COMMIT="${GITHUB_SHA:-local}"
export BENCH_MACHINE="${BENCH_MACHINE:-GitHub Actions ubuntu-latest}"
python3 - <<'PY'
import os, shutil, statistics, subprocess, sys, tempfile, time

root = os.environ["ROOT"]
qbin = os.environ["QANTARA_BIN"]
cases = ["loop_sum", "string_ops", "list_ops", "dict_ops"]
runs = 3

def time_cmd(cmd, cwd=None, capture=False):
    t0 = time.perf_counter()
    p = subprocess.run(
        cmd,
        cwd=cwd,
        stdout=subprocess.PIPE if capture else subprocess.DEVNULL,
        stderr=subprocess.PIPE,
    )
    dt = time.perf_counter() - t0
    if p.returncode != 0:
        sys.stderr.write(p.stderr.decode("utf-8", "replace"))
        raise SystemExit("command failed: %s" % (cmd,))
    return dt, p.stdout

rows = []
tmp = tempfile.mkdtemp(prefix="qantara_bench_")
try:
    for name in cases:
        py_file = os.path.join(root, "bench", name + ".py")
        rs_file = os.path.join(tmp, name + ".rs")
        bin_file = os.path.join(tmp, name)
        gen = subprocess.run([qbin, py_file], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if gen.returncode != 0:
            sys.stderr.write(gen.stderr.decode("utf-8", "replace"))
            raise SystemExit("generation failed for %s" % name)
        with open(rs_file, "wb") as f:
            f.write(gen.stdout)
        src_bytes = len(gen.stdout)

        py_outs = []
        py_times = []
        for _ in range(runs):
            dt, out = time_cmd(["python3", py_file], capture=True)
            py_times.append(dt)
            py_outs.append(out)

        compile_times = []
        for _ in range(runs):
            try:
                os.remove(bin_file)
            except FileNotFoundError:
                pass
            dt, _ = time_cmd(["rustc", "--edition=2021", "-O", rs_file, "-o", bin_file])
            compile_times.append(dt)

        rs_outs = []
        rs_times = []
        for _ in range(runs):
            dt, out = time_cmd([bin_file], capture=True)
            rs_times.append(dt)
            rs_outs.append(out)

        if py_outs[0] != rs_outs[0]:
            raise SystemExit(
                "%s: output mismatch\npython: %r\nrust:   %r"
                % (name, py_outs[0], rs_outs[0])
            )
        rows.append((
            name,
            statistics.median(py_times),
            statistics.median(compile_times),
            statistics.median(rs_times),
            src_bytes,
        ))
finally:
    shutil.rmtree(tmp, ignore_errors=True)

def ms(x):
    return "%.1f" % (x * 1000.0)

lines = []
lines.append("# نتائج قياس الأداء")
lines.append("")
lines.append("- التاريخ (UTC): %s" % os.environ["BENCH_DATE_UTC"])
lines.append("- Ø§ÙÙÙÙÙØª: %s" % os.environ["BENCH_COMMIT"])
lines.append("- Ø§ÙØ¬ÙØ§Ø²: %s â Ø£Ø±ÙØ§Ù§Ø³ØªØ±Ø´Ø§Ø¯ÙØ© (ÙØ³ÙØ· 3 ØªØ´ØºÙÙØ§ØªØØ¤ÙØª CI ÙÙÙ Ø¶Ø¬ÙØ¬)" % os.environ["BENCH_MACHINE"])
lines.append("")
lines.append("| Ø§ÙØ¨Ø±ÙØ§Ù | Python (ÙÙÙ Ø«Ø§ÙÙØ©) | ØªØ±Ø¬Ùc -O (ÙÙÙÙ Ø«Ø§ÙÙØ©) | Rust (ÙÙÙ Ø«Ø§ÙÙØ©) | Ø­Ø¬ÙÙÙØ¯Ø± (Ø¨Ø§ÙØª) | Ø³Ø±Ø¹Ø© Rust ÙØ§Ø¨Ù Python |")
lines.append("|---|---:|---:|---:|---:|---:|")
for name, py_t, cc_t, rs_t, sz in rows:
    speed = (py_t / rs_t) if rs_t > 0 else 0.0
    lines.append("| %s | %s | %s | %s | %d | %.1fx |" % (name, ms(py_t), ms(cc_t), ms(rs_t), sz, speed))
lines.append("")
lines.append("ØªÙÙÙØª Python ÙRust ÙÙ Ø²Ù ØªØ´ØºÙÙ Ø§ÙØ¹ÙÙØ© ÙØ§ÙØ© (Ø¨Ø¯Ø¡ Ø§ÙØªØ´ØºÙÙ + Ø§ÙØªÙÙÙØ°). Ø§ÙØªØ±Ø¬Ù Ø¨Ù rustc --edition=2021 -O. ÙØ§ ØªÙØ¬Ø¯ Ø£Ù Ø§Ø®ØªØ¨Ø§Ø±Ø§Øª Ø¹ÙÙ Ø§ÙØ£Ø²ÙÙØ©Ø ÙØ§ÙØ§Ø®ØªØ¨Ø§Ø± Ø§ÙÙØ­ÙØ¯ Ø£Ù Ø§ÙØ¨Ø±Ø§Ù ØªØ¹Ù ÙÙØ§ØªØ¬ Rust ÙØ·Ø§Ø¨Ù Python.")

# Parallel conversion synthetic benchmark: 200 chained modules, -j1 vs default jobs.
tdir = tempfile.mkdtemp(prefix="qantara_scale_")
try:
    for i in range(200):
        if i + 1 < 200:
            body = "from mod%03d import f%03d\ndef f%03d(x):\n    return f%03d(x) + 1\n" % (i+1, i+1, i, i+1)
        else:
            body = "def f%03d(x):\n    return x\n" % i
        with open(os.path.join(tdir, "mod%03d.py" % i), "w", encoding="utf-8") as f:
            f.write(body)
    main_py = os.path.join(tdir, "main.py")
    with open(main_py, "w", encoding="utf-8") as f:
        f.write("from mod000 import f000\nprint(f000(1))\n")
    t_seq = []
    out_seq = None
    for _ in range(runs):
        dt, out = time_cmd([qbin, "-j", "1", main_py], capture=True)
        t_seq.append(dt)
        out_seq = out
    t_par = []
    for _ in range(runs):
        dt, out = time_cmd([qbin, main_py], capture=True)
        t_par.append(dt)
        if out != out_seq:
            raise SystemExit("parallel output differs from -j1 on synthetic project")
    seq_med = statistics.median(t_seq)
    par_med = statistics.median(t_par)
    speed = (seq_med / par_med) if par_med > 0 else 0.0
    lines.append("")
    lines.append("## الترجمة المتوازية (مشروع صناعي: 200 موديول متسلسل الاستيراد)")
    lines.append("")
    lines.append("- `-j1`: %s مللي ثانية" % ms(seq_med))
    lines.append("- التوازي (الافتراضي): %s مللي ثانية" % ms(par_med))
    lines.append("- السرعة: %.2fx (والناتج مطابق بالبايت)" % speed)
finally:
    shutil.rmtree(tdir, ignore_errors=True)

text = "\n".join(lines) + "\n"
os.makedirs(os.path.join(root, "bench"), exist_ok=True)
with open(os.path.join(root, "bench", "RESULTS.md"), "w", encoding="utf-8") as f:
    f.write(text)
print(text)
PY
