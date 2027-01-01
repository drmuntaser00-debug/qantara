use std::collections::{HashMap, HashSet};

use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Param, Pattern, Stmt, UnOp};
use crate::types::{
    bind_call, collect_program, BoundArg, BoundCall, elem_type_of_iter, infer_ty, module_attr_ty, path_name,
    stmts_have_yield, ArgDefault, ClassInfo, FuncSig, MethodDef, MethodInfo, ModuleEnv, Ty,
};

use crate::ir::{IrClassDef, IrClassItem, IrStmt};

use super::*;

fn expr_mentions_self(e: &Expr) -> bool {
    match e {
        Expr::Name(n) => n == "self",
        Expr::Bin { l, r, .. } => expr_mentions_self(l) || expr_mentions_self(r),
        Expr::BoolOp { l, r, .. } => expr_mentions_self(l) || expr_mentions_self(r),
        Expr::Compare { l, r, .. } => expr_mentions_self(l) || expr_mentions_self(r),
        Expr::Unary { e, .. } => expr_mentions_self(e),
        Expr::Call { args, kwargs, .. } => {
            args.iter().any(expr_mentions_self)
                || kwargs.iter().any(|(_, v)| expr_mentions_self(v))
        }
        Expr::MethodCall { obj, args, kwargs, .. } => {
            expr_mentions_self(obj)
                || args.iter().any(expr_mentions_self)
                || kwargs.iter().any(|(_, v)| expr_mentions_self(v))
        }
        Expr::Attr { obj, .. } => expr_mentions_self(obj),
        Expr::List(items) | Expr::Tuple(items) | Expr::Set(items) => {
            items.iter().any(expr_mentions_self)
        }
        Expr::Dict(pairs) => pairs
            .iter()
            .any(|(k, v)| expr_mentions_self(k) || expr_mentions_self(v)),
        Expr::Index { obj, idx } => expr_mentions_self(obj) || expr_mentions_self(idx),
        Expr::Slice { obj, start, stop, step } => {
            expr_mentions_self(obj)
                || start.as_ref().map(|x| expr_mentions_self(x)).unwrap_or(false)
                || stop.as_ref().map(|x| expr_mentions_self(x)).unwrap_or(false)
                || step.as_ref().map(|x| expr_mentions_self(x)).unwrap_or(false)
        }
        Expr::FStr(parts) => parts.iter().any(|p| match p {
            FStrPart::Expr { expr, .. } => expr_mentions_self(expr),
            _ => false,
        }),
        Expr::Lambda { body, .. } => expr_mentions_self(body),
        Expr::ListComp { elem, iter, cond, .. } => {
            expr_mentions_self(elem)
                || expr_mentions_self(iter)
                || cond.as_ref().map(|c| expr_mentions_self(c)).unwrap_or(false)
        }
        _ => false,
    }
}

fn is_super_init_stmt(st: &Stmt) -> bool {
    if let Stmt::ExprStmt(Expr::MethodCall { obj, name, .. }) = st {
        if name == "__init__" {
            if let Expr::Call { name: sn, args: sa, kwargs: sk } = &**obj {
                return sn == "super" && sa.is_empty() && sk.is_empty();
            }
        }
    }
    false
}

