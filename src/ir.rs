//! Initial typed IR for the scalar native-assembly backend.
//! The common Vega type and ownership passes run before this lowering.
//! Unsupported values and operations are rejected, never reinterpreted.

use crate::ast::{BinOp, UnOp};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScalarType {
    Int,
    Bool,
    Unit,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Module {
    pub(crate) functions: Vec<Function>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Function {
    pub(crate) name: String,
    pub(crate) params: Vec<ScalarType>,
    pub(crate) return_type: ScalarType,
    /// 64-bit stack slots; parameters occupy the first slots.
    pub(crate) locals: Vec<ScalarType>,
    pub(crate) body: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Statement {
    Declare {
        slot: usize,
        value: Expression,
    },
    Assign {
        slot: usize,
        value: Expression,
    },
    Evaluate(Expression),
    Return(Option<Expression>),
    If {
        branches: Vec<(Expression, Vec<Statement>)>,
        else_body: Option<Vec<Statement>>,
    },
    While {
        condition: Expression,
        body: Vec<Statement>,
    },
    Break,
    Continue,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Expression {
    pub(crate) ty: ScalarType,
    pub(crate) kind: ExpressionKind,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ExpressionKind {
    Int(i64),
    Bool(bool),
    Local(usize),
    Unary {
        op: UnOp,
        value: Box<Expression>,
    },
    Binary {
        op: BinOp,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Call {
        name: String,
        args: Vec<Expression>,
    },
    Print(Box<Expression>),
}

mod lowering;
pub(crate) use lowering::lower;
