use super::*;

#[cfg(test)]
pub(crate) fn generate(program: &Program) -> Result<String, Vec<CodegenError>> {
    let mut g = Gen::new();
    g.run(program);
    if g.errors.is_empty() {
        Ok(g.finish())
    } else {
        Err(g.errors)
    }
}

/// AST-free C backend entry point. It accepts only verified target-independent IR
/// and concrete Drop plans; it never receives or reconstructs the source AST.
///
/// During the backend migration this entry point deliberately accepts only the
/// scalar Copy subset already represented completely in low-level SSA. Owned
/// values, FFI layouts and containers fail closed until their operations and
/// type declarations are represented in the common IR as well.
#[cfg(test)]
pub(crate) fn generate_verified_ir(
    low_level: &crate::verified_ir::ScalarLowLevelModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    crate::verified_ir::verify(low_level).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("SSA escalar no verificada: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    if !plans.is_empty() {
        return Err(vec![CodegenError {
            func: "<Drop>".into(),
            msg: "el backend C scalar Copy no admite planes Drop".into(),
        }]);
    }
    generate_low_level_verified(low_level)
}

/// C Resource consumes the typed Resource SSA and its verified low-level form.
#[cfg(test)]
pub(crate) fn generate_verified_with_resources(
    resources: &crate::resource_ir::ResourceSsaModule,
    low_level: &crate::resource_ir::ResourceLowLevelModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    generate_with_resources(resources, low_level, plans)
}

#[cfg(test)]
pub(super) fn generate_with_resources(
    resources: &crate::resource_ir::ResourceSsaModule,
    low_level: &crate::resource_ir::ResourceLowLevelModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    if let Err(errors) = crate::verified_backend::verify_resource_bundle(resources, low_level) {
        return Err(errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("IR/OwnerId no verificada: {}", error.message),
            })
            .collect());
    }

    emit_resource_module(resources, plans, low_level)
}

/// Production entry point for the canonical frontend/SSA/Resource SSA/layout/
/// Drop bundle. It prevents the CLI from pairing independently derived
/// resources or Drop plans with a different frontend module.
pub(crate) fn generate_from_verified_backend(
    backend: &crate::verified_backend::VerifiedBackendModule,
) -> Result<String, Vec<CodegenError>> {
    if let Some(scalar_ssa) = backend.scalar_ssa() {
        return generate_low_level_verified(scalar_ssa);
    }
    emit_resource_module(
        backend.resources(),
        backend.drop_plans(),
        backend.resource_low_level(),
    )
}