impl Gen {
    pub(crate) fn gen_class(&mut self, info: &ClassInfo) -> Result<(), String> {
        for p in &info.init_params {
            if is_rust_keyword_ident(p) {
                return Err(format!("constructor parameter '{}' is a Rust keyword", p));
            }
        }
        let mut fl = Vec::new();
        for (fname, fty) in &info.fields {
            fl.push(format!("{}: {}", member_ident(fname), self.sig_rust(fty)));
        }
        if fl.is_empty() {
            self.line(&format!("struct {} {{}}", member_ident(&info.name)));
        } else {
            self.line(&format!("struct {} {{ {} }}", member_ident(&info.name), fl.join(", ")));
        }
        self.indent += 1;
        // constructor
        let params: Vec<String> = info
            .init_params
            .iter()
            .zip(info.init_args.iter())
            .enumerate()
            .map(|(i, (n, t))| {
                if Some(i) == info.init_vararg {
                    format!("mut {}: Vec<{}>", n, self.sig_rust(t))
                } else if Some(i) == info.init_varkw {
                    format!("mut {}: HashMap<String, {}>", n, self.sig_rust(t))
                } else {
                    format!("mut {}: {}", n, self.sig_rust(t))
                }
            })
            .collect();
        self.line(&format!("impl {} {{", member_ident(&info.name)));
        self.indent += 1;
        self.line(&format!(
            "fn new({}) -> Self {{",
            params.join(", ")
        ));
        self.indent += 1;
        let saved_env = std::mem::take(&mut self.env);
        let saved_decl = std::mem::take(&mut self.declared);
        let saved_class = self.cur_class.clone();
        let saved_inits = self.init_field_values.clone();
        self.cur_class = Some(info.name.clone());
        for (i, (n, t)) in info.init_params.iter().zip(info.init_args.iter()).enumerate() {
            let pt = if Some(i) == info.init_vararg {
                Ty::List(Box::new(t.clone()))
            } else if Some(i) == info.init_varkw {
                Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
            } else {
                t.clone()
            };
            self.env.insert(n.clone(), pt);
            self.declared.insert(n.clone());
        }
        if let Some(init_body) = info.init_body.clone() {
            let mut inits: Vec<(String, String)> = Vec::new();
            for (fname, fty) in &info.fields {
                let mut chosen: Option<String> = None;
                for (n, e) in &info.field_inits {
                    if n == fname && !expr_mentions_self(e) {
                        if let Ok(et) = self.expr_ty(e) {
                            if et == *fty {
                                if let Ok(raw) = self.gen_expr(e) {
                                    chosen = Some(self.copy_val(fty, raw));
                                    break;
                                }
                            }
                        }
                    }
                }
                if chosen.is_none() {
                    chosen = fty.default_rust();
                }
                match chosen {
                    Some(v) => inits.push((fname.clone(), v)),
                    None => {
                        return Err(format!(
                            "class '{}': complex __init__ needs an initial value for field '{}'",
                            info.name, fname
                        ))
                    }
                }
            }
            let init_text: Vec<String> = inits
                .iter()
                .map(|(n, v)| format!("{}: {}", member_ident(n), v))
                .collect();
            self.line(&format!(
                "let mut __qself: Self = Self {{ {} }};",
                init_text.join(", ")
            ));
            let call_args: Vec<String> = info
                .init_params
                .iter()
                .map(|p| safe_param_name(p))
                .collect();
            self.line(&format!("__qself.__q_init({});", call_args.join(", ")));
            if info.methods.contains_key("__post_init__") {
                self.line("__qself.__post_init__();");
            }
            self.line("__qself");
            self.indent -= 1;
            self.line("}");
            self.env = saved_env;
            self.declared = saved_decl;
            self.cur_class = saved_class;
            self.init_field_values = saved_inits;
            let mut body = init_body;
            body.retain(|st| !is_super_init_stmt(st));
            let mi = MethodInfo {
                params: info.init_args.clone(),
                annotated: Vec::new(),
                ret: Ty::Unit,
                mutates: true,
                is_static: false,
                is_property: false,
                def: MethodDef {
                    name: "__q_init".to_string(),
                    params: info.init_params.clone(),
                    param_annots: Vec::new(),
                    defaults: info.init_defaults.clone(),
                    vararg: info.init_vararg,
                    varkw: info.init_varkw,
                    kwonly: info.init_kwonly.clone(),
                    body,
                    is_property: false,
                },
                mut_params: Vec::new(),
            };
            self.gen_one_method(&info.name, &info.name, "__q_init", &mi, None)?;
        } else {
        let mut computed: HashMap<String, String> = HashMap::new();
        self.init_field_values = Some(HashMap::new());
        let mut field_codes: Vec<(String, String)> = Vec::new();
        let inits = info.field_inits.clone();
        for (fname, init_e) in &inits {
            let fty = info
                .fields
                .iter()
                .find(|(n, _)| n == fname)
                .map(|(_, t)| t.clone())
                .ok_or_else(|| format!("class '{}': unknown field '{}'", info.name, fname))?;
            let et = self.expr_ty(init_e)?;
            if et != fty {
                return Err(format!(
                    "class '{}': field '{}' is initialized with {:?}, expected {:?}",
                    info.name, fname, et, fty
                ));
            }
            let raw = self.gen_expr(init_e)?;
            let val = self.copy_val(&fty, raw);
            computed.insert(fname.clone(), val.clone());
            self.init_field_values = Some(computed.clone());
            if let Some(pos) = field_codes.iter().position(|(n, _)| n == fname) {
                field_codes[pos].1 = val;
            } else {
                field_codes.push((fname.clone(), val));
            }
        }
        for (fname, _) in &info.fields {
            if !field_codes.iter().any(|(n, _)| n == fname) {
                return Err(format!(
                    "class '{}': field '{}' is not assigned in __init__",
                    info.name, fname
                ));
            }
        }
        let ordered: Vec<(String, String)> = info
            .fields
            .iter()
            .map(|(n, _)| {
                let v = field_codes
                    .iter()
                    .find(|(fnm, _)| fnm == n)
                    .map(|(_, v)| v.clone())
                    .unwrap();
                (n.clone(), v)
            })
            .collect();
        let init_text: Vec<String> = ordered
            .iter()
            .map(|(n, v)| format!("{}: {}", member_ident(n), v))
            .collect();
        if info.methods.contains_key("__post_init__") {
            self.line(&format!(
                "let mut __qself: Self = Self {{ {} }};",
                init_text.join(", ")
            ));
            self.line("__qself.__post_init__();");
            self.line("__qself");
        } else {
            self.line(&format!("{} {{ {} }}", member_ident(&info.name), init_text.join(", ")));
        }
        self.indent -= 1;
        self.line("}");
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_class = saved_class;
        self.init_field_values = saved_inits;
        }

        // methods
        let mut mnames: Vec<String> = info.methods.keys().cloned().collect();
        mnames.sort();
        for mname in mnames {
            let owner = if info.own_methods.iter().any(|x| x == &mname) {
                info.name.clone()
            } else {
                let mut o = info.name.clone();
                let mut cur = info.base.clone();
                while let Some(b) = cur {
                    if let Some(bi) = self.classes.get(&b).cloned() {
                        if bi.own_methods.iter().any(|x| x == &mname) {
                            o = b.clone();
                            break;
                        }
                        cur = bi.base.clone();
                    } else {
                        break;
                    }
                }
                o
            };
            let mi = self
                .classes
                .get(&owner)
                .and_then(|ci| ci.methods.get(&mname))
                .cloned()
                .or_else(|| info.methods.get(&mname).cloned())
                .unwrap();
            if self.lenient {
                self.lenient_one_method(&info.name, &owner, &mname, &mi, None);
            } else {
                self.gen_one_method(&info.name, &owner, &mname, &mi, None)?;
            }
        }
        let mut ancestors: Vec<String> = Vec::new();
        let mut cur = info.base.clone();
        while let Some(b) = cur {
            if ancestors.contains(&b) { break; }
            ancestors.push(b.clone());
            cur = self.classes.get(&b).and_then(|ci| ci.base.clone());
        }
        for anc in &ancestors {
            if let Some(ai) = self.classes.get(anc).cloned() {
                let mut am: Vec<String> = ai.own_methods.clone();
                am.sort();
                for m in am {
                    if let Some(mi) = ai.methods.get(&m).cloned() {
                        let alias = format!("__super_{}_{}", anc, m);
                        if self.lenient {
                            self.lenient_one_method(&info.name, anc, &alias, &mi, None);
                        } else {
                            self.gen_one_method(&info.name, anc, &alias, &mi, None)?;
                        }
                    }
                }
            }
        }
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        Ok(())
    }

