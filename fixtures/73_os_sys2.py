import os
import os.path
import sys

base = "q73_tmp_dir"
if os.path.isfile(base):
    os.remove(base)
if os.path.isdir(base):
    os.rmdir(base)
print(os.path.isabs(base), os.path.isabs("/tmp"))
os.mkdir(base)
p = os.path.join(base, "a.txt")
with open(p, "w") as f:
    f.write("hello")
print(os.path.exists(p), os.path.isfile(p), os.path.getsize(p))
q = os.path.join(base, "b.txt")
os.rename(p, q)
print(os.path.exists(p), os.path.exists(q))
print(os.path.basename(q), os.path.dirname(q))
print(os.path.split(q))
print(os.path.normpath("a/./b/../c"))
print(os.path.splitext(q))
print(int(os.path.getmtime(q)) > 0)
print(os.getenv("QANTARA_NO_SUCH_ENV_XYZ", "fallback"))
print(os.cpu_count() > 0)
v = sys.version
print(v.startswith("3."))
print(len(sys.argv) >= 1)
os.remove(q)
os.rmdir(base)
