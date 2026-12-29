import pathlib
root = pathlib.Path(__file__).resolve().parent.parent
p = root / "src" / "codegen.rs"
s = p.read_text(encoding="utf-8")
s = s.replace('format!("(({}).as_str() == "{}")", acc, escape_str_lit(s)),', 'format!("(({}).as_str() == \\"{}\\")", acc, escape_str_lit(s)),')
s = s.replace('" __qkw.insert("{}".to_string(), {});",', '" __qkw.insert(\\"{}\\".to_string(), {});",')
a = '                    let base = format!("({})", cond_parts.join(" || "));'
b = '''                    let mut base = format!("({})", cond_parts.join(" || "));
                    let guard_code = match &c.guard {
                        Some(g) => Some(self.gen_cond(g)?),
                        None => None,
                    };
                    if let Some(gc) = &guard_code {
                        if bind_lines.is_empty() {
                            base = format!("({}) && ({})", base, gc);
                        }
                    }'''
s = s.replace(a, b)
c = '''                    if let Some(g) = &c.guard {
                        let gc = self.gen_cond(g)?;
'''
d = '''                    if let Some(gc) = guard_code.as_ref().filter(|_| !bind_lines.is_empty()) {
'''
s = s.replace(c, d)
p.write_text(s, encoding="utf-8")
print("fixup: applied")
