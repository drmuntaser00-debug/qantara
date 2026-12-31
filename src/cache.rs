//! Opt-in content-hash conversion cache.
//!
//! Each local module's transformed statement list is serialised to a small
//! JSON document keyed by a stable FNV-1a 64 hash of (qantara version, module
//! name, main flag, module source). On a hit the stored module is reused
//! without re-parsing/re-transforming it; its output is still included in the
//! generated Rust exactly as before (byte-identical). The cache is disabled
//! unless `--cache-dir` or `QANTARA_CACHE` is given.

use std::fs;
use std::path::{Path, PathBuf};

use crate::ast::*;
use crate::json::{parse_json, to_json_string, Json};

pub struct Cache {
    dir: PathBuf,
}

fn fnv1a64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

impl Cache {
    pub fn open(dir: &Path) -> Result<Cache, String> {
        fs::create_dir_all(dir)
            .map_err(|e| format!("cannot create cache dir {}: {}", dir.display(), e))?;
        Ok(Cache { dir: dir.to_path_buf() })
    }

    pub fn key(module: &str, is_main: bool, src: &str) -> String {
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(env!("CARGO_PKG_VERSION").as_bytes());
        buf.push(0);
        buf.extend_from_slice(module.as_bytes());
        buf.push(0);
        buf.push(if is_main { b'1' } else { b'0' });
        buf.push(0);
        buf.extend_from_slice(src.as_bytes());
        format!("{:016x}", fnv1a64(&buf))
    }

    fn entry_path(&self, key: &str) -> PathBuf {
        self.dir.join(format!("{}.json", key))
    }

    pub fn load(&self, key: &str) -> Option<Vec<Stmt>> {
        let text = fs::read_to_string(self.entry_path(key)).ok()?;
        let v = parse_json(&text).ok()?;
        if v.get("format").and_then(|x| x.as_str()) != Some("qantara-cache-v1") {
            return None;
        }
        let ast = v.get("stmts")?;
        decode_stmts(ast).ok()
    }

    pub fn store(&self, key: &str, stmts: &[Stmt]) {
        let doc = Json::Obj(vec![
            ("format".to_string(), Json::Str("qantara-cache-v1".to_string())),
            ("stmts".to_string(), Json::Arr(stmts.iter().map(enc_stmt).collect())),
        ]);
        let path = self.entry_path(key);
        let _ = fs::write(path, to_json_string(&doc));
    }
}

// ---------------------------------------------------------------------------
// AST <-> JSON codec (stable, std-only; ints/floats stored as strings so
// large i64 values round-trip exactly).
// ---------------------------------------------------------------------------

