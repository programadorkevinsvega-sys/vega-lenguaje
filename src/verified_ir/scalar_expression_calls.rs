use super::super::super::super::{
    BlockId, FrontendCallable, Instruction, InstructionKind, ParamMode, Type, ValueId,
};
use super::super::ScalarSsaLowerer;
use std::collections::BTreeMap;

struct ScalarCall {
    block: u32,
    instruction: Option<usize>,
    source_id: ValueId,
    ty: Type,
    callee: FrontendCallable,
    arguments: Vec<ValueId>,
    argument_modes: Vec<ParamMode>,
    expected_argument_types: Vec<Type>,
    receiver_mode: Option<ParamMode>,
}

impl<'a> ScalarSsaLowerer<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lower_call(
        &mut self,
        block: u32,
        instruction: Option<usize>,
        source_id: ValueId,
        ty: Type,
        callee: FrontendCallable,
        arguments: Vec<ValueId>,
        argument_modes: Vec<ParamMode>,
        expected_argument_types: Vec<Type>,
        receiver_mode: Option<ParamMode>,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) -> Option<ValueId> {
        if matches!(&callee, FrontendCallable::Method { .. }) {
            return self.lower_wrapping_method(
                ScalarCall {
                    block,
                    instruction,
                    source_id,
                    ty,
                    callee,
                    arguments,
                    argument_modes,
                    expected_argument_types,
                    receiver_mode,
                },
                output,
                cache,
            );
        }
        if receiver_mode.is_some()
            || arguments.len() != argument_modes.len()
            || arguments.len() != expected_argument_types.len()
            || argument_modes.iter().any(|mode| *mode != ParamMode::Read)
        {
            self.error(
                Some(BlockId(block)),
                instruction,
                "call is not a direct read-only scalar call",
            );
            cache.insert(source_id, None);
            return None;
        }
        let FrontendCallable::Named(name) = callee else {
            self.error(
                Some(BlockId(block)),
                instruction,
                "indirect/method calls need dedicated low-level call metadata",
            );
            cache.insert(source_id, None);
            return None;
        };
        let mut args = Vec::with_capacity(arguments.len());
        for (argument, expected) in arguments.into_iter().zip(expected_argument_types) {
            let Some(lowered) = self.lower_expression(block, instruction, argument, output, cache)
            else {
                cache.insert(source_id, None);
                return None;
            };
            if expected != Type::AnyRead && self.value_types.get(&lowered) != Some(&expected) {
                self.error(
                    Some(BlockId(block)),
                    instruction,
                    format!(
                        "argument type mismatch in call '{}': expected {:?}, got {:?}",
                        name,
                        expected,
                        self.value_types.get(&lowered)
                    ),
                );
                cache.insert(source_id, None);
                return None;
            }
            args.push(lowered);
        }
        if name == "print" {
            if ty != Type::Unit
                || args.len() != 1
                || !matches!(self.value_types.get(&args[0]), Some(Type::I64 | Type::Bool))
            {
                self.error(
                    Some(BlockId(block)),
                    instruction,
                    "print requires one Int/Bool argument and Unit result",
                );
                cache.insert(source_id, None);
                return None;
            }
            output.push(Instruction {
                result: None,
                kind: InstructionKind::Print { value: args[0] },
            });
            None
        } else if ty == Type::Unit {
            output.push(Instruction {
                result: None,
                kind: InstructionKind::Call { callee: name, args },
            });
            None
        } else {
            self.emit_value(output, ty, InstructionKind::Call { callee: name, args })
        }
    }

    fn lower_wrapping_method(
        &mut self,
        call: ScalarCall,
        output: &mut Vec<Instruction>,
        cache: &mut BTreeMap<ValueId, Option<ValueId>>,
    ) -> Option<ValueId> {
        let ScalarCall {
            block,
            instruction,
            source_id,
            ty,
            callee,
            arguments,
            argument_modes,
            expected_argument_types,
            receiver_mode,
        } = call;
        let FrontendCallable::Method { receiver, name } = callee else {
            unreachable!("the caller only routes methods through this helper");
        };
        let valid_signature = receiver_mode == Some(ParamMode::Read)
            && ty == Type::I64
            && arguments.len() == argument_modes.len()
            && arguments.len() == expected_argument_types.len()
            && argument_modes.iter().all(|mode| *mode == ParamMode::Read)
            && expected_argument_types.iter().all(|ty| *ty == Type::I64);
        let operation = match name.as_str() {
            "wrapping_add" => Some((Some(crate::verified_ir::BinaryOp::Add), 1)),
            "wrapping_sub" => Some((Some(crate::verified_ir::BinaryOp::Subtract), 1)),
            "wrapping_mul" => Some((Some(crate::verified_ir::BinaryOp::Multiply), 1)),
            "wrapping_neg" => Some((None, 0)),
            _ => None,
        };
        let Some((binary_op, arity)) = operation else {
            self.error(
                Some(BlockId(block)),
                instruction,
                "method call is outside scalar SSA",
            );
            cache.insert(source_id, None);
            return None;
        };
        if !valid_signature || arguments.len() != arity {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!("invalid signature for Int::{name} in scalar SSA"),
            );
            cache.insert(source_id, None);
            return None;
        }
        let Some(receiver) = self.lower_expression(block, instruction, receiver, output, cache)
        else {
            cache.insert(source_id, None);
            return None;
        };
        if self.value_types.get(&receiver) != Some(&Type::I64) {
            self.error(
                Some(BlockId(block)),
                instruction,
                format!("Int::{name} receiver must be Int"),
            );
            cache.insert(source_id, None);
            return None;
        }
        if let Some(op) = binary_op {
            let Some(argument) =
                self.lower_expression(block, instruction, arguments[0], output, cache)
            else {
                cache.insert(source_id, None);
                return None;
            };
            if self.value_types.get(&argument) != Some(&Type::I64) {
                self.error(
                    Some(BlockId(block)),
                    instruction,
                    format!("Int::{name} argument must be Int"),
                );
                cache.insert(source_id, None);
                return None;
            }
            self.emit_value(
                output,
                Type::I64,
                InstructionKind::Binary {
                    op,
                    left: receiver,
                    right: argument,
                    semantics: crate::verified_ir::BinarySemantics::Integer {
                        overflow: crate::verified_ir::OverflowMode::Wrapping,
                    },
                },
            )
        } else {
            self.emit_value(
                output,
                Type::I64,
                InstructionKind::Unary {
                    op: crate::verified_ir::UnaryOp::Negate,
                    operand: receiver,
                    integer_overflow: Some(crate::verified_ir::OverflowMode::Wrapping),
                },
            )
        }
    }
}
