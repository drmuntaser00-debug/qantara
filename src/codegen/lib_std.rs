use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Pattern, Stmt, UnOp};
use crate::types::{
    bind_call, collect_program, BoundArg, BoundCall, elem_type_of_iter, infer_ty, module_attr_ty, path_name,
    stmts_have_yield, ArgDefault, ClassInfo, FuncSig, MethodInfo, ModuleEnv, Ty,
};

use super::*;

impl Gen {
    pub(crate) fn module_attr_code(&self, module: &str, symbol: &str) -> Result<String, String> {
        match (module, symbol) {
            ("math", "pi") => Ok("std::f64::consts::PI".to_string()),
            ("math", "e") => Ok("std::f64::consts::E".to_string()),
            ("math", "tau") => Ok("std::f64::consts::TAU".to_string()),
            ("math", "inf") => Ok("f64::INFINITY".to_string()),
            ("math", "nan") => Ok("f64::NAN".to_string()),
            ("sys", "argv") => Ok("__qargv()".to_string()),
            ("sys", "version") => Ok("String::from(\"3.12.0\")".to_string()),
            ("sys", "stderr") => Ok("QStderr".to_string()),
            ("sys", "maxsize") => Ok("i64::MAX".to_string()),
            ("os", "sep") | ("os", "pathsep") | ("os.path", "sep") | ("os.path", "pathsep") => {
                Ok("String::from(std::path::MAIN_SEPARATOR.to_string())".to_string())
            }
            ("string", "ascii_letters") => Ok(
                "String::from(\"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ\")".to_string(),
            ),
            ("string", "ascii_lowercase") => {
                Ok("String::from(\"abcdefghijklmnopqrstuvwxyz\")".to_string())
            }
            ("string", "ascii_uppercase") => {
                Ok("String::from(\"ABCDEFGHIJKLMNOPQRSTUVWXYZ\")".to_string())
            }
            ("string", "digits") => Ok("String::from(\"0123456789\")".to_string()),
            ("string", "punctuation") => Ok(
                "String::from(\"!\\\"#$%&'()*+,-./:;<=>?@[\\\\]^_`{|}~\")".to_string(),
            ),
            ("string", "whitespace") => {
                Ok("String::from(\" \\t\\n\\r\\x0b\\x0c\")".to_string())
            }
            ("string", "hexdigits") => {
                Ok("String::from(\"0123456789abcdefABCDEF\")".to_string())
            }
            ("re", "IGNORECASE") | ("re", "I") => Ok("2i64".to_string()),
            ("typing", "TYPE_CHECKING") => Ok("false".to_string()),
            ("flask", "request") => Ok("QFlaskRequest".to_string()),
            ("flask", "current_app") => Ok("__qflask_current()".to_string()),
            ("flask", "request.method") => Ok("__qflask_req_method()".to_string()),
            ("flask", "request.path") => Ok("__qflask_path()".to_string()),
            ("flask", "request.args") => Ok("__qflask_req_all(\"args\")".to_string()),
            ("flask", "request.form") => Ok("__qflask_req_all(\"form\")".to_string()),
            _ => Err(format!(
                "unsupported attribute '{}' on module '{}'",
                symbol, module
            )),
        }
    }

