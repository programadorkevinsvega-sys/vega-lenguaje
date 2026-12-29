/// Lowers only the scalar Copy subset of the already-verified frontend into
/// the common block/SSA IR. Unsupported ownership or control-flow operations
/// fail closed; callers must not silently fall back to an AST backend.
pub fn lower_scalar_frontend(module: &Module) -> Result<Module, Vec<Diagnostic>> {
    if !module.functions.is_empty() {
        return Err(vec![Diagnostic {
            function: "<module>".into(),
            block: None,
            instruction: None,
            message: "frontend->SSA lowering does not accept pre-existing low-level functions"
                .into(),
        }]);
    }
    let Some(frontend) = module.frontend.as_ref() else {
        return Err(vec![Diagnostic {
            function: "<module>".into(),
            block: None,
            instruction: None,
            message: "missing verified frontend module".into(),
        }]);
    };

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
        return Err(errors);
    }

    let lowered = Module {
        functions,
        frontend: module.frontend.clone(),
        resource_ssa: module.resource_ssa.clone(),
        resource_low_level: module.resource_low_level.clone(),
    };
    verify(&lowered)?;
    Ok(lowered)
}

include!("scalar_ssa_lowerer.rs");


