use crate::ast::{BinOp, Expr};
use crate::types::Ty;

use super::Gen;

impl Gen {
    pub(crate) fn itemgetter_key_index(&self, key: &Expr) -> Option<i64> {
        crate::stdlib2::itemgetter_index(key, &self.modules)
    }

    pub(crate) fn module_call_code2(
        &mut self,
        module: &str,
        symbol: &str,
        args: &[Expr],
        kwargs: &[(String, Expr)],
    ) -> Result<Option<String>, String> {
        match (module, symbol) {
            ("argparse", "StringIO") => {
                let code = if args.is_empty() {
                    "QStringIO::new(String::new())".to_string()
                } else {
                    let a = self.gen_expr(&args[0])?;
                    format!("QStringIO::new(({}).clone())", a)
                };
                Ok(Some(code))
            }
            ("argparse", "heappush") => {
                let var = match &args[0] {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("heapq.heappush() needs a list variable".to_string()),
                };
                let inner = match self.expr_ty(&args[0])? {
                    Ty::List(i) => *i,
                    _ => return Err("heapq.heappush() needs a list".to_string()),
                };
                let v = self.gen_expr(&args[1])?;
                let v = self.copy_val(&inner, v);
                Ok(Some(format!(
                    "{{ {v}.push({val}); {v}.sort_by(|__a, __b| __a.partial_cmp(__b).unwrap_or(std::cmp::Ordering::Equal)); }}",
                    v = var,
                    val = v
                )))
            }
            ("argparse", "heappop") => {
                let var = match &args[0] {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("heapq.heappop() needs a list variable".to_string()),
                };
                Ok(Some(format!(
                    "{{ {v}.sort_by(|__a, __b| __a.partial_cmp(__b).unwrap_or(std::cmp::Ordering::Equal)); if {v}.is_empty() {{ __qraise(\"IndexError\", \"pop from empty heap\".to_string()); }} {v}.remove(0) }}",
                    v = var
                )))
            }
            ("argparse", "heapify") => {
                let var = match &args[0] {
                    Expr::Name(n) => n.clone(),
                    _ => return Err("heapq.heapify() needs a list variable".to_string()),
                };
                Ok(Some(format!(
                    "{{ {v}.sort_by(|__a, __b| __a.partial_cmp(__b).unwrap_or(std::cmp::Ordering::Equal)); }}",
                    v = var
                )))
            }
            ("argparse", "nlargest") | ("argparse", "nsmallest") => {
                let n = self.gen_expr(&args[0])?;
                let t = self.expr_ty(&args[1])?;
                let v = self.to_vec_expr(&args[1], &t)?;
                let largest = if symbol == "nlargest" { "true" } else { "false" };
                Ok(Some(format!("__qnlargest(&({}), {}, {})", v, n, largest)))
            }
            ("argparse", "bisect_left")
            | ("argparse", "bisect_right")
            | ("argparse", "insort") => {
                let var = match &args[0] {
                    Expr::Name(n) => n.clone(),
                    _ => return Err(format!("bisect.{}() needs a list variable", symbol)),
                };
                let inner = match self.expr_ty(&args[0])? {
                    Ty::List(i) => *i,
                    _ => return Err("bisect needs a list".to_string()),
                };
                let v = self.gen_expr(&args[1])?;
                let v = self.copy_val(&inner, v);
                let lo = if args.len() > 2 {
                    self.gen_expr(&args[2])?
                } else {
                    "0i64".to_string()
                };
                let hi = if args.len() > 3 {
                    self.gen_expr(&args[3])?
                } else {
                    "-1i64".to_string()
                };
                if symbol == "insort" {
                    Ok(Some(format!(
                        "{{ let __iv = {}; let __ip = __qbisect_right(&({}), &__iv, {}, {}) as usize; {}.insert(__ip, __iv); }}",
                        v, var, lo, hi, var
                    )))
                } else if symbol == "bisect_left" {
                    Ok(Some(format!(
                        "__qbisect_left(&({}), &({}), {}, {})",
                        var, v, lo, hi
                    )))
                } else {
                    Ok(Some(format!(
                        "__qbisect_right(&({}), &({}), {}, {})",
                        var, v, lo, hi
                    )))
                }
            }
            ("argparse", "dedent") => {
                let a = self.gen_expr(&args[0])?;
                Ok(Some(format!("__qtextwrap_dedent(&({}))", a)))
            }
            ("argparse", "wrap") | ("argparse", "fill") => {
                let text = self.gen_expr(&args[0])?;
                let w = self.gen_expr(&args[1])?;
                let f = if symbol == "wrap" {
                    "__qtextwrap_wrap"
                } else {
                    "__qtextwrap_fill"
                };
                Ok(Some(format!("{}(&({}), {})", f, text, w)))
            }
            ("argparse", "add") | ("argparse", "sub") | ("argparse", "mul")
            | ("argparse", "truediv") => {
                let op = match symbol {
                    "add" => BinOp::Add,
                    "sub" => BinOp::Sub,
                    "mul" => BinOp::Mul,
                    _ => BinOp::Div,
                };
                let bin = Expr::Bin {
                    op,
                    l: Box::new(args[0].clone()),
                    r: Box::new(args[1].clone()),
                };
                let code = self.gen_expr(&bin)?;
                Ok(Some(code))
            }
            ("argparse", "itemgetter") => Err(
                "operator.itemgetter is only supported directly as key= for sorted()/list.sort()/min()/max()"
                    .to_string(),
            ),
            ("itertools", "count") => {
                let start = if args.is_empty() {
                    "0i64".to_string()
                } else {
                    self.gen_expr(&args[0])?
                };
                let step = if args.len() > 1 {
                    self.gen_expr(&args[1])?
                } else {
                    "1i64".to_string()
                };
                Ok(Some(format!("__qcount({}, {}, 10000i64)", start, step)))
            }
            ("itertools", "cycle") => {
                let t = self.expr_ty(&args[0])?;
                let elem = match &t {
                    Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => (**i).clone(),
                    Ty::Str => Ty::Str,
                    _ => return Err("itertools.cycle() needs an iterable".to_string()),
                };
                let v = self.to_vec_expr(&args[0], &t)?;
                Ok(Some(format!(
                    "{{ let __cv: Vec<{}> = {}; __qcycle(&__cv, 10000usize) }}",
                    elem.rust(),
                    v
                )))
            }
            ("itertools", "zip_longest") => {
                let ta = self.expr_ty(&args[0])?;
                let tb = self.expr_ty(&args[1])?;
                let ea = match &ta {
                    Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => (**i).clone(),
                    Ty::Str => Ty::Str,
                    _ => return Err("zip_longest() needs iterables".to_string()),
                };
                let eb = match &tb {
                    Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => (**i).clone(),
                    Ty::Str => Ty::Str,
                    _ => return Err("zip_longest() needs iterables".to_string()),
                };
                if ea != eb {
                    return Err("zip_longest() iterables must share an element type".to_string());
                }
                let va = self.to_vec_expr(&args[0], &ta)?;
                let vb = self.to_vec_expr(&args[1], &tb)?;
                let fill_expr = kwargs
                    .iter()
                    .find(|(k, _)| k == "fillvalue")
                    .map(|(_, v)| v)
                    .ok_or_else(|| "zip_longest() needs fillvalue=".to_string())?;
                let fc = self.gen_expr(fill_expr)?;
                let fc = self.copy_val(&ea, fc);
                Ok(Some(format!(
                    "{{ let __za: Vec<{e}> = {va}; let __zb: Vec<{e}> = {vb}; let __zf: {e} = {fv}; __qzip_longest(&__za, &__zb, __zf) }}",
                    e = ea.rust(),
                    va = va,
                    vb = vb,
                    fv = fc
                )))
            }
            ("itertools", "takewhile")
            | ("itertools", "dropwhile")
            | ("itertools", "filterfalse") => {
                let t = self.expr_ty(&args[1])?;
                let elem = match &t {
                    Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => (**i).clone(),
                    Ty::Str => Ty::Str,
                    _ => return Err(format!("itertools.{}() needs an iterable", symbol)),
                };
                let v = self.to_vec_expr(&args[1], &t)?;
                let (var, cond) = match &args[0] {
                    Expr::Lambda { params, body } => {
                        let pname = params[0].clone();
                        let old = self.env.get(&pname).cloned();
                        self.env.insert(pname.clone(), elem.clone());
                        let c = self.gen_cond(body)?;
                        match old {
                            Some(tt) => {
                                self.env.insert(pname.clone(), tt);
                            }
                            None => {
                                self.env.remove(&pname);
                            }
                        }
                        (pname, c)
                    }
                    Expr::Name(fname) => (
                        "__x".to_string(),
                        format!("__qtruthy(&({}(__x.clone())))", fname),
                    ),
                    _ => {
                        return Err(
                            "itertools predicate needs a lambda or function name".to_string()
                        )
                    }
                };
                let e = elem.rust();
                let code = match symbol {
                    "takewhile" => format!(
                        "{{ let __tv: Vec<{e}> = {v}; let mut __out: Vec<{e}> = Vec::new(); for {p} in __tv {{ if !({c}) {{ break; }} __out.push({p}); }} __out }}",
                        e = e,
                        v = v,
                        p = var,
                        c = cond
                    ),
                    "dropwhile" => format!(
                        "{{ let __tv: Vec<{e}> = {v}; let mut __out: Vec<{e}> = Vec::new(); let mut __drop = true; for {p} in __tv {{ if __drop {{ if ({c}) {{ continue; }} __drop = false; }} __out.push({p}); }} __out }}",
                        e = e,
                        v = v,
                        p = var,
                        c = cond
                    ),
                    _ => format!(
                        "{{ let __tv: Vec<{e}> = {v}; let mut __out: Vec<{e}> = Vec::new(); for {p} in __tv {{ if !({c}) {{ __out.push({p}); }} }} __out }}",
                        e = e,
                        v = v,
                        p = var,
                        c = cond
                    ),
                };
                Ok(Some(code))
            }
            ("itertools", "starmap") => {
                let t = self.expr_ty(&args[1])?;
                let elem = match &t {
                    Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => (**i).clone(),
                    _ => return Err("starmap() needs a list of pairs".to_string()),
                };
                let (ta, tb) = match &elem {
                    Ty::Tuple(ts) if ts.len() == 2 => (ts[0].clone(), ts[1].clone()),
                    _ => return Err("starmap() needs 2-tuples".to_string()),
                };
                let v = self.to_vec_expr(&args[1], &t)?;
                match &args[0] {
                    Expr::Lambda { params, body } => {
                        let p0 = params[0].clone();
                        let p1 = params[1].clone();
                        let o0 = self.env.get(&p0).cloned();
                        let o1 = self.env.get(&p1).cloned();
                        self.env.insert(p0.clone(), ta.clone());
                        self.env.insert(p1.clone(), tb.clone());
                        let body_code = self.gen_expr(body)?;
                        let out_ty = self.expr_ty(body)?;
                        match o0 {
                            Some(tt) => {
                                self.env.insert(p0.clone(), tt);
                            }
                            None => {
                                self.env.remove(&p0);
                            }
                        }
                        match o1 {
                            Some(tt) => {
                                self.env.insert(p1.clone(), tt);
                            }
                            None => {
                                self.env.remove(&p1);
                            }
                        }
                        let pushed = self.copy_val(&out_ty, body_code);
                        Ok(Some(format!(
                            "{{ let __sv: Vec<({a}, {b})> = {v}; let mut __out: Vec<{r}> = Vec::new(); for ({p0}, {p1}) in __sv {{ __out.push({x}); }} __out }}",
                            a = ta.rust(),
                            b = tb.rust(),
                            v = v,
                            r = out_ty.rust(),
                            p0 = p0,
                            p1 = p1,
                            x = pushed
                        )))
                    }
                    Expr::Name(fname) => {
                        let sig = self
                            .funcs
                            .get(fname)
                            .cloned()
                            .ok_or_else(|| format!("starmap(): unknown function '{}'", fname))?;
                        let ret = sig.ret.clone();
                        Ok(Some(format!(
                            "{{ let __sv: Vec<({a}, {b})> = {v}; let mut __out: Vec<{r}> = Vec::new(); for __x in __sv {{ __out.push({f}(__x.0.clone(), __x.1.clone())); }} __out }}",
                            a = ta.rust(),
                            b = tb.rust(),
                            v = v,
                            r = ret.rust(),
                            f = fname
                        )))
                    }
                    _ => Err("starmap() needs a lambda or function name".to_string()),
                }
            }
            ("itertools", "permutations")
            | ("itertools", "combinations_with_replacement") => {
                let t = self.expr_ty(&args[0])?;
                let elem = match &t {
                    Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => (**i).clone(),
                    Ty::Str => Ty::Str,
                    _ => return Err("permutations needs an iterable".to_string()),
                };
                let v = self.to_vec_expr(&args[0], &t)?;
                let r = match &args[1] {
                    Expr::Int(n) => *n,
                    _ => return Err("permutations needs a literal int r".to_string()),
                };
                let h = if symbol == "permutations" {
                    "__qpermutations"
                } else {
                    "__qcwr"
                };
                let e = elem.rust();
                let code = if r == 1 {
                    format!("{{ let __cv: Vec<{e}> = {v}; {h}(&__cv, 1).into_iter().map(|__c| (__c[0].clone(),)).collect::<Vec<({e},)>>() }}")
                } else if r == 2 {
                    format!("{{ let __cv: Vec<{e}> = {v}; {h}(&__cv, 2).into_iter().map(|__c| (__c[0].clone(), __c[1].clone())).collect::<Vec<({e}, {e})>>() }}")
                } else {
                    format!("{{ let __cv: Vec<{e}> = {v}; {h}(&__cv, 3).into_iter().map(|__c| (__c[0].clone(), __c[1].clone(), __c[2].clone())).collect::<Vec<({e}, {e}, {e})>>() }}")
                };
                Ok(Some(code))
            }
            ("collections", "OrderedDict") => {
                let t = self.expr_ty(&args[0])?;
                let (kt, vt) = match &t {
                    Ty::List(inner) => match &**inner {
                        Ty::Tuple(ts) if ts.len() == 2 => (ts[0].clone(), ts[1].clone()),
                        _ => return Err("OrderedDict() needs pairs".to_string()),
                    },
                    _ => return Err("OrderedDict() needs pairs".to_string()),
                };
                let v = self.to_vec_expr(&args[0], &t)?;
                Ok(Some(format!(
                    "{{ let mut __dm: HashMap<{}, {}> = HashMap::new(); for __kv in {} {{ __dm.insert((__kv.0).clone(), (__kv.1).clone()); }} __dm }}",
                    kt.rust(),
                    vt.rust(),
                    v
                )))
            }
            ("statistics", "mode") => {
                let t = self.expr_ty(&args[0])?;
                let elem = match &t {
                    Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => (**i).clone(),
                    _ => return Err("mode() needs a list".to_string()),
                };
                let v = self.to_vec_expr(&args[0], &t)?;
                Ok(Some(format!(
                    "{{ let __mv: Vec<{}> = {}; __qmode(&__mv) }}",
                    elem.rust(),
                    v
                )))
            }
            ("statistics", "variance") => {
                let t = self.expr_ty(&args[0])?;
                let elem = match &t {
                    Ty::List(i) | Ty::Set(i) | Ty::Deque(i) => (**i).clone(),
                    _ => return Err("variance() needs a list".to_string()),
                };
                let a = self.gen_expr(&args[0])?;
                let to_f = if elem == Ty::Int {
                    format!(
                        "({}).iter().map(|__z| *__z as f64).collect::<Vec<f64>>()",
                        a
                    )
                } else {
                    format!("({}).iter().cloned().collect::<Vec<f64>>()", a)
                };
                Ok(Some(format!(
                    "{{ let __sd: Vec<f64> = {}; __qstat_variance(&__sd) }}",
                    to_f
                )))
            }
            ("csv", "reader") | ("csv", "DictReader") | ("csv", "writer")
            | ("csv", "DictWriter") => {
                let delim_expr = match kwargs.iter().find(|(k, _)| k == "delimiter") {
                    Some((_, v)) => v.clone(),
                    None => return Ok(None),
                };
                let dc = self.gen_expr(&delim_expr)?;
                let delim = format!("({}).chars().next().unwrap_or(',')", dc);
                match symbol {
                    "reader" | "DictReader" => {
                        let var = match &args[0] {
                            Expr::Name(n) => n.clone(),
                            _ => return Err(format!("csv.{}() needs a file variable", symbol)),
                        };
                        let f = if symbol == "reader" {
                            "__qcsv_read_d"
                        } else {
                            "__qcsv_dict_read_d"
                        };
                        Ok(Some(format!("{}(&mut {}, {})", f, var, delim)))
                    }
                    "writer" => {
                        let a = self.gen_expr(&args[0])?;
                        Ok(Some(format!("__qcsv_writer_d(&({}), {})", a, delim)))
                    }
                    _ => {
                        let var = match &args[0] {
                            Expr::Name(n) => n.clone(),
                            _ => return Err("csv.DictWriter() needs a file variable".to_string()),
                        };
                        let fa: &Expr = if args.len() == 2 {
                            &args[1]
                        } else {
                            kwargs
                                .iter()
                                .find(|(k, _)| k == "fieldnames")
                                .map(|(_, v)| v)
                                .ok_or_else(|| "csv.DictWriter() needs fieldnames".to_string())?
                        };
                        let ft = self.expr_ty(fa)?;
                        let fv = self.to_vec_expr(fa, &ft)?;
                        Ok(Some(format!(
                            "__qcsv_dict_writer_d(&{}, &({}), {})",
                            var, fv, delim
                        )))
                    }
                }
            }
            _ => Ok(None),
        }
    }
}
