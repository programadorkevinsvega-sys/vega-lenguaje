use super::{block, def, function, has_error, instruction, verified};
use crate::verified_ir::{Constant, InstructionKind, Terminator, Type, UnaryOp, ValueId};

#[test]
fn requires_explicit_integer_overflow_policy() {
    let function = function(
        "arithmetic",
        vec![],
        Type::I64,
        vec![],
        vec![block(
            0,
            vec![
                instruction(
                    def(0, Type::I64),
                    InstructionKind::Const {
                        value: Constant::I64(1),
                    },
                ),
                instruction(
                    def(1, Type::I64),
                    InstructionKind::Unary {
                        op: UnaryOp::Negate,
                        operand: ValueId(0),
                        integer_overflow: None,
                    },
                ),
            ],
            Terminator::Return(Some(ValueId(1))),
        )],
    );
    assert!(has_error(verified(function), "política de overflow"));
}

#[test]
fn rejects_unknown_call_contract() {
    let function = function(
        "main",
        vec![],
        Type::Unit,
        vec![],
        vec![block(
            0,
            vec![instruction(
                None,
                InstructionKind::Call {
                    callee: "foreign".into(),
                    args: vec![],
                },
            )],
            Terminator::Return(None),
        )],
    );
    assert!(has_error(verified(function), "sin firma verificada"));
}
