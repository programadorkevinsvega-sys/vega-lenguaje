#[path = "low_level_preservation/backend.rs"]
mod backend;
#[path = "low_level_preservation/cfg.rs"]
mod cfg;
#[path = "low_level_preservation/functions.rs"]
mod functions;
#[path = "low_level_preservation/metadata.rs"]
mod metadata;
#[path = "low_level_preservation/ownership.rs"]
mod ownership;
#[path = "low_level_preservation/values.rs"]
mod values;

use super::*;

pub(super) fn backend_for(source: &str) -> VerifiedBackendModule {
    verified_backend(lower_source(source))
}

pub(super) fn rejects_low_level_change(
    backend: &VerifiedBackendModule,
    low_level: &crate::resource_ir::ResourceLowLevelModule,
    obligation: &str,
) {
    crate::resource_ir::verify(backend.resources()).expect("la Resource SSA de origen es válida");
    let errors = crate::verified_backend::verify_resource_bundle(backend.resources(), low_level)
        .expect_err("la alteración low-level debe ser rechazada");
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains(obligation)),
        "obligación {obligation:?}; diagnósticos: {errors:#?}"
    );
}
