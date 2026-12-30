import sys

def rep(path, old, new, count=1):
    s = open(path, encoding='utf-8').read()
    n = s.count(old)
    assert n >= 1, "not found in %s: %r" % (path, old[:80])
    s = s.replace(old, new, count)
    open(path, 'w', encoding='utf-8').write(s)

def add(path, content):
    prev = ''
    try:
        prev = open(path, encoding='utf-8').read()
    except FileNotFoundError:
        pass
    if prev:
        open(path, 'w', encoding='utf-8').write(prev + content)
    else:
        open(path, 'w', encoding='utf-8').write(content)

# 1) tuple unpack into '_' must not emit `let mut _`
rep('src/codegen/stmt.rs',
"""                for (i, (tgt, t)) in targets.iter().zip(ts.iter()).enumerate() {
                    if self.declared.contains(tgt) {""",
"""                for (i, (tgt, t)) in targets.iter().zip(ts.iter()).enumerate() {
                    if tgt == "_" {
                        self.line(&format!("let _ = {}.{};", tmp, i));
                        continue;
                    }
                    if self.declared.contains(tgt) {""")

rep('src/codegen/stmt.rs',
"""                    let pat: Vec<String> =
                        vars.iter().map(|v| format!("mut {}", v)).collect();
                    self.line(&format!(
                        "for ({}) in {} {{",
                        pat.join(", "),
                        vec_code
                    ));""",
"""                    let pat: Vec<String> = vars
                        .iter()
                        .map(|v| if v == "_" { "_".to_string() } else { format!("mut {}", v) })
                        .collect();
                    self.line(&format!(
                        "for ({}) in {} {{",
                        pat.join(", "),
                        vec_code
                    ));""")

rep('src/codegen/ir_emit.rs',
"""                    let pat: Vec<String> =
                        vars.iter().map(|v| format!("mut {}", v)).collect();
                    self.line(&format!("for ({}) in {} {{", pat.join(", "), vec_code));""",
"""                    let pat: Vec<String> = vars
                        .iter()
                        .map(|v| if v == "_" { "_".to_string() } else { format!("mut {}", v) })
                        .collect();
                    self.line(&format!("for ({}) in {} {{", pat.join(", "), vec_code));""")

print("patch38 applied")
