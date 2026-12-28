old = """                    Ty::DefaultDict(_, v) => {
                        let k = self.gen_expr(idx)?;
                        let def = v
                            .default_rust()
                            .ok_or_else(|| "defaultdict value has no default".to_string())?;
                        Ok(format!(
                            "({}).get(&({})).cloned().unwrap_or({})",
                            o, k, def
                        ))
                    }"""
new = """                    Ty::DefaultDict(_, v) => {
                        let k = self.gen_expr(idx)?;
                        let def = v
                            .default_rust()
                            .ok_or_else(|| "defaultdict value has no default".to_string())?;
                        if let Expr::Name(n) = obj.as_ref() {
                            let kn = self.fresh("__dk");
                            let en = self.fresh("__de");
                            Ok(format!(
                                "{{ let {} = ({}).clone(); let {} = {}.entry({}).or_insert({}); (*{}).clone() }}",
                                kn, k, en, n, kn, def, en
                            ))
                        } else {
                            Ok(format!(
                                "({}).get(&({})).cloned().unwrap_or({})",
                                o, k, def
                            ))
                        }
                    }"""
s = open('src/codegen.rs', encoding='utf-8').read()
if old not in s:
    raise SystemExit('pattern not found')
s = s.replace(old, new, 1)
open('src/codegen.rs', 'w', encoding='utf-8').write(s)
print('patched defaultdict index insert')
