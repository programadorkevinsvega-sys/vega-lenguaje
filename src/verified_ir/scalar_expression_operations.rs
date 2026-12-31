use super::super::super::super::{
    BinaryOp, BinarySemantics, BlockId, FrontendBinaryOp, Instruction, InstructionKind,
    OverflowMode, Type, UnaryOp, ValueId,
};
use super::super::ScalarSsaLowerer;
use std::collections::BTreeMap;

pub(super) struct ScalarExpressionContext<'a> {
    pub(super) block: u32,
    pub(super) instruction: Option<usize>,
    pub(super) source_id: ValueId,
    pub(super) ty: Type,
    pub(super) output: &'a mut Vec<Instruction>,
    pub(super) cache: &'a mut BTreeMap<ValueId, Option<ValueId>>,
}

impl<'a> ScalarSsaLowerer<'a> {
    pub(super) fn lower_unary(
        &mut self,
        context: ScalarExpressionContext<'_>,
        op: UnaryOp,
        operand: ValueId,
    ) -> Option<ValueId> {
        let ScalarExpressionContext {
            block,
            instruction,
            source_id,
            ty,
            output,
            cache,
        } = context;
        let Some(operand) = self.lower_expression(block, instruction, operand, output, cache)
        else {
            cache.insert(source_id, None);
            return None;
        };
        let (op, integer_overflow) = match op {
            UnaryOp::Negate if ty == Type::I64 => (UnaryOp::Negate, Some(OverflowMode::Checked)),
            UnaryOp::Negate if ty == Type::F64 => (UnaryOp::Negate, None),
            UnaryOp::Not if ty == Type::Bool => (UnaryOp::Not, None),
            _ => {
                self.error(
                    Some(BlockId(block)),
                    instruction,
                    "unsupported unary operation in scalar SSA",
                );
                cache.insert(source_id, None);
                return None;
            }
        };
        self.emit_value(
            output,
            ty,
            InstructionKind::Unary {
                op,
                operand,
                integer_overflow,
            },
        )
    }

    pub(super) fn lower_binary(
        &mut self,
        context: ScalarExpressionContext<'_>,
        op: FrontendBinaryOp,
        left: ValueId,
        right: ValueId,
    ) -> Option<ValueId> {
        let ScalarExpressionContext {
            block,
            instruction,
            source_id,
            ty,
            output,
            cache,
        } = context;
        let Some(left) = self.lower_expression(block, instruction, left, output, cache) else {
            cache.insert(source_id, None);
            return None;
        };
        let Some(right) = self.lower_expression(block, instruction, right, output, cache) else {
            cache.insert(source_id, None);
            return None;
        };
        let left_type = self.value_types.get(&left).cloned();
        let right_type = self.value_types.get(&right).cloned();
        let mapped = match op {
            FrontendBinaryOp::Add if ty == Type::I64 => Some((
                BinaryOp::Add,
                BinarySemantics::Integer {
                    overflow: OverflowMode::Checked,
                },
            )),
            FrontendBinaryOp::Sub if ty == Type::I64 => Some((
                BinaryOp::Subtract,
                BinarySemantics::Integer {
                    overflow: OverflowMode::Checked,
                },
            )),
            FrontendBinaryOp::Mul if ty == Type::I64 => Some((
                BinaryOp::Multiply,
                BinarySemantics::Integer {
                    overflow: OverflowMode::Checked,
                },
            )),
            FrontendBinaryOp::Add if ty == Type::F64 => {
                Some((BinaryOp::Add, BinarySemantics::FloatIeee))
            }
            FrontendBinaryOp::Sub if ty == Type::F64 => {
                Some((BinaryOp::Subtract, BinarySemantics::FloatIeee))
            }
            FrontendBinaryOp::Mul if ty == Type::F64 => {
                Some((BinaryOp::Multiply, BinarySemantics::FloatIeee))
            }
            FrontendBinaryOp::Eq | FrontendBinaryOp::Ne
                if left_type == right_type && matches!(left_type, Some(Type::I64 | Type::Bool)) =>
            {
                Some((
                    if op == FrontendBinaryOp::Eq {
                        BinaryOp::Equal
                    } else {
                        BinaryOp::NotEqual
                    },
                    BinarySemantics::Equality,
                ))
            }
            FrontendBinaryOp::Eq | FrontendBinaryOp::Ne
                if left_type == Some(Type::F64) && right_type == Some(Type::F64) =>
            {
                Some((
                    if op == FrontendBinaryOp::Eq {
                        BinaryOp::Equal
                    } else {
                        BinaryOp::NotEqual
                    },
                    BinarySemantics::FloatIeee,
                ))
            }
            FrontendBinaryOp::Lt
            | FrontendBinaryOp::Le
            | FrontendBinaryOp::Gt
            | FrontendBinaryOp::Ge
                if left_type == Some(Type::I64) && right_type == Some(Type::I64) =>
            {
                let op = match op {
                    FrontendBinaryOp::Lt => BinaryOp::Less,
                    FrontendBinaryOp::Le => BinaryOp::LessEqual,
                    FrontendBinaryOp::Gt => BinaryOp::Greater,
                    FrontendBinaryOp::Ge => BinaryOp::GreaterEqual,
                    _ => unreachable!(),
                };
                Some((op, BinarySemantics::IntegerComparison))
            }
            FrontendBinaryOp::Lt
            | FrontendBinaryOp::Le
            | FrontendBinaryOp::Gt
            | FrontendBinaryOp::Ge
                if left_type == Some(Type::F64) && right_type == Some(Type::F64) =>
            {
                let op = match op {
                    FrontendBinaryOp::Lt => BinaryOp::Less,
                    FrontendBinaryOp::Le => BinaryOp::LessEqual,
                    FrontendBinaryOp::Gt => BinaryOp::Greater,
                    FrontendBinaryOp::Ge => BinaryOp::GreaterEqual,
                    _ => unreachable!(),
                };
                Some((op, BinarySemantics::FloatIeee))
            }
            _ => None,
        };
        let Some((op, semantics)) = mapped else {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!(
                    "binary operation {:?} is outside scalar SSA or lacks explicit semantics",
                    op
                ),
            );
            cache.insert(source_id, None);
            return None;
        };
        self.emit_value(
            output,
            ty,
            InstructionKind::Binary {
                op,
                left,
                right,
                semantics,
            },
        )
    }
}