    pub(crate) fn gen_class_ir(
        &mut self,
        cd: &IrClassDef,
        info: &ClassInfo,
    ) -> Result<(), String> {
        if info.init_body.is_some() {
            return self.gen_class(info);
        }
        for p in &info.init_params {
            if is_rust_keyword_ident(p) {
                return Err(format!("constructor parameter '{}' is a Rust keyword", p));
            }
        }
        let mut fl = Vec::new();
        for (fname, fty) in &info.fields {
            fl.push(format!("{}: {}", member_ident(fname), self.sig_rust(fty)));
        }
        if fl.is_empty() {
            self.line(&format!("struct {} {{}}", member_ident(&info.name)));
        } else {
            self.line(&format!("struct {} {{ {} }}", member_ident(&info.name), fl.join(", ")));
        }
        self.indent += 1;
        // constructor
        let params: Vec<String> = info
            .init_params
            .iter()
            .zip(info.init_args.iter())
            .enumerate()
            .map(|(i, (n, t))| {
                if Some(i) == info.init_vararg {
                    format!("mut {}: Vec<{}>", n, self.sig_rust(t))
                } else if Some(i) == info.init_varkw {
                    format!("mut {}: HashMap<String, {}>", n, self.sig_rust(t))
                } else {
                    format!("mut {}: {}", n, self.sig_rust(t))
                }
            })
            .collect();
        self.line(&format!("impl {} {{", member_ident(&info.name)));
        self.indent += 1;
        self.line(&format!(
            "fn new({}) -> Self {{",
            params.join(", ")
        ));
        self.indent += 1;
        let saved_env = std::mem::take(&mut self.env);
        let saved_decl = std::mem::take(&mut self.declared);
        let saved_class = self.cur_class.clone();
        let saved_inits = self.init_field_values.clone();
        self.cur_class = Some(info.name.clone());
        for (i, (n, t)) in info.init_params.iter().zip(info.init_args.iter()).enumerate() {
            let pt = if Some(i) == info.init_vararg {
                Ty::List(Box::new(t.clone()))
            } else if Some(i) == info.init_varkw {
                Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
            } else {
                t.clone()
            };
            self.env.insert(n.clone(), pt);
            self.declared.insert(n.clone());
        }
        let mut computed: HashMap<String, String> = HashMap::new();
        self.init_field_values = Some(HashMap::new());
        let mut field_codes: Vec<(String, String)> = Vec::new();
        let inits = cd.field_inits.clone();
        for (fname, init_e) in &inits {
            let fty = info
                .fields
                .iter()
                .find(|(n, _)| n == fname)
                .map(|(_, t)| t.clone())
                .ok_or_else(|| format!("class '{}': unknown field '{}'", info.name, fname))?;
            let et = self.ir_ty(init_e)?;
            if et != fty {
                return Err(format!(
                    "class '{}': field '{}' is initialized with {:?}, expected {:?}",
                    info.name, fname, et, fty
                ));
            }
            let raw = self.gen_expr_ir(init_e)?;
            let val = self.copy_val(&fty, raw);
            computed.insert(fname.clone(), val.clone());
            self.init_field_values = Some(computed.clone());
            if let Some(pos) = field_codes.iter().position(|(n, _)| n == fname) {
                field_codes[pos].1 = val;
            } else {
                field_codes.push((fname.clone(), val));
            }
        }
        for (fname, _) in &info.fields {
            if !field_codes.iter().any(|(n, _)| n == fname) {
                return Err(format!(
                    "class '{}': field '{}' is not assigned in __init__",
                    info.name, fname
                ));
            }
        }
        let ordered: Vec<(String, String)> = info
            .fields
            .iter()
            .map(|(n, _)| {
                let v = field_codes
                    .iter()
                    .find(|(fnm, _)| fnm == n)
                    .map(|(_, v)| v.clone())
                    .unwrap();
                (n.clone(), v)
            })
            .collect();
        let init_text: Vec<String> = ordered
            .iter()
            .map(|(n, v)| format!("{}: {}", member_ident(n), v))
            .collect();
        self.line(&format!("{} {{ {} }}", member_ident(&info.name), init_text.join(", ")));
        self.indent -= 1;
        self.line("}");
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_class = saved_class;
        self.init_field_values = saved_inits;

        // methods
        let mut mnames: Vec<String> = info.methods.keys().cloned().collect();
        mnames.sort();
        for mname in mnames {
            let owner = if info.own_methods.iter().any(|x| x == &mname) {
                info.name.clone()
            } else {
                let mut o = info.name.clone();
                let mut cur = info.base.clone();
                while let Some(b) = cur {
                    if let Some(bi) = self.classes.get(&b).cloned() {
                        if bi.own_methods.iter().any(|x| x == &mname) {
                            o = b.clone();
                            break;
                        }
                        cur = bi.base.clone();
                    } else {
                        break;
                    }
                }
                o
            };
            let mi = self
                .classes
                .get(&owner)
                .and_then(|ci| ci.methods.get(&mname))
                .cloned()
                .or_else(|| info.methods.get(&mname).cloned())
                .unwrap();
            let body_ir = if owner == info.name {
                cd.items.iter().find_map(|it| match it {
                    IrClassItem::Method(m) if m.name == mname => Some(m.body.as_slice()),
                    _ => None,
                })
            } else {
                None
            };
            if self.lenient {
                self.lenient_one_method(&info.name, &owner, &mname, &mi, body_ir);
            } else {
                self.gen_one_method(&info.name, &owner, &mname, &mi, body_ir)?;
            }
        }
        let mut ancestors: Vec<String> = Vec::new();
        let mut cur = info.base.clone();
        while let Some(b) = cur {
            if ancestors.contains(&b) { break; }
            ancestors.push(b.clone());
            cur = self.classes.get(&b).and_then(|ci| ci.base.clone());
        }
        for anc in &ancestors {
            if let Some(ai) = self.classes.get(anc).cloned() {
                let mut am: Vec<String> = ai.own_methods.clone();
                am.sort();
                for m in am {
                    if let Some(mi) = ai.methods.get(&m).cloned() {
                        let alias = format!("__super_{}_{}", anc, m);
                        if self.lenient {
                            self.lenient_one_method(&info.name, anc, &alias, &mi, None);
                        } else {
                            self.gen_one_method(&info.name, anc, &alias, &mi, None)?;
                        }
                    }
                }
            }
        }
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
        Ok(())
    }

