#[path = "scalar_expression_calls.rs"]
mod scalar_expression_calls;
#[path = "scalar_expression_literals.rs"]
mod scalar_expression_literals;
#[path = "scalar_expression_operations.rs"]
mod scalar_expression_operations;
use scalar_expression_operations::ScalarExpressionContext;

impl<'a> ScalarSsaLowerer<'a> {
    pub(crate) fn lower_expression(
        &mut self,
        block: u32,
        instruction: Option<usize>,
        source_id: ValueId,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) -> Option<ValueId> {
        if let Some(cached) = cache.get(&source_id) {
            return *cached;
        }
        let Some(expression) = self
            .source
            .expressions
            .get(source_id.0 as usize)
            .filter(|expression| expression.id == source_id)
            .cloned()
        else {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!("frontend ValueId {} does not exist", source_id.0),
            );
            return None;
        };

        if !matches!(
            expression.ty,
            Type::I64 | Type::Bool | Type::F64 | Type::Unit
        ) {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!(
                    "ValueId {} type {:?} is outside scalar SSA",
                    source_id.0, expression.ty
                ),
            );
            cache.insert(source_id, None);
            return None;
        }

        let result = match expression.kind {
            FrontendExpressionKind::Bool(value) => {
                self.lower_literal(output, Type::Bool, Constant::Bool(value))
            }
            FrontendExpressionKind::I64(value) => {
                self.lower_literal(output, Type::I64, Constant::I64(value))
            }
            FrontendExpressionKind::F64Bits(value) => {
                self.lower_literal(output, Type::F64, Constant::F64Bits(value))
            }
            FrontendExpressionKind::Local(local) => self.lower_local(output, expression.ty, local),
            FrontendExpressionKind::Unary { op, operand } => self.lower_unary(
                ScalarExpressionContext {
                    block,
                    instruction,
                    source_id,
                    ty: expression.ty,
                    output,
                    cache,
                },
                op,
                operand,
            ),
            FrontendExpressionKind::Binary { op, left, right } => self.lower_binary(
                ScalarExpressionContext {
                    block,
                    instruction,
                    source_id,
                    ty: expression.ty,
                    output,
                    cache,
                },
                op,
                left,
                right,
            ),
            FrontendExpressionKind::Call {
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
            } => self.lower_call(
                block,
                instruction,
                source_id,
                expression.ty,
                callee,
                arguments,
                argument_modes,
                expected_argument_types,
                receiver_mode,
                output,
                cache,
            ),
            other => {
                self.error(
                    Some(BlockId(block)),
                    instruction,
                    format!("expression {:?} has no scalar SSA lowering", other),
                );
                None
            }
        };
        cache.insert(source_id, result);
        result
    }
}
use super::super::super::{BlockId, Constant, FrontendExpressionKind, Instruction, Type, ValueId};
use super::ScalarSsaLowerer;
use std::collections::BTreeMap;
