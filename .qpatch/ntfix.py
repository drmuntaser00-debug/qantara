import pathlib
p = pathlib.Path('src/stdlib2.rs')
s = p.read_text(encoding='utf-8')
old = '''        if let Stmt::Assign { name, value } = s {
            if let Expr::Call { name: cname, args, kwargs } = value {
                if is_nt_call(cname) && kwargs.is_empty() && args.len() == 2 {
'''
new = '''        if let Stmt::Assign { name, value } = s {
            let norm: Option<(String, &Vec<Expr>, &Vec<(String, Expr)>)> = match value {
                Expr::Call { name: cname, args, kwargs } => Some((cname.clone(), args, kwargs)),
                Expr::MethodCall { obj, name: mname, args, kwargs } if mname == "namedtuple" => {
                    match &**obj {
                        Expr::Name(m) if coll_aliases.iter().any(|a| a == m) => {
                            Some(("collections.namedtuple".to_string(), args, kwargs))
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            if let Some((cname, args, kwargs)) = norm {
                if is_nt_call(&cname) && kwargs.is_empty() && args.len() == 2 {
'''
assert s.count(old) == 1, s.count(old)
s = s.replace(old, new, 1)
p.write_text(s, encoding='utf-8')
print('patched namedtuple method call')