fn obj(pairs: Vec<(&str, Json)>) -> Json {
    Json::Obj(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

fn s(x: &str) -> Json {
    Json::Str(x.to_string())
}

fn opt_expr(e: &Option<Box<Expr>>) -> Json {
    match e {
        Some(x) => enc_expr(x),
        None => Json::Null,
    }
}

fn opt_expr_ref(e: &Option<Expr>) -> Json {
    match e {
        Some(x) => enc_expr(x),
        None => Json::Null,
    }
}

fn enc_binop(op: BinOp) -> Json {
    s(match op {
        BinOp::Add => "add",
        BinOp::Sub => "sub",
        BinOp::Mul => "mul",
        BinOp::Div => "div",
        BinOp::FloorDiv => "floordiv",
        BinOp::Mod => "mod",
        BinOp::Pow => "pow",
        BinOp::BitOr => "bitor",
        BinOp::BitAnd => "bitand",
        BinOp::BitXor => "bitxor",
        BinOp::MatMul => "matmul",
    })
}

fn enc_boolop(op: BoolOp) -> Json {
    s(match op {
        BoolOp::And => "and",
        BoolOp::Or => "or",
    })
}

fn enc_unop(op: UnOp) -> Json {
    s(match op {
        UnOp::Not => "not",
        UnOp::Neg => "neg",
        UnOp::BitNot => "bitnot",
    })
}

fn enc_cmpop(op: CmpOp) -> Json {
    s(match op {
        CmpOp::Eq => "eq",
        CmpOp::Ne => "ne",
        CmpOp::Lt => "lt",
        CmpOp::Le => "le",
        CmpOp::Gt => "gt",
        CmpOp::Ge => "ge",
        CmpOp::In => "in",
        CmpOp::NotIn => "notin",
        CmpOp::Is => "is",
        CmpOp::IsNot => "isnot",
    })
}

fn enc_param(p: &Param) -> Json {
    obj(vec![
        ("name", s(&p.name)),
        ("default", opt_expr_ref(&p.default)),
        ("vararg", Json::Bool(p.vararg)),
        ("varkw", Json::Bool(p.varkw)),
        ("kwonly", Json::Bool(p.kwonly)),
        ("annot", match &p.annot { Some(a) => Json::Str(a.clone()), None => Json::Null }),
    ])
}

fn enc_pattern(p: &Pattern) -> Json {
    match p {
        Pattern::Wildcard => obj(vec![("k", s("wildcard"))]),
        Pattern::Capture(n) => obj(vec![("k", s("capture")), ("name", s(n))]),
        Pattern::Int(v) => obj(vec![("k", s("int")), ("v", s(&v.to_string()))]),
        Pattern::Float(v) => obj(vec![("k", s("float")), ("v", s(&v.to_string()))]),
        Pattern::Str(v) => obj(vec![("k", s("str")), ("v", s(v))]),
        Pattern::Bool(v) => obj(vec![("k", s("bool")), ("v", Json::Bool(*v))]),
        Pattern::None => obj(vec![("k", s("none"))]),
        Pattern::Seq(items) => {
            obj(vec![("k", s("seq")), ("items", Json::Arr(items.iter().map(enc_pattern).collect()))])
        }
        Pattern::Value(v) => obj(vec![("k", s("value")), ("v", s(v))]),
        Pattern::TypeCapture { name, inner, .. } => obj(vec![
            ("k", s("typecapture")), ("name", s(name)), ("inner", enc_pattern(inner))
        ]),
        Pattern::Class { name, fields } => obj(vec![
            ("k", s("class")),
            ("name", s(name)),
            (
                "fields",
                Json::Arr(
                    fields
                        .iter()
                        .map(|(f, p)| Json::Arr(vec![s(f), enc_pattern(p)]))
                        .collect(),
                ),
            ),
        ]),
    }
}

fn enc_case(c: &MatchCase) -> Json {
    obj(vec![
        ("patterns", Json::Arr(c.patterns.iter().map(enc_pattern).collect())),
        ("guard", opt_expr_ref(&c.guard)),
        ("body", Json::Arr(c.body.iter().map(enc_stmt).collect())),
    ])
}

fn enc_handler(h: &ExceptHandler) -> Json {
    obj(vec![
        ("kinds", Json::Arr(h.kinds.iter().map(|k| s(k)).collect())),
        (
            "name",
            match &h.name {
                Some(n) => s(n),
                None => Json::Null,
            },
        ),
        ("body", Json::Arr(h.body.iter().map(enc_stmt).collect())),
    ])
}

fn enc_stmt(st: &Stmt) -> Json {
    match st {
        Stmt::Assign { name, value } => obj(vec![
            ("k", s("assign")),
            ("name", s(name)),
            ("value", enc_expr(value)),
        ]),
        Stmt::TupleAssign { targets, value } => obj(vec![
            ("k", s("tuple_assign")),
            ("targets", Json::Arr(targets.iter().map(|t| s(t)).collect())),
            ("value", enc_expr(value)),
        ]),
        Stmt::AttrAssign { obj: o, attr, value } => obj(vec![
            ("k", s("attr_assign")),
            ("obj", enc_expr(o)),
            ("attr", s(attr)),
            ("value", enc_expr(value)),
        ]),
        Stmt::IndexAssign { obj: o, idx, value } => obj(vec![
            ("k", s("index_assign")),
            ("obj", enc_expr(o)),
            ("idx", enc_expr(idx)),
            ("value", enc_expr(value)),
        ]),
        Stmt::AugAssign { target, op, value } => obj(vec![
            ("k", s("aug_assign")),
            ("target", enc_expr(target)),
            ("op", enc_binop(*op)),
            ("value", enc_expr(value)),
        ]),
        Stmt::If { cond, body, orelse } => obj(vec![
            ("k", s("if")),
            ("cond", enc_expr(cond)),
            ("body", Json::Arr(body.iter().map(enc_stmt).collect())),
            ("orelse", Json::Arr(orelse.iter().map(enc_stmt).collect())),
        ]),
        Stmt::While { cond, body } => obj(vec![
            ("k", s("while")),
            ("cond", enc_expr(cond)),
            ("body", Json::Arr(body.iter().map(enc_stmt).collect())),
        ]),
        Stmt::ForRange { var, start, end, step, body } => obj(vec![
            ("k", s("for_range")),
            ("var", s(var)),
            ("start", enc_expr(start)),
            ("end", enc_expr(end)),
            ("step", opt_expr_ref(step)),
            ("body", Json::Arr(body.iter().map(enc_stmt).collect())),
        ]),
        Stmt::ForIn { vars, iter, body } => obj(vec![
            ("k", s("for_in")),
            ("vars", Json::Arr(vars.iter().map(|v| s(v)).collect())),
            ("iter", enc_expr(iter)),
            ("body", Json::Arr(body.iter().map(enc_stmt).collect())),
        ]),
        Stmt::FuncDef { name, params, body, is_static, is_property, is_lru_cache } => obj(vec![
            ("k", s("func_def")),
            ("name", s(name)),
            ("params", Json::Arr(params.iter().map(enc_param).collect())),
            ("body", Json::Arr(body.iter().map(enc_stmt).collect())),
            ("is_static", Json::Bool(*is_static)),
            ("is_property", Json::Bool(*is_property)),
            ("is_lru_cache", Json::Bool(*is_lru_cache)),
        ]),
        Stmt::ClassDef { name, base, body, is_dataclass } => obj(vec![
            ("k", s("class_def")),
            ("name", s(name)),
            (
                "base",
                match base {
                    Some(b) => s(b),
                    None => Json::Null,
                },
            ),
            ("body", Json::Arr(body.iter().map(enc_stmt).collect())),
            ("is_dataclass", Json::Bool(*is_dataclass)),
        ]),
        Stmt::AnnAssign { name, annot, default } => obj(vec![
            ("k", s("ann_assign")),
            ("name", s(name)),
            ("annot", s(annot)),
            ("default", opt_expr_ref(default)),
        ]),
        Stmt::Return(e) => obj(vec![("k", s("return")), ("e", opt_expr_ref(e))]),
        Stmt::ExprStmt(e) => obj(vec![("k", s("expr_stmt")), ("e", enc_expr(e))]),
        Stmt::Break => obj(vec![("k", s("break"))]),
        Stmt::Continue => obj(vec![("k", s("continue"))]),
        Stmt::Pass => obj(vec![("k", s("pass"))]),
        Stmt::Import { module, alias } => obj(vec![
            ("k", s("import")),
            ("module", s(module)),
            (
                "alias",
                match alias {
                    Some(a) => s(a),
                    None => Json::Null,
                },
            ),
        ]),
        Stmt::FromImport { module, names } => obj(vec![
            ("k", s("from_import")),
            ("module", s(module)),
            (
                "names",
                Json::Arr(
                    names
                        .iter()
                        .map(|(n, a)| {
                            Json::Arr(vec![
                                s(n),
                                match a {
                                    Some(x) => s(x),
                                    None => Json::Null,
                                },
                            ])
                        })
                        .collect(),
                ),
            ),
        ]),
        Stmt::Try { body, handlers, orelse, finally } => obj(vec![
            ("k", s("try")),
            ("body", Json::Arr(body.iter().map(enc_stmt).collect())),
            ("handlers", Json::Arr(handlers.iter().map(enc_handler).collect())),
            ("orelse", Json::Arr(orelse.iter().map(enc_stmt).collect())),
            ("finally", Json::Arr(finally.iter().map(enc_stmt).collect())),
        ]),
        Stmt::Match { subject, cases } => obj(vec![
            ("k", s("match")),
            ("subject", enc_expr(subject)),
            ("cases", Json::Arr(cases.iter().map(enc_case).collect())),
        ]),
        Stmt::Raise { kind, msg } => obj(vec![
            ("k", s("raise")),
            (
                "kind",
                match kind {
                    Some(k) => s(k),
                    None => Json::Null,
                },
            ),
            ("msg", opt_expr_ref(msg)),
        ]),
        Stmt::Yield(e) => obj(vec![("k", s("yield")), ("e", enc_expr(e))]),
        Stmt::With { path, mode, as_name, body } => obj(vec![
            ("k", s("with")),
            ("path", enc_expr(path)),
            ("mode", opt_expr_ref(mode)),
            ("as_name", s(as_name)),
            ("body", Json::Arr(body.iter().map(enc_stmt).collect())),
        ]),
        Stmt::Assert(e) => obj(vec![("k", s("assert")), ("e", enc_expr(e))]),
    }
}

fn enc_expr(e: &Expr) -> Json {
    match e {
        Expr::Int(v) => obj(vec![("k", s("int")), ("v", s(&v.to_string()))]),
        Expr::Float(v) => obj(vec![("k", s("float")), ("v", s(&v.to_string()))]),
        Expr::Str(v) => obj(vec![("k", s("str")), ("v", s(v))]),
        Expr::Bool(v) => obj(vec![("k", s("bool")), ("v", Json::Bool(*v))]),
        Expr::None => obj(vec![("k", s("none"))]),
        Expr::Name(n) => obj(vec![("k", s("name")), ("v", s(n))]),
        Expr::Bin { op, l, r } => obj(vec![
            ("k", s("bin")),
            ("op", enc_binop(*op)),
            ("l", enc_expr(l)),
            ("r", enc_expr(r)),
        ]),
        Expr::BoolOp { op, l, r } => obj(vec![
            ("k", s("boolop")),
            ("op", enc_boolop(*op)),
            ("l", enc_expr(l)),
            ("r", enc_expr(r)),
        ]),
        Expr::Unary { op, e } => obj(vec![
            ("k", s("unary")),
            ("op", enc_unop(*op)),
            ("e", enc_expr(e)),
        ]),
        Expr::Compare { op, l, r } => obj(vec![
            ("k", s("compare")),
            ("op", enc_cmpop(*op)),
            ("l", enc_expr(l)),
            ("r", enc_expr(r)),
        ]),
        Expr::Call { name, args, kwargs } => obj(vec![
            ("k", s("call")),
            ("name", s(name)),
            ("args", Json::Arr(args.iter().map(enc_expr).collect())),
            (
                "kwargs",
                Json::Arr(
                    kwargs
                        .iter()
                        .map(|(k, v)| Json::Arr(vec![s(k), enc_expr(v)]))
                        .collect(),
                ),
            ),
        ]),
        Expr::MethodCall { obj: o, name, args, kwargs } => obj(vec![
            ("k", s("method_call")),
            ("obj", enc_expr(o)),
            ("name", s(name)),
            ("args", Json::Arr(args.iter().map(enc_expr).collect())),
            (
                "kwargs",
                Json::Arr(
                    kwargs
                        .iter()
                        .map(|(k, v)| Json::Arr(vec![s(k), enc_expr(v)]))
                        .collect(),
                ),
            ),
        ]),
        Expr::Attr { obj: o, name } => obj(vec![
            ("k", s("attr")),
            ("obj", enc_expr(o)),
            ("name", s(name)),
        ]),
        Expr::List(items) => obj(vec![("k", s("list")), ("items", Json::Arr(items.iter().map(enc_expr).collect()))]),
        Expr::Tuple(items) => obj(vec![("k", s("tuple")), ("items", Json::Arr(items.iter().map(enc_expr).collect()))]),
        Expr::Set(items) => obj(vec![("k", s("set")), ("items", Json::Arr(items.iter().map(enc_expr).collect()))]),
        Expr::Dict(pairs) => obj(vec![
            ("k", s("dict")),
            (
                "pairs",
                Json::Arr(
                    pairs
                        .iter()
                        .map(|(k, v)| Json::Arr(vec![enc_expr(k), enc_expr(v)]))
                        .collect(),
                ),
            ),
        ]),
        Expr::ListComp { elem, var, iter, cond } => obj(vec![
            ("k", s("list_comp")),
            ("elem", enc_expr(elem)),
            ("var", s(var)),
            ("iter", enc_expr(iter)),
            ("cond", opt_expr(cond)),
        ]),
        Expr::Lambda { params, body } => obj(vec![
            ("k", s("lambda")),
            ("params", Json::Arr(params.iter().map(|p| s(p)).collect())),
            ("body", enc_expr(body)),
        ]),
        Expr::FStr(parts) => obj(vec![
            ("k", s("fstr")),
            (
                "parts",
                Json::Arr(
                    parts
                        .iter()
                        .map(|p| match p {
                            FStrPart::Lit(v) => obj(vec![("k", s("lit")), ("v", s(v))]),
                            FStrPart::Expr { expr, spec } => obj(vec![
                                ("k", s("expr")),
                                ("expr", enc_expr(expr)),
                                (
                                    "spec",
                                    match spec {
                                        Some(sp) => s(sp),
                                        None => Json::Null,
                                    },
                                ),
                            ]),
                        })
                        .collect(),
                ),
            ),
        ]),
        Expr::Index { obj: o, idx } => obj(vec![
            ("k", s("index")),
            ("obj", enc_expr(o)),
            ("idx", enc_expr(idx)),
        ]),
        Expr::Slice { obj: o, start, stop, step } => obj(vec![
            ("k", s("slice")),
            ("obj", enc_expr(o)),
            ("start", opt_expr(start)),
            ("stop", opt_expr(stop)),
            ("step", opt_expr(step)),
        ]),
    }
}

// ------------------------------- decoding ---------------------------------

type R<T> = Result<T, String>;

fn get<'a>(v: &'a Json, k: &str) -> R<&'a Json> {
    v.get(k).ok_or_else(|| format!("missing field '{}'", k))
}

