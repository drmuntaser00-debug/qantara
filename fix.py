def patch(path, pairs):
    s = open(path, encoding='utf-8').read()
    for old, new in pairs:
        if old not in s:
            raise SystemExit('missing pattern in %s: %r' % (path, old[:60]))
        s = s.replace(old, new)
    open(path, 'w', encoding='utf-8').write(s)

codegen_pairs = [
    ('''impl<A: QRepr, B: QRepr> QRepr for (A, B) {
    fn qrepr(&self) -> String { format!("({}, {})", self.0.qrepr(), self.1.qrepr()) }
}''',
     '''impl<A: QRepr> QRepr for (A,) {
    fn qrepr(&self) -> String { format!("({},)", self.0.qrepr()) }
}
impl<A: QRepr, B: QRepr> QRepr for (A, B) {
    fn qrepr(&self) -> String { format!("({}, {})", self.0.qrepr(), self.1.qrepr()) }
}'''),
    ('''                    Ty::List(_) => {
                        let i = self.gen_expr(idx)?;
                        let tname = self.fresh("__ix");
                        Ok(format!(
                            "{{ let {} = &({}); (*{})[__qidx({}.len(), {})].clone() }}",
                            tname, o, tname, tname, i
                        ))
                    }
                    Ty::Dict(_, _) => {''',
     '''                    Ty::List(_) => {
                        let i = self.gen_expr(idx)?;
                        let tname = self.fresh("__ix");
                        Ok(format!(
                            "{{ let {} = &({}); (*{})[__qidx({}.len(), {})].clone() }}",
                            tname, o, tname, tname, i
                        ))
                    }
                    Ty::Deque(_) => {
                        let i = self.gen_expr(idx)?;
                        let d = self.fresh("__dq");
                        Ok(format!(
                            "{{ let {} = ({}).clone(); {}[__qidx({}.len(), {})].clone() }}",
                            d, o, d, d, i
                        ))
                    }
                    Ty::Dict(_, _) => {'''),
]

types_pairs = [
    ('''                Ty::List(inner) => {
                    if i != Ty::Int {
                        return Err("list index must be an integer".to_string());
                    }
                    Ok(*inner)
                }
                Ty::Dict(k, v) => {''',
     '''                Ty::List(inner) => {
                    if i != Ty::Int {
                        return Err("list index must be an integer".to_string());
                    }
                    Ok(*inner)
                }
                Ty::Deque(inner) => {
                    if i != Ty::Int {
                        return Err("deque index must be an integer".to_string());
                    }
                    Ok(*inner)
                }
                Ty::Dict(k, v) => {'''),
]

patch('src/codegen.rs', codegen_pairs)
patch('src/types.rs', types_pairs)
print('patched')
