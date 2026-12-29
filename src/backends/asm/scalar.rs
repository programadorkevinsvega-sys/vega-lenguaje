//! Backend x86-64 System V/Linux. Emite GNU assembler AT&T directamente
//! desde la IR tipada; nunca genera ni analiza código C.
pub(crate) const ARG_REGS: [&str; 6] = ["%rdi", "%rsi", "%rdx", "%rcx", "%r8", "%r9"];

pub(crate) fn symbol(name: &str) -> String {
    if name == "main" {
        return "main".into();
    }
    let suffix = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect::<String>();
    format!("vega_{suffix}")
}

fn offset(slot: usize) -> isize {
    -8 * (slot as isize + 1)
}

/// Emite ensamblador desde la IR low-level CFG/SSA verificada para escalares;
/// conserva rutas verificadas separadas para recursos que aún no bajan a ella.
/// Backend entry point that receives the same concrete Drop plans as C.
/// x86-64 ASM currently implements only scalar Copy values, so any owner plan
/// is rejected rather than bypassing verified destruction semantics.
#[cfg(test)]
pub fn generate_verified_with_drop_plans(
    module: &crate::verified_ir::Module,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<String>> {
    let frontend = module
        .frontend
        .as_ref()
        .ok_or_else(|| vec!["backend ASM requiere la IR frontend verificada".into()])?;
    let resources = crate::resource_ir::lower_and_verify(frontend).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<_>>()
    })?;
    generate_verified_with_resources(module, &resources, drop_plans)
}

/// ASM consumes the same canonical Resource SSA and rejects owner identities
/// until its native owner/Drop lowering is implemented.
#[cfg(test)]
pub fn generate_verified_with_resources(
    module: &crate::verified_ir::Module,
    resources: &crate::resource_ir::ResourceSsaModule,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
) -> Result<String, Vec<String>> {
    generate_with_resources(module, resources, drop_plans, true)
}

fn generate_with_resources(
    module: &crate::verified_ir::Module,
    resources: &crate::resource_ir::ResourceSsaModule,
    drop_plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
    verify_binding: bool,
) -> Result<String, Vec<String>> {
    let metadata = &resources.metadata;
    {
        if metadata.declarations.iter().any(|declaration| {
            declaration.kind == crate::resource_ir::ResourceDeclarationKind::Extern
        }) {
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
    }
    let binding_errors = if verify_binding {
        crate::verified_ir::verify_with_resources(module, resources)
    } else {
        crate::verified_ir::verify(module).and_then(|()| {
            crate::resource_ir::verify(resources).map_err(|errors| {
                errors
                    .into_iter()
                    .map(|error| crate::verified_ir::Diagnostic {
                        function: error.function,
                        block: None,
                        instruction: None,
                        message: format!("Resource SSA inválida: {}", error.message),
                    })
                    .collect()
            })
        })
    };
    binding_errors.map_err(|errors| {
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
    let lowered_for_emission;
    let low_level = if let Some(low_level) = module.resource_low_level.as_ref() {
        low_level
    } else {
        lowered_for_emission = crate::resource_ir::lower_to_low_level(resources);
        &lowered_for_emission
    };
    // Resource SSA also carries scalar evaluation/assignment instructions.
    // Their presence alone does not select the Resource runtime emitter: doing
    // so routed ordinary scalar programs to a backend that correctly requires
    // at least one owned resource representation.
    let has_resource_values = resources.functions.iter().any(|function| {
        function.values.iter().any(|value| value.ty.is_resource())
            || !function.owner_model.definitions.is_empty()
    });
    if has_resource_values || !drop_plans.is_empty() {
        return crate::asm_string_codegen::generate(low_level, drop_plans);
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
    if verify_binding {
        let lowered = crate::verified_ir::lower_scalar_frontend(module).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| {
                    format!(
                        "backend ASM: lowering SSA de '{}' falló: {}",
                        error.function, error.message
                    )
                })
                .collect::<Vec<_>>()
        })?;
        return generate_low_level_verified(&lowered);
    }
    Err(vec![
        "backend ASM: falta una SSA escalar previamente verificada; no se vuelve a bajar Module.frontend durante codegen".into(),
    ])
}

/// Production ASM entry point for the same canonical verified backend input
/// used by C. Scalar SSA and Resource SSA cannot be mixed with separately
/// lowered ownership or Drop data at this boundary.
pub fn generate_from_verified_backend(
    backend: &crate::verified_backend::VerifiedBackendModule,
) -> Result<String, Vec<String>> {
    if let Some(scalar_ssa) = backend.scalar_ssa() {
        return generate_low_level_verified(scalar_ssa);
    }
    generate_with_resources(
        backend.source(),
        backend.resources(),
        backend.drop_plans(),
        false,
    )
}

#[path = "scalar/emission.rs"]
mod emission;
#[path = "scalar/validation.rs"]
mod validation;
use emission::generate_low_level_verified;

#[cfg(test)]
#[path = "scalar/tests.rs"]
mod tests;
