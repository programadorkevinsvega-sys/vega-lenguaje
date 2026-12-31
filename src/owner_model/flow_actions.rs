use std::collections::BTreeMap;

use super::{
    is_descendant, rebase_descendants, take_owner, transfer_descendants, FlowState,
    OwnerDefinition, OwnerId, OwnerLocation, OwnerOrigin, OwnerState,
};
use crate::verified_ir::{LocalId, ValueId};

pub(super) fn take_owner_with_definitions(
    state: &mut FlowState,
    location: &OwnerLocation,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    temporary_values: &[(ValueId, LocalId)],
) -> Result<OwnerId, String> {
    let mut candidate_ids = Vec::new();
    candidate_ids.extend(
        definitions
            .values()
            .filter(|definition| definition.location == *location)
            .map(|definition| definition.id),
    );
    if let OwnerLocation::Local(local) = location {
        for (value, temporary_local) in temporary_values {
            if temporary_local == local {
                if let Some(id) = definitions.values().find_map(|definition| {
                    let matches_value = match &definition.origin {
                        OwnerOrigin::SsaValue { value: candidate }
                        | OwnerOrigin::Field {
                            value: candidate, ..
                        } => candidate == value,
                        _ => false,
                    };
                    (matches_value && definition.location == *location).then_some(definition.id)
                }) {
                    if !candidate_ids.contains(&id) {
                        candidate_ids.push(id);
                    }
                }
            }
        }
    }

    let mut active = Vec::new();
    for (actual, owner) in &state.locations {
        if candidate_ids.contains(owner) || actual == location {
            active.push((*owner, actual.clone(), false));
        }
    }
    for (actual, owner) in &state.transit {
        if candidate_ids.contains(owner) || actual == location {
            active.push((*owner, actual.clone(), true));
        }
    }
    if active.len() > 1 {
        return Err(format!(
            "identidad propietaria ambigua en {location:?}: múltiples padres activos {active:?}"
        ));
    }
    if let Some((owner, actual, in_transit)) = active.pop() {
        let removed = if in_transit {
            state.transit.remove(&actual)
        } else {
            state.locations.remove(&actual)
        };
        if removed != Some(owner) {
            return Err(format!(
                "estado de ubicación inconsistente para propietario {owner:?} en {actual:?}"
            ));
        }
        if !in_transit {
            state.states.insert(owner, OwnerState::InTransit);
        }
        state.transit.insert(location.clone(), owner);
        if actual != *location {
            rebase_descendants(state, &actual, location)?;
        }
        return take_owner(state, location);
    }

    let materializable: Vec<_> = candidate_ids
        .into_iter()
        .filter(|candidate| {
            let is_ssa_value = definitions.get(candidate).is_some_and(|definition| {
                matches!(
                    &definition.origin,
                    OwnerOrigin::SsaValue { .. } | OwnerOrigin::Field { .. }
                )
            });
            !state.states.contains_key(candidate)
                || (is_ssa_value && state.states.get(candidate) == Some(&OwnerState::Uninitialized))
        })
        .collect();
    if materializable.len() > 1 {
        return Err(format!(
            "identidad propietaria ambigua en {location:?}: varios valores SSA pueden materializarse {:?}",
            materializable
        ));
    }
    if let Some(candidate) = materializable.first().copied() {
        if state.locations.contains_key(location) || state.transit.contains_key(location) {
            return Err(format!(
                "no se puede materializar {candidate:?}: destino ocupado en {location:?}"
            ));
        }
        state.locations.insert(location.clone(), candidate);
        state.states.insert(candidate, OwnerState::Valid);
        return take_owner(state, location);
    }
    take_owner(state, location)
}

pub(super) fn refine_owner_on_variant_branch(state: &mut FlowState, location: &OwnerLocation) {
    let owner = state
        .locations
        .get(location)
        .or_else(|| state.transit.get(location))
        .copied();
    if let Some(owner) = owner {
        if state.states.get(&owner) == Some(&OwnerState::MaybeValid) {
            state.states.insert(owner, OwnerState::Valid);
        }
    }
}

pub(super) fn drop_location(
    state: &mut FlowState,
    location: &OwnerLocation,
    conditional: bool,
) -> Result<(), String> {
    if let Some(owner) = state.locations.remove(location) {
        if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
            return Err(format!("Drop de {location:?} con préstamos activos"));
        }
        state.states.insert(owner, OwnerState::Destroyed);
        transfer_descendants(state, location, OwnerState::Destroyed);
    } else if let Some(owner) = state.transit.remove(location) {
        state.states.insert(owner, OwnerState::Destroyed);
        transfer_descendants(state, location, OwnerState::Destroyed);
    } else {
        let has_children = state
            .locations
            .keys()
            .chain(state.transit.keys())
            .any(|candidate| is_descendant(candidate, location));
        if has_children {
            transfer_descendants(state, location, OwnerState::Destroyed);
        } else if !conditional {
            return Err(format!("Drop de propietario inexistente en {location:?}"));
        }
    }
    Ok(())
}
