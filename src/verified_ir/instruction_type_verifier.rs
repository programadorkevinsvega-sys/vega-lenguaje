pub(in crate::verified_ir) fn verify_instruction_types(
    context: &FunctionContext<'_>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    for block in &context.function.blocks {
        for (index, instruction) in block.instructions.iter().enumerate() {
            let expected =
                instruction_expected_type(context, block.id, index, instruction, diagnostics);
            check_result(context, block.id, index, instruction, expected, diagnostics);
        }

        match block.terminator {
            Terminator::Branch { condition, .. } => {
                if value_type(context, condition) != Some(&Type::Bool) {
                    diagnostics.push(Diagnostic::at(
                        context.function,
                        block.id,
                        None,
                        "la condición de Branch debe ser Bool",
                    ));
                }
            }
            Terminator::Return(value) => match (value, &context.function.return_type) {
                (None, Type::Unit) => {}
                (Some(value), expected) if value_type(context, value) == Some(expected) => {
                    if expected.is_reference() {
                        diagnostics.push(Diagnostic::at(
                            context.function,
                            block.id,
                            None,
                            "no se puede retornar una referencia sin procedencia 'from' verificada",
                        ));
                    }
                }
                (None, expected) => diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    format!("falta retorno de tipo {:?}", expected),
                )),
                (Some(value), expected) => diagnostics.push(Diagnostic::at(
                    context.function,
                    block.id,
                    None,
                    format!(
                        "retorno ValueId {} de tipo {:?}; la función retorna {:?}",
                        value.0,
                        value_type(context, value),
                        expected
                    ),
                )),
            },
            Terminator::Jump(_) | Terminator::Unreachable => {}
        }
    }
}

#[path = "instruction_expected_type.rs"]
mod instruction_expected_type;
use super::super::low_verifier_models::FunctionContext;
use super::super::{Diagnostic, Type};
use super::check_result;
use super::value_type;
use super::Terminator;
use instruction_expected_type::instruction_expected_type;
