//! طبقة التمثيل الوسيط (IR) لقنطرة.
//!
//! IR شجرة مكتوبة الأنواع: كل عقدة تعبير أو جملة تحمل نوعها المحلول `Ty`.
//! التحويل من AST إلى IR جزئي: الجزء المدعوم حاليًا (التعبيرات الأساسية والجمل
//! الأساسية) يتحول لعقد IR حقيقية، وأي بناء لسه على المسار القديم يظهر صراحةً
//! كـ `Legacy` بدل ما يتسرب خطأ صامت.

use crate::ast::{BinOp, Expr, Stmt, UnOp};
use crate::types::Ty;

/// تعبير في IR مع نوعه المحلول.
#[derive(Debug, Clone)]
pub struct IrExpr {
    pub kind: IrExprKind,
    pub ty: Ty,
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
    Unary {
        op: UnOp,
        e: Box<IrExpr>,
    },
    List(Vec<IrExpr>),
    Tuple(Vec<IrExpr>),
    Set(Vec<IrExpr>),
    Dict(Vec<(IrExpr, IrExpr)>),
    /// تعبير لسه على المسار القديم (استدعاءات، خصائص، شرائح، f-strings، ...).
    Legacy(Box<Expr>),
}

/// جملة في IR. الجمل غير المدعومة بعد تُحفظ كـ `Legacy` بنص AST الأصلي.
#[derive(Debug, Clone)]
pub enum IrStmt {
    Assign {
        name: String,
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
    Return(Option<IrExpr>),
    Break,
    Continue,
    Pass,
    Expr(IrExpr),
    /// جملة لسه على المسار القديم (أصناف، استثناءات، with، match، for-in، ...).
    Legacy(Stmt),
}

pub mod lower;

pub use lower::Lowerer;