    pub(crate) fn gen_one_method(
        &mut self,
        struct_class: &str,
        owner_class: &str,
        emit_name: &str,
        mi: &MethodInfo,
        body_ir: Option<&[IrStmt]>,
    ) -> Result<(), String> {
        for p in &mi.def.params {
            if is_rust_keyword_ident(p) {
                return Err(format!("parameter '{}' is a Rust keyword", p));
            }
        }
        let is_gen = has_yield(&mi.def.body);
        let mut ps: Vec<String> = Vec::new();
        if !mi.is_static {
            let self_param = if mi.is_property {
                "&self"
            } else if mi.mutates {
                "&mut self"
            } else {
                "&self"
            };
            ps.push(self_param.to_string());
        }
        for (i, (n, t)) in mi.def.params.iter().zip(mi.params.iter()).enumerate() {
            let pn = safe_param_name(n);
            let vararg = Some(i) == mi.def.vararg;
            let varkw = Some(i) == mi.def.varkw;
            let mut_ref = !vararg && !varkw && mi.mut_params.get(i).copied().unwrap_or(false);
            ps.push(self.param_decl(&pn, t, vararg, varkw, mut_ref));
        }
        self.line(&format!("fn {}({}) -> {} {{", member_ident(emit_name), ps.join(", "), self.sig_rust(&mi.ret)));
        self.indent += 1;
        let saved_env = std::mem::take(&mut self.env);
        let saved_decl = std::mem::take(&mut self.declared);
        let saved_ret = self.cur_ret.clone();
        let saved_class = self.cur_class.clone();
        let saved_def = self.cur_def_class.clone();
        let saved_inits = self.init_field_values.clone();
        let saved_gen_buf = self.gen_buf.clone();
        let saved_gen_elem = self.gen_elem.clone();
        let saved_exc = std::mem::take(&mut self.exc_stack);
        let saved_refs = std::mem::take(&mut self.ref_params);
        let saved_qval = self.qval.clone();
        self.cur_ret = mi.ret.clone();
        self.cur_class = Some(struct_class.to_string());
        self.cur_def_class = Some(owner_class.to_string());
        self.init_field_values = None;
        if !mi.is_static {
            self.env.insert("self".to_string(), Ty::Class(struct_class.to_string()));
        }
        for (i, (n, t)) in mi.def.params.iter().zip(mi.params.iter()).enumerate() {
            let pt = if Some(i) == mi.def.vararg {
                Ty::List(Box::new(t.clone()))
            } else if Some(i) == mi.def.varkw {
                Ty::Dict(Box::new(Ty::Str), Box::new(t.clone()))
            } else {
                t.clone()
            };
            if Some(i) != mi.def.vararg
                && Some(i) != mi.def.varkw
                && mi.mut_params.get(i).copied().unwrap_or(false)
            {
                self.ref_params.insert(n.clone());
            }
            self.env.insert(n.clone(), pt);
            self.declared.insert(n.clone());
        }
        if is_gen {
            let elem = match &mi.ret {
                Ty::List(inner) => (**inner).clone(),
                _ => Ty::Int,
            };
            let buf = self.fresh("__gen");
            self.line(&format!("let mut {}: Vec<{}> = Vec::new();", buf, elem.rust()));
            self.gen_buf = Some(buf);
            self.gen_elem = Some(elem);
        } else if mi.ret != Ty::Unit && !always_returns(&mi.def.body) {
            return Err(format!(
                "method '{}.{}' may finish without returning a value; add a return on every path",
                struct_class, emit_name
            ));
        }
        let qv = super::qval::scan_qval_vars(
            &mi.def.body,
            &mi.def.params,
            &self.env,
            &self.funcs,
            &self.classes,
            &self.modules,
        );
        self.qval = qv;
        let body_out_start = self.out.len();
        if let Some(body) = body_ir {
            self.hoist_ir_locals(body);
            for st in body {
                if !self.try_lowered_stmt(st) {
                    break;
                }
            }
        } else {
            self.hoist_ast_locals(&mi.def.body);
            for st in &mi.def.body {
                if !self.try_stmt(st) {
                    break;
                }
            }
        }
        if !is_gen && mi.ret != Ty::Unit {
            let body_txt = self.out[body_out_start..].to_string();
            if !body_txt.contains("return") && !body_txt.contains("panic!") && !body_txt.contains("__qraise") {
                self.line(&format!("panic!(\"NotImplementedError: method {}.{} could not be lowered\")", struct_class, emit_name));
            }
        }
        if is_gen {
            let buf = self.gen_buf.clone().unwrap_or_else(|| "__gen".to_string());
            self.line(&format!("return {};", buf));
        }
        self.indent -= 1;
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_ret = saved_ret;
        self.cur_class = saved_class;
        self.cur_def_class = saved_def;
        self.init_field_values = saved_inits;
        self.gen_buf = saved_gen_buf;
        self.gen_elem = saved_gen_elem;
        self.exc_stack = saved_exc;
        self.ref_params = saved_refs;
        self.qval = saved_qval;
        self.line("}");
        Ok(())
    }

