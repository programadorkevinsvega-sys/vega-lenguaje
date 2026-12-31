use super::*;
use crate::frontend_model::{FrontendFunction, FrontendModule, FrontendTypeLayout};
use std::collections::BTreeSet;

mod blocks;
mod metadata;
mod values;

use metadata::module_metadata;

struct LoweringState<'a> {
    function: &'a FrontendFunction,
    function_index: usize,
    owner_model: &'a crate::owner_model::OwnerFunction,
    emitted: BTreeSet<crate::frontend_model::ValueId>,
}

fn lower_function(
    function: &FrontendFunction,
    function_index: usize,
    layouts: &[FrontendTypeLayout],
    external_calls: &[String],
) -> Result<ResourceSsaFunction, String> {
    let owner_function_index = u32::try_from(function_index).map_err(|_| {
        "demasiadas funciones para el espacio de identidades de propietarios".to_string()
    })?;
    let owner_model = crate::owner_model::lower_function_for_resource(
        function,
        owner_function_index,
        layouts,
        external_calls,
    )?;
    // A frontend ValueId is one SSA definition even when several CFG blocks
    // consume it (notably loop conditions and branch joins).
    let mut state = LoweringState {
        function,
        function_index,
        owner_model: &owner_model,
        emitted: BTreeSet::new(),
    };
    let mut blocks = Vec::with_capacity(function.ownership_cfg.blocks.len());
    for block in &function.ownership_cfg.blocks {
        blocks.push(blocks::lower_block(block, &mut state)?);
    }
    Ok(ResourceSsaFunction {
        name: function.name.clone(),
        params: function.params.clone(),
        generic_params: function.generic_params.clone(),
        generic_bounds: function.generic_bounds.clone(),
        attributes: function.attributes.clone(),
        is_async: function.is_async,
        return_type: function.return_type.clone(),
        return_origin: function.return_origin.clone(),
        owner_model,
        locals: function
            .locals
            .iter()
            .map(|local| (local.id, local.ty.clone(), local.parameter))
            .collect(),
        values: function
            .expressions
            .iter()
            .map(ResourceValue::from_frontend)
            .collect(),
        temporary_values: function.temporary_values.clone(),
        blocks,
        entry: function.ownership_cfg.entry,
    })
}

pub(crate) fn lower(module: &FrontendModule) -> Result<ResourceSsaModule, Vec<ResourceIrError>> {
    let mut functions = Vec::with_capacity(module.functions.len());
    let mut errors = Vec::new();
    for (index, function) in module.functions.iter().enumerate() {
        match lower_function(function, index, &module.layouts, &module.external_calls) {
            Ok(lowered) => functions.push(lowered),
            Err(message) => errors.push(ResourceIrError {
                function: function.name.clone(),
                message,
            }),
        }
    }
    if errors.is_empty() {
        Ok(ResourceSsaModule {
            functions,
            metadata: module_metadata(module),
        })
    } else {
        Err(errors)
    }
}
