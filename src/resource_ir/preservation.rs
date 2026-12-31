mod blocks;
mod function;
mod low_level;
mod materializations;
mod metadata;
mod owners;
mod values;

pub(crate) use low_level::verify as verify_resource_low_level_relation;

use crate::frontend_model::FrontendModule;
use crate::resource_ir::{ResourceIrError, ResourceSsaModule};

pub(crate) fn verify_frontend_relation(
    frontend: &FrontendModule,
    resources: &ResourceSsaModule,
) -> Result<(), Vec<ResourceIrError>> {
    let mut errors = Vec::new();
    metadata::verify(frontend, resources, &mut errors);
    if frontend.functions.len() != resources.functions.len() {
        errors.push(ResourceIrError {
            function: "<módulo>".into(),
            message: format!(
                "cantidad de funciones Resource SSA {} no coincide con frontend {}",
                resources.functions.len(),
                frontend.functions.len()
            ),
        });
    }
    for (index, (source, lowered)) in frontend
        .functions
        .iter()
        .zip(&resources.functions)
        .enumerate()
    {
        if source.name != lowered.name {
            errors.push(ResourceIrError {
                function: source.name.clone(),
                message: format!(
                    "identidad de función Resource SSA en índice {index} no coincide: '{}'",
                    lowered.name
                ),
            });
            continue;
        }
        function::verify(source, lowered, index, &mut errors);
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