fn gs(v: &Json, k: &str) -> R<String> {
    get(v, k)?
        .as_str()
        .map(|x| x.to_string())
        .ok_or_else(|| format!("field '{}' is not a string", k))
}

fn gbool(v: &Json, k: &str) -> R<bool> {
    get(v, k)?
        .as_bool()
        .ok_or_else(|| format!("field '{}' is not a bool", k))
}

fn gopt_bool(v: &Json, k: &str) -> R<Option<bool>> {
    match v.get(k) {
        None => Ok(None),
        Some(Json::Bool(b)) => Ok(Some(*b)),
        Some(_) => Err(format!("field '{}' is not a bool", k)),
    }
}

fn garr<'a>(v: &'a Json, k: &str) -> R<&'a [Json]> {
    match get(v, k)? {
        Json::Arr(items) => Ok(items.as_slice()),
        _ => Err(format!("field '{}' is not an array", k)),
    }
}

fn gopt_str(v: &Json, k: &str) -> R<Option<String>> {
    match get(v, k)? {
        Json::Null => Ok(None),
        Json::Str(x) => Ok(Some(x.clone())),
        _ => Err(format!("field '{}' is not a string or null", k)),
    }
}

fn gopt_expr(v: &Json, k: &str) -> R<Option<Expr>> {
    match get(v, k)? {
        Json::Null => Ok(None),
        x => Ok(Some(dec_expr(x)?)),
    }
}

