patch("src/codegen/mod.rs",
"""mod ir_emit;
mod lib_std;
mod runtime;
mod stmt;""",
"""mod ir_emit;
mod lib_std;
mod runtime;
mod runtime2;
mod stmt;
mod stdlib2;""")

patch("src/codegen/mod.rs",
"""    let stmts: &[Stmt] = &hoisted;
    let info = match collect_program(stmts) {""",
"""    let remapped = crate::stdlib2::remap_imports(&hoisted);
    let stmts: &[Stmt] = &remapped;
    let info = match collect_program(stmts) {""")

patch("src/codegen/mod.rs",
"""    let helpers_txt = helpers::select_helpers(&body);""",
"""    let extra_req = runtime2::extra_requirements(&body);
    let mut scan_body = body.clone();
    scan_body.push_str(&extra_req);
    let mut helpers_txt = helpers::select_helpers(&scan_body);
    helpers_txt.push_str(&runtime2::select_extra_helpers(&body));""")

patch("src/codegen/expr.rs",
"""                    BinOp::Add => {
                        if lt == Ty::Str && rt == Ty::Str {""",
"""                    BinOp::Add => {
                        if let (Ty::Counter(_), Ty::Counter(_)) = (&lt, &rt) {
                            return Ok(format!(
                                "{{ let mut __ca: HashMap<_, i64> = ({}).clone(); for (__k, __v) in ({}).iter() {{ *__ca.entry(__k.clone()).or_insert(0) += *__v; }} __ca.retain(|_, __v| *__v > 0); __ca }}",
                                a, b
                            ));
                        }
                        if lt == Ty::Str && rt == Ty::Str {""")

patch("src/codegen/expr.rs",
"""                    BinOp::Sub => {
                        if let Ty::Set(_) = &lt {""",
"""                    BinOp::Sub => {
                        if let (Ty::Counter(_), Ty::Counter(_)) = (&lt, &rt) {
                            return Ok(format!(
                                "{{ let mut __ca: HashMap<_, i64> = ({}).clone(); for (__k, __v) in ({}).iter() {{ *__ca.entry(__k.clone()).or_insert(0) -= *__v; }} __ca.retain(|_, __v| *__v > 0); __ca }}",
                                a, b
                            ));
                        }
                        if let Ty::Set(_) = &lt {""")

patch("src/codegen/expr.rs",
"""                    Ty::Path => match name.as_str() {
                        "name" => Ok(format!("({}).name()", o)),
                        "suffix" => Ok(format!("({}).suffix()", o)),
                        "stem" => Ok(format!("({}).stem()", o)),
                        "parent" => Ok(format!("({}).parent()", o)),
                        _ => Err(format!("Path has no attribute '{}' in this subset", name)),
                    },""",
"""                    Ty::Path => match name.as_str() {
                        "name" => Ok(format!("({}).name()", o)),
                        "suffix" => Ok(format!("({}).suffix()", o)),
                        "stem" => Ok(format!("({}).stem()", o)),
                        "parent" => Ok(format!("({}).parent()", o)),
                        "parts" => Ok(format!("__qpath_parts(&({}))", o)),
                        _ => Err(format!("Path has no attribute '{}' in this subset", name)),
                    },
                    Ty::Stat => match name.as_str() {
                        "st_size" => Ok(format!("({}).st_size()", o)),
                        _ => Err(format!("stat has no attribute '{}' in this subset", name)),
                    },""")

patch("src/codegen/expr.rs",
"""        if let Some(path) = path_name(obj) {
            let full = format!("{}.{}", path, name);
            if let Some((module, symbol)) = self.modules.resolve_call(&full) {
                return self.module_call_code(&module, &symbol, args, kwargs);
            }
        }""",
"""        if let Some(path) = path_name(obj) {
            let full = format!("{}.{}", path, name);
            if let Some((module, symbol)) = self.modules.resolve_call(&full) {
                if let Some(r) = self.module_call_code2(&module, &symbol, args, kwargs)? {
                    return Ok(r);
                }
                return self.module_call_code(&module, &symbol, args, kwargs);
            }
        }""")

