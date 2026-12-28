old = """            // put field types into working for self.field references in method bodies
            working.insert(cname.clone(), info.clone());"""
new = """            // propagate inherited field types (and matching base init args) to the base class
            // so base methods are inferred even when only the subclass is constructed
            if let Some(bname) = info.base.clone() {
                if let Some(mut binfo) = working.get(&bname).cloned() {
                    for (f, t) in &info.fields {
                        if let Some(slot) = binfo.fields.iter_mut().find(|(n, _)| n == f) {
                            slot.1 = t.clone();
                        }
                    }
                    let base_inits = binfo.field_inits.clone();
                    for (f, init_e) in &base_inits {
                        if let Expr::Name(p) = init_e {
                            if let Some(pi) = binfo.init_params.iter().position(|x| x == p) {
                                if let Some((_, t)) = info.fields.iter().find(|(n, _)| n == f) {
                                    if pi < binfo.init_args.len() {
                                        binfo.init_args[pi] = t.clone();
                                    }
                                }
                            }
                        }
                    }
                    working.insert(bname, binfo);
                }
            }
            // put field types into working for self.field references in method bodies
            working.insert(cname.clone(), info.clone());"""
s = open('src/types.rs', encoding='utf-8').read()
if old not in s:
    raise SystemExit('pattern not found')
s = s.replace(old, new, 1)
open('src/types.rs', 'w', encoding='utf-8').write(s)
print('patched inheritance field types')
