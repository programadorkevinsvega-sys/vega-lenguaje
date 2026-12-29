//! Initial typed IR for the scalar native-assembly backend.
//! The common Vega type and ownership passes run before this lowering.
//! Unsupported values and operations are rejected, never reinterpreted.

use crate::ast::{BinOp, UnOp};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScalarType {
    Int,
    Bool,
    Unit,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Module {
    pub functions: Vec<Function>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Function {
    pub name: String,
    pub params: Vec<ScalarType>,
    pub return_type: ScalarType,
    /// 64-bit stack slots; parameters occupy the first slots.
    pub locals: Vec<ScalarType>,
    pub body: Vec<Statement>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Statement {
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
pub struct Expression {
    pub ty: ScalarType,
    pub kind: ExpressionKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExpressionKind {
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
pub use lowering::lower;
