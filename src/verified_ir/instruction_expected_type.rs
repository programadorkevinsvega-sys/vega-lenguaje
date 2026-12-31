pub(super) fn instruction_expected_type(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    instruction: &Instruction,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    match &instruction.kind {
        InstructionKind::Const { value } => Some(match value {
            Constant::Bool(_) => Type::Bool,
            Constant::I64(_) => Type::I64,
            Constant::F64Bits(_) => Type::F64,
        }),
        InstructionKind::LoadCopy { local } => match local_decl(context.function, *local) {
            Some(decl) if decl.ty.is_copy() && !decl.ty.is_reference() => Some(decl.ty.clone()),
            Some(decl) => {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!(
                        "LoadCopy requiere tipo Copy; '{}' tiene {:?}",
                        decl.name, decl.ty
                    ),
                ));
                None
            }
            None => {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!("LoadCopy referencia local inexistente {}", local.0),
                ));
                None
            }
        },
        InstructionKind::Store { local, value } => {
            let local_type = local_decl(context.function, *local).map(|decl| decl.ty.clone());
            let value_type = value_type(context, *value).cloned();
            if local_type.is_none() || value_type.is_none() {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    "Store referencia un local o valor inexistente",
                ));
            } else if local_type != value_type {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!(
                        "Store recibe {:?}, pero el local requiere {:?}",
                        value_type, local_type
                    ),
                ));
            }
            None
        }
        InstructionKind::Unary {
            op,
            operand,
            integer_overflow,
        } => {
            let operand_type = value_type(context, *operand);
            match (op, operand_type) {
                (UnaryOp::Not, Some(Type::Bool)) if integer_overflow.is_none() => Some(Type::Bool),
                (UnaryOp::Negate, Some(Type::I64)) if integer_overflow.is_some() => Some(Type::I64),
                (UnaryOp::Negate, Some(Type::F64)) if integer_overflow.is_none() => Some(Type::F64),
                _ => {
                    diagnostics.push(Diagnostic::at(
                        context.function,
                        block,
                        Some(index),
                        "operación unaria incompatible con el tipo o la política de overflow",
                    ));
                    None
                }
            }
        }
        InstructionKind::Binary {
            op,
            left,
            right,
            semantics,
        } => {
            let left_type = value_type(context, *left);
            let right_type = value_type(context, *right);
            verify_binary_type(
                context,
                block,
                index,
                BinaryCheck {
                    op: *op,
                    left: left_type,
                    right: right_type,
                    semantics: *semantics,
                },
                diagnostics,
            )
        }
        InstructionKind::Call { callee, args } => {
            instruction_call_expected_type(context, block, index, callee, args, diagnostics)
        }
        InstructionKind::Print { value } => match value_type(context, *value) {
            Some(Type::I64 | Type::Bool) => None,
            Some(other) => {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!("Print requiere Int o Bool; recibió {:?}", other),
                ));
                None
            }
            None => {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!("Print referencia ValueId inexistente {}", value.0),
                ));
                None
            }
        },
    }
}

#[path = "instruction_call_expected_type.rs"]
mod instruction_call_expected_type;
use super::super::super::low_verifier_models::FunctionContext;
use super::super::super::{BlockId, Diagnostic, InstructionKind, Type};
use super::super::value_type;
use crate::verified_ir::frontend_support_and_binary::{
    local_decl, verify_binary_type, BinaryCheck,
};
use crate::verified_ir::{Constant, Instruction, UnaryOp};
use instruction_call_expected_type::instruction_call_expected_type;