fn gopt_box(v: &Json, k: &str) -> R<Option<Box<Expr>>> {
    Ok(gopt_expr(v, k)?.map(Box::new))
}

fn dec_binop(v: &Json) -> R<BinOp> {
    Ok(match v.as_str().unwrap_or("") {
        "add" => BinOp::Add,
        "sub" => BinOp::Sub,
        "mul" => BinOp::Mul,
        "div" => BinOp::Div,
        "floordiv" => BinOp::FloorDiv,
        "mod" => BinOp::Mod,
        "pow" => BinOp::Pow,
        "bitor" => BinOp::BitOr,
        "bitand" => BinOp::BitAnd,
        "bitxor" => BinOp::BitXor,
        other => return Err(format!("bad binop '{}'", other)),
    })
}

fn dec_boolop(v: &Json) -> R<BoolOp> {
    Ok(match v.as_str().unwrap_or("") {
        "and" => BoolOp::And,
        "or" => BoolOp::Or,
        other => return Err(format!("bad boolop '{}'", other)),
    })
}

fn dec_unop(v: &Json) -> R<UnOp> {
    Ok(match v.as_str().unwrap_or("") {
        "not" => UnOp::Not,
        "neg" => UnOp::Neg,
        "bitnot" => UnOp::BitNot,
        other => return Err(format!("bad unop '{}'", other)),
    })
}

