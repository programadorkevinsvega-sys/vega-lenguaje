use super::*;

#[cfg(test)]
pub fn generate(program: &Program) -> Result<String, Vec<CodegenError>> {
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
pub fn generate_verified_ir(
    module: &crate::verified_ir::Module,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    let frontend = module.frontend.as_ref().ok_or_else(|| {
        vec![CodegenError {
            func: "<módulo>".into(),
            msg: "backend C requiere IR frontend verificada".into(),
        }]
    })?;
    crate::verified_ir::verify(module).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("IR no verificada: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;

    let layouts = crate::drop_glue::verify_type_layouts(&frontend.layouts).map_err(|errors| {
        errors
            .into_iter()
            .map(|message| CodegenError {
                func: "<layouts>".into(),
                msg: message,
            })
            .collect::<Vec<_>>()
    })?;
    for (root, plan) in plans {
        if plan.root != *root || !plan.is_fully_executable() {
            return Err(vec![CodegenError {
                func: "<Drop>".into(),
                msg: format!("DropGluePlan inválido o diferido para {:?}", root),
            }]);
        }
        if crate::drop_glue::layout_contains_rust_native_abi(&layouts, root) {
            return Err(vec![CodegenError {
                func: "<FFI Rust>".into(),
                msg: format!("el plan {:?} requiere Drop Rust nativo", root),
            }]);
        }
    }

    if !plans.is_empty()
        || !frontend.declarations.is_empty()
        || !frontend.borrow_contracts.is_empty()
    {
        return Err(vec![CodegenError {
            func: "<módulo>".into(),
            msg: "el backend C AST-free todavía no admite propietarios, FFI, layouts ni contratos de préstamo; se rechaza en lugar de recurrir al AST".into(),
        }]);
    }

    let low_level = crate::verified_ir::lower_scalar_frontend(module).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("lowering SSA: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    generate_low_level_verified(&low_level)
}

/// Test-only compatibility entry point. Production C generation consumes the
/// canonical verified Resource SSA; it never reconstructs ownership from AST.
#[cfg(test)]
pub fn generate_verified(
    module: &crate::verified_ir::Module,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    let frontend = module.frontend.as_ref().ok_or_else(|| {
        vec![CodegenError {
            func: "<módulo>".into(),
            msg: "backend C requiere la IR frontend verificada".into(),
        }]
    })?;
    let resources = crate::resource_ir::lower_and_verify(frontend).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("Resource SSA inválida: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    generate_verified_with_resources(module, &resources, plans)
}

/// C consumes the same canonical Resource SSA and OwnerIds verified by the frontend.
#[cfg(test)]
pub fn generate_verified_with_resources(
    module: &crate::verified_ir::Module,
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    generate_with_resources(module, resources, plans)
}

#[cfg(test)]
pub(super) fn generate_with_resources(
    module: &crate::verified_ir::Module,
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<CodegenError>> {
    if let Err(errors) = crate::verified_ir::verify_with_resources(module, resources) {
        return Err(errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("IR/OwnerId no verificada: {}", error.message),
            })
            .collect());
    }

    emit_resource_module(resources, plans, module.resource_low_level.as_ref())
}

/// Production entry point for the canonical frontend/SSA/Resource SSA/layout/
/// Drop bundle. It prevents the CLI from pairing independently derived
/// resources or Drop plans with a different frontend module.
pub fn generate_from_verified_backend(
    backend: &crate::verified_backend::VerifiedBackendModule,
) -> Result<String, Vec<CodegenError>> {
    if let Some(scalar_ssa) = backend.scalar_ssa() {
        return generate_low_level_verified(scalar_ssa);
    }
    emit_resource_module(
        backend.resources(),
        backend.drop_plans(),
        Some(backend.resource_low_level()),
    )
}
