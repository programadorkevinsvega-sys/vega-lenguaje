use super::location_helpers::{is_owned_value, location_for_value};
use super::lower_collect::{
    collect_definitions_and_init_owners, collect_owner_local_refs, collect_tracking,
};
use super::lower_owner_blocks::lower_owner_blocks;
use super::lower_owner_finalize::finalize_owner_blocks;
use super::model::{OwnerFunction, OwnerOrigin, OwnerValueBinding};
use crate::verified_ir::{FrontendFunction, FrontendTypeLayout};

pub(in crate::owner_model) fn lower_function(
    function: &FrontendFunction,
    function_index: u32,
    layouts: &[FrontendTypeLayout],
    external_calls: &[String],
) -> Result<OwnerFunction, String> {
    let (mut definitions, init_owners, next_owner_index) =
        collect_definitions_and_init_owners(function, function_index)?;
    let _ = collect_owner_local_refs(function, function_index, &mut definitions, next_owner_index)?;
    let (tracked_locations, tracked_loans) = collect_tracking(function, layouts, &definitions)?;

    let mut blocks = lower_owner_blocks(
        function,
        function_index,
        layouts,
        &init_owners,
        &tracked_locations,
        &tracked_loans,
        &definitions,
    )?;

    finalize_owner_blocks(function, function_index, &tracked_locations, &mut blocks)?;

    let value_bindings = function
        .expressions
        .iter()
        .filter(|item| is_owned_value(function, item.id))
        .map(|item| {
            let location = location_for_value(function, item.id)?;
            let owner = definitions.iter().find_map(|definition| {
                let value = match &definition.origin {
                    OwnerOrigin::SsaValue { value } | OwnerOrigin::Field { value, .. } => {
                        Some(*value)
                    }
                    _ => None,
                };
                (value == Some(item.id)).then_some(definition.id)
            });
            Ok(OwnerValueBinding {
                value: item.id,
                ty: item.ty.clone(),
                location,
                owner,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    Ok(OwnerFunction {
        name: function.name.clone(),
        function_index,
        return_type: function.return_type.clone(),
        parameters: function
            .params
            .iter()
            .filter_map(|parameter| {
                function
                    .locals
                    .get(parameter.local.0 as usize)
                    .map(|local| (parameter.local, parameter.mode, local.ty.clone()))
            })
            .collect(),
        temporary_values: function.temporary_values.clone(),
        value_bindings,
        definitions,
        tracked_locations: tracked_locations.into_iter().collect(),
        tracked_loans: tracked_loans.into_iter().collect(),
        external_calls: external_calls.to_vec(),
        blocks,
        entry: function.ownership_cfg.entry,
    })
}
