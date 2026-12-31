#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Mod,
    Pow,
    MatMul,
    BitOr,
    BitAnd,
    BitXor,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BoolOp {
    And,
    Or,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnOp {
    Not,
    Neg,
    BitNot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    NotIn,
    Is,
    IsNot,
}

#[derive(Debug, Clone)]
pub enum FStrPart {
    Lit(String),
    Expr { expr: Expr, spec: Option<String> },
}

#[derive(Debug, Clone)]
pub struct ExceptHandler {
    pub kinds: Vec<String>,
    pub name: Option<String>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub default: Option<Expr>,
    pub vararg: bool,
    pub varkw: bool,
    pub kwonly: bool,
    pub annot: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Pattern {
    Wildcard,
    Capture(String),
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    None,
    Seq(Vec<Pattern>),
    Class {
        name: String,
        fields: Vec<(String, Pattern)>,
    },
    Value(String),
    TypeCapture {
        name: String,
        var: Option<String>,
        inner: Box<Pattern>,
    },
}

#[derive(Debug, Clone)]
pub struct MatchCase {
    pub patterns: Vec<Pattern>,
    pub guard: Option<Expr>,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Assign {
        name: String,
        value: Expr,
    },
    TupleAssign {
        targets: Vec<String>,
        value: Expr,
    },
    AttrAssign {
        obj: Expr,
        attr: String,
        value: Expr,
    },
    IndexAssign {
        obj: Expr,
        idx: Expr,
        value: Expr,
    },
    AugAssign {
        target: Expr,
        op: BinOp,
        value: Expr,
    },
    If {
        cond: Expr,
        body: Vec<Stmt>,
        orelse: Vec<Stmt>,
    },
    While {
        cond: Expr,
        body: Vec<Stmt>,
    },
    ForRange {
        var: String,
        start: Expr,
        end: Expr,
        step: Option<Expr>,
        body: Vec<Stmt>,
    },
    ForIn {
        vars: Vec<String>,
        iter: Expr,
        body: Vec<Stmt>,
    },
    FuncDef {
        name: String,
        params: Vec<Param>,
        body: Vec<Stmt>,
        is_static: bool,
        is_property: bool,
        is_lru_cache: bool,
    },
    ClassDef {
        name: String,
        base: Option<String>,
        body: Vec<Stmt>,
        is_dataclass: bool,
    },
    AnnAssign {
        name: String,
        annot: String,
        default: Option<Expr>,
    },
    Return(Option<Expr>),
    ExprStmt(Expr),
    Break,
    Continue,
    Pass,
    Import {
        module: String,
        alias: Option<String>,
    },
    FromImport {
        module: String,
        names: Vec<(String, Option<String>)>,
    },
    Try {
        body: Vec<Stmt>,
        handlers: Vec<ExceptHandler>,
        orelse: Vec<Stmt>,
        finally: Vec<Stmt>,
    },
    Match {
        subject: Expr,
        cases: Vec<MatchCase>,
    },
    Raise {
        kind: Option<String>,
        msg: Option<Expr>,
    },
    Yield(Expr),
    With {
        path: Expr,
        mode: Option<Expr>,
        as_name: String,
        body: Vec<Stmt>,
    },
    Assert(Expr),
}

#[derive(Debug, Clone)]
pub enum Expr {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    None,
    Name(String),
    Bin {
        op: BinOp,
        l: Box<Expr>,
        r: Box<Expr>,
    },
    BoolOp {
        op: BoolOp,
        l: Box<Expr>,
        r: Box<Expr>,
    },
    Unary {
        op: UnOp,
        e: Box<Expr>,
    },
    Compare {
        op: CmpOp,
        l: Box<Expr>,
        r: Box<Expr>,
    },
    Call {
        name: String,
        args: Vec<Expr>,
        kwargs: Vec<(String, Expr)>,
    },
    MethodCall {
        obj: Box<Expr>,
        name: String,
        args: Vec<Expr>,
        kwargs: Vec<(String, Expr)>,
    },
    Attr {
        obj: Box<Expr>,
        name: String,
    },
    List(Vec<Expr>),
    Tuple(Vec<Expr>),
    Set(Vec<Expr>),
    Dict(Vec<(Expr, Expr)>),
    ListComp {
        elem: Box<Expr>,
        var: String,
        iter: Box<Expr>,
        cond: Option<Box<Expr>>,
    },
    Lambda {
        params: Vec<String>,
        body: Box<Expr>,
    },
    FStr(Vec<FStrPart>),
    Index {
        obj: Box<Expr>,
        idx: Box<Expr>,
    },
    Slice {
        obj: Box<Expr>,
        start: Option<Box<Expr>>,
        stop: Option<Box<Expr>>,
        step: Option<Box<Expr>>,
    },
}
