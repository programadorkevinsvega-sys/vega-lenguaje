/// Lowers only the scalar Copy subset of the already-verified frontend into
/// the common block/SSA IR. Unsupported ownership or control-flow operations
/// fail closed; callers must not silently fall back to an AST backend.
#[cfg(test)]
pub(crate) fn lower_scalar_frontend(
    frontend: &FrontendModule,
) -> Result<ScalarLowLevelModule, Vec<Diagnostic>> {
    match lower_scalar_frontend_if_applicable(frontend)? {
        ScalarLoweringOutcome::Available(module) => Ok(module),
        ScalarLoweringOutcome::Unsupported(errors) => Err(errors),
    }
}

pub(crate) fn lower_scalar_frontend_if_applicable(
    frontend: &FrontendModule,
) -> Result<ScalarLoweringOutcome, Vec<Diagnostic>> {
    let mut functions = Vec::with_capacity(frontend.functions.len());
    let mut errors = Vec::new();
    for source in &frontend.functions {
        match ScalarSsaLowerer::new(source).lower() {
            Ok(function) => functions.push(function),
            Err(mut function_errors) => errors.append(&mut function_errors),
        }
    }
    if !errors.is_empty() {
        errors.sort_by(|left, right| {
            (&left.function, left.block, left.instruction, &left.message).cmp(&(
                &right.function,
                right.block,
                right.instruction,
                &right.message,
            ))
        });
        errors.dedup();
        return Ok(ScalarLoweringOutcome::Unsupported(errors));
    }

    let lowered = ScalarLowLevelModule { functions };
    verify(&lowered)?;
    Ok(ScalarLoweringOutcome::Available(lowered))
}

pub(crate) enum ScalarLoweringOutcome {
    Available(ScalarLowLevelModule),
    Unsupported(Vec<Diagnostic>),
}

#[path = "scalar_ssa_lowerer.rs"]
mod scalar_ssa_lowerer;
use scalar_ssa_lowerer::ScalarSsaLowerer;

use super::{verify, Diagnostic, FrontendModule, ScalarLowLevelModule};
