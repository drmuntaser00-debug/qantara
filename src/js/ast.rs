//! AST for Qantara's JavaScript (subset) frontend, v0.27.0.
//!
//! The JavaScript frontend is a separate, hand-written front end (lexer,
//! parser, codegen) that produces a standalone Rust program using a small
//! dynamic `JsVal` runtime so results match Node.js output (numbers as f64,
//! `+` string concatenation, `true`/`false`, arrays and plain objects).
//!
//! v0.25 added closures, classes, `switch`, `try`/`catch`, ternary,
//! destructuring, spread/rest, `new`/`this` and `JSON` helpers. v0.27 adds
//! accessors, `instanceof`, `typeof`, `delete`, `for..in`, `do..while`,
//! bitwise operators, function expressions, destructured/default parameters
//! and by-reference closure captures.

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
        rest: Option<String>,
        body: Vec<JsStmt>,
        line: usize,
        col: usize,
    },
    ClassDecl {
        name: String,
        parent: Option<String>,
        fields: Vec<(String, JsExpr)>,
        methods: Vec<JsMethod>,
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
    ForIn {
        name: String,
        obj: JsExpr,
        body: Vec<JsStmt>,
    },
    DoWhile {
        body: Vec<JsStmt>,
        cond: JsExpr,
    },
    Switch {
        disc: JsExpr,
        cases: Vec<JsCase>,
    },
    Try {
        body: Vec<JsStmt>,
        catch_name: Option<String>,
        catch_body: Vec<JsStmt>,
        finally_body: Vec<JsStmt>,
    },
    Throw(JsExpr),
    Return(Option<JsExpr>),
    Break,
    Continue,
    Block(Vec<JsStmt>),
    Empty,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accessor {
    None,
    Get,
    Set,
}

#[derive(Clone, Debug)]
pub struct JsMethod {
    pub name: String,
    pub params: Vec<String>,
    pub rest: Option<String>,
    pub body: Vec<JsStmt>,
    pub is_static: bool,
    pub accessor: Accessor,
}

#[derive(Clone, Debug)]
pub struct JsCase {
    pub test: Option<JsExpr>,
    pub body: Vec<JsStmt>,
}

#[derive(Clone, Debug)]
pub enum ObjItem {
    Prop(String, JsExpr),
    Spread(JsExpr),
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
    Object(Vec<ObjItem>),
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
    Cond {
        cond: Box<JsExpr>,
        then_e: Box<JsExpr>,
        else_e: Box<JsExpr>,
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
    New {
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
        rest: Option<String>,
        body: ArrowBody,
    },
    Func {
        name: Option<String>,
        params: Vec<String>,
        rest: Option<String>,
        body: Vec<JsStmt>,
    },
    Delete(Box<JsExpr>),
    FnRef {
        id: usize,
    },
    Spread(Box<JsExpr>),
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
    TypeOf,
    BitNot,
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
    InstanceOf,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    UShr,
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
