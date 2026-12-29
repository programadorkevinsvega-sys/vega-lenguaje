//! Explicit owner identities and ownership-boundary model for Resource SSA.
//!
//! LocalId is a storage slot, not an owner identity. This module assigns stable
//! symbolic identities to owned SSA values and parameters, then records every
//! bind, replacement, call transfer, return, field store, wrapper store,
//! borrow and destruction in the same CFG as Resource SSA.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::ownership_cfg::{
    LoanId, OwnershipEvent, OwnershipInstruction, OwnershipOperation, OwnershipTerminator,
    PlacePath, Projection,
};
mod identity;
use self::identity::OwnerIdentityRegistry;

use crate::verified_ir::{
    FrontendCallable, FrontendExpressionKind, FrontendFunction, FrontendModule, FrontendTypeLayout,
    FrontendTypeLayoutKind, LayoutType, LocalId, ParamMode, Type, ValueId, ValueOwnership,
};

include!("owner_model/model.rs");

include!("owner_model/location_helpers.rs");

include!("owner_model/aggregate_helpers.rs");

include!("owner_model/layout_helpers.rs");

include!("owner_model/deferred_helpers.rs");

include!("owner_model/lower_collect.rs");
include!("owner_model/lower_owner_events.rs");
include!("owner_model/lower_owner_operation_bindings.rs");
include!("owner_model/lower_owner_operation_calls.rs");
include!("owner_model/lower_owner_operation_dispatch.rs");
include!("owner_model/lower_owner_blocks.rs");
include!("owner_model/lower_owner_finalize.rs");

fn lower_function(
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

include!("owner_model/module_lower.rs");

include!("owner_model/flow_state_join.rs");

include!("owner_model/location_rebase.rs");

include!("owner_model/flow_actions.rs");

include!("owner_model/apply_action_state.rs");
include!("owner_model/apply_action_loans.rs");
include!("owner_model/apply_action_transfers.rs");
include!("owner_model/apply_action_fields.rs");

#[allow(clippy::too_many_arguments)]
fn apply_action(
    _function: &OwnerFunction,
    _block: u32,
    action: &OwnerAction,
    state: &mut FlowState,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    tracked_locations: &BTreeSet<OwnerLocation>,
    tracked_loans: &BTreeSet<LoanId>,
    temporary_values: &[(ValueId, LocalId)],
    identities: &mut OwnerIdentityRegistry,
) -> Result<(), String> {
    match action {
        OwnerAction::Init { .. }
        | OwnerAction::AcquireParameter { .. }
        | OwnerAction::Materialize { .. }
        | OwnerAction::Read { .. }
        | OwnerAction::Move { .. }
        | OwnerAction::AssumeVariant { .. } => apply_action_state(
            action,
            state,
            definitions,
            tracked_locations,
            tracked_loans,
            temporary_values,
            identities,
        ),
        OwnerAction::Borrow { .. }
        | OwnerAction::EndBorrow { .. }
        | OwnerAction::Drop { .. }
        | OwnerAction::DropLocation { .. } => apply_action_loans(
            action,
            state,
            definitions,
            tracked_locations,
            tracked_loans,
            temporary_values,
            identities,
        ),
        OwnerAction::Bind { .. }
        | OwnerAction::Replace { .. }
        | OwnerAction::TransferCall { .. }
        | OwnerAction::Return { .. }
        | OwnerAction::Propagate { .. }
        | OwnerAction::UnwrapTry { .. } => apply_action_transfers(
            action,
            state,
            definitions,
            tracked_locations,
            tracked_loans,
            temporary_values,
            identities,
        ),
        OwnerAction::StoreField { .. } | OwnerAction::Wrap { .. } => apply_action_fields(
            action,
            state,
            definitions,
            tracked_locations,
            tracked_loans,
            temporary_values,
            identities,
        ),
    }
}

include!("owner_model/resource_lower.rs");

include!("owner_model/identity_kind.rs");

include!("owner_model/function_verifier.rs");

include!("owner_model/module_verifier.rs");

include!("owner_model/final_verifier.rs");

#[cfg(test)]
mod tests {
    include!("owner_model/tests_support.rs");
    include!("owner_model/tests_cases_1.rs");
    include!("owner_model/tests_cases_2.rs");
}
