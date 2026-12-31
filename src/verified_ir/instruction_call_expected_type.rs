pub(super) fn instruction_call_expected_type(
    context: &FunctionContext<'_>,
    block: BlockId,
    index: usize,
    callee: &str,
    args: &[ValueId],
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<Type> {
    match context.signatures.get(callee) {
        Some(signature) => {
            if args.len() != signature.params.len() {
                diagnostics.push(Diagnostic::at(
                    context.function,
                    block,
                    Some(index),
                    format!(
                        "llamada a '{}' con {} argumentos; se esperaban {}",
                        callee,
                        args.len(),
                        signature.params.len()
                    ),
                ));
            }
            for (argument, (parameter_type, mode)) in args.iter().zip(&signature.params) {
                let actual = value_type(context, *argument);
                let valid = match (mode, parameter_type, actual) {
                    (ParamMode::Read, ty, Some(actual)) if ty.is_copy() => actual == ty,
                    _ => false,
                };
                if !valid {
                    diagnostics.push(Diagnostic::at(
                        context.function,
                        block,
                        Some(index),
                        format!(
                            "argumento {:?} incompatible con parámetro {:?} {:?} de '{}'",
                            actual, mode, parameter_type, callee
                        ),
                    ));
                }
            }
            if signature.return_type == Type::Unit {
                None
            } else {
                Some(signature.return_type.clone())
            }
        }
        None => {
            diagnostics.push(Diagnostic::at(
                context.function,
                block,
                Some(index),
                format!("llamada a '{}' sin firma verificada", callee),
            ));
            None
        }
    }
}
use super::super::super::super::low_verifier_models::FunctionContext;
use super::super::super::super::{BlockId, Diagnostic, ParamMode, Type, ValueId};
use crate::verified_ir::value_instruction_support::value_type;
