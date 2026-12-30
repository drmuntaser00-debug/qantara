//! AST for the Go subset frontend (v0.29.0).

#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    Int,
    Float,
    Str,
    Bool,
    Rune,
    Error,
    Slice(Box<Type>),
    Array(Box<Type>, usize),
    Map(Box<Type>, Box<Type>),
    Struct(String),
    Ptr(Box<Type>),
    Tuple(Vec<Type>),
    Void,
}

impl Type {
    pub fn rust(&self) -> String {
        match self {
            Type::Int => "i64".to_string(),
            Type::Float => "f64".to_string(),
            Type::Str => "String".to_string(),
            Type::Bool => "bool".to_string(),
            Type::Rune => "char".to_string(),
            Type::Error => "String".to_string(),
            Type::Slice(t) => format!("Vec<{}>", t.rust()),
            Type::Array(t, n) => format!("[{}; {}]", t.rust(), n),
            Type::Map(k, v) => format!("std::collections::HashMap<{}, {}>", k.rust(), v.rust()),
            Type::Struct(n) => n.clone(),
            Type::Ptr(t) => format!("&mut {}", t.rust()),
            Type::Tuple(ts) => {
                let parts: Vec<String> = ts.iter().map(|t| t.rust()).collect();
                format!("({})", parts.join(", "))
            }
            Type::Void => "()".to_string(),
        }
    }

    pub fn is_copy(&self) -> bool {
        match self {
            Type::Int | Type::Float | Type::Bool | Type::Rune => true,
            Type::Tuple(ts) => ts.iter().all(|t| t.is_copy()),
            _ => false,
        }
    }

    pub fn display(&self) -> String {
        match self {
            Type::Int => "int".to_string(),
            Type::Float => "float64".to_string(),
            Type::Str => "string".to_string(),
            Type::Bool => "bool".to_string(),
            Type::Rune => "rune".to_string(),
            Type::Error => "error".to_string(),
            Type::Slice(t) => format!("[]{}", t.display()),
            Type::Array(t, n) => format!("[{}]{}", n, t.display()),
            Type::Map(k, v) => format!("map[{}]{}", k.display(), v.display()),
            Type::Struct(n) => n.clone(),
            Type::Ptr(t) => format!("*{}", t.display()),
            Type::Tuple(ts) => {
                let parts: Vec<String> = ts.iter().map(|t| t.display()).collect();
                format!("({})", parts.join(", "))
            }
            Type::Void => "void".to_string(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Expr {
    pub kind: ExprKind,
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Str(String),
    Rune(char),
    Bool(bool),
    Ident(String),
    Binary(String, Box<Expr>, Box<Expr>),
    Unary(String, Box<Expr>),
    Call(String, Vec<Expr>),
    MethodCall(Box<Expr>, String, Vec<Expr>),
    Index(Box<Expr>, Box<Expr>),
    SliceExpr(Box<Expr>, Option<Box<Expr>>, Option<Box<Expr>>),
    Field(Box<Expr>, String),
    StructLit(String, Vec<(String, Expr)>),
    SliceLit(Type, Vec<Expr>),
    MapLit(Type, Type, Vec<(Expr, Expr)>),
    Addr(Box<Expr>),
    Deref(Box<Expr>),
    Range(Box<Expr>),
    Spread(Box<Expr>),
    Make(Type, Vec<Expr>),
}

#[derive(Clone, Debug)]
pub struct Stmt {
    pub kind: StmtKind,
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Debug)]
pub enum StmtKind {
    VarDecl {
        names: Vec<String>,
        ty: Option<Type>,
        values: Vec<Expr>,
        is_const: bool,
    },
    ShortDecl {
        names: Vec<String>,
        values: Vec<Expr>,
    },
    Assign {
        targets: Vec<Expr>,
        values: Vec<Expr>,
        op: String,
    },
    IncDec {
        target: Expr,
        inc: bool,
    },
    If {
        init: Option<Box<Stmt>>,
        cond: Expr,
        then_body: Vec<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },
    For {
        spec: ForSpec,
        body: Vec<Stmt>,
    },
    Switch {
        init: Option<Box<Stmt>>,
        tag: Option<Expr>,
        cases: Vec<SwitchCase>,
        default: Option<Vec<Stmt>>,
    },
    Return(Vec<Expr>),
    Defer(Expr),
    Break,
    Continue,
    ExprStmt(Expr),
    Block(Vec<Stmt>),
}

#[derive(Clone, Debug)]
pub enum ForSpec {
    Three(Option<Box<Stmt>>, Option<Expr>, Option<Box<Stmt>>),
    Cond(Option<Expr>),
    Range {
        key: Option<String>,
        value: Option<String>,
        expr: Expr,
    },
}

#[derive(Clone, Debug)]
pub struct SwitchCase {
    pub exprs: Vec<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Clone, Debug)]
pub struct Param {
    pub name: String,
    pub ty: Type,
}

#[derive(Clone, Debug)]
pub struct FuncDecl {
    pub name: String,
    pub receiver: Option<(String, Type)>,
    pub params: Vec<Param>,
    pub rets: Vec<Type>,
    pub body: Vec<Stmt>,
    pub line: usize,
    pub col: usize,
}

#[derive(Clone, Debug)]
pub struct StructDecl {
    pub name: String,
    pub fields: Vec<(String, Type)>,
}

#[derive(Clone, Debug)]
pub struct ConstDecl {
    pub name: String,
    pub ty: Option<Type>,
    pub value: Expr,
}

#[derive(Clone, Debug)]
pub struct Program {
    pub imports: Vec<String>,
    pub structs: Vec<StructDecl>,
    pub aliases: Vec<(String, Type)>,
    pub consts: Vec<ConstDecl>,
    pub funcs: Vec<FuncDecl>,
}