    pub(crate) fn module_call_code(
        &mut self,
        module: &str,
        symbol: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        let symbol = if module == "datetime" {
            symbol.strip_prefix("datetime.").unwrap_or(symbol)
        } else {
            symbol
        };
        match module {
            "math" => {
                let a0 = if !args.is_empty() {
                    let c = self.gen_expr(&args[0])?;
                    Some(format!("({} as f64)", c))
                } else {
                    None
                };
                match symbol {
                    "gcd" => {
                        let b = self.gen_expr(&args[1])?;
                        Ok(format!("__qgcd(({}), ({}))", self.gen_expr(&args[0])?, b))
                    }
                    "lcm" => {
                        let b = self.gen_expr(&args[1])?;
                        Ok(format!("__qlcm(({}), ({}))", self.gen_expr(&args[0])?, b))
                    }
                    "factorial" => Ok(format!("__qfactorial({})", self.gen_expr(&args[0])?)),
                    "isnan" => Ok(format!("(({}) as f64).is_nan()", self.gen_expr(&args[0])?)),
                    "log2" => Ok(format!("({}).log2()", a0.ok_or("log2 needs an argument")?)),
                    "log10" => Ok(format!("({}).log10()", a0.ok_or("log10 needs an argument")?)),
                    "trunc" => Ok(format!("({}).trunc() as i64", a0.ok_or("trunc needs an argument")?)),
                    "isinf" => Ok(format!("(({}) as f64).is_infinite()", self.gen_expr(&args[0])?)),
                    "isfinite" => Ok(format!("(({}) as f64).is_finite()", self.gen_expr(&args[0])?)),
                    "hypot" => {
                        let a1 = self.gen_expr(&args[1])?;
                        Ok(format!("({}).hypot({} as f64)", a0.unwrap(), a1))
                    }
                    "copysign" => {
                        let a1 = self.gen_expr(&args[1])?;
                        Ok(format!("({}).copysign({} as f64)", a0.unwrap(), a1))
                    }
                    "comb" => {
                        let a = self.gen_expr(&args[0])?;
                        let b = self.gen_expr(&args[1])?;
                        Ok(format!("__qcomb(({}) as i64, ({}) as i64)", a, b))
                    }
                    "perm" => {
                        let a = self.gen_expr(&args[0])?;
                        let b = self.gen_expr(&args[1])?;
                        Ok(format!("__qperm(({}) as i64, ({}) as i64)", a, b))
                    }
                    "prod" => {
                        let t = self.expr_ty(&args[0])?;
                        let elem = elem_type_of_iter(&t)
                            .ok_or_else(|| "math.prod() needs a list of numbers".to_string())?;
                        let v = self.to_vec_expr(&args[0], &t)?;
                        if elem == Ty::Int {
                            Ok(format!(
                                "{{ let __pv: Vec<i64> = {}; let mut __p: i64 = 1; for __x in __pv.iter() {{ __p = __qmul(__p, *__x); }} __p }}",
                                v
                            ))
                        } else {
                            Ok(format!(
                                "{{ let __pv: Vec<f64> = {}; let mut __p: f64 = 1.0; for __x in __pv.iter() {{ __p *= *__x; }} __p }}",
                                v
                            ))
                        }
                    }
                    "sqrt" => Ok(format!("({}).sqrt()", a0.ok_or("sqrt needs an argument")?)),
                    "sin" => Ok(format!("({}).sin()", a0.ok_or("sin needs an argument")?)),
                    "cos" => Ok(format!("({}).cos()", a0.ok_or("cos needs an argument")?)),
                    "tan" => Ok(format!("({}).tan()", a0.ok_or("tan needs an argument")?)),
                    "asin" => Ok(format!("({}).asin()", a0.ok_or("asin needs an argument")?)),
                    "acos" => Ok(format!("({}).acos()", a0.ok_or("acos needs an argument")?)),
                    "atan" => Ok(format!("({}).atan()", a0.ok_or("atan needs an argument")?)),
                    "sinh" => Ok(format!("({}).sinh()", a0.ok_or("sinh needs an argument")?)),
                    "cosh" => Ok(format!("({}).cosh()", a0.ok_or("cosh needs an argument")?)),
                    "tanh" => Ok(format!("({}).tanh()", a0.ok_or("tanh needs an argument")?)),
                    "atan2" => {
                        let a1 = self.gen_expr(&args[1])?;
                        Ok(format!("({}).atan2({} as f64)", a0.unwrap(), a1))
                    }
                    "exp" => Ok(format!("({}).exp()", a0.ok_or("exp needs an argument")?)),
                    "fabs" => Ok(format!("({}).abs()", a0.ok_or("fabs needs an argument")?)),
                    "floor" => Ok(format!("({}).floor() as i64", a0.ok_or("floor needs an argument")?)),
                    "ceil" => Ok(format!("({}).ceil() as i64", a0.ok_or("ceil needs an argument")?)),
                    "pow" => {
                        let a1 = self.gen_expr(&args[1])?;
                        Ok(format!("({}).powf({} as f64)", a0.unwrap(), a1))
                    }
                    "log" => {
                        if args.len() == 2 {
                            let a1 = self.gen_expr(&args[1])?;
                            Ok(format!("({}).log({} as f64)", a0.unwrap(), a1))
                        } else {
                            Ok(format!("({}).ln()", a0.unwrap()))
                        }
                    }
                    "radians" => Ok(format!("({}).to_radians()", a0.ok_or("radians needs an argument")?)),
                    "degrees" => Ok(format!("({}).to_degrees()", a0.ok_or("degrees needs an argument")?)),
                    "dist" => {
                        let t0 = self.expr_ty(&args[0])?;
                        let t1 = self.expr_ty(&args[1])?;
                        let to_vec_f64 = |g: &mut Gen, e: &Expr, t: &Ty| -> Result<String, String> {
                            match t {
                                Ty::Tuple(ts) => {
                                    let raw = g.gen_expr(e)?;
                                    let tmp = g.fresh("__dv");
                                    let mut items = Vec::new();
                                    for (i, tt) in ts.iter().enumerate() {
                                        let acc = format!("({}.{})", tmp, i);
                                        if *tt == Ty::Bool {
                                            items.push(format!("((({} as i64)) as f64)", acc));
                                        } else if *tt == Ty::Int {
                                            items.push(format!("(({}) as f64)", acc));
                                        } else {
                                            items.push(format!("(({}) as f64)", acc));
                                        }
                                    }
                                    Ok(format!(
                                        "{{ let {} = {}; vec![{}] }}",
                                        tmp,
                                        raw,
                                        items.join(", ")
                                    ))
                                }
                                Ty::List(inner) | Ty::Deque(inner) | Ty::Set(inner) => {
                                    let raw = g.gen_expr(e)?;
                                    if **inner == Ty::Bool {
                                        Ok(format!(
                                            "({}).iter().map(|__z| ((*__z as i64) as f64)).collect::<Vec<f64>>()",
                                            raw
                                        ))
                                    } else if **inner == Ty::Int {
                                        Ok(format!(
                                            "({}).iter().map(|__z| (*__z as f64)).collect::<Vec<f64>>()",
                                            raw
                                        ))
                                    } else {
                                        Ok(format!(
                                            "({}).iter().map(|__z| *__z).collect::<Vec<f64>>()",
                                            raw
                                        ))
                                    }
                                }
                                _ => Err("math.dist() needs sequences of numbers".to_string()),
                            }
                        };
                        let va = to_vec_f64(self, &args[0], &t0)?;
                        let vb = to_vec_f64(self, &args[1], &t1)?;
                        Ok(format!(
                            "{{ let __da: Vec<f64> = {}; let __db: Vec<f64> = {}; if __da.len() != __db.len() {{ __qraise(\"ValueError\", \"math.dist() arguments must have the same length\".to_string()); }} let mut __s = 0.0f64; for __i in 0..__da.len() {{ let __d = __da[__i] - __db[__i]; __s += __d * __d; }} __s.sqrt() }}",
                            va, vb
                        ))
                    }
                    _ => Err(format!("math.{}() is not supported", symbol)),
                }
            }
            "random" => match symbol {
                "random" => Ok("__qrand_float()".to_string()),
                "randrange" => {
                    if !kwargs.is_empty() || args.is_empty() || args.len() > 3 {
                        return Err("random.randrange() takes 1 to 3 arguments".to_string());
                    }
                    let mut cs = Vec::new();
                    for a in args {
                        if self.expr_ty(a)? != Ty::Int {
                            return Err("random.randrange() needs integer bounds".to_string());
                        }
                        cs.push(self.gen_expr(a)?);
                    }
                    match cs.len() {
                        1 => Ok(format!("__qrand_range(0, {}, 1)", cs[0])),
                        2 => Ok(format!("__qrand_range({}, {}, 1)", cs[0], cs[1])),
                        _ => Ok(format!("__qrand_range({}, {}, {})", cs[0], cs[1], cs[2])),
                    }
                }
                "randint" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    Ok(format!("__qrand_int({}, {})", a, b))
                }
                "choice" => {
                    let t = self.expr_ty(&args[0])?;
                    let a = self.gen_expr(&args[0])?;
                    match t {
                        Ty::List(_) | Ty::Deque(_) => Ok(format!(
                            "{{ let __c = ({}).clone(); if __c.is_empty() {{ panic!(\"cannot choose from an empty sequence\"); }} let __i = __qrand_int(0, (__c.len() as i64) - 1) as usize; __c[__i].clone() }}",
                            a
                        )),
                        _ => Err("random.choice() needs a list".to_string()),
                    }
                }
                "shuffle" => {
                    let var = match &args[0] {
                        Expr::Name(n) => n.clone(),
                        _ => return Err("random.shuffle() needs a list variable".to_string()),
                    };
                    Ok(format!(
                        "{{ let __n = {}.len(); for __i in (1..__n).rev() {{ let __j = __qrand_int(0, __i as i64) as usize; {}.swap(__i, __j); }} }}",
                        var, var
                    ))
                }
                "seed" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("{{ __qrand_seed({}); }}", a))
                }
                _ => Err(format!("random.{}() is not supported", symbol)),
            },
            "datetime" => match symbol {
                "now" | "utcnow" => Ok("QDateTime::now()".to_string()),
                "today" => Ok("QDate::today()".to_string()),
                "date.today" => Ok("QDate::today()".to_string()),
                "date.fromisoformat" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qdate_from_iso(&({}))", a))
                }
                "date" => {
                    let y = self.gen_expr(&args[0])?;
                    let m = self.gen_expr(&args[1])?;
                    let d = self.gen_expr(&args[2])?;
                    Ok(format!("QDate::from_ymd({}, {}, {})", y, m, d))
                }
                "datetime" => {
                    let y = self.gen_expr(&args[0])?;
                    let mo = self.gen_expr(&args[1])?;
                    let d = self.gen_expr(&args[2])?;
                    let h = if args.len() > 3 {
                        self.gen_expr(&args[3])?
                    } else {
                        "0i64".to_string()
                    };
                    let mi = if args.len() > 4 {
                        self.gen_expr(&args[4])?
                    } else {
                        "0i64".to_string()
                    };
                    let s = if args.len() > 5 {
                        self.gen_expr(&args[5])?
                    } else {
                        "0i64".to_string()
                    };
                    Ok(format!(
                        "QDateTime::from_ymd_hms({}, {}, {}, {}, {}, {})",
                        y, mo, d, h, mi, s
                    ))
                }
                "timedelta" => {
                    let days_code = if !args.is_empty() {
                        self.gen_expr(&args[0])?
                    } else if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "days") {
                        self.gen_expr(v)?
                    } else {
                        "0i64".to_string()
                    };
                    Ok(format!("QTimeDelta::new_days({})", days_code))
                }
                _ => Err(format!("datetime.{}() is not supported", symbol)),
            },
            "collections" => match symbol {
                "Counter" => {
                    let t = self.expr_ty(&args[0])?;
                    let elem = elem_type_of_iter(&t)
                        .ok_or_else(|| "Counter() needs a list, set or string".to_string())?;
                    let iter_code = match &t {
                        Ty::Str => {
                            let a = self.gen_expr(&args[0])?;
                            format!("({}).chars().map(|__c| __c.to_string())", a)
                        }
                        _ => {
                            let a = self.gen_expr(&args[0])?;
                            format!("({}).clone().into_iter()", a)
                        }
                    };
                    Ok(format!(
                        "{{ let mut __c: HashMap<{}, i64> = HashMap::new(); for __v in {} {{ *__c.entry(__v).or_insert(0i64) += 1; }} __c }}",
                        elem.rust(),
                        iter_code
                    ))
                }
                "defaultdict" => Ok("HashMap::new()".to_string()),
                "deque" => {
                    if args.is_empty() {
                        Ok("VecDeque::new()".to_string())
                    } else {
                        let a = self.gen_expr(&args[0])?;
                        Ok(format!("VecDeque::from(({}).clone())", a))
                    }
                }
                _ => Err(format!("collections.{} is not supported", symbol)),
            },
            "json" => match symbol {
                "dumps" => {
                    let a = self.gen_expr(&args[0])?;
                    let sort = match kwargs.iter().find(|(k, _)| k == "sort_keys") {
                        Some((_, v)) => Some(self.gen_expr(v)?),
                        None => None,
                    };
                    if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "indent") {
                        let n = self.gen_expr(v)?;
                        return Ok(format!("__qjson_dumps_indent(&({}), ({} as usize))", a, n));
                    }
                    if let Some(sc) = sort {
                        return Ok(format!(
                            "if {} {{ __qjson_dumps_sorted(&({})) }} else {{ __qjson_dumps(&({})) }}",
                            sc, a, a
                        ));
                    }
                    Ok(format!("__qjson_dumps(&({}))", a))
                }
                "loads" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qjson_parse(&({}))", a))
                }
                "load" => {
                    let f = self.gen_expr(&args[0])?;
                    Ok(format!("__qjson_parse(&({}).read())", f))
                }
                "dump" => {
                    let obj = self.gen_expr(&args[0])?;
                    let f = self.gen_expr(&args[1])?;
                    if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "sort_keys") {
                        let sc = self.gen_expr(v)?;
                        return Ok(format!(
                            "{{ let __jd = if {} {{ __qjson_dumps_sorted(&({})) }} else {{ __qjson_dumps(&({})) }}; ({}).write(__jd.as_str()) }}",
                            sc, obj, obj, f
                        ));
                    }
                    Ok(format!(
                        "{{ let __jd = __qjson_dumps(&({})); ({}).write(__jd.as_str()) }}",
                        obj, f
                    ))
                }
                _ => Err(format!("json.{}() is not supported", symbol)),
            },
            "re" => match symbol {
                "findall" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    Ok(format!("__qre_findall(&({}), &({}))", a, b))
                }
                "search" | "match" | "fullmatch" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    let ci = if args.len() == 3 {
                        let fl = self.gen_expr(&args[2])?;
                        format!("((({}) & 2i64) != 0)", fl)
                    } else {
                        "false".to_string()
                    };
                    let f = match symbol {
                        "search" => "__qre_search_f",
                        "match" => "__qre_match_start_f",
                        _ => "__qre_fullmatch_f",
                    };
                    Ok(format!("{}(&({}), &({}), {})", f, a, b, ci))
                }
                "escape" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qre_escape(&({}))", a))
                }
                "finditer" => {
                    let a = self.gen_expr(&args[0])?;
                    let b = self.gen_expr(&args[1])?;
                    Ok(format!("__qre_finditer(&({}), &({}))", a, b))
                }
                "sub" => {
                    let p = self.gen_expr(&args[0])?;
                    let r = self.gen_expr(&args[1])?;
                    let t = self.gen_expr(&args[2])?;
                    let c = if args.len() == 4 {
                        self.gen_expr(&args[3])?
                    } else {
                        "0i64".to_string()
                    };
                    Ok(format!("__qre_sub(&({}), &({}), &({}), {})", p, r, t, c))
                }
                "split" => {
                    let p = self.gen_expr(&args[0])?;
                    let t = self.gen_expr(&args[1])?;
                    let m = if args.len() == 3 {
                        self.gen_expr(&args[2])?
                    } else {
                        "0i64".to_string()
                    };
                    Ok(format!("__qre_split(&({}), &({}), {})", p, t, m))
                }
                _ => Err(format!("re.{}() is not supported", symbol)),
            },
            "sys" => match symbol {
                "exit" => {
                    if args.is_empty() {
                        return Ok("{{ let _ = std::io::stdout().flush(); std::process::exit(0) }}".to_string());
                    }
                    let t = self.expr_ty(&args[0])?;
                    let c = self.gen_expr(&args[0])?;
                    self.gen_exit_code(&t, c)
                }
                "stderr.write" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qstderr_write(&({}))", a))
                }
                _ => Err(format!("sys.{}() is not supported", symbol)),
            },
            "os.path" => match symbol {
                "join" => {
                    let mut parts = Vec::new();
                    for a in args {
                        let c = self.gen_expr(a)?;
                        parts.push(format!("({}).as_str()", c));
                    }
                    Ok(format!("__qpath_join(&[{}])", parts.join(", ")))
                }
                "exists" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_exists(&({}))", a))
                }
                "basename" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_basename(&({}))", a))
                }
                "dirname" | "abspath" | "realpath" => {
                    let a = self.gen_expr(&args[0])?;
                    let f = if symbol == "dirname" { "__qpath_dirname" } else { "__qpath_abspath" };
                    Ok(format!("{}(&({}))", f, a))
                }
                "isfile" | "isdir" => {
                    let a = self.gen_expr(&args[0])?;
                    let f = if symbol == "isfile" { "__qpath_isfile" } else { "__qpath_isdir" };
                    Ok(format!("{}(&({}))", f, a))
                }
                "splitext" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_splitext(&({}))", a))
                }
                "split" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_split(&({}))", a))
                }
                "getsize" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_getsize(&({}))", a))
                }
                "getmtime" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_getmtime(&({}))", a))
                }
                "isabs" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_isabs(&({}))", a))
                }
                "normpath" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qpath_normpath(&({}))", a))
                }
                _ => Err(format!("os.path.{}() is not supported", symbol)),
            },
            "itertools" => match symbol {
                "chain" => {
                    let t = self.expr_ty(&args[0])?;
                    let elem = elem_type_of_iter(&t)
                        .ok_or_else(|| "itertools.chain() needs iterables".to_string())?;
                    let mut out = format!(
                        "{{ let mut __c: Vec<{}> = Vec::new();",
                        elem.rust()
                    );
                    for a in args {
                        let at = self.expr_ty(a)?;
                        let v = self.to_vec_expr(a, &at)?;
                        out.push_str(&format!(" __c.extend({});", v));
                    }
                    out.push_str(" __c }");
                    Ok(out)
                }
                "product" => {
                    if args.len() == 1 {
                        let ta = self.expr_ty(&args[0])?;
                        let ea = elem_type_of_iter(&ta)
                            .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                        let va = self.to_vec_expr(&args[0], &ta)?;
                        let r = kwargs
                            .iter()
                            .find(|(k, _)| k == "repeat")
                            .and_then(|(_, v)| match v {
                                Expr::Int(n) => Some(*n as usize),
                                _ => None,
                            })
                            .unwrap_or(1);
                        if r < 1 || r > 4 {
                            return Err(
                                "itertools.product() repeat must be between 1 and 4".to_string()
                            );
                        }
                        let e = ea.rust();
                        let mut loops = String::new();
                        let mut names: Vec<String> = Vec::new();
                        for k in 0..r {
                            let vn = format!("__i{}", k);
                            names.push(vn.clone());
                            loops.push_str(&format!("for {} in 0..__a.len() {{ ", vn));
                        }
                        let items: Vec<String> = names
                            .iter()
                            .map(|n| format!("__a[{}].clone()", n))
                            .collect();
                        let tuple = if r == 1 {
                            format!("({},)", items[0])
                        } else {
                            format!("({})", items.join(", "))
                        };
                        let tuple_ty = if r == 1 {
                            format!("({},)", e)
                        } else {
                            let parts: Vec<String> = vec![e.clone(); r];
                            format!("({})", parts.join(", "))
                        };
                        let close = "} ".repeat(r);
                        Ok(format!(
                            "{{ let __a: Vec<{e}> = {va}; let mut __p: Vec<{tt}> = Vec::new(); {loops}__p.push({tuple}); {close}__p }}",
                            e = e,
                            va = va,
                            tt = tuple_ty,
                            loops = loops,
                            tuple = tuple,
                            close = close
                        ))
                    } else {
                        let ta = self.expr_ty(&args[0])?;
                        let tb = self.expr_ty(&args[1])?;
                        let ea = elem_type_of_iter(&ta)
                            .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                        let eb = elem_type_of_iter(&tb)
                            .ok_or_else(|| "itertools.product() needs iterables".to_string())?;
                        let va = self.to_vec_expr(&args[0], &ta)?;
                        let vb = self.to_vec_expr(&args[1], &tb)?;
                        Ok(format!(
                            "{{ let __a: Vec<{}> = {}; let __b: Vec<{}> = {}; let mut __p: Vec<({}, {})> = Vec::new(); for __x in __a.iter() {{ for __y in __b.iter() {{ __p.push((__x.clone(), __y.clone())); }} }} __p }}",
                            ea.rust(), va, eb.rust(), vb, ea.rust(), eb.rust()
                        ))
                    }
                }
                "pairwise" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.pairwise() needs an iterable".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    let e = ea.rust();
                    Ok(format!(
                        "{{ let __w: Vec<{e}> = {va}; __w.windows(2).map(|__s| (__s[0].clone(), __s[1].clone())).collect::<Vec<({e}, {e})>>() }}",
                        e = e,
                        va = va
                    ))
                }
                "combinations" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.combinations() needs an iterable".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    match &args[1] {
                        Expr::Int(0) => Ok("vec![()]".to_string()),
                        Expr::Int(n) if *n == 2 => Ok(format!(
                            "{{ let __cv: Vec<{}> = {}; __qcombinations(&__cv, 2).into_iter().map(|__c| (__c[0].clone(), __c[1].clone())).collect::<Vec<({}, {})>>() }}",
                            ea.rust(), va, ea.rust(), ea.rust()
                        )),
                        Expr::Int(n) if *n == 3 => Ok(format!(
                            "{{ let __cv: Vec<{}> = {}; __qcombinations(&__cv, 3).into_iter().map(|__c| (__c[0].clone(), __c[1].clone(), __c[2].clone())).collect::<Vec<({}, {}, {})>>() }}",
                            ea.rust(), va, ea.rust(), ea.rust(), ea.rust()
                        )),
                        Expr::Int(n) => Err(format!(
                            "itertools.combinations() supports r = 2 or 3 for a literal r (got {})",
                            n
                        )),
                        _ => {
                            let rc = self.gen_expr(&args[1])?;
                            Ok(format!(
                                "{{ let __cv: Vec<{}> = {}; __qcombinations(&__cv, ({}).max(0) as usize) }}",
                                ea.rust(), va, rc
                            ))
                        }
                    }
                }
                "accumulate" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.accumulate() needs an iterable".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    Ok(format!(
                        "{{ let __av: Vec<{}> = {}; __qaccumulate(&__av) }}",
                        ea.rust(),
                        va
                    ))
                }
                "repeat" => {
                    let t = self.expr_ty(&args[0])?;
                    let a = self.gen_expr(&args[0])?;
                    let n = self.gen_expr(&args[1])?;
                    let a = self.copy_val(&t, a);
                    Ok(format!("{{ let __rv = {}; let __rn = ({}) as usize; vec![__rv; __rn] }}", a, n))
                }
                "islice" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.islice() needs an iterable".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    let (st, sp) = if args.len() == 2 {
                        ("0i64".to_string(), self.gen_expr(&args[1])?)
                    } else {
                        (self.gen_expr(&args[1])?, self.gen_expr(&args[2])?)
                    };
                    Ok(format!(
                        "{{ let __iv: Vec<{}> = {}; __qislice(__iv, {}, {}) }}",
                        ea.rust(), va, st, sp
                    ))
                }
                "groupby" => {
                    let ta = self.expr_ty(&args[0])?;
                    let ea = elem_type_of_iter(&ta)
                        .ok_or_else(|| "itertools.groupby() needs an iterable".to_string())?;
                    let va = self.to_vec_expr(&args[0], &ta)?;
                    Ok(format!(
                        "{{ let __gv: Vec<{e}> = {v}; let mut __g: Vec<({e}, Vec<{e}>)> = Vec::new(); for __x in __gv {{ let mut __same = false; if let Some(__last) = __g.last_mut() {{ if __last.0 == __x {{ __last.1.push(__x.clone()); __same = true; }} }} if !__same {{ __g.push((__x.clone(), vec![__x])); }} }} __g }}",
                        e = ea.rust(), v = va
                    ))
                }
                _ => Err(format!("itertools.{}() is not supported", symbol)),
            },
            "pathlib" => match symbol {
                "Path" => {
                    let t = self.expr_ty(&args[0])?;
                    let c = self.gen_expr(&args[0])?;
                    if t == Ty::Path {
                        Ok(format!("({}).clone()", c))
                    } else {
                        let s = self.coerce_value(&Ty::Str, &t, c, "Path argument")?;
                        Ok(format!("QPath::new(&({}))", s))
                    }
                }
                _ => Err(format!("pathlib.{} is not supported", symbol)),
            },
            "csv" => match symbol {
                "reader" => {
                    let var = match &args[0] {
                        Expr::Name(n) => n.clone(),
                        _ => return Err("csv.reader() needs a file variable".to_string()),
                    };
                    Ok(format!("__qcsv_read(&mut {})", var))
                }
                "DictReader" => {
                    let var = match &args[0] {
                        Expr::Name(n) => n.clone(),
                        _ => return Err("csv.DictReader() needs a file variable".to_string()),
                    };
                    Ok(format!("__qcsv_dict_read(&mut {})", var))
                }
                "writer" => {
                    let c = self.gen_expr(&args[0])?;
                    Ok(format!("__qcsv_writer(&({}))", c))
                }
                "DictWriter" => {
                    let var = match &args[0] {
                        Expr::Name(n) => n.clone(),
                        _ => return Err("csv.DictWriter() needs a file variable".to_string()),
                    };
                    let fa = if args.len() == 2 {
                        &args[1]
                    } else if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "fieldnames") {
                        v
                    } else {
                        return Err("csv.DictWriter() needs fieldnames".to_string());
                    };
                    let ft = self.expr_ty(fa)?;
                    let fv = self.to_vec_expr(fa, &ft)?;
                    Ok(format!("__qcsv_dict_writer(&{}, &({}))", var, fv))
                }
                _ => Err(format!("csv.{} is not supported", symbol)),
            },
            "functools" => match symbol {
                "reduce" => {
                    let it = self.expr_ty(&args[1])?;
                    let elem = elem_type_of_iter(&it)
                        .ok_or_else(|| "functools.reduce() needs an iterable".to_string())?;
                    let vec_code = self.to_vec_expr(&args[1], &it)?;
                    let acc = self.fresh("__acc");
                    let xv = self.fresh("__x");
                    let vv = self.fresh("__v");
                    let step = match &args[0] {
                        Expr::Lambda { params, body } => {
                            let p0 = params[0].clone();
                            let p1 = params[1].clone();
                            let old0 = self.env.get(&p0).cloned();
                            let old1 = self.env.get(&p1).cloned();
                            self.env.insert(p0.clone(), elem.clone());
                            self.env.insert(p1.clone(), elem.clone());
                            let bcode = self.gen_expr(body)?;
                            match old0 {
                                Some(t) => {
                                    self.env.insert(p0.clone(), t);
                                }
                                None => {
                                    self.env.remove(&p0);
                                }
                            }
                            match old1 {
                                Some(t) => {
                                    self.env.insert(p1.clone(), t);
                                }
                                None => {
                                    self.env.remove(&p1);
                                }
                            }
                            format!(
                                "{{ let {} = {}.clone(); let {} = {}.clone(); {} }}",
                                p0, acc, p1, xv, bcode
                            )
                        }
                        Expr::Name(fname) => {
                            let sig = self
                                .funcs
                                .get(fname)
                                .cloned()
                                .ok_or_else(|| format!("unknown function '{}'", fname))?;
                            if sig.params.len() != 2 {
                                return Err(format!(
                                    "reduce() needs a two-argument function, '{}' takes {}",
                                    fname,
                                    sig.params.len()
                                ));
                            }
                            format!("{}({}.clone(), {}.clone())", fname, acc, xv)
                        }
                        _ => {
                            return Err(
                                "reduce() needs a lambda or a top-level function".to_string()
                            )
                        }
                    };
                    if args.len() == 3 {
                        let init = self.gen_expr(&args[2])?;
                        let init = self.copy_val(&elem, init);
                        Ok(format!(
                            "{{ let {}: Vec<{}> = {}; let mut {}: {} = {}; for {} in {}.iter().cloned() {{ {} = {}; }} {} }}",
                            vv,
                            elem.rust(),
                            vec_code,
                            acc,
                            elem.rust(),
                            init,
                            xv,
                            vv,
                            acc,
                            step,
                            acc
                        ))
                    } else {
                        Ok(format!(
                            "{{ let {}: Vec<{}> = {}; if {}.is_empty() {{ __qraise(\"TypeError\", \"reduce() of empty sequence with no initial value\".to_string()); }} let mut {}: {} = {}[0].clone(); for {} in {}.iter().skip(1).cloned() {{ {} = {}; }} {} }}",
                            vv,
                            elem.rust(),
                            vec_code,
                            vv,
                            acc,
                            elem.rust(),
                            vv,
                            xv,
                            vv,
                            acc,
                            step,
                            acc
                        ))
                    }
                }
                _ => Err(format!("functools.{} is not supported", symbol)),
            },
            "time" => match symbol {
                "sleep" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!(
                        "std::thread::sleep(std::time::Duration::from_secs_f64(({}) as f64))",
                        a
                    ))
                }
                "time" | "monotonic" | "perf_counter" => Ok("__qtime_now()".to_string()),
                _ => Err(format!("time.{} is not supported", symbol)),
            },
            "statistics" => {
                let t = self.expr_ty(&args[0])?;
                let elem = elem_type_of_iter(&t)
                    .ok_or_else(|| "statistics needs a list of numbers".to_string())?;
                let a = self.gen_expr(&args[0])?;
                let to_f = if elem == Ty::Int {
                    format!(
                        "({}).iter().map(|__z| *__z as f64).collect::<Vec<f64>>()",
                        a
                    )
                } else {
                    format!("({}).iter().cloned().collect::<Vec<f64>>()", a)
                };
                match symbol {
                    "mean" => Ok(format!(
                        "{{ let __sd: Vec<f64> = {}; __qstat_mean(&__sd) }}",
                        to_f
                    )),
                    "median" => Ok(format!(
                        "{{ let mut __sd: Vec<f64> = {}; __qstat_median(&mut __sd) }}",
                        to_f
                    )),
                    "stdev" => Ok(format!(
                        "{{ let __sd: Vec<f64> = {}; __qstat_stdev(&__sd) }}",
                        to_f
                    )),
                    _ => Err(format!("statistics.{} is not supported", symbol)),
                }
            }
            "argparse" => match symbol {
                "ArgumentParser" => Ok("QArgParser::new()".to_string()),
                _ => Err(format!("argparse.{} is not supported", symbol)),
            },
            "hashlib" => match symbol {
                "sha256" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qhash_sha256(&({}))", a))
                }
                "md5" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qhash_md5(&({}))", a))
                }
                _ => Err(format!("hashlib.{} is not supported", symbol)),
            },
            "base64" => match symbol {
                "b64encode" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qb64encode(&({}))", a))
                }
                "b64decode" => {
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("__qb64decode(&({}))", a))
                }
                _ => Err(format!("base64.{} is not supported", symbol)),
            },
            "os" => match symbol {
                "getcwd" => Ok("__qgetcwd()".to_string()),
                "listdir" => {
                    let t = if args.is_empty() {
                        Ty::Str
                    } else {
                        self.expr_ty(&args[0])?
                    };
                    let c = if args.is_empty() {
                        "\".\"".to_string()
                    } else {
                        let raw = self.gen_expr(&args[0])?;
                        if t == Ty::Path {
                            format!("({}).__str()", raw)
                        } else {
                            raw
                        }
                    };
                    Ok(format!("__qlistdir(&({}))", c))
                }
                "makedirs" => {
                    let t = self.expr_ty(&args[0])?;
                    let raw = self.gen_expr(&args[0])?;
                    let c = if t == Ty::Path {
                        format!("({}).__str()", raw)
                    } else {
                        raw
                    };
                    let exist_ok = match kwargs.iter().find(|(k, _)| k == "exist_ok") {
                        Some((_, v)) => self.gen_expr(v)?,
                        None => "false".to_string(),
                    };
                    Ok(format!("__qmakedirs(&({}), {})", c, exist_ok))
                }
                "remove" => {
                    let t = self.expr_ty(&args[0])?;
                    let raw = self.gen_expr(&args[0])?;
                    let c = if t == Ty::Path {
                        format!("({}).__str()", raw)
                    } else {
                        raw
                    };
                    Ok(format!("__qremove(&({}))", c))
                }
                "environ.get" => {
                    let k = self.gen_expr(&args[0])?;
                    let d = if args.len() >= 2 {
                        self.gen_expr(&args[1])?
                    } else {
                        "String::new()".to_string()
                    };
                    Ok(format!("__qenviron_get(&({}), &({}))", k, d))
                }
                "mkdir" => {
                    let t = self.expr_ty(&args[0])?;
                    let raw = self.gen_expr(&args[0])?;
                    let c = if t == Ty::Path { format!("({}).__str()", raw) } else { raw };
                    Ok(format!("__qmkdir(&({}))", c))
                }
                "rmdir" => {
                    let t = self.expr_ty(&args[0])?;
                    let raw = self.gen_expr(&args[0])?;
                    let c = if t == Ty::Path { format!("({}).__str()", raw) } else { raw };
                    Ok(format!("__qrmdir(&({}))", c))
                }
                "rename" => {
                    let t0 = self.expr_ty(&args[0])?;
                    let t1 = self.expr_ty(&args[1])?;
                    let r0 = self.gen_expr(&args[0])?;
                    let r1 = self.gen_expr(&args[1])?;
                    let c0 = if t0 == Ty::Path { format!("({}).__str()", r0) } else { r0 };
                    let c1 = if t1 == Ty::Path { format!("({}).__str()", r1) } else { r1 };
                    Ok(format!("__qrename(&({}), &({}))", c0, c1))
                }
                "getenv" => {
                    let k = self.gen_expr(&args[0])?;
                    let d = if args.len() >= 2 {
                        self.gen_expr(&args[1])?
                    } else {
                        "String::new()".to_string()
                    };
                    Ok(format!("__qenviron_get(&({}), &({}))", k, d))
                }
                "cpu_count" => Ok("__qcpu_count()".to_string()),
                _ => Err(format!("os.{} is not supported", symbol)),
            },
            "string" => match symbol {
                "capwords" => {
                    let a = self.gen_expr(&args[0])?;
                    let sep = if args.len() == 2 {
                        let s = self.gen_expr(&args[1])?;
                        format!("Some(({}).clone())", s)
                    } else {
                        "None".to_string()
                    };
                    Ok(format!("__qcapwords(&({}), {})", a, sep))
                }
                _ => Err(format!("string.{}() is not supported", symbol)),
            },
            "urllib.parse" => {
                let sym = symbol.strip_prefix("parse.").unwrap_or(symbol);
                let s0 = self.gen_expr(&args[0])?;
                match sym {
                    "quote" => {
                        let safe = if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "safe") {
                            self.gen_expr(v)?
                        } else { "\"/\"".to_string() };
                        Ok(format!("__qurl_quote(&({}), &({}))", s0, safe))
                    }
                    "quote_plus" => Ok(format!("__qurl_quote_plus(&({}))", s0)),
                    "unquote" => Ok(format!("__qurl_unquote(&({}))", s0)),
                    "unquote_plus" => Ok(format!("__qurl_unquote_plus(&({}))", s0)),
                    "urlencode" => Ok(format!("__qurl_urlencode(&({}))", s0)),
                    "urlparse" | "urlsplit" => Ok(format!("__qurl_parse(&({}))", s0)),
                    "parse_qs" => Ok(format!("__qurl_parse_qs(&({}))", s0)),
                    _ => Err(format!("urllib.parse.{} is not supported", sym)),
                }
            }
            "urllib.request" => {
                let sym = symbol.strip_prefix("request.").unwrap_or(symbol);
                match sym {
                    "urlopen" => {
                        let url = self.gen_expr(&args[0])?;
                        let timeout = if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "timeout") {
                            format!("(({}) as f64)", self.gen_expr(v)?)
                        } else { "30.0f64".to_string() };
                        Ok(format!("__qurlopen(&({}), {})", url, timeout))
                    }
                    _ => Err(format!("urllib.request.{} is not supported", sym)),
                }
            }
            "sqlite3" => match symbol {
                "connect" => {
                    let t = self.expr_ty(&args[0])?;
                    let p = self.gen_expr(&args[0])?;
                    let ps = match t {
                        Ty::Path => format!("({}).p.clone()", p),
                        Ty::QVal => format!("__qval_str(&({}))", p),
                        _ => p,
                    };
                    Ok(format!("__qsql_connect(&({}))", ps))
                }
                _ => Err(format!("sqlite3.{} is not supported", symbol)),
            },
            "dotenv" => match symbol {
                "load_dotenv" => {
                    let mut path = "String::new()".to_string();
                    let mut over = "false".to_string();
                    if !args.is_empty() {
                        let t = self.expr_ty(&args[0])?;
                        let c = self.gen_expr(&args[0])?;
                        path = self.coerce_value(&Ty::Str, &t, c, "dotenv path")?;
                    }
                    for (k, v) in kwargs {
                        if k == "dotenv_path" {
                            let t = self.expr_ty(v)?;
                            let c = self.gen_expr(v)?;
                            path = self.coerce_value(&Ty::Str, &t, c, "dotenv path")?;
                        } else if k == "override" {
                            let t = self.expr_ty(v)?;
                            let c = self.gen_expr(v)?;
                            over = self.coerce_value(&Ty::Bool, &t, c, "dotenv override")?;
                        }
                    }
                    Ok(format!("__qdotenv_load(&({}), ({}) as bool)", path, over))
                }
                "dotenv_values" => {
                    let mut path = "String::new()".to_string();
                    if !args.is_empty() {
                        let t = self.expr_ty(&args[0])?;
                        let c = self.gen_expr(&args[0])?;
                        path = self.coerce_value(&Ty::Str, &t, c, "dotenv path")?;
                    }
                    Ok(format!("__qdotenv_values(&({}))", path))
                }
                _ => Err(format!("dotenv.{} is not supported", symbol)),
            },
            "threading" => match symbol {
                "Thread" => {
                    let target = kwargs.iter().find(|(k, _)| k == "target").map(|(_, v)| v);
                    let targs = kwargs.iter().find(|(k, _)| k == "args").map(|(_, v)| v);
                    if let Some(t) = target {
                        let tc = self.gen_expr(t)?;
                        if let Some(a) = targs {
                            let at = self.expr_ty(a)?;
                            let ac = self.gen_expr(a)?;
                            let n = match &at { Ty::Tuple(ts) => ts.len(), _ => return Err("Thread(args=...) must be a tuple literal in this subset".to_string()) };
                            let mut call_args = Vec::new();
                            for i in 0..n { call_args.push(format!("__qta.{}", i)); }
                            Ok(format!("{{ let __qtt = ({}); let __qta = ({}); QThread::new(Box::new(move || {{ __qtt({}); }})) }}", tc, ac, call_args.join(", ")))
                        } else {
                            Ok(format!("{{ let __qtt = ({}); QThread::new(Box::new(move || {{ __qtt(); }})) }}", tc))
                        }
                    } else {
                        Ok("QThread::new(Box::new(|| {}))".to_string())
                    }
                }
                "Lock" | "RLock" => Ok("QLock::new()".to_string()),
                "Event" => Ok("QEvent::new()".to_string()),
                "current_thread" => Ok("QCurThread::new()".to_string()),
                _ => Err(format!("threading.{} is not supported", symbol)),
            },
            "flask" => match symbol {
                "Flask" => Ok("__qflask_new()".to_string()),
                "render_template_string" | "render_template" => {
                    let tpl = self.gen_expr(&args[0])?;
                    let mut vars: Vec<String> = Vec::new();
                    for (k, v) in kwargs {
                        let vt = self.expr_ty(v)?;
                        let c = self.gen_expr(v)?;
                        let q = self.qval_wrap_value(k, &vt, c)?;
                        vars.push(format!("(String::from({:?}), ({}))", k, q));
                    }
                    let ve = format!("vec![{}]", vars.join(", "));
                    if symbol == "render_template_string" {
                        Ok(format!("__qflask_render_str(&({}), &{})", tpl, ve))
                    } else {
                        Ok(format!("__qflask_render_file(&({}), &{})", tpl, ve))
                    }
                }
                "get_flashed_messages" => Ok("__qflask_get_flashed()".to_string()),
                "redirect" => {
                    let u = self.gen_expr(&args[0])?;
                    Ok(format!("__qflask_redirect(&({}))", u))
                }
                "url_for" => {
                    let ep = self.gen_expr(&args[0])?;
                    let mut vars: Vec<String> = Vec::new();
                    for (k, v) in kwargs {
                        let c = self.gen_expr(v)?;
                        vars.push(format!("(String::from({:?}), format!(\"{{}}\", ({})))", k, c));
                    }
                    let ve = format!("vec![{}]", vars.join(", "));
                    Ok(format!("__qflask_url_for(&({}), &{})", ep, ve))
                }
                "flash" => {
                    let m = self.gen_expr(&args[0])?;
                    Ok(format!("__qflask_flash(&({}))", m))
                }
                "request.args.get" | "request.form.get" => {
                    let which = if symbol.starts_with("request.form") { "form" } else { "args" };
                    let k = self.gen_expr(&args[0])?;
                    let d = if args.len() >= 2 { self.gen_expr(&args[1])? } else { "String::new()".to_string() };
                    Ok(format!("__qflask_req_get(\"{}\", &({}), &({}))", which, k, d))
                }
                _ => Err(format!("flask.{} is not supported", symbol)),
            },
            "requests" => self.gen_req_module_call(symbol, args, kwargs),
            "bs4" => self.gen_bs4_module_call(symbol, args, kwargs),
            "typing" | "typing_extensions" => match symbol {
                "cast" => {
                    if args.len() != 2 { return Err("cast() expects 2 arguments".to_string()); }
                    let v = self.gen_expr(&args[1])?;
                    Ok(format!("({})", v))
                }
                "TYPE_CHECKING" => Ok("false".to_string()),
                _ => Err(format!("{}.{} is not supported at runtime (typing is only for annotations)", module, symbol)),
            },
            "rich" => match symbol {
                "print" => self.gen_rich_print_expr(args, kwargs, true),
                _ => Err(format!("rich.{}() is not supported in this subset", symbol)),
            },
            "rich.console" => match symbol {
                "Console" => Ok("__qrich_console()".to_string()),
                _ => Err(format!("rich.console.{}() is not supported in this subset", symbol)),
            },
            "rich.table" => match symbol {
                "Table" => {
                    let title = if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "title") { self.gen_expr(v)? } else { "String::new()".to_string() };
                    Ok(format!("__qrich_table(&({}))", title))
                }
                _ => Err(format!("rich.table.{}() is not supported in this subset", symbol)),
            },
            "rich.progress" => match symbol {
                "track" => {
                    if args.is_empty() { return Err("track() needs an iterable".to_string()); }
                    let a = self.gen_expr(&args[0])?;
                    Ok(format!("({})", a))
                }
                _ => Err(format!("rich.progress.{}() is not supported in this subset", symbol)),
            },
            "rich.panel" => match symbol {
                "Panel" => {
                    if args.is_empty() { return Err("Panel() needs a body".to_string()); }
                    let b = self.gen_expr(&args[0])?;
                    let t = if let Some((_, v)) = kwargs.iter().find(|(k, _)| k == "title") { self.gen_expr(v)? } else { "String::new()".to_string() };
                    Ok(format!("__qrich_panel(&({}), &({}))", b, t))
                }
                _ => Err(format!("rich.panel.{}() is not supported in this subset", symbol)),
            },
            "pygments" => match symbol {
                "highlight" => {
                    if args.is_empty() { return Err("highlight() needs code".to_string()); }
                    let c = self.gen_expr(&args[0])?;
                    Ok(format!("({}).clone()", c))
                }
                _ => Err(format!("pygments.{}() is not supported in this subset", symbol)),
            },
            "pygments.lexers" | "pygments.formatters" => Ok("String::new()".to_string()),
            "click" => match symbol {
                "echo" => self.gen_rich_print_expr(args, kwargs, false),
                "Choice" => Ok("String::new()".to_string()),
                _ => Err(format!("click.{}() is not supported in this subset (use @click.command/@click.option/@click.argument or click.echo)", symbol)),
            },
            _ => Err(format!("unsupported module '{}'", module)),
        }
    }

    pub(crate) fn gen_rich_print_expr(
        &mut self,
        args: &[Expr],
        kwargs: &[(String, Expr)],
        strip_markup: bool,
    ) -> Result<String, String> {
        let _ = kwargs;
        let mut parts: Vec<String> = Vec::new();
        for a in args {
            let t = self.expr_ty(a)?;
            if t == Ty::RichTable {
                let c = self.gen_expr(a)?;
                parts.push(format!("__qrich_render_table(&({}).borrow())", c));
            } else {
                let v = self.render_value(a)?;
                if strip_markup { parts.push(format!("__qrich_strip_markup(&({}))", v)); } else { parts.push(v); }
            }
        }
        let joined = if parts.is_empty() {
            "String::new()".to_string()
        } else if parts.len() == 1 {
            parts[0].clone()
        } else {
            let fmt = vec!["{}"; parts.len()].join(" ");
            format!("format!(\"{}\", {})", fmt, parts.join(", "))
        };
        Ok(format!("{{ println!(\"{{}}\", {}); }}", joined))
    }

    pub(crate) fn req_tail_parts(
        &mut self,
        kwargs: &[(String, Expr)],
    ) -> Result<(String, String, String, String, String), String> {
        let mut headers = "HashMap::new()".to_string();
        let mut params = "HashMap::new()".to_string();
        let mut json = "None".to_string();
        let mut data = "None".to_string();
        let mut timeout = "None".to_string();
        for (k, v) in kwargs {
            match k.as_str() {
                "headers" => { let c = self.gen_expr(v)?; headers = format!("__qreq_map_from_json(&({}))", c); }
                "params" => { let c = self.gen_expr(v)?; params = format!("__qreq_map_from_json(&({}))", c); }
                "json" => { let c = self.gen_expr(v)?; json = format!("Some(__qjson_dumps(&({})))", c); }
                "data" => {
                    let t = self.expr_ty(v)?;
                    let c = self.gen_expr(v)?;
                    if t == Ty::Str { data = format!("Some(({}).clone())", c); }
                    else if t == Ty::Json { data = format!("Some(__qjson_py(&({})))", c); }
                    else { data = format!("Some(__qreq_form(&({})))", c); }
                }
                "timeout" => {
                    let t = self.expr_ty(v)?;
                    let c = self.gen_expr(v)?;
                    if t == Ty::Float { timeout = format!("Some(({}).round() as i64)", c); }
                    else { timeout = format!("Some(({}) as i64)", c); }
                }
                other => return Err(format!("requests keyword '{}' is not supported", other)),
            }
        }
        Ok((headers, params, json, data, timeout))
    }

    pub(crate) fn gen_req_module_call(
        &mut self,
        symbol: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        if symbol == "Session" { return Ok("__qreq_session()".to_string()); }
        let mut idx = 0usize;
        let method_code = if symbol == "request" {
            let a = args.get(0).ok_or_else(|| "requests.request() needs the HTTP method".to_string())?;
            idx = 1;
            format!("&({})", self.gen_expr(a)?)
        } else if matches!(symbol, "get" | "post" | "put" | "delete") {
            format!("\"{}\"", symbol.to_ascii_uppercase())
        } else {
            return Err(format!("requests.{} is not supported in this subset", symbol));
        };
        let url_expr = args.get(idx).ok_or_else(|| format!("requests.{}() needs a URL", symbol))?;
        let url = self.gen_expr(url_expr)?;
        let (headers, params, json, data, timeout) = self.req_tail_parts(kwargs)?;
        Ok(format!("__qreq_request({}, &({}), {}, {}, {}, {}, {})", method_code, url, headers, params, json, data, timeout))
    }

    pub(crate) fn gen_bs4_module_call(
        &mut self,
        symbol: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<String, String> {
        let _ = kwargs;
        match symbol {
            "BeautifulSoup" => {
                if args.is_empty() {
                    return Err("BeautifulSoup() needs an HTML string".to_string());
                }
                let ht = self.expr_ty(&args[0])?;
                let hc = self.gen_expr(&args[0])?;
                let html = self.coerce_value(&Ty::Str, &ht, hc, "BeautifulSoup html")?;
                let parser = if args.len() >= 2 {
                    let pt = self.expr_ty(&args[1])?;
                    let pc = self.gen_expr(&args[1])?;
                    self.coerce_value(&Ty::Str, &pt, pc, "BeautifulSoup parser")?
                } else {
                    "String::from(\"html.parser\")".to_string()
                };
                Ok(format!("__qbs_parse(&({}), &({}))", html, parser))
            }
            _ => Err(format!("bs4.{} is not supported in this subset", symbol)),
        }
    }

    fn bs4_filter_pair(&mut self, key: &str, val: &Expr) -> Result<Option<String>, String> {
        let attr = if key == "class_" || key == "class" { "class" } else { key };
        let val_code = match val {
            Expr::Bool(true) => "None".to_string(),
            Expr::Bool(false) => return Ok(None),
            Expr::Str(s) => format!("Some(String::from({:?}))", s),
            Expr::Int(n) => format!("Some(String::from({:?}))", n.to_string()),
            _ => {
                let t = self.expr_ty(val)?;
                let c = self.gen_expr(val)?;
                if t == Ty::Str {
                    format!("Some(({}).clone())", c)
                } else if t == Ty::QVal {
                    format!("Some(__qval_str(&({})))", c)
                } else {
                    return Err("find() attribute filters need a string or True".to_string());
                }
            }
        };
        Ok(Some(format!("(String::from({:?}), {})", attr, val_code)))
    }

    pub(crate) fn gen_bs4_filters(
        &mut self,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<(String, String), String> {
        if args.is_empty() {
            return Err("find()/find_all() needs a tag name".to_string());
        }
        if args.len() > 2 {
            return Err("find()/find_all() takes a tag name and optional filters".to_string());
        }
        let nt = self.expr_ty(&args[0])?;
        let nc = self.gen_expr(&args[0])?;
        let name_code = self.coerce_value(&Ty::Str, &nt, nc, "tag name")?;
        let mut pairs: Vec<String> = Vec::new();
        if args.len() == 2 {
            match &args[1] {
                Expr::Dict(items) => {
                    for (k, v) in items {
                        if let Expr::Str(key) = k {
                            if let Some(p) = self.bs4_filter_pair(key, v)? { pairs.push(p); }
                        } else {
                            return Err("find() attrs dict keys must be string literals".to_string());
                        }
                    }
                }
                _ => return Err("find() positional filters must be a dict literal".to_string()),
            }
        }
        for (k, v) in kwargs {
            if matches!(k.as_str(), "limit" | "recursive" | "string") {
                return Err(format!("find() keyword '{}' is not supported in this subset", k));
            }
            if k == "attrs" {
                match v {
                    Expr::Dict(items) => {
                        for (ak, av) in items {
                            if let Expr::Str(key) = ak {
                                if let Some(p) = self.bs4_filter_pair(key, av)? { pairs.push(p); }
                            } else {
                                return Err("attrs= keys must be string literals".to_string());
                            }
                        }
                    }
                    _ => return Err("attrs= needs a dict literal".to_string()),
                }
                continue;
            }
            if let Some(p) = self.bs4_filter_pair(k, v)? { pairs.push(p); }
        }
        let filters = if pairs.is_empty() {
            "Vec::<(String, Option<String>)>::new()".to_string()
        } else {
            format!("vec![{}]", pairs.join(", "))
        };
        Ok((name_code, filters))
    }
}