    pub(crate) fn try_gen_partial(&mut self, name: &str, value: &Expr) -> Result<bool, String> {
        let (cname, args) = match value {
            Expr::Call { name, args, kwargs } if kwargs.is_empty() => (name.clone(), args.clone()),
            _ => return Ok(false),
        };
        let is_partial = match self.modules.resolve_call(&cname) {
            Some((m, sym)) => m == "functools" && sym == "partial",
            None => false,
        };
        if !is_partial {
            return Ok(false);
        }
        if args.len() != 2 {
            return Err(
                "functools.partial() takes a function and one bound argument".to_string(),
            );
        }
        let fname = match &args[0] {
            Expr::Name(n) => n.clone(),
            _ => {
                return Err(
                    "functools.partial() needs the name of a top-level function".to_string(),
                )
            }
        };
        let sig = self
            .funcs
            .get(&fname)
            .cloned()
            .ok_or_else(|| format!("partial(): unknown function '{}'", fname))?;
        if sig.params.len() != 2 {
            return Err(
                "functools.partial() supports two-argument functions only".to_string(),
            );
        }
        let ty = sig.params[0].clone();
        let code = self.gen_expr(&args[1])?;
        let val = self.copy_val(&ty, code);
        let vname = self.fresh("__qpartial");
        self.line(&format!("let {}: {} = {};", vname, ty.rust(), val));
        self.partials.insert(
            name.to_string(),
            PartialDef {
                fname: fname.clone(),
                bound: vec![vname],
                params: sig.params.clone(),
            },
        );
        self.env.insert(name.to_string(), Ty::Partial(fname, 1));
        self.declared.insert(name.to_string());
        Ok(true)
    }
}