fn dec_cmpop(v: &Json) -> R<CmpOp> {
    Ok(match v.as_str().unwrap_or("") {
        "eq" => CmpOp::Eq,
        "ne" => CmpOp::Ne,
        "lt" => CmpOp::Lt,
        "le" => CmpOp::Le,
        "gt" => CmpOp::Gt,
        "ge" => CmpOp::Ge,
        "in" => CmpOp::In,
        "notin" => CmpOp::NotIn,
        "is" => CmpOp::Is,
        "isnot" => CmpOp::IsNot,
        other => return Err(format!("bad cmpop '{}'", other)),
    })
}

fn dec_param(v: &Json) -> R<Param> {
    Ok(Param {
        name: gs(v, "name")?,
        default: gopt_expr(v, "default")?,
        vararg: gbool(v, "vararg")?,
        varkw: gbool(v, "varkw")?,
        kwonly: gbool(v, "kwonly")?,
        annot: match v.get("annot") { Some(Json::Str(a)) => Some(a.clone()), _ => None },
    })
}

fn dec_pattern(v: &Json) -> R<Pattern> {
    let k = gs(v, "k")?;
    Ok(match k.as_str() {
        "wildcard" => Pattern::Wildcard,
        "capture" => Pattern::Capture(gs(v, "name")?),
        "int" => Pattern::Int(gs(v, "v")?.parse::<i64>().map_err(|e| e.to_string())?),
        "float" => Pattern::Float(gs(v, "v")?.parse::<f64>().map_err(|e| e.to_string())?),
        "str" => Pattern::Str(gs(v, "v")?),
        "bool" => Pattern::Bool(gbool(v, "v")?),
        "none" => Pattern::None,
        "seq" => {
            let mut items = Vec::new();
            for it in garr(v, "items")? {
                items.push(dec_pattern(it)?);
            }
            Pattern::Seq(items)
        }
        "class" => {
            let name = gs(v, "name")?;
            let mut fields = Vec::new();
            for f in garr(v, "fields")? {
                let pair = as_arr(f, "class field")?;
                if pair.len() != 2 {
                    return Err("class field must have 2 items".to_string());
                }
                fields.push((as_str(&pair[0], "field name")?, dec_pattern(&pair[1])?));
            }
            Pattern::Class { name, fields }
        }
        other => return Err(format!("bad pattern kind '{}'", other)),
    })
}