patch("src/codegen/expr.rs",
"""                    "glob" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).glob(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on Path", name)),""",
"""                    "glob" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).glob(&({}))", o, a))
                    }
                    "with_suffix" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("__qpath_with_suffix(&({}), &({}))", o, a))
                    }
                    "with_name" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("__qpath_with_name(&({}), &({}))", o, a))
                    }
                    "relative_to" => {
                        let a = self.gen_expr(&args[0])?;
                        let at = self.expr_ty(&args[0])?;
                        let arg = if at == Ty::Path {
                            format!("({}).__str()", a)
                        } else {
                            a
                        };
                        Ok(format!("__qpath_relative_to(&({}), &({}))", o, arg))
                    }
                    "stat" => Ok(format!("__qpath_stat(&({}))", o)),
                    _ => Err(format!("method '{}' is not supported on Path", name)),""")

patch("src/codegen/expr.rs",
"""            Ty::CsvDictWriter => {
                let o = self.gen_expr(obj)?;
                match name {
                    "writeheader" => Ok(format!("({}).writeheader()", o)),
                    "writerow" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).writerow(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on csv DictWriter", name)),
                }
            }
            other => Err(format!("method '{}' is not supported on {:?}", name, other)),""",
"""            Ty::CsvDictWriter => {
                let o = self.gen_expr(obj)?;
                match name {
                    "writeheader" => Ok(format!("({}).writeheader()", o)),
                    "writerow" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).writerow(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on csv DictWriter", name)),
                }
            }
            Ty::CsvWriterDelim => {
                let o = self.gen_expr(obj)?;
                match name {
                    "writerow" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).writerow(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on csv writer", name)),
                }
            }
            Ty::CsvDictWriterDelim => {
                let o = self.gen_expr(obj)?;
                match name {
                    "writeheader" => Ok(format!("({}).writeheader()", o)),
                    "writerow" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).writerow(&({}))", o, a))
                    }
                    _ => Err(format!("method '{}' is not supported on csv DictWriter", name)),
                }
            }
            Ty::StringIO => {
                let o = self.gen_expr(obj)?;
                match name {
                    "write" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("({}).write(&({}))", o, a))
                    }
                    "getvalue" => Ok(format!("({}).getvalue()", o)),
                    _ => Err(format!("method '{}' is not supported on StringIO", name)),
                }
            }
            other => Err(format!("method '{}' is not supported on {:?}", name, other)),""")

patch("src/codegen/builtins.rs",
"""        if let Some((module, symbol)) = self.modules.symbols.get(name).cloned() {
            return self.module_call_code(&module, &symbol, args, kwargs);
        }""",
"""        if let Some((module, symbol)) = self.modules.symbols.get(name).cloned() {
            if let Some(r) = self.module_call_code2(&module, &symbol, args, kwargs)? {
                return Ok(r);
            }
            return self.module_call_code(&module, &symbol, args, kwargs);
        }""")

patch("src/codegen/builtins.rs",
"""            _ => Err("key= supports a lambda or a named function".to_string()),
        }
    }""",
"""            _ => {
                if let Some(idx) = self.itemgetter_key_index(key) {
                    match elem {
                        Ty::Tuple(ts) => {
                            let i = if idx < 0 { ts.len() as i64 + idx } else { idx };
                            if i < 0 || i as usize >= ts.len() {
                                return Err("itemgetter index out of range for tuple".to_string());
                            }
                            Ok(format!("({}).{}.clone()", arg, i as usize))
                        }
                        Ty::List(_) => Ok(format!(
                            "{{ let __e = ({}).clone(); __e[__qidx(__e.len(), {})].clone() }}",
                            arg, idx
                        )),
                        _ => Err("key=: operator.itemgetter needs tuple or list elements".to_string()),
                    }
                } else {
                    Err("key= supports a lambda or a named function".to_string())
                }
            }
        }
    }""")
