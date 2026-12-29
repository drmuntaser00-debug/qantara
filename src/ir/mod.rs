//! طبقة التمثيل الوسيط (IR) لقنطرة.
//!
//! IR شجرة مكتوبة الأنواع: كل عقدة تعبير أو جملة تحمل نوعها المحلول `Ty`.
//! التحويل من AST إلى IR جزئي: الجزء المدعوم حاليًا يتحول لعقد IR حقيقية، وأي
//! بناء لسه على المسار القديم يظهر صراحةً كـ `Legacy` بدل ما يتسرب خطأ صامت.

use crate::ast::{BinOp, BoolOp, CmpOp, Expr, FStrPart, Pattern, Stmt, UnOp};
use crate::types::Ty;

/// تعبير في IR مع نوعه المحلول.
#[derive(Debug, Clone)]
pub struct IrExpr {
    pub kind: IrExprKind,
    pub ty: Ty,
}

/// جزء من f-string في IR.
#[derive(Debug, Clone)]
pub enum IrFStrPart {
    Lit(String),
    Expr {
        expr: Box<IrExpr>,
        spec: Option<String>,
    },
}

/// تصنيف الهدف في نداء `IrExprKind::Call` (دالة مستخدمة، مدمجة، صنف، موديول...).
#[derive(Debug, Clone, PartialEq)]
pub enum Callee {
    Builtin(String),
    Function(String),
    Class(String),
    Module { module: String, symbol: String },
    Other,
}

/// أنواع التعبيرات المدعومة في IR (والباقي تحت `Legacy`).
#[derive(Debug, Clone)]
pub enum IrExprKind {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Name(String),
    Bin {
        op: BinOp,
        l: Box<IrExpr>,
        r: Box<IrExpr>,
    },
    BoolOp {
        op: BoolOp,
        l: Box<IrExpr>,
        r: Box<IrExpr>,
    },
    Unary {
        op: UnOp,
        e: Box<IrExpr>,
    },
    Compare {
        op: CmpOp,
        l: Box<IrExpr>,
        r: Box<IrExpr>,
    },
    Call {
        name: String,
        args: Vec<IrExpr>,
        kwargs: Vec<(String, IrExpr)>,
        callee: Callee,
    },
    MethodCall {
        obj: Box<IrExpr>,
        receiver_ty: Ty,
        name: String,
        args: Vec<IrExpr>,
        kwargs: Vec<(String, IrExpr)>,
    },
    Attr {
        obj: Box<IrExpr>,
        receiver_ty: Ty,
        name: String,
    },
    Index {
        obj: Box<IrExpr>,
        idx: Box<IrExpr>,
        obj_ty: Ty,
    },
    Slice {
        obj: Box<IrExpr>,
        start: Option<Box<IrExpr>>,
        stop: Option<Box<IrExpr>>,
        step: Option<Box<IrExpr>>,
    },
    FStr(Vec<IrFStrPart>),
    ListComp {
        elem: Box<IrExpr>,
        var: String,
        iter: Box<IrExpr>,
        cond: Option<Box<IrExpr>>,
    },
    List(Vec<IrExpr>),
    Tuple(Vec<IrExpr>),
    Set(Vec<IrExpr>),
    Dict(Vec<(IrExpr, IrExpr)>),
    /// lambda: المعاملات والجسم كعقدة IR (الإصدار يعيد بناء AST ليستخدم
    /// مسار sorted(key=)/map()/filter() القديم المطابق بالبايت).
    Lambda {
        params: Vec<String>,
        body: Box<IrExpr>,
    },
    /// تعبير لسه على المسار القديم (أي بناء غير مدعوم بعد).
    Legacy(Box<Expr>),
}

impl IrFStrPart {
    pub fn to_ast(&self) -> Option<FStrPart> {
        Some(match self {
            IrFStrPart::Lit(s) => FStrPart::Lit(s.clone()),
            IrFStrPart::Expr { expr, spec } => FStrPart::Expr {
                expr: expr.to_ast()?,
                spec: spec.clone(),
            },
        })
    }
}

impl IrExpr {
    /// إعادة بناء تعبير AST مطابق من عقدة IR (تُستخدم في المسارات القديمة
    /// المكافئة عشان يفضل الناتج مطابق بالبايت للمسار القديم).
    pub fn to_ast(&self) -> Option<Expr> {
        self.kind.to_ast()
    }
}

