//! Code generator, part 4: fmt verbs and call lowering for the Go subset (v0.28.0).

use crate::go::ast::*;
use crate::go::codegen::Codegen;

impl Codegen {
    pub(crate) fn gen_printf(
        &mut self,
        args: &[Expr],
        e: &Expr,
        as_string: bool,
    ) -> Result<(String, Type), String> {
        if args.is_empty() {
            return Err(self.err_at(e.line, e.col, "Printf/Sprintf needs a format string"));
        }
        let fmt_text = match &args[0].kind {
            ExprKind::Str(s) => s.clone(),
            _ => {
                return Err(self.err_at(
                    args[0].line,
                    args[0].col,
                    "the format string must be a string literal",
                ))
            }
        };
        let chars: Vec<char> = fmt_text.chars().collect();
        let mut i = 0usize;
        let mut fmt_src = String::new();
        let mut out_args: Vec<String> = Vec::new();
        let mut arg_idx = 1usize;
        while i < chars.len() {
            let c = chars[i];
            if c != '%' {
                match c {
                    '\\' => fmt_src.push_str("\\\\"),
                    '"' => fmt_src.push_str("\\\""),
                    '\n' => fmt_src.push_str("\\n"),
                    '\t' => fmt_src.push_str("\\t"),
                    '\r' => fmt_src.push_str("\\r"),
                    '{' => fmt_src.push_str("{{"),
                    '}' => fmt_src.push_str("}}"),
                    other => fmt_src.push(other),
                }
                i += 1;
                continue;
            }
            i += 1;
            if i >= chars.len() {
                return Err(self.err_at(e.line, e.col, "dangling '%' in format string"));
            }
            if chars[i] == '%' {
                fmt_src.push('%');
                i += 1;
                continue;
            }
            let mut left = false;
            let mut zero = false;
            let mut width = String::new();
            let mut prec: Option<String> = None;
            while i < chars.len()
                && (chars[i] == '-' || chars[i] == '+' || chars[i] == ' ' || chars[i] == '0'
                    || chars[i] == '#')
            {
                if chars[i] == '-' {
                    left = true;
                }
                if chars[i] == '0' {
                    zero = true;
                }
                i += 1;
            }
            while i < chars.len() && chars[i].is_ascii_digit() {
                width.push(chars[i]);
                i += 1;
            }
            if i < chars.len() && chars[i] == '.' {
                i += 1;
                let mut p = String::new();
                while i < chars.len() && chars[i].is_ascii_digit() {
                    p.push(chars[i]);
                    i += 1;
                }
                prec = Some(p);
            }
            if i >= chars.len() {
                return Err(self.err_at(e.line, e.col, "incomplete verb in format string"));
            }
            let verb = chars[i];
            i += 1;
            if arg_idx >= args.len() {
                return Err(self.err_at(
                    e.line,
                    e.col,
                    &format!("not enough arguments for format verb %{}", verb),
                ));
            }
            let arg = &args[arg_idx];
            arg_idx += 1;
            let (acode, aty) = self.gen_expr(arg)?;
            let mut spec = String::new();
            if !width.is_empty() {
                let w: usize = width.parse::<usize>().unwrap_or(0);
                if left {
                    spec = format!(":<{}", w);
                } else if zero {
                    spec = format!(":0{}", w);
                } else {
                    spec = format!(":>{}", w);
                }
            }
            match verb {
                'd' => {
                    if aty != Type::Int {
                        return Err(self.err_at(
                            arg.line,
                            arg.col,
                            "%d needs an integer value",
                        ));
                    }
                    fmt_src.push('{');
                    fmt_src.push_str(&spec);
                    fmt_src.push('}');
                    out_args.push(acode);
                }
                's' => {
                    if aty != Type::Str {
                        return Err(self.err_at(arg.line, arg.col, "%s needs a string value"));
                    }
                    fmt_src.push('{');
                    fmt_src.push_str(&spec);
                    fmt_src.push('}');
                    out_args.push(acode);
                }
                't' => {
                    if aty != Type::Bool {
                        return Err(self.err_at(arg.line, arg.col, "%t needs a bool value"));
                    }
                    fmt_src.push('{');
                    fmt_src.push_str(&spec);
                    fmt_src.push('}');
                    out_args.push(acode);
                }
                'q' => {
                    if aty != Type::Str {
                        return Err(self.err_at(arg.line, arg.col, "%q needs a string value"));
                    }
                    if !spec.is_empty() {
                        return Err(self.err_at(
                            arg.line,
                            arg.col,
                            "width is not supported with %q",
                        ));
                    }
                    fmt_src.push_str("{:?}");
                    out_args.push(acode);
                }
                'f' | 'F' => {
                    if aty != Type::Float {
                        return Err(self.err_at(arg.line, arg.col, "%f needs a float64 value"));
                    }
                    let p = match &prec {
                        Some(p) => p.clone(),
                        None => "6".to_string(),
                    };
                    fmt_src.push('{');
                    if spec.is_empty() {
                        fmt_src.push(':');
                    } else {
                        fmt_src.push_str(&spec);
                    }
                    fmt_src.push('.');
                    fmt_src.push_str(&p);
                    fmt_src.push('}');
                    out_args.push(acode);
                }
                'v' => {
                    if aty == Type::Void
                        || matches!(aty, Type::Ptr(_))
                        || matches!(aty, Type::Struct(_))
                    {
                        return Err(self.err_at(
                            arg.line,
                            arg.col,
                            "%v is not supported for this value",
                        ));
                    }
                    fmt_src.push_str("{}");
                    out_args.push(format!("({}).go_str()", acode));
                }
                'c' => {
                    if !spec.is_empty() {
                        return Err(self.err_at(
                            arg.line,
                            arg.col,
                            "width is not supported with %c",
                        ));
                    }
                    if aty == Type::Rune {
                        fmt_src.push_str("{}");
                        out_args.push(acode);
                    } else if aty == Type::Int {
                        fmt_src.push_str("{}");
                        out_args.push(format!(
                            "char::from_u32(({}) as u32).unwrap_or('\\u{{fffd}}')",
                            acode
                        ));
                    } else {
                        return Err(self.err_at(
                            arg.line,
                            arg.col,
                            "%c needs a rune or integer value",
                        ));
                    }
                }
                other => {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("unsupported fmt verb %{}", other),
                    ))
                }
            }
        }
        if arg_idx < args.len() {
            return Err(self.err_at(
                e.line,
                e.col,
                "too many arguments for the format string",
            ));
        }
        let mut call = String::new();
        if as_string {
            call.push_str("format!(");
        } else {
            call.push_str("print!(");
        }
        call.push('"');
        call.push_str(&fmt_src);
        call.push('"');
        for a in &out_args {
            call.push_str(", ");
            call.push_str(a);
        }
        call.push(')');
        let ty = if as_string { Type::Str } else { Type::Void };
        Ok((call, ty))
    }

    pub(crate) fn gen_call(&mut self, e: &Expr, name: &str, args: &[Expr]) -> Result<(String, Type), String> {
        match name {
            "len" => {
                let a = self.one_arg(args, e, "len")?;
                let (c, t) = self.gen_expr(a)?;
                match t {
                    Type::Slice(_) | Type::Array(_, _) | Type::Map(_, _) | Type::Str => {
                        Ok((format!("(({}).len() as i64)", c), Type::Int))
                    }
                    other => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("len is not supported on {}", other.display()),
                    )),
                }
            }
            "int" | "int64" | "int32" | "int16" | "int8" | "uint" | "uint64" | "uint32"
            | "uint16" | "uint8" | "uintptr" | "byte" => {
                let a = self.one_arg(args, e, name)?;
                let (c, t) = self.gen_expr(a)?;
                match t {
                    Type::Int => Ok((c, Type::Int)),
                    Type::Float | Type::Rune => Ok((format!("(({}) as i64)", c), Type::Int)),
                    other => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("cannot convert {} to int", other.display()),
                    )),
                }
            }
            "float64" | "float32" => {
                let a = self.one_arg(args, e, name)?;
                let (c, t) = self.gen_expr(a)?;
                match t {
                    Type::Float => Ok((c, Type::Float)),
                    Type::Int | Type::Rune => Ok((format!("(({}) as f64)", c), Type::Float)),
                    other => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("cannot convert {} to float64", other.display()),
                    )),
                }
            }
            "string" => {
                let a = self.one_arg(args, e, "string")?;
                let (c, t) = self.gen_expr(a)?;
                match t {
                    Type::Str => Ok((c, Type::Str)),
                    Type::Rune => Ok((format!("({}).to_string()", c), Type::Str)),
                    other => Err(self.err_at(
                        e.line,
                        e.col,
                        &format!(
                            "string(...) is only supported for a rune or a string (got {})",
                            other.display()
                        ),
                    )),
                }
            }
            "bool" => Err(self.err_at(
                e.line,
                e.col,
                "conversions to bool are not supported",
            )),
            "append" => {
                if args.is_empty() {
                    return Err(self.err_at(e.line, e.col, "append needs a slice"));
                }
                let (sc, st) = self.gen_expr(&args[0])?;
                let elem = match &st {
                    Type::Slice(t) => (**t).clone(),
                    _ => {
                        return Err(self.err_at(
                            args[0].line,
                            args[0].col,
                            "the first argument of append must be a slice",
                        ))
                    }
                };
                let n = self.next_tmp();
                let mut code = String::new();
                code.push_str("{ let mut __a");
                code.push_str(&n.to_string());
                code.push_str(" = (");
                code.push_str(&sc);
                code.push_str(").clone();");
                for a in &args[1..] {
                    match &a.kind {
                        ExprKind::Spread(inner) => {
                            let (ic, _it) = self.gen_expr(inner)?;
                            code.push_str(" __a");
                            code.push_str(&n.to_string());
                            code.push_str(".extend((");
                            code.push_str(&ic);
                            code.push_str(").iter().cloned());");
                        }
                        _ => {
                            let (vc, vt) = self.gen_expr(a)?;
                            let vc = self.coerce(vc, &vt, &elem, a.line, a.col)?;
                            code.push_str(" __a");
                            code.push_str(&n.to_string());
                            code.push_str(".push(");
                            code.push_str(&vc);
                            code.push_str(");");
                        }
                    }
                }
                code.push_str(" __a");
                code.push_str(&n.to_string());
                code.push_str(" }");
                Ok((code, Type::Slice(Box::new(elem))))
            }
            "cap" | "copy" | "panic" | "recover" | "close" | "new" | "print" | "println" => {
                Err(self.err_at(
                    e.line,
                    e.col,
                    &format!("builtin '{}' is not supported in this Go subset", name),
                ))
            }
            "fmt.Println" => self.fmt_print(args, true),
            "fmt.Print" => self.fmt_print(args, false),
            "fmt.Printf" => self.gen_printf(args, e, false),
            "fmt.Sprintf" => self.gen_printf(args, e, true),
            "strings.ToUpper" => {
                let p = self.gen_args_typed(args, &[Type::Str], name, e)?;
                Ok((format!("({}).to_uppercase()", p[0]), Type::Str))
            }
            "strings.ToLower" => {
                let p = self.gen_args_typed(args, &[Type::Str], name, e)?;
                Ok((format!("({}).to_lowercase()", p[0]), Type::Str))
            }
            "strings.Contains" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Str], name, e)?;
                Ok((
                    format!("({}).contains(({}).as_str())", p[0], p[1]),
                    Type::Bool,
                ))
            }
            "strings.HasPrefix" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Str], name, e)?;
                Ok((
                    format!("({}).starts_with(({}).as_str())", p[0], p[1]),
                    Type::Bool,
                ))
            }
            "strings.HasSuffix" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Str], name, e)?;
                Ok((
                    format!("({}).ends_with(({}).as_str())", p[0], p[1]),
                    Type::Bool,
                ))
            }
            "strings.Split" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Str], name, e)?;
                Ok((
                    format!(
                        "({}).split(({}).as_str()).map(|__p| __p.to_string()).collect::<Vec<String>>()",
                        p[0], p[1]
                    ),
                    Type::Slice(Box::new(Type::Str)),
                ))
            }
            "strings.Join" => {
                let p = self.gen_args_typed(
                    args,
                    &[Type::Slice(Box::new(Type::Str)), Type::Str],
                    name,
                    e,
                )?;
                Ok((format!("({}).join(({}).as_str())", p[0], p[1]), Type::Str))
            }
            "strings.TrimSpace" => {
                let p = self.gen_args_typed(args, &[Type::Str], name, e)?;
                Ok((format!("({}).trim().to_string()", p[0]), Type::Str))
            }
            "strings.Index" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Str], name, e)?;
                Ok((
                    format!(
                        "({}).find(({}).as_str()).map(|__i| __i as i64).unwrap_or(-1)",
                        p[0], p[1]
                    ),
                    Type::Int,
                ))
            }
            "strings.ReplaceAll" => {
                let p = self.gen_args_typed(
                    args,
                    &[Type::Str, Type::Str, Type::Str],
                    name,
                    e,
                )?;
                Ok((
                    format!(
                        "({}).replace(({}).as_str(), ({}).as_str())",
                        p[0], p[1], p[2]
                    ),
                    Type::Str,
                ))
            }
            "strings.Repeat" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Int], name, e)?;
                Ok((format!("({}).repeat(({}) as usize)", p[0], p[1]), Type::Str))
            }
            "strings.Count" => {
                let p = self.gen_args_typed(args, &[Type::Str, Type::Str], name, e)?;
                Ok((
                    format!(
                        "({}).matches(({}).as_str()).count() as i64",
                        p[0], p[1]
                    ),
                    Type::Int,
                ))
            }
            "strings.Fields" => {
                let p = self.gen_args_typed(args, &[Type::Str], name, e)?;
                Ok((
                    format!(
                        "({}).split_whitespace().map(|__p| __p.to_string()).collect::<Vec<String>>()",
                        p[0]
                    ),
                    Type::Slice(Box::new(Type::Str)),
                ))
            }
            "strconv.Itoa" => {
                let p = self.gen_args_typed(args, &[Type::Int], name, e)?;
                Ok((format!("({}).to_string()", p[0]), Type::Str))
            }
            "strconv.Quote" => {
                let p = self.gen_args_typed(args, &[Type::Str], name, e)?;
                Ok((format!("format!(\"{{:?}}\", {})", p[0]), Type::Str))
            }
            "strconv.FormatFloat" => {
                if args.len() != 4 {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        "strconv.FormatFloat expects 4 arguments",
                    ));
                }
                let fmt_ok = match &args[1].kind {
                    ExprKind::Rune(c) => *c == 'f',
                    ExprKind::Str(s) => s == "f",
                    _ => false,
                };
                if !fmt_ok {
                    return Err(self.err_at(
                        args[1].line,
                        args[1].col,
                        "FormatFloat only supports the 'f' format in this subset",
                    ));
                }
                let (fcode, ft) = self.gen_expr(&args[0])?;
                let fcode = self.coerce(fcode, &ft, &Type::Float, args[0].line, args[0].col)?;
                let (pcode, pt) = self.gen_expr(&args[2])?;
                let pcode = self.coerce(pcode, &pt, &Type::Int, args[2].line, args[2].col)?;
                let (_bcode, _bt) = self.gen_expr(&args[3])?;
                Ok((
                    format!("format!(\"{{:.*}}\", ({}) as usize, {})", pcode, fcode),
                    Type::Str,
                ))
            }
            "strconv.Atoi" | "strconv.ParseInt" | "strconv.ParseFloat" => Err(self.err_at(
                e.line,
                e.col,
                "strconv.Atoi/ParseFloat return two values: use `n, _ := strconv.Atoi(s)`",
            )),
            "math.Sqrt" | "math.Abs" | "math.Floor" | "math.Ceil" => {
                if args.len() != 1 {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("{} expects 1 argument", name),
                    ));
                }
                let (c, _t) = self.gen_expr(&args[0])?;
                let method = match name {
                    "math.Sqrt" => "sqrt",
                    "math.Abs" => "abs",
                    "math.Floor" => "floor",
                    _ => "ceil",
                };
                Ok((format!("((({}) as f64).{}())", c, method), Type::Float))
            }
            "math.Max" | "math.Min" => {
                if args.len() != 2 {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("{} expects 2 arguments", name),
                    ));
                }
                let (a, _) = self.gen_expr(&args[0])?;
                let (b, _) = self.gen_expr(&args[1])?;
                let method = if name == "math.Max" { "max" } else { "min" };
                Ok((
                    format!("((({}) as f64).{}(({}) as f64))", a, method, b),
                    Type::Float,
                ))
            }
            "math.Pow" => {
                if args.len() != 2 {
                    return Err(self.err_at(e.line, e.col, "math.Pow expects 2 arguments"));
                }
                let (a, _) = self.gen_expr(&args[0])?;
                let (b, _) = self.gen_expr(&args[1])?;
                Ok((
                    format!("((({}) as f64).powf(({}) as f64))", a, b),
                    Type::Float,
                ))
            }
            _ => {
                if name.contains('.') {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        &format!("unsupported function '{}'", name),
                    ));
                }
                let sig = match self.funcs.get(name) {
                    Some(s) => s.clone(),
                    None => {
                        return Err(self.err_at(
                            e.line,
                            e.col,
                            &format!("unknown function '{}'", name),
                        ))
                    }
                };
                if args.len() != sig.params.len() {
                    return Err(self.err_at(
                        e.line,
                        e.col,
                        &format!(
                            "function '{}' expects {} argument(s), got {}",
                            name,
                            sig.params.len(),
                            args.len()
                        ),
                    ));
                }
                let mut parts: Vec<String> = Vec::new();
                for (a, wt) in args.iter().zip(sig.params.iter()) {
                    let (c, t) = self.gen_expr(a)?;
                    parts.push(self.coerce(c, &t, wt, a.line, a.col)?);
                }
                Ok((format!("{}({})", name, parts.join(", ")), sig.ret))
            }
        }
    }
}
