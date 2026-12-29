import glob, os
base = "scripts"
ns = {"__name__": "__patch__"}
exec(compile(open(os.path.join(base, "q21_lib.py"), encoding="utf-8").read(), "q21_lib", "exec"), ns)
patch, put = ns["patch"], ns["put"]
os.makedirs(os.path.join(base, "q21_patches"), exist_ok=True)
for p in sorted(glob.glob(os.path.join(base, "q21_patches", "*.py"))):
    g = {"__name__": "__patch__", "patch": patch, "put": put}
    exec(compile(open(p, encoding="utf-8").read(), p, "exec"), g)
open("/tmp/q21_msg.txt", "w", encoding="utf-8").write(
    open(os.path.join(base, "q21_patches", "msg.txt"), encoding="utf-8").read()
)
print("patches applied")
