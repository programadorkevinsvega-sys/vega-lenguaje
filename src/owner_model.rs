//! Explicit owner identities and ownership-boundary model for Resource SSA.
//!
//! LocalId is a storage slot, not an owner identity. This module assigns stable
//! symbolic identities to owned SSA values and parameters, then records every
//! bind, replacement, call transfer, return, field store, wrapper store,
//! borrow and destruction in the same CFG as Resource SSA.

mod model;
pub(crate) use model::{
    OwnerAction, OwnerBlock, OwnerDefinition, OwnerFunction, OwnerId, OwnerIdentityKind,
    OwnerLocation, OwnerModelError, OwnerOrigin, OwnerState,
};
#[cfg(test)]
pub(crate) use model::{OwnerModule, OwnerValueBinding};
mod identity;
use self::identity::OwnerIdentityRegistry;
mod location_helpers;
use location_helpers::{
    checked_index, checked_payload_index, expr, is_materialized_expression, is_owned_value,
    location_for_consumed_value, location_for_place, location_for_value, owner_id,
    value_definition,
};
mod aggregate_helpers;
use aggregate_helpers::{append_aggregate_payload_actions, callee_name, type_head};
mod layout_helpers;
use layout_helpers::variant_payload_types;

mod deferred_helpers;
use deferred_helpers::collect_block_deferred_transfers;

mod lower_collect;
mod lower_owner_events;
mod lower_owner_operation_bindings;
use lower_owner_operation_bindings::lower_owner_operation_bindings;
mod lower_owner_operation_calls;
use lower_owner_operation_calls::lower_owner_operation_calls;
mod lower_owner_blocks;
mod lower_owner_finalize;
mod lower_owner_operation_dispatch;

mod function_lower;
pub(in crate::owner_model) use function_lower::lower_function;

mod flow_state_join;
use flow_state_join::{join_states, successors, take_owner, FlowState};

mod location_rebase;
use location_rebase::{is_descendant, rebase_descendants, transfer_descendants};

mod flow_actions;
use flow_actions::{drop_location, refine_owner_on_variant_branch, take_owner_with_definitions};

mod action_dispatch;
mod apply_action_fields;
mod apply_action_loans;
mod apply_action_state;
mod apply_action_transfers;
pub(in crate::owner_model) use action_dispatch::apply_action;

mod resource_lower;
pub(crate) use resource_lower::lower_function_for_resource;

mod identity_kind;
use identity_kind::expected_identity_kind;

mod function_verifier;
mod function_verifier_setup;
use function_verifier::verify_function_model;

mod module_verifier;
pub(crate) use module_verifier::verify_module;

#[cfg(test)]
mod final_verifier;
#[cfg(test)]
pub(crate) use final_verifier::verify;

#[cfg(test)]
mod tests;
