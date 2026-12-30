import pathlib
p = pathlib.Path('src/codegen/expr.rs')
s = p.read_text(encoding='utf-8')
old = '''                            Ok(format!(
                                "{{ let __ni = __qidx({}usize, {}); match __ni {{ {} _ => panic!(\\"namedtuple index out of range\\"), }} }}",
                                fields.len(),
                                iv,
                                arms.join(" ")
                            ))'''
new = '''                            Ok(format!(
                                "{{ let __ni = __qidx({}usize, {}); match __ni {{ {}, _ => panic!(\\"namedtuple index out of range\\"), }} }}",
                                fields.len(),
                                iv,
                                arms.join(", ")
                            ))'''
assert s.count(old) == 1, s.count(old)
s = s.replace(old, new, 1)
p.write_text(s, encoding='utf-8')
print('patched namedtuple match commas')
