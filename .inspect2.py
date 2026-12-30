import os, subprocess, shutil
M = os.path.abspath('target/debug/qantara')
base = '/tmp/ip2'
shutil.rmtree(base, ignore_errors=True)
def w(p, s):
    os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, 'w').write(s)
w(base+'/py/a.py', '''PI = 3
RATE = 1.5
TAG = "hi"
FLAG = True


def add(a, b):
    return a + b


def greet(name):
    return "Hello, " + name


def half(x):
    return x / 2.0


def flag(v):
    return v > 0


def nums(n):
    return [n, n + 1]


def scaled():
    return PI * 2


class Box:
    def __init__(self, v):
        self.v = v

    def get(self):
        return self.v
''')
w(base+'/py/b.py', '''from .a import add, greet, half, flag, nums, scaled, PI, RATE, TAG
import a


def use_all():
    s = add(2, 3)
    g = greet("x")
    h = half(4)
    f = flag(1)
    ns = nums(5)
    sc = scaled()
    c = a.add(10, 20)
    print(s, g, h, f, ns, sc, c)
    print(PI, RATE, TAG)


use_all()
''')
w(base+'/js/a.js', '''function add(a, b) {
  return a + b;
}
function greet(name) {
  return "hi " + name;
}
''')
w(base+'/js/b.js', '''console.log(add(2, 3));
console.log(greet("z"));
''')
w(base+'/js/d.js', '''function add(a, b) {
  return a + b;
}
function ping() {
  return add(1, 2);
}
console.log(ping());
''')
w(base+'/go/a.go', '''package main

func add(a int, b int) int {
    return a + b
}

func greet(name string) string {
    return "hi " + name
}
''')
w(base+'/go/b.go', '''package main

import "fmt"

func main() {
    fmt.Println(add(2, 3))
    fmt.Println(greet("q"))
}
''')
w(base+'/go/c.go', '''package main

import "fmt"

func __q_link_0(a int, b int) int {
    return 0
}

func main() {
    fmt.Println(__q_link_0(2, 3))
}
''')
out = []
def run(args):
    p = subprocess.run([M]+args, capture_output=True, text=True)
    out.append('$ qantara '+' '.join(args))
    out.append('stdout: '+p.stdout)
    out.append('stderr: '+p.stderr)
for l in ['py','js','go']:
    run(['build', base+'/'+l, '-o', base+'/out_'+l, '--lenient'])
for l in ['py','js','go']:
    for root, dirs, files in os.walk(base+'/out_'+l):
        for f in sorted(files):
            if f.endswith('.rs') or f == 'report.json':
                p = os.path.join(root, f)
                out.append('===== '+p+' =====')
                out.append(open(p).read())
open('.inspect2.txt','w').write('\n'.join(out))