impl Gen {
    /// Lenient mode: emit a placeholder class (struct + constructor + method
    /// stubs) for a class whose full translation failed, so references to the
    /// class name and its methods still compile.
    pub(crate) fn emit_stub_class(&mut self, name: &str, info: &ClassInfo) {
        let rname = member_ident(name);
        let mut fl = Vec::new();
        for (fname, fty) in &info.fields {
            fl.push(format!("{}: {}", member_ident(fname), self.sig_rust(fty)));
        }
        if fl.is_empty() {
            self.line(&format!("struct {} {{}}", rname));
        } else {
            self.line(&format!("struct {} {{ {} }}", rname, fl.join(", ")));
        }
        self.indent += 1;
        self.line(&format!("impl {} {{", rname));
        self.indent += 1;
        let params: Vec<String> = info
            .init_params
            .iter()
            .zip(info.init_args.iter())
            .enumerate()
            .map(|(i, (n, t))| {
                if Some(i) == info.init_vararg {
                    format!("mut {}: Vec<{}>", safe_param_name(n), self.sig_rust(t))
                } else if Some(i) == info.init_varkw {
                    format!("mut {}: HashMap<String, {}>", safe_param_name(n), self.sig_rust(t))
                } else {
                    format!("mut {}: {}", safe_param_name(n), self.sig_rust(t))
                }
            })
            .collect();
        self.line(&format!("fn new({}) -> Self {{", params.join(", ")));
        self.indent += 1;
        self.line(&format!(
            "panic!(\"{{}}\", \"NotImplementedError: qantara skipped class {}\");",
            escape_str_lit(name)
        ));
        self.indent -= 1;
        self.line("}");
        let mut mnames: Vec<String> = info.methods.keys().cloned().collect();
        mnames.sort();
        for mname in mnames {
            if mname == "__init__" {
                continue;
            }
            let mi = match info.methods.get(&mname) {
                Some(m) => m.clone(),
                None => continue,
            };
            let mut ps: Vec<String> = Vec::new();
            if !mi.is_static {
                ps.push("&self".to_string());
            }
            for (i, pname) in mi.def.params.iter().enumerate() {
                let t = mi.params.get(i).cloned().unwrap_or(Ty::QVal);
                let pn = safe_param_name(pname);
                let vararg = Some(i) == mi.def.vararg;
                let varkw = Some(i) == mi.def.varkw;
                let mut_ref = !vararg && !varkw && mi.mut_params.get(i).copied().unwrap_or(false);
                ps.push(self.param_decl(&pn, &t, vararg, varkw, mut_ref));
            }
            let ret = self.sig_rust(&mi.ret);
            self.line(&format!("fn {}({}) -> {} {{", member_ident(&mname), ps.join(", "), ret));
            self.indent += 1;
            self.line(&format!(
                "panic!(\"{{}}\", \"NotImplementedError: qantara skipped class {}\");",
                escape_str_lit(name)
            ));
            self.indent -= 1;
            self.line("}");
        }
        self.indent -= 1;
        self.line("}");
        self.indent -= 1;
    }

