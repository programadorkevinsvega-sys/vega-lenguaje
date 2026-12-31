use crate::resource_ir::{lower_and_verify, lower_to_low_level, ResourceSsaModule};

pub(super) fn verified_resources(
    source: &str,
) -> (crate::verified_ir::FrontendModule, ResourceSsaModule) {
    let frontend = super::lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("pipeline Vega rechazó el programa: {errors:#?}"));
    let resources = lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA/OwnerModel: {errors:#?}"));
    let low_level = lower_to_low_level(&resources);
    crate::verified_backend::verify_resource_bundle(&resources, &low_level)
        .unwrap_or_else(|errors| panic!("verificación Resource low-level: {errors:#?}"));
    (frontend, resources)
}
