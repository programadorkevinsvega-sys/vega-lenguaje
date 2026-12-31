use super::emit_resources;
use super::err;
use super::support_error;
use super::ResourceSsaModule;
use super::Result;
use crate::verified_ir::ResourceLowLevelModule;

#[cfg(test)]
pub(crate) fn generate(
    resources: &ResourceSsaModule,
    low_level: &ResourceLowLevelModule,
) -> Result<String> {
    generate_bound(resources, low_level)
}

/// Emit from the Resource SSA instance already bound to a private
/// `VerifiedBackendModule`. This entry point checks the IR's own invariants
/// without lowering the frontend a second time to recreate OwnerIds.
#[cfg(test)]
pub(crate) fn generate_verified(
    resources: &ResourceSsaModule,
    low_level: &crate::verified_ir::ResourceLowLevelModule,
) -> Result<String> {
    generate_bound(resources, low_level)
}

/// Emit from the canonical Resource SSA and the low-level representation
/// already bound to it at the verified backend boundary.
pub(crate) fn generate_bound(
    resources: &ResourceSsaModule,
    low_level: &ResourceLowLevelModule,
) -> Result<String> {
    crate::verified_ir::verify_with_resources(resources, low_level).map_err(|errors| {
        err(
            "<Resource low-level C>",
            errors
                .into_iter()
                .map(|error| format!("{}: {}", error.function, error.message))
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    if let Some(reason) = support_error(resources) {
        return Err(err(
            "<Resource SSA C>",
            format!("sin lowering C completo: {}", reason),
        ));
    }
    crate::resource_ir::verify(resources).map_err(|errors| {
        err(
            "<Resource SSA>",
            errors
                .into_iter()
                .map(|e| format!("{}: {}", e.function, e.message))
                .collect::<Vec<_>>()
                .join("; "),
        )
    })?;
    emit_resources(resources)
}
