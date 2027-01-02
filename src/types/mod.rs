use std::collections::HashMap;

use crate::ast::{BinOp, CmpOp, Expr, FStrPart, Param, Pattern, Stmt, UnOp};

mod classes;
mod collect;
mod expr;
mod mut_params;
mod stdlib;

pub(crate) use classes::find_super_method;
pub use collect::{annotation_ty, collect_program, collect_program_with_lenient, parse_arg_spec, stmts_have_return, stmts_have_yield};
pub use expr::{infer_ty, path_name};
pub use stdlib::{is_builtin_exception, module_attr_ty, module_call_ty, module_refusal, shim_attr_ty, shim_method_ty, SUPPORTED_MODULES, SUPPORTED_MODULES_TEXT};
pub(crate) use classes::{method_mutates, method_param_spec, substitute_expr};
pub(crate) use mut_params::compute_mut_params;
pub(crate) use collect::{collect_pattern_captures, first_yield_ty, infer_return, scan_return_stmts, RawClass, Scan};
pub(crate) use expr::{arith_kind, call_ty, infer_lambda_body, is_negative_int_literal, key_fn_ty, method_call_ty};

#[derive(Debug, Clone, PartialEq)]
pub enum ArgDefault {
    Str(String),
    Int(i64),
    Float(f64),
    Bool(bool),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArgSpec {
    pub name: String,
    pub ty: Ty,
    pub default: Option<ArgDefault>,
    pub flag: bool,
    pub positional: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ArgInfo {
    pub specs: Vec<ArgSpec>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ty {
    Int,
    Float,
    Str,
    Bool,
    Unit,
    QVal,
    List(Box<Ty>),
    Dict(Box<Ty>, Box<Ty>),
    Set(Box<Ty>),
    Tuple(Vec<Ty>),
    Deque(Box<Ty>),
    DefaultDict(Box<Ty>, Box<Ty>),
    Counter(Box<Ty>),
    Class(String),
    File,
    Json,
    Date,
    DateTime,
    TimeDelta,
    Match,
    Lambda,
    Path,
    CsvWriter,
    CsvDictWriter,
    Partial(String, usize),
    Hash,
    Environ,
    Stderr,
    ArgParser(ArgInfo),
    Args(ArgInfo),
    Slice,
    StringIO,
    Stat,
    CsvWriterDelim,
    CsvDictWriterDelim,
    ReqResponse,
    ReqSession,
    RichConsole,
    RichTable,
    Shim(String),
}

pub(crate) fn is_prim_or_qval(t: &Ty) -> bool {
    matches!(t, Ty::Int | Ty::Float | Ty::Str | Ty::Bool | Ty::QVal)
}

pub(crate) fn types_compatible(target: &Ty, actual: &Ty) -> bool {
    if target == actual {
        return true;
    }
    match (target, actual) {
        (Ty::QVal, Ty::Int | Ty::Float | Ty::Str | Ty::Bool | Ty::List(_) | Ty::Tuple(_) | Ty::Dict(_, _)) => true,
        (Ty::Int | Ty::Float | Ty::Str | Ty::Bool, Ty::QVal) => true,
        (Ty::List(_) | Ty::Dict(_, _), Ty::QVal) => true,
        (Ty::Float, Ty::Int) => true,
        (Ty::List(t), Ty::List(a)) => types_compatible(t, a),
        (Ty::Set(t), Ty::Set(a)) => types_compatible(t, a),
        (Ty::Deque(t), Ty::Deque(a)) => types_compatible(t, a),
        (Ty::Tuple(ts), Ty::Tuple(as_)) => {
            ts.len() == as_.len() && ts.iter().zip(as_.iter()).all(|(x, y)| types_compatible(x, y))
        }
        (Ty::Dict(tk, tv), Ty::Dict(ak, av)) => {
            types_compatible(tk, ak) && types_compatible(tv, av)
        }
        _ => false,
    }
}

impl Ty {
    pub fn rust(&self) -> String {
        match self {
            Ty::Int => "i64".to_string(),
            Ty::Float => "f64".to_string(),
            Ty::Str => "String".to_string(),
            Ty::Bool => "bool".to_string(),
            Ty::Unit => "()".to_string(),
            Ty::QVal => "QVal".to_string(),
            Ty::List(t) => format!("Vec<{}>", t.rust()),
            Ty::Dict(k, v) => format!("HashMap<{}, {}>", k.rust(), v.rust()),
            Ty::Set(t) => format!("BTreeSet<{}>", t.rust()),
            Ty::Tuple(ts) => {
                if ts.is_empty() {
                    "()".to_string()
                } else if ts.len() == 1 {
                    format!("({},)", ts[0].rust())
                } else {
                    let inner: Vec<String> = ts.iter().map(|t| t.rust()).collect();
                    format!("({})", inner.join(", "))
                }
            }
            Ty::Deque(t) => format!("VecDeque<{}>", t.rust()),
            Ty::DefaultDict(k, v) => format!("HashMap<{}, {}>", k.rust(), v.rust()),
            Ty::Counter(t) => format!("HashMap<{}, i64>", t.rust()),
            Ty::Class(name) => {
                format!("Rc<RefCell<{}>>", crate::codegen::member_ident(name))
            }
            Ty::File => "QFile".to_string(),
            Ty::Json => "QJson".to_string(),
            Ty::Date => "QDate".to_string(),
            Ty::DateTime => "QDateTime".to_string(),
            Ty::TimeDelta => "QTimeDelta".to_string(),
            Ty::Match => "QMatch".to_string(),
            Ty::Lambda => "()".to_string(),
            Ty::Path => "QPath".to_string(),
            Ty::CsvWriter => "QCsvWriter".to_string(),
            Ty::CsvDictWriter => "QCsvDictWriter".to_string(),
            Ty::Partial(_, _) => "()".to_string(),
            Ty::Hash => "QHash".to_string(),
            Ty::Environ => "QEnv".to_string(),
            Ty::Stderr => "QStderr".to_string(),
            Ty::ArgParser(_) => "QArgParser".to_string(),
            Ty::Args(_) => "QArgs".to_string(),
            Ty::Slice => "QSlice".to_string(),
            Ty::StringIO => "QStringIO".to_string(),
            Ty::Stat => "QStat".to_string(),
            Ty::CsvWriterDelim => "QCsvWriterD".to_string(),
            Ty::CsvDictWriterDelim => "QCsvDictWriterD".to_string(),
            Ty::ReqResponse => "QResp".to_string(),
            Ty::ReqSession => "Rc<RefCell<QSession>>".to_string(),
            Ty::RichConsole => "QConsole".to_string(),
            Ty::RichTable => "Rc<RefCell<QRichTable>>".to_string(),
            Ty::Shim(n) => if n == "QSqlConn" { "Rc<RefCell<QSqlConn>>".to_string() } else { n.clone() },
        }
    }

    pub fn numeric(&self) -> bool {
        matches!(self, Ty::Int | Ty::Float)
    }

    pub fn needs_clone(&self) -> bool {
        matches!(
            self,
            Ty::Str
                | Ty::List(_)
                | Ty::Dict(_, _)
                | Ty::Set(_)
                | Ty::Deque(_)
                | Ty::DefaultDict(_, _)
                | Ty::Counter(_)
                | Ty::Class(_)
                | Ty::Json
                | Ty::Match
                | Ty::Path
                | Ty::QVal
                | Ty::ReqResponse
                | Ty::ReqSession
                | Ty::RichConsole
                | Ty::RichTable
                | Ty::Shim(_)
        ) || matches!(self, Ty::Tuple(ts) if ts.iter().any(|t| t.needs_clone()))
    }

    pub fn default_rust(&self) -> Option<String> {
        match self {
            Ty::Int => Some("0i64".to_string()),
            Ty::Float => Some("0.0".to_string()),
            Ty::Str => Some("String::new()".to_string()),
            Ty::Bool => Some("false".to_string()),
            Ty::List(_) => Some("Vec::new()".to_string()),
            Ty::Dict(_, _) | Ty::DefaultDict(_, _) | Ty::Counter(_) => {
                Some("HashMap::new()".to_string())
            }
            Ty::Set(_) => Some("BTreeSet::new()".to_string()),
            Ty::Deque(_) => Some("VecDeque::new()".to_string()),
            Ty::Json => Some("QJson::Null".to_string()),
            Ty::Path => Some("QPath::new(\".\")".to_string()),
            Ty::Tuple(ts) => {
                let mut parts = Vec::new();
                for t in ts {
                    parts.push(t.default_rust()?);
                }
                if parts.is_empty() {
                    Some("()".to_string())
                } else if parts.len() == 1 {
                    Some(format!("({},)", parts[0]))
                } else {
                    Some(format!("({})", parts.join(", ")))
                }
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum DefVal {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    None,
}

#[derive(Clone)]
pub struct FuncSig {
    pub params: Vec<Ty>,
    pub ret: Ty,
    pub param_names: Vec<String>,
    pub defaults: Vec<Option<DefVal>>,
    pub vararg: Option<usize>,
    pub varkw: Option<usize>,
    pub kwonly: Vec<bool>,
    /// Per parameter: the function mutates the list/dict/set in place, so the
    /// Rust signature takes `&mut T` and call sites pass `&mut` (Python
    /// containers have reference semantics).
    pub mut_params: Vec<bool>,
}

#[derive(Debug, Clone, Default)]
pub struct ModuleEnv {
    /// alias -> canonical module name
    pub aliases: HashMap<String, String>,
    /// imported name -> (canonical module, symbol)
    pub symbols: HashMap<String, (String, String)>,
}

#[derive(Debug, Clone)]
pub struct MethodDef {
    pub name: String,
    pub params: Vec<String>,
    pub param_annots: Vec<Option<String>>,
    pub defaults: Vec<Option<DefVal>>,
    pub vararg: Option<usize>,
    pub varkw: Option<usize>,
    pub kwonly: Vec<bool>,
    pub body: Vec<Stmt>,
    pub is_property: bool,
}

#[derive(Debug, Clone)]
pub struct MethodInfo {
    pub params: Vec<Ty>,
    pub annotated: Vec<bool>,
    pub ret: Ty,
    pub mutates: bool,
    pub is_static: bool,
    pub is_property: bool,
    pub def: MethodDef,
    pub mut_params: Vec<bool>,
}

#[derive(Debug, Clone)]
pub struct ClassInfo {
    pub name: String,
    pub base: Option<String>,
    pub field_order: Vec<String>,
    pub fields: Vec<(String, Ty)>,
    pub methods: HashMap<String, MethodInfo>,
    pub init_params: Vec<String>,
    pub init_args: Vec<Ty>,
    pub init_annot: Vec<bool>,
    pub init_defaults: Vec<Option<DefVal>>,
    pub init_vararg: Option<usize>,
    pub init_varkw: Option<usize>,
    pub init_kwonly: Vec<bool>,
    pub field_inits: Vec<(String, Expr)>,
    pub own_methods: Vec<String>,
    pub consts: Vec<(String, Ty, Expr)>,
    pub init_body: Option<Vec<Stmt>>,
}

pub struct ProgramInfo {
    pub funcs: HashMap<String, FuncSig>,
    pub classes: HashMap<String, ClassInfo>,
    pub modules: ModuleEnv,
    pub class_order: Vec<String>,
}

pub fn elem_type_of_iter(t: &Ty) -> Option<Ty> {
    match t {
        Ty::List(inner) => Some((**inner).clone()),
        Ty::Set(inner) => Some((**inner).clone()),
        Ty::Deque(inner) => Some((**inner).clone()),
        Ty::Str => Some(Ty::Str),
        Ty::Dict(k, _) => Some((**k).clone()),
        Ty::DefaultDict(k, _) => Some((**k).clone()),
        Ty::Counter(k) => Some((**k).clone()),
        Ty::File => Some(Ty::Str),
        Ty::Tuple(ts) if !ts.is_empty() && ts.iter().all(|x| x == &ts[0]) => Some(ts[0].clone()),
        _ => None,
    }
}

pub(crate) fn need_args(name: &str, args: &[Expr], n: usize) -> Result<(), String> {
    if args.len() != n {
        Err(format!("{}() expects {} argument(s), got {}", name, n, args.len()))
    } else {
        Ok(())
    }
}

pub(crate) fn no_kwargs(name: &str, kwargs: &[(String, Expr)]) -> Result<(), String> {
    if !kwargs.is_empty() {
        Err(format!("{}() does not support keyword arguments here", name))
    } else {
        Ok(())
    }
}

/// Parse an annotation with the program's class names in scope (`list[int]`,
/// `dict[str, int]`, `tuple[...]`, unions, classes, ...).
pub fn annot_ty_for(annot: &str, classes: &HashMap<String, ClassInfo>) -> Option<Ty> {
    let names: Vec<String> = classes.keys().cloned().collect();
    collect::parse_annot_ty(annot, &names)
}

/// True when `a` says strictly more about the value than `i` without
/// contradicting it: concrete where `i` has QVal, e.g. `list[list[int]]`
/// against the `list[QVal]` an empty `[]` literal infers.
fn annot_refines(a: &Ty, i: &Ty) -> bool {
    if a == i {
        return false;
    }
    match (a, i) {
        (Ty::QVal, _) => false,
        (_, Ty::QVal) => true,
        (Ty::List(x), Ty::List(y))
        | (Ty::Set(x), Ty::Set(y))
        | (Ty::Deque(x), Ty::Deque(y)) => annot_refines(x, y),
        (Ty::Dict(ak, av), Ty::Dict(ik, iv))
        | (Ty::DefaultDict(ak, av), Ty::DefaultDict(ik, iv)) => {
            annot_refines(ak, ik) || annot_refines(av, iv)
        }
        (Ty::Tuple(ts), Ty::Tuple(is)) => {
            ts.len() == is.len() && ts.iter().zip(is.iter()).any(|(x, y)| annot_refines(x, y))
        }
        _ => false,
    }
}

/// Type of an annotated assignment: keep the inferred type when it is already
/// as specific, take the annotation when it refines the inferred type (empty
/// list/dict/set literals infer QVal elements), and fall back to the
/// annotation when the default could not be typed.
pub fn merge_decl_ty(
    annot: &str,
    inferred: Option<Ty>,
    classes: &HashMap<String, ClassInfo>,
) -> Option<Ty> {
    let a = annot_ty_for(annot, classes);
    match (a, inferred) {
        (Some(a), Some(i)) => {
            if annot_refines(&a, &i) {
                Some(a)
            } else {
                Some(i)
            }
        }
        (Some(a), None) => Some(a),
        (None, i) => i,
    }
}

pub fn def_val_of(e: &Expr) -> Result<DefVal, String> {
    match e {
        Expr::Int(n) => Ok(DefVal::Int(*n)),
        Expr::Float(f) => Ok(DefVal::Float(*f)),
        Expr::Str(s) => Ok(DefVal::Str(s.clone())),
        Expr::Bool(b) => Ok(DefVal::Bool(*b)),
        Expr::None => Ok(DefVal::None),
        Expr::Unary { op: UnOp::Neg, e } => match &**e {
            Expr::Int(n) => Ok(DefVal::Int(-*n)),
            Expr::Float(f) => Ok(DefVal::Float(-*f)),
            _ => Err(
                "default argument values must be simple literals (int, float, str, bool)"
                    .to_string(),
            ),
        },
        _ => Err(
            "default argument values must be simple literals (int, float, str, bool)".to_string(),
        ),
    }
}

pub fn def_val_ty(d: &DefVal) -> Ty {
    match d {
        DefVal::Int(_) => Ty::Int,
        DefVal::Float(_) => Ty::Float,
        DefVal::Str(_) => Ty::Str,
        DefVal::Bool(_) => Ty::Bool,
        DefVal::None => Ty::QVal,
    }
}

pub fn def_val_to_expr(d: &DefVal) -> Expr {
    match d {
        DefVal::Int(n) => Expr::Int(*n),
        DefVal::Float(f) => Expr::Float(*f),
        DefVal::Str(s) => Expr::Str(s.clone()),
        DefVal::Bool(b) => Expr::Bool(*b),
        DefVal::None => Expr::None,
    }
}

pub enum BoundArg {
    One(Expr),
    Many(Vec<Expr>),
    Kw(Vec<(String, Expr)>, Ty),
    KwMap(Expr),
    DefaultNone,
}

pub struct BoundCall {
    pub slots: Vec<BoundArg>,
}

#[allow(clippy::too_many_arguments)]
pub fn bind_call(
    ctx: &str,
    param_names: &[String],
    params: &[Ty],
    defaults: &[Option<DefVal>],
    vararg: Option<usize>,
    varkw: Option<usize>,
    kwonly: &[bool],
    args: &[Expr],
    kwargs: &[(String, Expr)],
    env: &HashMap<String, Ty>,
    funcs: &HashMap<String, FuncSig>,
    classes: &HashMap<String, ClassInfo>,
    modules: &ModuleEnv,
) -> Result<BoundCall, String> {
    let n = params.len();
    let is_kwonly = |i: usize| kwonly.get(i).copied().unwrap_or(false);
    let mut slots: Vec<Option<Expr>> = vec![None; n];
    let mut extras: Vec<Expr> = Vec::new();
    let mut kw_pairs: Vec<(String, Expr)> = Vec::new();
    let mut i_arg = 0usize;
    let mut kw_splat_expr: Option<Expr> = None;
    let mut pos_args: Vec<Expr> = Vec::new();
    for a in args {
        if let Expr::Call { name, args: sargs, kwargs: skw } = a {
            if name == "__qantara_kwargs_splat" && sargs.len() == 1 && skw.is_empty() {
                kw_splat_expr = Some(sargs[0].clone());
                continue;
            }
        }
        pos_args.push(a.clone());
    }
    for a in &pos_args {
        while i_arg < n
            && (Some(i_arg) == vararg || Some(i_arg) == varkw || is_kwonly(i_arg))
        {
            i_arg += 1;
        }
        if i_arg < n {
            slots[i_arg] = Some(a.clone());
            i_arg += 1;
        } else if vararg.is_some() {
            extras.push(a.clone());
        } else {
            let fixed_n = (0..n)
                .filter(|i| Some(*i) != vararg && Some(*i) != varkw && !is_kwonly(*i))
                .count();
            return Err(format!(
                "{} expects at most {} argument(s), got {}",
                ctx,
                fixed_n,
                args.len()
            ));
        }
    }
    for (k, v) in kwargs {
        let found = (0..n).find(|i| {
            Some(*i) != vararg
                && Some(*i) != varkw
                && param_names.get(*i).map(|x| x == k).unwrap_or(false)
        });
        if let Some(j) = found {
            if slots[j].is_some() {
                return Err(format!(
                    "{}: multiple values for argument '{}'",
                    ctx, k
                ));
            }
            slots[j] = Some(v.clone());
        } else if varkw.is_some() {
            kw_pairs.push((k.clone(), v.clone()));
        } else {
            return Err(format!(
                "{} got an unexpected keyword argument '{}'",
                ctx, k
            ));
        }
    }
    let mut out: Vec<BoundArg> = Vec::with_capacity(n);
    for i in 0..n {
        if Some(i) == vararg {
            out.push(BoundArg::Many(extras.clone()));
            continue;
        }
        if Some(i) == varkw {
            if let Some(splat) = &kw_splat_expr {
                if !kw_pairs.is_empty() {
                    return Err(format!("{}: keyword arguments plus **kwargs is not supported", ctx));
                }
                let st = infer_ty(splat, env, funcs, classes, modules)?;
                let val_t = match st {
                    Ty::Dict(k, v) if *k == Ty::Str => *v,
                    _ => return Err(format!("{}: **kwargs needs a dict with string keys", ctx)),
                };
                if !types_compatible(&params[i], &val_t) && !types_compatible(&val_t, &params[i]) {
                    return Err(format!("{}: **kwargs values have type {:?}, expected {:?}", ctx, val_t, params[i]));
                }
                out.push(BoundArg::KwMap(splat.clone()));
                continue;
            }
            let mut kt: Option<Ty> = None;
            for (_, v) in &kw_pairs {
                let t = infer_ty(v, env, funcs, classes, modules)?;
                kt = Some(match kt {
                    None => t,
                    Some(prev) if prev == t => prev,
                    Some(prev) if is_prim_or_qval(&prev) && is_prim_or_qval(&t) => Ty::QVal,
                    Some(prev) => {
                        return Err(format!(
                            "{}: **kwargs values must share one type, got {:?} and {:?}",
                            ctx, prev, t
                        ));
                    }
                });
            }
            let mut kt = kt.unwrap_or_else(|| params[i].clone());
            if params[i] == Ty::QVal && is_prim_or_qval(&kt) {
                kt = Ty::QVal;
            }
            let compatible =
                kt == params[i] || (params[i] == Ty::QVal && is_prim_or_qval(&kt));
            if !compatible {
                return Err(format!(
                    "{}: **kwargs values have type {:?}, expected {:?}",
                    ctx, kt, params[i]
                ));
            }
            out.push(BoundArg::Kw(kw_pairs.clone(), kt));
            continue;
        }
        if slots[i].is_none() && matches!(defaults.get(i), Some(Some(DefVal::None))) {
            out.push(BoundArg::DefaultNone);
            continue;
        }
        let e = match &slots[i] {
            Some(e) => e.clone(),
            None => {
                if let Some(Some(d)) = defaults.get(i) {
                    def_val_to_expr(d)
                } else if is_kwonly(i) {
                    return Err(format!(
                        "{} is missing required keyword-only argument '{}'",
                        ctx, param_names[i]
                    ));
                } else {
                    return Err(format!(
                        "{} is missing required argument '{}'",
                        ctx, param_names[i]
                    ));
                }
            }
        };
        let t = infer_ty(&e, env, funcs, classes, modules)?;
        let empty_list = matches!(&e, Expr::List(items) if items.is_empty());
        let compatible = types_compatible(&params[i], &t)
            || (empty_list && matches!(params[i], Ty::List(_)));
        if !compatible {
            return Err(format!(
                "argument '{}' to {} has type {:?}, expected {:?}",
                param_names[i], ctx, t, params[i]
            ));
        }
        out.push(BoundArg::One(e));
    }
    if let Some(vi) = vararg {
        let vt = &params[vi];
        for a in &extras {
            let t = infer_ty(a, env, funcs, classes, modules)?;
            let compatible = types_compatible(vt, &t);
            if !compatible {
                return Err(format!(
                    "extra argument to {} has type {:?}, expected {:?} (all *{} values must share one type)",
                    ctx, t, vt, param_names[vi]
                ));
            }
        }
    }
    Ok(BoundCall { slots: out })
}