    /// Lenient mode: translate one top-level function; on failure roll back
    /// what was written, record a warning and emit a panicking stub instead.
    pub(crate) fn lenient_top_func(&mut self, s: &Stmt) {
        let (name, params) = match s {
            Stmt::FuncDef { name, params, .. } => (name.clone(), params.clone()),
            _ => return,
        };
        let saved_out = self.out.len();
        let saved_env = self.env.clone();
        let saved_decl = self.declared.clone();
        let saved_ret = self.cur_ret.clone();
        let saved_class = self.cur_class.clone();
        let saved_def = self.cur_def_class.clone();
        let saved_indent = self.indent;
        let saved_inits = self.init_field_values.clone();
        let saved_gen_buf = self.gen_buf.clone();
        let saved_gen_elem = self.gen_elem.clone();
        let saved_exc = self.exc_stack.clone();
        let saved_refs = self.ref_params.clone();
        let saved_qval = self.qval.clone();
        let err_before = self.errors.len();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.gen_stmt(s)));
        let mut reason: Option<String> = None;
        match res {
            Ok(Ok(())) => {
                if self.errors.len() > err_before {
                    reason = Some(self.errors[err_before].clone());
                }
            }
            Ok(Err(e)) => reason = Some(e),
            Err(_) => {
                reason = Some("internal codegen error while translating this function".to_string())
            }
        }
        let reason = match reason {
            Some(r) => r,
            None => return,
        };
        self.errors.truncate(err_before);
        self.out.truncate(saved_out);
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_ret = saved_ret;
        self.cur_class = saved_class;
        self.cur_def_class = saved_def;
        self.indent = saved_indent;
        self.init_field_values = saved_inits;
        self.gen_buf = saved_gen_buf;
        self.gen_elem = saved_gen_elem;
        self.exc_stack = saved_exc;
        self.ref_params = saved_refs;
        self.qval = saved_qval;
        self.warnings.push(format!(
            "qantara could not translate function '{}': {} (emitted as a stub that panics at runtime)",
            name, reason
        ));
        self.emit_func_stub(&name, &params, &reason);
    }

    pub(crate) fn emit_func_stub(&mut self, name: &str, params: &[Param], reason: &str) {
        let sig = match self.funcs.get(name).cloned() {
            Some(s) => s,
            None => return,
        };
        let mut ps: Vec<String> = Vec::new();
        for (i, p) in params.iter().enumerate() {
            let t = match sig.params.get(i) {
                Some(t) => t.clone(),
                None => continue,
            };
            let pn = safe_param_name(&p.name);
            let mut_ref = !p.vararg
                && !p.varkw
                && sig.mut_params.get(i).copied().unwrap_or(false);
            ps.push(self.param_decl(&pn, &t, p.vararg, p.varkw, mut_ref));
        }
        let msg = format!(
            "NotImplementedError: qantara could not translate function {}: {}",
            name, reason
        );
        self.line(&format!(
            "fn {}({}) -> {} {{",
            rust_ident(name),
            ps.join(", "),
            self.sig_rust(&sig.ret)
        ));
        self.indent += 1;
        self.line(&format!("panic!(\"{{}}\", \"{}\");", escape_str_lit(&msg)));
        self.indent -= 1;
        self.line("}");
    }

    /// Lenient mode for class methods: on failure roll back and emit a stub.
    pub(crate) fn lenient_one_method(
        &mut self,
        struct_class: &str,
        owner_class: &str,
        emit_name: &str,
        mi: &MethodInfo,
        body_ir: Option<&[IrStmt]>,
    ) {
        let saved_out = self.out.len();
        let saved_env = self.env.clone();
        let saved_decl = self.declared.clone();
        let saved_ret = self.cur_ret.clone();
        let saved_class = self.cur_class.clone();
        let saved_def = self.cur_def_class.clone();
        let saved_indent = self.indent;
        let saved_inits = self.init_field_values.clone();
        let saved_gen_buf = self.gen_buf.clone();
        let saved_gen_elem = self.gen_elem.clone();
        let saved_exc = self.exc_stack.clone();
        let saved_refs = self.ref_params.clone();
        let saved_qval = self.qval.clone();
        let err_before = self.errors.len();
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.gen_one_method(struct_class, owner_class, emit_name, mi, body_ir)
        }));
        let mut reason: Option<String> = None;
        match res {
            Ok(Ok(())) => {
                if self.errors.len() > err_before {
                    reason = Some(self.errors[err_before].clone());
                }
            }
            Ok(Err(e)) => reason = Some(e),
            Err(_) => {
                reason = Some("internal codegen error while translating this method".to_string())
            }
        }
        let reason = match reason {
            Some(r) => r,
            None => return,
        };
        self.errors.truncate(err_before);
        self.out.truncate(saved_out);
        self.env = saved_env;
        self.declared = saved_decl;
        self.cur_ret = saved_ret;
        self.cur_class = saved_class;
        self.cur_def_class = saved_def;
        self.indent = saved_indent;
        self.init_field_values = saved_inits;
        self.gen_buf = saved_gen_buf;
        self.gen_elem = saved_gen_elem;
        self.exc_stack = saved_exc;
        self.ref_params = saved_refs;
        self.qval = saved_qval;
        self.warnings.push(format!(
            "qantara could not translate method '{}.{}': {} (emitted as a stub that panics at runtime)",
            struct_class, emit_name, reason
        ));
        self.emit_method_stub(struct_class, emit_name, mi, &reason);
    }

    pub(crate) fn emit_method_stub(
        &mut self,
        struct_class: &str,
        emit_name: &str,
        mi: &MethodInfo,
        reason: &str,
    ) {
        let mut ps: Vec<String> = Vec::new();
        if !mi.is_static {
            let self_param = if mi.is_property || !mi.mutates {
                "&self"
            } else {
                "&mut self"
            };
            ps.push(self_param.to_string());
        }
        for (i, (n, t)) in mi.def.params.iter().zip(mi.params.iter()).enumerate() {
            let pn = safe_param_name(n);
            let vararg = Some(i) == mi.def.vararg;
            let varkw = Some(i) == mi.def.varkw;
            let mut_ref = !vararg && !varkw && mi.mut_params.get(i).copied().unwrap_or(false);
            ps.push(self.param_decl(&pn, t, vararg, varkw, mut_ref));
        }
        let msg = format!(
            "NotImplementedError: qantara could not translate function {}.{}: {}",
            struct_class, emit_name, reason
        );
        self.line(&format!(
            "fn {}({}) -> {} {{",
            member_ident(emit_name),
            ps.join(", "),
            self.sig_rust(&mi.ret)
        ));
        self.indent += 1;
        self.line(&format!("panic!(\"{{}}\", \"{}\");", escape_str_lit(&msg)));
        self.indent -= 1;
        self.line("}");
    }
}
