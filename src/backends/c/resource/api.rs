use super::*;

#[cfg(test)]
pub fn generate(frontend: &FrontendModule, resources: &ResourceSsaModule) -> Result<String> {
    // Keep the public emitter fail-closed as well: callers must not be able to
    // bypass the capability check and obtain partially emitted C. This is an
    // AST-free backend; unsupported declarations/instructions are never
    // reconstructed from the source tree.
    if let Some(reason) = support_error(resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    // `verify(resources)` checks the IR's internal consistency, but it does not
    // prove that this exact instance came from the frontend supplied here.
    // Keep the public emitter fail-closed even when called outside
    // `codegen::generate_verified_with_resources`.
    let canonical = crate::resource_ir::lower_and_verify(frontend).map_err(|errors| {
        err(
            "<Resource SSA>",
            errors
                .into_iter()
                .map(|error| format!("{}: {}", error.function, error.message))
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    if &canonical != resources {
        return Err(err(
            "<Resource SSA>",
            "Resource SSA no corresponde exactamente al frontend suministrado",
        ));
    }
    let low_level = crate::resource_ir::lower_to_low_level(resources);
    generate_verified(&low_level)
}

/// Emit from the Resource SSA instance already bound to a private
/// `VerifiedBackendModule`. This entry point checks the IR's own invariants
/// without lowering the frontend a second time to recreate OwnerIds.
#[cfg(test)]
pub(crate) fn generate_verified(
    low_level: &crate::verified_ir::ResourceLowLevelModule,
) -> Result<String> {
    let resources = crate::resource_ir::from_low_level(low_level)
        .map_err(|message| err("<Resource low-level C>", message))?;
    if let Some(reason) = support_error(&resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    crate::resource_ir::verify(&resources).map_err(|errors| {
        err(
            "<Resource SSA>",
            errors
                .into_iter()
                .map(|e| format!("{}: {}", e.function, e.message))
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    emit_resources(&resources)
}

/// Emit from the private low-level instance held by `VerifiedBackendModule`.
/// Its constructor already verified the Resource/low-level binding, so this
/// path intentionally does not consult the embedded provenance frontend again.
pub(crate) fn generate_bound(
    low_level: &crate::verified_ir::ResourceLowLevelModule,
) -> Result<String> {
    let resources = crate::resource_ir::from_low_level(low_level)
        .map_err(|message| err("<Resource low-level C>", message))?;
    if let Some(reason) = support_error(&resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    emit_resources(&resources)
}
