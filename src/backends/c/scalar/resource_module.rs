use super::{resource_module_emission, resource_module_validation, CodegenError};

/// Coordinates validation, verified Resource emission, and C source assembly.
pub(super) fn emit_resource_module(
    resources: &crate::resource_ir::ResourceSsaModule,
    plans: &std::collections::BTreeMap<
        crate::verified_ir::LayoutType,
        crate::drop_glue::DropGluePlan,
    >,
    low_level: &crate::resource_ir::ResourceLowLevelModule,
) -> Result<String, Vec<CodegenError>> {
    crate::verified_backend::verify_resource_bundle(resources, low_level).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| CodegenError {
                func: error.function,
                msg: format!("IR Resource/low-level no verificada: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    resource_module_validation::validate_resource_input(resources, plans)?;
    let body =
        crate::resource_c_codegen::generate_bound(resources, low_level).map_err(|error| {
            vec![CodegenError {
                func: error.function,
                msg: error.message,
            }]
        })?;
    resource_module_emission::assemble_resource_module(resources, plans, body)
}