impl IrExprKind {
    pub fn to_ast(&self) -> Option<Expr> {
        Some(match self {
            IrExprKind::Int(n) => Expr::Int(*n),
            IrExprKind::Float(f) => Expr::Float(*f),
            IrExprKind::Str(s) => Expr::Str(s.clone()),
            IrExprKind::Bool(b) => Expr::Bool(*b),
            IrExprKind::Name(n) => Expr::Name(n.clone()),
            IrExprKind::Bin { op, l, r } => Expr::Bin {
                op: *op,
                l: Box::new(l.to_ast()?),
                r: Box::new(r.to_ast()?),
            },
            IrExprKind::BoolOp { op, l, r } => Expr::BoolOp {
                op: *op,
                l: Box::new(l.to_ast()?),
                r: Box::new(r.to_ast()?),
            },
            IrExprKind::Unary { op, e } => Expr::Unary {
                op: *op,
                e: Box::new(e.to_ast()?),
            },
            IrExprKind::Compare { op, l, r } => Expr::Compare {
                op: *op,
                l: Box::new(l.to_ast()?),
                r: Box::new(r.to_ast()?),
            },
            IrExprKind::Call {
                name,
                args,
                kwargs,
                ..
            } => Expr::Call {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| a.to_ast())
                    .collect::<Option<Vec<_>>>()?,
                kwargs: kwargs
                    .iter()
                    .map(|(k, v)| Some((k.clone(), v.to_ast()?)))
                    .collect::<Option<Vec<_>>>()?,
            },
            IrExprKind::MethodCall {
                obj,
                name,
                args,
                kwargs,
                ..
            } => Expr::MethodCall {
                obj: Box::new(obj.to_ast()?),
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| a.to_ast())
                    .collect::<Option<Vec<_>>>()?,
                kwargs: kwargs
                    .iter()
                    .map(|(k, v)| Some((k.clone(), v.to_ast()?)))
                    .collect::<Option<Vec<_>>>()?,
            },
            IrExprKind::Attr { obj, name, .. } => Expr::Attr {
                obj: Box::new(obj.to_ast()?),
                name: name.clone(),
            },
            IrExprKind::Index { obj, idx, .. } => Expr::Index {
                obj: Box::new(obj.to_ast()?),
                idx: Box::new(idx.to_ast()?),
            },
            IrExprKind::Slice {
                obj,
                start,
                stop,
                step,
            } => Expr::Slice {
                obj: Box::new(obj.to_ast()?),
                start: match start {
                    Some(s) => Some(Box::new(s.to_ast()?)),
                    None => None,
                },
                stop: match stop {
                    Some(s) => Some(Box::new(s.to_ast()?)),
                    None => None,
                },
                step: match step {
                    Some(s) => Some(Box::new(s.to_ast()?)),
                    None => None,
                },
            },
            IrExprKind::FStr(parts) => Expr::FStr(
                parts
                    .iter()
                    .map(|p| p.to_ast())
                    .collect::<Option<Vec<_>>>()?,
            ),
            IrExprKind::ListComp {
                elem,
                var,
                iter,
                cond,
            } => Expr::ListComp {
                elem: Box::new(elem.to_ast()?),
                var: var.clone(),
                iter: Box::new(iter.to_ast()?),
                cond: match cond {
                    Some(c) => Some(Box::new(c.to_ast()?)),
                    None => None,
                },
            },
            IrExprKind::List(items) => Expr::List(
                items
                    .iter()
                    .map(|it| it.to_ast())
                    .collect::<Option<Vec<_>>>()?,
            ),
            IrExprKind::Tuple(items) => Expr::Tuple(
                items
                    .iter()
                    .map(|it| it.to_ast())
                    .collect::<Option<Vec<_>>>()?,
            ),
            IrExprKind::Set(items) => Expr::Set(
                items
                    .iter()
                    .map(|it| it.to_ast())
                    .collect::<Option<Vec<_>>>()?,
            ),
            IrExprKind::Dict(pairs) => Expr::Dict(
                pairs
                    .iter()
                    .map(|(k, v)| Some((k.to_ast()?, v.to_ast()?)))
                    .collect::<Option<Vec<_>>>()?,
            ),
            IrExprKind::Lambda { params, body } => Expr::Lambda {
                params: params.clone(),
                body: Box::new(body.to_ast()?),
            },
            IrExprKind::Legacy(e) => (**e).clone(),
        })
    }
}

/// معالج `except` في IR: أنواع الاستثناءات، واسم المتغير الاختياري، والجسم.
#[derive(Debug, Clone)]
pub struct IrExceptHandler {
    pub kinds: Vec<String>,
    pub name: Option<String>,
    pub body: Vec<IrStmt>,
}

