import io

def patch(path, pairs):
    s = open(path, encoding='utf-8').read()
    for old, new in pairs:
        if old not in s:
            raise SystemExit('missing pattern in %s: %r' % (path, old[:60]))
        s = s.replace(old, new)
    open(path, 'w', encoding='utf-8').write(s)

types_pairs = [
    ('use crate::ast::BoolOp;\n', ''),
    ('if let Expr::Int(n) = idx {', 'if let Expr::Int(n) = &**idx {'),
    ('''                        "key" => {
                            has_key = true;
                            match &**v {
                                Expr::Lambda { params, body } => {
                                    let kt = infer_lambda_body(
                                        params,
                                        body,
                                        &[(**inner).clone()],''',
     '''                        "key" => {
                            has_key = true;
                            match v {
                                Expr::Lambda { params, body } => {
                                    let kt = infer_lambda_body(
                                        params,
                                        &**body,
                                        &[(**inner).clone()],'''),
    ('''                    "key" => match &**v {
                        Expr::Lambda { params, body } => {
                            let kt = infer_lambda_body(
                                params,
                                body,
                                &[elem.clone()],''',
     '''                    "key" => match v {
                        Expr::Lambda { params, body } => {
                            let kt = infer_lambda_body(
                                params,
                                &**body,
                                &[elem.clone()],'''),
    ('Ty::List(other) if other == **inner => Ok(Ty::Unit),',
     'Ty::List(other) if other.as_ref() == inner.as_ref() => Ok(Ty::Unit),'),
]

codegen_pairs = [
    ('''            Expr::Attr { obj, attr } => {
                if matches!(&**obj, Expr::Name(n) if n == "self") {''',
     '''            Expr::Attr { obj, name: attr } => {
                if matches!(&**obj, Expr::Name(n) if n == "self") {'''),
    ('if t == Ty::Class(_) {', 'if matches!(t, Ty::Class(_)) {'),
]

patch('src/types.rs', types_pairs)
patch('src/codegen.rs', codegen_pairs)
print('patched')
