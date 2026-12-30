//! AST for Qantara's JavaScript (subset) frontend, v0.24.0.
//!
//! The JavaScript frontend is a separate, hand-written front end (lexer,
//! parser, codegen) that produces a standalone Rust program using a small
//! dynamic `JsVal` runtime so results match Node.js output (numbers as f64,
//! `+` string concatenation, `true`/`false`, arrays and plain objects).

#[derive(Clone, Debug)]
pub enum JsStmt {
    VarDecl {
        name: String,
        init: Option<JsExpr>,
        line: usize,
        col: usize,
    },
    FuncDecl {
        name: String,
        params: Vec<String>,
        body: Vec<JsStmt>,
        line: usize,
        col: usize,
    },
    ExprStmt(JsExpr),
    If {
        cond: JsExpr,
        then_body: Vec<JsStmt>,
        else_body: Vec<JsStmt>,
    },
    While {
        cond: JsExpr,
        body: Vec<JsStmt>,
    },
    For {
        init: Option<Box<JsStmt>>,
        cond: Option<JsExpr>,
        step: Option<JsExpr>,
        body: Vec<JsStmt>,
    },
    ForOf {
        name: String,
        iter: JsExpr,
        body: Vec<JsStmt>,
    },
    Return(Option<JsExpr>),
    Break,
    Continue,
    Block(Vec<JsStmt>),
    Empty,
}

#[derive(Clone, Debug)]
pub enum JsExpr {
    Num(f64),
    Str(String),
    Bool(bool),
    Null,
    Undef,
    Ident(String),
    Template(Vec<TplPart>),
    Array(Vec<JsExpr>),
    Object(Vec<(String, JsExpr)>),
    Unary {
        op: UnOp,
        expr: Box<JsExpr>,
    },
    Binary {
        op: BinOp,
        left: Box<JsExpr>,
        right: Box<JsExpr>,
    },
    Logical {
        op: LogOp,
        left: Box<JsExpr>,
        right: Box<JsExpr>,
    },
    Update {
        inc: bool,
        prefix: bool,
        target: Box<JsExpr>,
    },
    Assign {
        op: AssignOp,
        target: Box<JsExpr>,
        value: Box<JsExpr>,
    },
    Call {
        callee: Box<JsExpr>,
        args: Vec<JsExpr>,
        line: usize,
        col: usize,
    },
    Member {
        obj: Box<JsExpr>,
        prop: String,
    },
    Index {
        obj: Box<JsExpr>,
        index: Box<JsExpr>,
    },
    Arrow {
        params: Vec<String>,
        body: ArrowBody,
    },
}

#[derive(Clone, Debug)]
pub enum TplPart {
    Text(String),
    Expr(JsExpr),
}

#[derive(Clone, Debug)]
pub enum ArrowBody {
    Expr(Box<JsExpr>),
    Block(Vec<JsStmt>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnOp {
    Neg,
    Not,
    Plus,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LogOp {
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AssignOp {
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
}
