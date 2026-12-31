use std::collections::{BTreeMap, BTreeSet};

use super::apply_action_fields::apply_action_fields;
use super::apply_action_loans::apply_action_loans;
use super::apply_action_state::apply_action_state;
use super::apply_action_transfers::apply_action_transfers;
use super::flow_state_join::FlowState;
use super::identity::OwnerIdentityRegistry;
use super::model::{OwnerAction, OwnerDefinition, OwnerFunction, OwnerId, OwnerLocation};
use crate::ownership_cfg::LoanId;
use crate::verified_ir::{LocalId, ValueId};

#[allow(clippy::too_many_arguments)]
pub(in crate::owner_model) fn apply_action(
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