fn as_arr<'a>(v: &'a Json, what: &str) -> R<&'a [Json]> {
    match v {
        Json::Arr(items) => Ok(items.as_slice()),
        _ => Err(format!("{} is not an array", what)),
    }
}

fn as_str(v: &Json, what: &str) -> R<String> {
    v.as_str()
        .map(|x| x.to_string())
        .ok_or_else(|| format!("{} is not a string", what))
}

fn dec_case(v: &Json) -> R<MatchCase> {
    let mut patterns = Vec::new();
    for p in garr(v, "patterns")? {
        patterns.push(dec_pattern(p)?);
    }
    let guard = gopt_expr(v, "guard")?;
    let body = dec_stmts_from(garr(v, "body")?)?;
    Ok(MatchCase { patterns, guard, body })
}

fn dec_handler(v: &Json) -> R<ExceptHandler> {
    let mut kinds = Vec::new();
    for k in garr(v, "kinds")? {
        kinds.push(as_str(k, "handler kind")?);
    }
    let name = gopt_str(v, "name")?;
    let body = dec_stmts_from(garr(v, "body")?)?;
    Ok(ExceptHandler { kinds, name, body })
}

fn dec_stmts_from(items: &[Json]) -> R<Vec<Stmt>> {
    let mut out = Vec::with_capacity(items.len());
    for it in items {
        out.push(dec_stmt(it)?);
    }
    Ok(out)
}

