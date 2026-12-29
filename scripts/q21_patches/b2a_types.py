patch("src/lib.rs",
"pub mod project;\npub mod project_v2;\npub mod symtab;",
"pub mod project;\npub mod project_v2;\npub mod stdlib2;\npub mod symtab;")

patch("src/types/mod.rs",
"""    ArgParser(ArgInfo),
    Args(ArgInfo),
    Slice,
}""",
"""    ArgParser(ArgInfo),
    Args(ArgInfo),
    Slice,
    StringIO,
    Stat,
    CsvWriterDelim,
    CsvDictWriterDelim,
}""")

patch("src/types/mod.rs",
"""            Ty::Slice => "QSlice".to_string(),
        }
    }""",
"""            Ty::Slice => "QSlice".to_string(),
            Ty::StringIO => "QStringIO".to_string(),
            Ty::Stat => "QStat".to_string(),
            Ty::CsvWriterDelim => "QCsvWriterD".to_string(),
            Ty::CsvDictWriterDelim => "QCsvDictWriterD".to_string(),
        }
    }""")

patch("src/types/expr.rs",
"""                BinOp::Add => {
                    if a == Ty::Str && b == Ty::Str {""",
"""                BinOp::Add => {
                    if let (Ty::Counter(x), Ty::Counter(y)) = (&a, &b) {
                        if x != y {
                            return Err("Counter addition needs counters with the same key type".to_string());
                        }
                        return Ok(a);
                    }
                    if a == Ty::Str && b == Ty::Str {""")

patch("src/types/expr.rs",
"""                BinOp::Sub => {
                    if let (Ty::Set(x), Ty::Set(y)) = (&a, &b) {""",
"""                BinOp::Sub => {
                    if let (Ty::Counter(x), Ty::Counter(y)) = (&a, &b) {
                        if x != y {
                            return Err("Counter subtraction needs counters with the same key type".to_string());
                        }
                        return Ok(a);
                    }
                    if let (Ty::Set(x), Ty::Set(y)) = (&a, &b) {""")

patch("src/types/expr.rs",
"""        _ => Err("key= supports a lambda or a named function".to_string()),
    }
}""",
"""        _ => {
            if let Some(idx) = crate::stdlib2::itemgetter_index(key, modules) {
                return match elem {
                    Ty::Tuple(ts) => {
                        let i = if idx < 0 { ts.len() as i64 + idx } else { idx };
                        if i < 0 || i as usize >= ts.len() {
                            return Err("itemgetter index out of range for tuple".to_string());
                        }
                        Ok(ts[i as usize].clone())
                    }
                    Ty::List(inner) => Ok((**inner).clone()),
                    _ => Err("key=: operator.itemgetter needs tuple or list elements".to_string()),
                };
            }
            Err("key= supports a lambda or a named function".to_string())
        }
    }
}""")

patch("src/types/expr.rs",
"""                Ty::Path => match name.as_str() {
                    "name" | "suffix" | "stem" => Ok(Ty::Str),
                    "parent" => Ok(Ty::Path),
                    _ => Err(format!("Path has no attribute '{}' in this subset", name)),
                },""",
"""                Ty::Path => match name.as_str() {
                    "name" | "suffix" | "stem" => Ok(Ty::Str),
                    "parent" => Ok(Ty::Path),
                    "parts" => Ok(Ty::List(Box::new(Ty::Str))),
                    _ => Err(format!("Path has no attribute '{}' in this subset", name)),
                },
                Ty::Stat => match name.as_str() {
                    "st_size" => Ok(Ty::Int),
                    _ => Err(format!("stat has no attribute '{}' in this subset", name)),
                },""")

