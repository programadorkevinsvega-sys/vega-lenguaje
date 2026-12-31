#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocalDecl {
    pub(crate) name: String,
    pub(crate) ty: Type,
    pub(crate) mutable: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Parameter {
    pub(crate) local: LocalId,
    pub(crate) mode: ParamMode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Constant {
    Bool(bool),
    I64(i64),
    F64Bits(u64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinaryOp {
    Add,
    Subtract,
    Multiply,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverflowMode {
    Checked,
    Wrapping,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BinarySemantics {
    Integer { overflow: OverflowMode },
    IntegerComparison,
    FloatIeee,
    Equality,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Instruction {
    pub(crate) result: Option<ValueDef>,
    pub(crate) kind: InstructionKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum InstructionKind {
    Const {
        value: Constant,
    },
    LoadCopy {
        local: LocalId,
    },
    Store {
        local: LocalId,
        value: ValueId,
    },
    Unary {
        op: UnaryOp,
        operand: ValueId,
        integer_overflow: Option<OverflowMode>,
    },
    Binary {
        op: BinaryOp,
        left: ValueId,
        right: ValueId,
        semantics: BinarySemantics,
    },
    Call {
        callee: String,
        args: Vec<ValueId>,
    },
    /// Built-in scalar output is an explicit low-level side effect, not an
    /// implicit frontend-only call that a backend has to rediscover.
    Print {
        value: ValueId,
    },
}
use super::super::{LocalId, ParamMode, Type, UnaryOp, ValueId};
use crate::frontend_model::ValueDef;