fn dec_stmt(v: &Json) -> R<Stmt> {
    let k = gs(v, "k")?;
    Ok(match k.as_str() {
        "assign" => Stmt::Assign {
            name: gs(v, "name")?,
            value: dec_expr(get(v, "value")?)?,
        },
        "tuple_assign" => {
            let mut targets = Vec::new();
            for t in garr(v, "targets")? {
                targets.push(as_str(t, "target")?);
            }
            Stmt::TupleAssign {
                targets,
                value: dec_expr(get(v, "value")?)?,
            }
        }
        "attr_assign" => Stmt::AttrAssign {
            obj: dec_expr(get(v, "obj")?)?,
            attr: gs(v, "attr")?,
            value: dec_expr(get(v, "value")?)?,
        },
        "index_assign" => Stmt::IndexAssign {
            obj: dec_expr(get(v, "obj")?)?,
            idx: dec_expr(get(v, "idx")?)?,
            value: dec_expr(get(v, "value")?)?,
        },
        "aug_assign" => Stmt::AugAssign {
            target: dec_expr(get(v, "target")?)?,
            op: dec_binop(get(v, "op")?)?,
            value: dec_expr(get(v, "value")?)?,
        },
        "if" => Stmt::If {
            cond: dec_expr(get(v, "cond")?)?,
            body: dec_stmts_from(garr(v, "body")?)?,
            orelse: dec_stmts_from(garr(v, "orelse")?)?,
        },
        "while" => Stmt::While {
            cond: dec_expr(get(v, "cond")?)?,
            body: dec_stmts_from(garr(v, "body")?)?,
        },
        "for_range" => Stmt::ForRange {
            var: gs(v, "var")?,
            start: dec_expr(get(v, "start")?)?,
            end: dec_expr(get(v, "end")?)?,
            step: gopt_expr(v, "step")?,
            body: dec_stmts_from(garr(v, "body")?)?,
        },
        "for_in" => {
            let mut vars = Vec::new();
            for x in garr(v, "vars")? {
                vars.push(as_str(x, "for var")?);
            }
            Stmt::ForIn {
                vars,
                iter: dec_expr(get(v, "iter")?)?,
                body: dec_stmts_from(garr(v, "body")?)?,
            }
        }
        "func_def" => {
            let mut params = Vec::new();
            for p in garr(v, "params")? {
                params.push(dec_param(p)?);
            }
            Stmt::FuncDef {
                name: gs(v, "name")?,
                params,
                body: dec_stmts_from(garr(v, "body")?)?,
                is_static: gbool(v, "is_static")?,
                is_property: gbool(v, "is_property")?,
                is_lru_cache: gopt_bool(v, "is_lru_cache")?.unwrap_or(false),
            }
        }
        "class_def" => Stmt::ClassDef {
            name: gs(v, "name")?,
            base: gopt_str(v, "base")?,
            body: dec_stmts_from(garr(v, "body")?)?,
            is_dataclass: gbool(v, "is_dataclass")?,
        },
        "ann_assign" => Stmt::AnnAssign {
            name: gs(v, "name")?,
            annot: gs(v, "annot")?,
            default: gopt_expr(v, "default")?,
        },
        "return" => Stmt::Return(gopt_expr(v, "e")?),
        "expr_stmt" => Stmt::ExprStmt(dec_expr(get(v, "e")?)?),
        "break" => Stmt::Break,
        "continue" => Stmt::Continue,
        "pass" => Stmt::Pass,
        "import" => Stmt::Import {
            module: gs(v, "module")?,
            alias: gopt_str(v, "alias")?,
        },
        "from_import" => {
            let module = gs(v, "module")?;
            let mut names = Vec::new();
            for pair in garr(v, "names")? {
                let a = as_arr(pair, "from-import name")?;
                if a.len() != 2 {
                    return Err("from-import name must have 2 items".to_string());
                }
                let n = as_str(&a[0], "imported name")?;
                let al = match &a[1] {
                    Json::Null => None,
                    Json::Str(x) => Some(x.clone()),
                    _ => return Err("import alias must be string or null".to_string()),
                };
                names.push((n, al));
            }
            Stmt::FromImport { module, names }
        }
        "try" => {
            let body = dec_stmts_from(garr(v, "body")?)?;
            let mut handlers = Vec::new();
            for h in garr(v, "handlers")? {
                handlers.push(dec_handler(h)?);
            }
            let orelse = dec_stmts_from(garr(v, "orelse")?)?;
            let finally = dec_stmts_from(garr(v, "finally")?)?;
            Stmt::Try { body, handlers, orelse, finally }
        }
        "match" => {
            let mut cases = Vec::new();
            for c in garr(v, "cases")? {
                cases.push(dec_case(c)?);
            }
            Stmt::Match {
                subject: dec_expr(get(v, "subject")?)?,
                cases,
            }
        }
        "raise" => Stmt::Raise {
            kind: gopt_str(v, "kind")?,
            msg: gopt_expr(v, "msg")?,
        },
        "yield" => Stmt::Yield(dec_expr(get(v, "e")?)?),
        "with" => Stmt::With {
            path: dec_expr(get(v, "path")?)?,
            mode: gopt_expr(v, "mode")?,
            as_name: gs(v, "as_name")?,
            body: dec_stmts_from(garr(v, "body")?)?,
        },
        "assert" => Stmt::Assert(dec_expr(get(v, "e")?)?),
        other => return Err(format!("bad statement kind '{}'", other)),
    })
}

