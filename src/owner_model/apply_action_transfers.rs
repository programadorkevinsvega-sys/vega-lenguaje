use std::collections::{BTreeMap, BTreeSet};

use super::{
    drop_location, is_descendant, rebase_descendants, refine_owner_on_variant_branch,
    take_owner_with_definitions, transfer_descendants, FlowState, OwnerAction, OwnerDefinition,
    OwnerId, OwnerIdentityRegistry, OwnerLocation, OwnerState,
};
use crate::ownership_cfg::LoanId;
use crate::verified_ir::{LocalId, ValueId};

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_action_transfers(
    action: &OwnerAction,
    state: &mut FlowState,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    _tracked_locations: &BTreeSet<OwnerLocation>,
    _tracked_loans: &BTreeSet<LoanId>,
    temporary_values: &[(ValueId, LocalId)],
    identities: &mut OwnerIdentityRegistry,
) -> Result<(), String> {
    match action {
        OwnerAction::Bind {
            source,
            destination,
        } => {
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("Bind {source:?} -> {destination:?}: {error}"))?;
            if state.locations.contains_key(destination) {
                return Err(format!(
                    "Bind sobrescribe propietario vivo en {destination:?}"
                ));
            }
            rebase_descendants(state, source, destination)?;
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
            Ok(())
        }
        OwnerAction::Replace {
            source,
            destination,
        } => {
            if source == destination {
                return Ok(());
            }
            let owner =
                take_owner_with_definitions(state, source, definitions, temporary_values)
                    .map_err(|error| format!("Replace {source:?} -> {destination:?}: {error}"))?;
            if state.locations.contains_key(destination) {
                drop_location(state, destination, false)
                    .map_err(|error| format!("Replace no pudo destruir el propietario anterior de {destination:?}: {error}"))?;
            }
            if state.locations.contains_key(destination) {
                return Err(format!(
                    "Replace dejó vivo el propietario anterior de {destination:?}"
                ));
            }
            rebase_descendants(state, source, destination)?;
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
            Ok(())
        }
        OwnerAction::TransferCall { source, .. } => {
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("TransferCall {source:?}: {error}"))?;
            transfer_descendants(state, source, OwnerState::Transferred);
            state.states.insert(owner, OwnerState::Transferred);
            Ok(())
        }
        OwnerAction::Return { source, .. } => {
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("Return {source:?}: {error}"))?;
            transfer_descendants(state, source, OwnerState::Returned);
            state.states.insert(owner, OwnerState::Returned);
            Ok(())
        }
        OwnerAction::Propagate { source, .. } => {
            refine_owner_on_variant_branch(state, source);
            if state.locations.contains_key(source) || state.transit.contains_key(source) {
                let owner =
                    take_owner_with_definitions(state, source, definitions, temporary_values)
                        .map_err(|error| format!("Propagate {source:?}: {error}"))?;
                transfer_descendants(state, source, OwnerState::Returned);
                state.states.insert(owner, OwnerState::Returned);
            } else {
                let has_payload = state
                    .locations
                    .keys()
                    .chain(state.transit.keys())
                    .any(|location| is_descendant(location, source));
                if has_payload {
                    transfer_descendants(state, source, OwnerState::Returned);
                }
            }
            Ok(())
        }
        OwnerAction::UnwrapTry {
            source,
            result,
            payload_type,
        } => {
            refine_owner_on_variant_branch(state, source);
            let parent_is_active_elsewhere = definitions.values().any(|definition| {
                definition.location == *source
                    && state
                        .locations
                        .values()
                        .chain(state.transit.values())
                        .any(|owner| *owner == definition.id)
            });
            if !state.locations.contains_key(source)
                && !state.transit.contains_key(source)
                && !parent_is_active_elsewhere
            {
                return Err(format!(
                    "UnwrapTry no tiene un propietario padre activo en {source:?}"
                ));
            }
            let parent = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("UnwrapTry {source:?}: {error}"))?;
            let payload_location = OwnerLocation::VariantField {
                base: Box::new(source.clone()),
                variant: "Ok".into(),
                index: 0,
            };
            let payload_owner = state
                .locations
                .remove(&payload_location)
                .or_else(|| state.transit.remove(&payload_location));
            if payload_type.is_resource() {
                let payload_owner = match payload_owner {
                    Some(owner) => {
                        identities.verify_type(owner, payload_type)?;
                        owner
                    }
                    None => identities.projection(parent, "Ok", 0, payload_type)?,
                };
                if state.locations.contains_key(result) {
                    return Err(format!("UnwrapTry sobrescribe propietario en {result:?}"));
                }
                rebase_descendants(state, &payload_location, result)?;
                state.locations.insert(result.clone(), payload_owner);
                state.states.insert(payload_owner, OwnerState::Valid);
            } else if let Some(payload_owner) = payload_owner {
                state.states.insert(payload_owner, OwnerState::Destroyed);
                transfer_descendants(state, &payload_location, OwnerState::Destroyed);
            }
            state.states.insert(parent, OwnerState::Destroyed);
            transfer_descendants(state, source, OwnerState::Destroyed);
            Ok(())
        }
        _ => Ok(()),
    }
}
