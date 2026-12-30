import os, subprocess, shutil
def sh(cmd):
    p = subprocess.run(['bash','-c',cmd], capture_output=True, text=True)
    return '$ '+cmd+'\n'+p.stdout+p.stderr
M = os.path.abspath('target/debug/qantara')
base = '/tmp/ip5'
shutil.rmtree(base, ignore_errors=True)
os.makedirs(base)
def w(n, s):
    open(os.path.join(base, n), 'w').write(s)
out = []
out.append(sh('sed -n "1800,1835p" src/types/collect.rs'))
w('m1.py', '''from .a import add
import a

s = add(2, 3)
print(s)
print(a.add(4, 5))
''')
w('m2.py', '''from .a import add


def add(a: int, b: int) -> int:
    return 0


print(add(2, 3))
''')
w('m3.py', '''class a:
    @staticmethod
    def add(x: int, y: int) -> int:
        return 0


print(a.add(4, 5))
''')
w('m4.py', '''from .a import add
import a

def use_all():
    s = add(2, 3)
    c = a.add(4, 5)
    print(s, c)


use_all()
''')
for f in ['m1.py', 'm2.py', 'm3.py', 'm4.py']:
    p = subprocess.run([M, os.path.join(base, f)], capture_output=True, text=True)
    out.append('### '+f+' rc='+str(p.returncode))
    out.append(p.stdout[-2500:])
    out.append('STDERR:'+p.stderr[-1500:])
open('.inspect5.txt','w').write('\n'.join(out))
