use crate::{
    resource_ir::ResourceSsaModule,
    verified_ir::{Diagnostic, FrontendModule},
};

pub(crate) fn attach_runtime_instances(
    frontend: &mut FrontendModule,
    resources: &mut ResourceSsaModule,
) -> Result<(), Vec<Diagnostic>> {
    crate::verified_ir::verify_frontend(frontend)?;
    crate::resource_ir::verify(resources).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;
    crate::resource_ir::verify_frontend_relation(frontend, resources).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA no preserva el frontend: {}", error.message),
            })
            .collect::<Vec<_>>()
    })?;

    let target = crate::drop_glue::TargetDataLayout::x86_64_sysv();
    let drop_plans = crate::drop_glue::build_resource_module_drop_plans(resources, &target)
        .map_err(|errors| {
            errors
                .into_iter()
                .map(|message| Diagnostic {
                    function: "<Drop/layout>".into(),
                    block: None,
                    instruction: None,
                    message,
                })
                .collect::<Vec<_>>()
        })?;
    let instances = crate::monomorphize::build_runtime_instances(
        &frontend.specializations,
        frontend,
        &drop_plans,
        &target,
    )
    .map_err(|errors| {
        errors
            .into_iter()
            .map(|message| Diagnostic {
                function: "<monomorphization>".into(),
                block: None,
                instruction: None,
                message,
            })
            .collect::<Vec<_>>()
    })?;

    frontend.monomorphized_instances = instances.clone();
    resources.metadata.monomorphized_instances = instances;
    crate::verified_ir::verify_frontend(frontend)?;
    crate::resource_ir::verify(resources).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| Diagnostic {
                function: error.function,
                block: None,
                instruction: None,
                message: format!("Resource SSA tras especialización: {}", error.message),
            })
            .collect()
    })
}
