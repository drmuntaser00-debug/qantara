import subprocess, glob
def sh(cmd):
    p = subprocess.run(['bash','-c',cmd], capture_output=True, text=True)
    return '$ '+cmd+'\n'+p.stdout+p.stderr
cmds = [
  'grep -rn "fn rust_ident" src/ | head',
  'grep -rn "unknown function" src/ | head -30',
  'grep -n "unknown function" -B 25 -A 10 src/go/codegen.rs | head -120',
  'grep -n "unknown function" -B 20 -A 10 src/go/codegen2.rs src/go/codegen3.rs src/go/codegen4.rs src/go/v29.rs | head -160',
  'grep -n "unknown function" -B 25 -A 10 src/codegen/func.rs src/codegen/expr.rs src/types/collect.rs | head -160',
  'grep -n "__f_" src/js/codegen.rs | head -60',
  'grep -n "__f_" -B 15 -A 25 src/js/codegen.rs | head -200',
  'grep -n "unsupported JavaScript feature" -B 8 -A 8 src/js/parser.rs | head -120',
  'grep -n "export" -B 5 -A 20 src/js/parser.rs | head -120',
  'sed -n "946,1120p" src/js/codegen.rs',
  'grep -n "FuncDef\|fn generate\|funcs" src/go/codegen.rs | head -60',
  'sed -n "83,200p" src/go/codegen.rs',
]
out = []
for c in cmds:
    out.append(sh(c))
open('.inspect3.txt','w').write('\n'.join(out))
