use crate::frontend_model::FrontendFunction;
use crate::resource_ir::{ResourceIrError, ResourceSsaFunction};

pub(super) fn verify(
    source: &FrontendFunction,
    lowered: &ResourceSsaFunction,
    function_index: usize,
    errors: &mut Vec<ResourceIrError>,
) {
    if source.params != lowered.params
        || source.generic_params != lowered.generic_params
        || source.generic_bounds != lowered.generic_bounds
        || source.attributes != lowered.attributes
        || source.is_async != lowered.is_async
        || source.return_type != lowered.return_type
        || source.return_origin != lowered.return_origin
        || source.temporary_values != lowered.temporary_values
        || source.ownership_cfg.entry != lowered.entry
    {
        errors.push(ResourceIrError {
            function: source.name.clone(),
            message: "firma o identidad de función no preservada en Resource SSA".into(),
        });
    }

    if source.locals.len() != lowered.locals.len()
        || source
            .locals
            .iter()
            .zip(&lowered.locals)
            .any(|(source, lowered)| {
                source.id != lowered.0 || source.ty != lowered.1 || source.parameter != lowered.2
            })
    {
        errors.push(ResourceIrError {
            function: source.name.clone(),
            message: "identidad LocalId o tipo de binding no preservado en Resource SSA".into(),
        });
    }

    if source.expressions.len() != lowered.values.len()
        || source
            .expressions
            .iter()
            .zip(&lowered.values)
            .any(|(source, lowered)| !super::values::matches(source, lowered))
    {
        errors.push(ResourceIrError {
            function: source.name.clone(),
            message: "identidad, tipo, acceso u operación ValueId no preservado en Resource SSA"
                .into(),
        });
    }

    if source.ownership_cfg.blocks.len() != lowered.blocks.len() {
        errors.push(ResourceIrError {
            function: source.name.clone(),
            message: "cantidad de bloques Resource SSA no coincide con el Ownership CFG".into(),
        });
    }
    for (source_block, resource_block) in source.ownership_cfg.blocks.iter().zip(&lowered.blocks) {
        super::blocks::verify(source, source_block, resource_block, errors);
    }
    super::owners::verify(source, lowered, function_index, errors);
}
