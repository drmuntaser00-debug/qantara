import os, subprocess, shutil
def sh(cmd):
    p = subprocess.run(['bash','-c',cmd], capture_output=True, text=True)
    return '$ '+cmd+'\n'+p.stdout+p.stderr
M = os.path.abspath('target/debug/qantara')
base = '/tmp/ip4'
shutil.rmtree(base, ignore_errors=True)
os.makedirs(base)
def w(n, s):
    open(os.path.join(base, n), 'w').write(s)
out = []
out.append(sh('sed -n "1,120p" src/ast.rs'))
out.append(sh('grep -n "annot" src/parser.rs | head -30'))
out.append(sh('grep -n "struct Param" -A 12 src/ast.rs'))
out.append(sh('grep -n "annot" src/types/collect.rs | head -30'))
out.append(sh('grep -n "annot" src/codegen/func.rs | head -30'))
out.append(sh('sed -n "40,70p" src/codegen/mod.rs'))
w('ann.py', 'def add(a: int, b: int) -> int:\n    return a + b\n\n\ndef greet(name: str) -> str:\n    return name + "!"\n\n\nprint(add(2, 3))\nprint(greet("x"))\n')
w('stub.py', 'def __q_link_0(a, b):\n    return 0\n\n\ndef __q_link_1(s):\n    return ""\n\n\ndef __q_link_2(x):\n    return 0.0\n\n\ndef __q_link_3(x):\n    return [0]\n\n\ndef use_all():\n    r1 = __q_link_0(2, 3)\n    r2 = __q_link_1("a")\n    r3 = __q_link_2(1.5)\n    r4 = __q_link_3(1)\n    print(r1, r2, r3, r4)\n')
w('stub2.py', 'def __q_link_0(a, b):\n    return 0\n\n\ndef caller(x, y):\n    return __q_link_0(x, y)\n\n\nprint(caller(4, 5))\n')
for f in ['ann.py', 'stub.py', 'stub2.py']:
    p = subprocess.run([M, os.path.join(base, f)], capture_output=True, text=True)
    out.append('### '+f+' rc='+str(p.returncode))
    out.append(p.stdout[-3000:])
    out.append(p.stderr[-2000:])
open('.inspect4.txt','w').write('\n'.join(out))
