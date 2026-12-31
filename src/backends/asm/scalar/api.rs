use super::generate_low_level_verified;

/// Emits verified scalar SSA for the current x86-64 System V subset.
#[cfg(test)]
pub(crate) fn generate_verified_with_drop_plans(
    low_level: &crate::verified_ir::ScalarLowLevelModule,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<String>> {
    if !drop_plans.is_empty() {
        return Err(vec!["backend ASM scalar Copy no admite planes Drop".into()]);
    }
    crate::verified_ir::verify(low_level).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| format!("backend ASM: SSA escalar no verificada: {}", error.message))
            .collect::<Vec<_>>()
    })?;
    generate_low_level_verified(low_level)
}

/// Consumes canonical Resource SSA and its verified low-level representation.
#[cfg(test)]
pub(crate) fn generate_verified_with_resources(
    resources: &crate::resource_ir::ResourceSsaModule,
    low_level: &crate::resource_ir::ResourceLowLevelModule,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<String>> {
    generate_with_resources(resources, low_level, drop_plans)
}

pub(super) fn generate_with_resources(
    resources: &crate::resource_ir::ResourceSsaModule,
    low_level: &crate::resource_ir::ResourceLowLevelModule,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<String>> {
    let metadata = &resources.metadata;
    if metadata
        .declarations
        .iter()
        .any(|declaration| declaration.kind == crate::resource_ir::ResourceDeclarationKind::Extern)
    {
        return Err(vec![
            "backend ASM: no se admite FFI ni bloques extern en esta etapa".into(),
        ]);
    }
    if metadata.declarations.iter().any(|declaration| {
        !matches!(
            declaration.kind,
            crate::resource_ir::ResourceDeclarationKind::Struct
                | crate::resource_ir::ResourceDeclarationKind::Impl
        )
    }) {
        return Err(metadata
            .declarations
            .iter()
            .filter(|declaration| {
                !matches!(
                    declaration.kind,
                    crate::resource_ir::ResourceDeclarationKind::Struct
                        | crate::resource_ir::ResourceDeclarationKind::Impl
                )
            })
            .map(|declaration| {
                format!(
                    "backend ASM: {:?} '{}' todavía no tiene representación en la IR scalar SSA",
                    declaration.kind, declaration.name
                )
            })
            .collect());
    }
    if !metadata.borrow_contracts.is_empty() {
        return Err(vec![
            "backend ASM: los contratos de retorno prestado requieren metadatos de préstamo low-level".into(),
        ]);
    }

    crate::verified_backend::verify_resource_bundle(resources, low_level).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| {
                format!(
                    "backend ASM: IR/OwnerId no verificada en '{}': {}",
                    error.function, error.message
                )
            })
            .collect::<Vec<_>>()
    })?;

    let has_resource_values = resources.functions.iter().any(|function| {
        function.values.iter().any(|value| value.ty.is_resource())
            || !function.owner_model.definitions.is_empty()
    });
    if has_resource_values || !drop_plans.is_empty() {
        return crate::asm_string_codegen::generate(resources, low_level, drop_plans);
    }
    if resources
        .functions
        .iter()
        .any(|function| !function.owner_model.definitions.is_empty())
    {
        return Err(vec![
            "backend ASM: no implementado: Resource SSA contiene OwnerId que aún no tienen lowering nativo; se rechaza sin reconstruir identidades".into()
        ]);
    }
    if !drop_plans.is_empty() {
        let roots = drop_plans
            .keys()
            .map(|root| format!("{root:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(vec![format!(
            "backend ASM: no puede bajar Drop glue propietario; planes requeridos: {roots}"
        )]);
    }
    Err(vec![
        "backend ASM: falta una SSA escalar previamente verificada; no hay lowering scalar desde Resource SSA".into(),
    ])
}

/// Production entry point for the canonical verified backend input.
pub(crate) fn generate_from_verified_backend(
    backend: &crate::verified_backend::VerifiedBackendModule,
) -> Result<String, Vec<String>> {
    if let Some(scalar_ssa) = backend.scalar_ssa() {
        return generate_low_level_verified(scalar_ssa);
    }
    generate_with_resources(
        backend.resources(),
        backend.resource_low_level(),
        backend.drop_plans(),
    )
}