patch("src/types/expr.rs",
"""            if let Some(path) = path_name(obj) {
                let full = format!("{}.{}", path, name);
                if let Some((module, symbol)) = modules.resolve_call(&full) {
                    return module_call_ty(&module, &symbol, args, kwargs, env, funcs, classes, modules);
                }
            }""",
"""            if let Some(path) = path_name(obj) {
                let full = format!("{}.{}", path, name);
                if let Some((module, symbol)) = modules.resolve_call(&full) {
                    if let Some(r) = crate::stdlib2::module_call_ty2(
                        &module, &symbol, args, kwargs, env, funcs, classes, modules,
                    ) {
                        return r;
                    }
                    return module_call_ty(&module, &symbol, args, kwargs, env, funcs, classes, modules);
                }
            }""")

patch("src/types/expr.rs",
"""    if let Some((module, symbol)) = modules.symbols.get(name) {
        let (m, s) = (module.clone(), symbol.clone());
        return module_call_ty(&m, &s, args, kwargs, env, funcs, classes, modules);
    }""",
"""    if let Some((module, symbol)) = modules.symbols.get(name) {
        let (m, s) = (module.clone(), symbol.clone());
        if let Some(r) = crate::stdlib2::module_call_ty2(&m, &s, args, kwargs, env, funcs, classes, modules) {
            return r;
        }
        return module_call_ty(&m, &s, args, kwargs, env, funcs, classes, modules);
    }""")

patch("src/types/expr.rs",
"""            "glob" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("glob() pattern must be a string".to_string());
                }
                Ok(Ty::List(Box::new(Ty::Path)))
            }
            _ => Err(format!("method '{}' is not supported on Path", name)),""",
"""            "glob" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("glob() pattern must be a string".to_string());
                }
                Ok(Ty::List(Box::new(Ty::Path)))
            }
            "with_suffix" | "with_name" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err(format!("{}() needs a string", name));
                }
                Ok(Ty::Path)
            }
            "relative_to" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                let t = arg(0)?;
                if t != Ty::Path && t != Ty::Str {
                    return Err("relative_to() needs a Path or string".to_string());
                }
                Ok(Ty::Path)
            }
            "stat" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Stat)
            }
            _ => Err(format!("method '{}' is not supported on Path", name)),""")

patch("src/types/expr.rs",
"""        Ty::CsvWriter => match name {
            "writerow" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::List(inner) if *inner == Ty::Str => Ok(Ty::Unit),
                    _ => Err("writerow() needs a list of strings".to_string()),
                }
            }
            _ => Err(format!("method '{}' is not supported on csv writer", name)),
        },
        other => Err(format!("method '{}' is not supported on {:?}", name, other)),""",
"""        Ty::CsvWriter => match name {
            "writerow" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::List(inner) if *inner == Ty::Str => Ok(Ty::Unit),
                    _ => Err("writerow() needs a list of strings".to_string()),
                }
            }
            _ => Err(format!("method '{}' is not supported on csv writer", name)),
        },
        Ty::CsvWriterDelim => match name {
            "writerow" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::List(inner) if *inner == Ty::Str => Ok(Ty::Unit),
                    _ => Err("writerow() needs a list of strings".to_string()),
                }
            }
            _ => Err(format!("method '{}' is not supported on csv writer", name)),
        },
        Ty::CsvDictWriterDelim => match name {
            "writeheader" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Unit)
            }
            "writerow" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                match arg(0)? {
                    Ty::Dict(k, v) if *k == Ty::Str && *v == Ty::Str => Ok(Ty::Unit),
                    _ => Err("DictWriter.writerow() needs a dict of str to str".to_string()),
                }
            }
            _ => Err(format!("method '{}' is not supported on csv DictWriter", name)),
        },
        Ty::StringIO => match name {
            "write" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 1)?;
                if arg(0)? != Ty::Str {
                    return Err("StringIO.write() needs a string".to_string());
                }
                Ok(Ty::Int)
            }
            "getvalue" => {
                no_kwargs(name, kwargs)?;
                need_args(name, args, 0)?;
                Ok(Ty::Str)
            }
            _ => Err(format!("method '{}' is not supported on StringIO", name)),
        },
        other => Err(format!("method '{}' is not supported on {:?}", name, other)),""")