fn dec_expr(v: &Json) -> R<Expr> {
    let k = gs(v, "k")?;
    Ok(match k.as_str() {
        "int" => Expr::Int(gs(v, "v")?.parse::<i64>().map_err(|e| e.to_string())?),
        "float" => Expr::Float(gs(v, "v")?.parse::<f64>().map_err(|e| e.to_string())?),
        "str" => Expr::Str(gs(v, "v")?),
        "bool" => Expr::Bool(gbool(v, "v")?),
        "none" => Expr::None,
        "name" => Expr::Name(gs(v, "v")?),
        "bin" => Expr::Bin {
            op: dec_binop(get(v, "op")?)?,
            l: Box::new(dec_expr(get(v, "l")?)?),
            r: Box::new(dec_expr(get(v, "r")?)?),
        },
        "boolop" => Expr::BoolOp {
            op: dec_boolop(get(v, "op")?)?,
            l: Box::new(dec_expr(get(v, "l")?)?),
            r: Box::new(dec_expr(get(v, "r")?)?),
        },
        "unary" => Expr::Unary {
            op: dec_unop(get(v, "op")?)?,
            e: Box::new(dec_expr(get(v, "e")?)?),
        },
        "compare" => Expr::Compare {
            op: dec_cmpop(get(v, "op")?)?,
            l: Box::new(dec_expr(get(v, "l")?)?),
            r: Box::new(dec_expr(get(v, "r")?)?),
        },
        "call" => {
            let name = gs(v, "name")?;
            let mut args = Vec::new();
            for a in garr(v, "args")? {
                args.push(dec_expr(a)?);
            }
            let mut kwargs = Vec::new();
            for pair in garr(v, "kwargs")? {
                let a = as_arr(pair, "kwarg")?;
                if a.len() != 2 {
                    return Err("kwarg must have 2 items".to_string());
                }
                kwargs.push((as_str(&a[0], "kwarg name")?, dec_expr(&a[1])?));
            }
            Expr::Call { name, args, kwargs }
        }
        "method_call" => {
            let o = dec_expr(get(v, "obj")?)?;
            let name = gs(v, "name")?;
            let mut args = Vec::new();
            for a in garr(v, "args")? {
                args.push(dec_expr(a)?);
            }
            let mut kwargs = Vec::new();
            for pair in garr(v, "kwargs")? {
                let a = as_arr(pair, "kwarg")?;
                if a.len() != 2 {
                    return Err("kwarg must have 2 items".to_string());
                }
                kwargs.push((as_str(&a[0], "kwarg name")?, dec_expr(&a[1])?));
            }
            Expr::MethodCall {
                obj: Box::new(o),
                name,
                args,
                kwargs,
            }
        }
        "attr" => Expr::Attr {
            obj: Box::new(dec_expr(get(v, "obj")?)?),
            name: gs(v, "name")?,
        },
        "list" | "tuple" | "set" => {
            let mut items = Vec::new();
            for it in garr(v, "items")? {
                items.push(dec_expr(it)?);
            }
            match k.as_str() {
                "list" => Expr::List(items),
                "tuple" => Expr::Tuple(items),
                _ => Expr::Set(items),
            }
        }
        "dict" => {
            let mut pairs = Vec::new();
            for pair in garr(v, "pairs")? {
                let a = as_arr(pair, "dict pair")?;
                if a.len() != 2 {
                    return Err("dict pair must have 2 items".to_string());
                }
                pairs.push((dec_expr(&a[0])?, dec_expr(&a[1])?));
            }
            Expr::Dict(pairs)
        }
        "list_comp" => Expr::ListComp {
            elem: Box::new(dec_expr(get(v, "elem")?)?),
            var: gs(v, "var")?,
            iter: Box::new(dec_expr(get(v, "iter")?)?),
            cond: gopt_box(v, "cond")?,
        },
        "lambda" => {
            let mut params = Vec::new();
            for p in garr(v, "params")? {
                params.push(as_str(p, "lambda param")?);
            }
            Expr::Lambda {
                params,
                body: Box::new(dec_expr(get(v, "body")?)?),
            }
        }
        "fstr" => {
            let mut parts = Vec::new();
            for p in garr(v, "parts")? {
                let pk = gs(p, "k")?;
                match pk.as_str() {
                    "lit" => parts.push(FStrPart::Lit(gs(p, "v")?)),
                    "expr" => parts.push(FStrPart::Expr {
                        expr: dec_expr(get(p, "expr")?)?,
                        spec: gopt_str(p, "spec")?,
                    }),
                    other => return Err(format!("bad f-string part '{}'", other)),
                }
            }
            Expr::FStr(parts)
        }
        "index" => Expr::Index {
            obj: Box::new(dec_expr(get(v, "obj")?)?),
            idx: Box::new(dec_expr(get(v, "idx")?)?),
        },
        "slice" => Expr::Slice {
            obj: Box::new(dec_expr(get(v, "obj")?)?),
            start: gopt_box(v, "start")?,
            stop: gopt_box(v, "stop")?,
            step: gopt_box(v, "step")?,
        },
        other => return Err(format!("bad expression kind '{}'", other)),
    })
}

fn decode_stmts(v: &Json) -> R<Vec<Stmt>> {
    let items = as_arr(v, "stmts")?;
    dec_stmts_from(items)
}