/// حالة `case` في match: الأنماط، وشرط الحراسة الاختياري، والجسم.
#[derive(Debug, Clone)]
pub struct IrMatchCase {
    pub patterns: Vec<Pattern>,
    pub guard: Option<IrExpr>,
    pub body: Vec<IrStmt>,
}

/// معامل في IR (دالة أو طريقة): الاسم والافتراضي و*args/**kwargs وkeyword-only.
#[derive(Debug, Clone)]
pub struct IrParam {
    pub name: String,
    pub default: Option<IrExpr>,
    pub vararg: bool,
    pub varkw: bool,
    pub kwonly: bool,
}

/// تعريف دالة/طريقة في IR مع جسمها المحوَّل لعقد IR (بمقاطع Legacy لكل جملة
/// غير مدعومة) وقائمة الـdecorators المطبَّقة.
#[derive(Debug, Clone)]
pub struct IrMethod {
    pub name: String,
    pub params: Vec<IrParam>,
    pub body: Vec<IrStmt>,
    pub decorators: Vec<String>,
    pub is_static: bool,
    pub is_property: bool,
}

/// عنصر في جسم صنف: حقل بقيمة افتراضية (dataclass)، أو ثابت صنف، أو طريقة،
/// أو جملة أخرى (تُحفظ كما هي).
#[derive(Debug, Clone)]
pub enum IrClassItem {
    Field {
        name: String,
        annotation: Option<String>,
        default: Option<IrExpr>,
    },
    Const {
        name: String,
        value: IrExpr,
    },
    Method(IrMethod),
    Other(Stmt),
}

/// تعريف صنف في IR: الاسم والأب وflag الـdataclass والـdocstring وعناصر
/// الجسم وتهيئات الحقول بترتيبها من التحليل النوعي.
#[derive(Debug, Clone)]
pub struct IrClassDef {
    pub name: String,
    pub base: Option<String>,
    pub is_dataclass: bool,
    pub docstring: Option<String>,
    pub items: Vec<IrClassItem>,
    pub field_inits: Vec<(String, IrExpr)>,
}

/// تعريف دالة عادية (أو محلية مدعومة) في IR مع جسمها المحوَّل لعقد IR.
#[derive(Debug, Clone)]
pub struct IrFuncDef {
    pub name: String,
    pub params: Vec<IrParam>,
    pub body: Vec<IrStmt>,
    pub is_static: bool,
    pub is_property: bool,
    pub is_generator: bool,
    pub always_returns: bool,
}

/// جملة في IR. الجمل غير المدعومة بعد تُحفظ كـ `Legacy` بنص AST الأصلي.
#[derive(Debug, Clone)]
pub enum IrStmt {
    Assign {
        name: String,
        value: IrExpr,
    },
    AugAssign {
        target: IrExpr,
        op: BinOp,
        value: IrExpr,
    },
    If {
        cond: IrExpr,
        body: Vec<IrStmt>,
        orelse: Vec<IrStmt>,
    },
    While {
        cond: IrExpr,
        body: Vec<IrStmt>,
    },
    ForRange {
        var: String,
        start: IrExpr,
        end: IrExpr,
        step: Option<IrExpr>,
        body: Vec<IrStmt>,
    },
    ForIn {
        vars: Vec<String>,
        iter: IrExpr,
        body: Vec<IrStmt>,
    },
    Return(Option<IrExpr>),
    Break,
    Continue,
    Pass,
    Expr(IrExpr),
    Try {
        body: Vec<IrStmt>,
        handlers: Vec<IrExceptHandler>,
        orelse: Vec<IrStmt>,
        finally: Vec<IrStmt>,
    },
    With {
        path: IrExpr,
        mode: Option<String>,
        as_name: String,
        body: Vec<IrStmt>,
    },
    Match {
        subject: IrExpr,
        cases: Vec<IrMatchCase>,
    },
    Raise {
        kind: Option<String>,
        msg: Option<IrExpr>,
    },
    Assert {
        cond: IrExpr,
        msg: Option<IrExpr>,
    },
    FuncDef(IrFuncDef),
    ClassDef(IrClassDef),
    Yield(IrExpr),
    /// جملة لسه على المسار القديم (دوال محلية، with بوضع غير حرفي، ...).
    Legacy(Stmt),
}

pub mod lower;
pub mod opt;

pub use lower::Lowerer;
