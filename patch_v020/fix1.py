import pathlib

p = pathlib.Path('src/types/expr.rs')
s = p.read_text(encoding='utf-8')
old = '''            if !matches!(elem, Ty::Int | Ty::Float | Ty::Str) {
                return Err("sorted() is only supported for numbers and strings".to_string());
            }'''
new = '''            if !matches!(elem, Ty::Int | Ty::Float | Ty::Str | Ty::Tuple(_)) {
                return Err("sorted() is only supported for numbers, strings and tuples".to_string());
            }'''
if s.count(old) != 1:
    raise SystemExit('fix1 anchor count %d' % s.count(old))
p.write_text(s.replace(old, new, 1), encoding='utf-8')
