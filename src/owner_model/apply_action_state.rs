use std::collections::{BTreeMap, BTreeSet};

use super::{
    location_for_place, rebase_descendants, refine_owner_on_variant_branch,
    take_owner_with_definitions, transfer_descendants, FlowState, OwnerAction, OwnerDefinition,
    OwnerId, OwnerIdentityKind, OwnerIdentityRegistry, OwnerLocation, OwnerOrigin, OwnerState,
};
use crate::ownership_cfg::LoanId;
use crate::verified_ir::{LocalId, ValueId};

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_action_state(
    action: &OwnerAction,
    state: &mut FlowState,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    tracked_locations: &BTreeSet<OwnerLocation>,
    _tracked_loans: &BTreeSet<LoanId>,
    temporary_values: &[(ValueId, LocalId)],
    identities: &mut OwnerIdentityRegistry,
) -> Result<(), String> {
    match action {
        OwnerAction::Init { place, owner } => {
            // El CFG verificado ya demostró que este slot está limpio. Un Phi
            // MaybeValid puede ser el residuo de una generación anterior del
            // mismo temporal en un bucle; no representa el nuevo valor.
            let location = location_for_place(place);
            if let Some(existing) = state
                .locations
                .get(&location)
                .or_else(|| state.transit.get(&location))
                .copied()
            {
                if existing.kind == OwnerIdentityKind::Phi {
                    // Init es un evento validado por el CFG: el slot anterior
                    // ya fue movido o destruido antes de esta nueva generación.
                    state.locations.remove(&location);
                    state.transit.remove(&location);
                    state.states.insert(existing, OwnerState::Moved);
                    transfer_descendants(state, &location, OwnerState::Moved);
                }
            }
            // Init inicializa el almacenamiento local, no el valor SSA que
            // puede materializarse a continuación en la misma ubicación.
            match state.states.get(owner) {
                None | Some(OwnerState::Uninitialized) => {
                    state.states.insert(*owner, OwnerState::Uninitialized);
                }
                Some(
                    OwnerState::Moved
                    | OwnerState::Destroyed
                    | OwnerState::Transferred
                    | OwnerState::Returned
                    | OwnerState::MaybeValid,
                ) => {
                    state.states.insert(*owner, OwnerState::Uninitialized);
                }
                Some(other) => {
                    return Err(format!(
                        "Init reutiliza identidad de almacenamiento en estado {other:?}"
                    ))
                }
            }
            Ok(())
        }
        OwnerAction::AcquireParameter { owner, local } => {
            if state
                .locations
                .insert(OwnerLocation::Local(*local), *owner)
                .is_some()
            {
                return Err(format!("el parámetro own {local:?} ya tiene propietario"));
            }
            state.states.insert(*owner, OwnerState::Valid);
            Ok(())
        }
        OwnerAction::Materialize {
            owner, location, ..
        } => {
            // Un Phi ya representa la identidad dinámica del valor que ocupa
            // este slot tras una unión o una iteración; no lo reemplazamos por
            // la identidad estática de la expresión que reutiliza el temporal.
            if state
                .locations
                .get(location)
                .or_else(|| state.transit.get(location))
                .is_some_and(|existing| existing.kind == OwnerIdentityKind::Phi)
            {
                return Ok(());
            }
            let origin = definitions.get(owner).map(|definition| &definition.origin);
            match state.states.get(owner).copied() {
                Some(OwnerState::Valid | OwnerState::InTransit) => {
                    if state.locations.get(location) == Some(owner)
                        || state.transit.get(location) == Some(owner)
                    {
                        return Ok(());
                    }
                    if let Some(actual) = state.locations.iter().find_map(|(actual, existing)| {
                        (*existing == *owner).then_some(actual.clone())
                    }) {
                        if state.locations.contains_key(location)
                            || state.transit.contains_key(location)
                        {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                        state.locations.remove(&actual);
                        rebase_descendants(state, &actual, location)?;
                        state.locations.insert(location.clone(), *owner);
                    } else if let Some(actual) =
                        state.transit.iter().find_map(|(actual, existing)| {
                            (*existing == *owner).then_some(actual.clone())
                        })
                    {
                        if state.locations.contains_key(location)
                            || state.transit.contains_key(location)
                        {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                        state.transit.remove(&actual);
                        rebase_descendants(state, &actual, location)?;
                        state.locations.insert(location.clone(), *owner);
                        state.states.insert(*owner, OwnerState::Valid);
                    } else {
                        if !matches!(origin, Some(OwnerOrigin::SsaValue { .. })) {
                            return Err(format!(
                                "identidad {owner:?} válida sin ubicación verificable"
                            ));
                        }
                        if state.locations.contains_key(location)
                            || state.transit.contains_key(location)
                        {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                        state.locations.insert(location.clone(), *owner);
                        state.states.insert(*owner, OwnerState::Valid);
                    }
                }
                Some(OwnerState::MaybeValid)
                    if matches!(origin, Some(OwnerOrigin::SsaValue { .. })) =>
                {
                    if let Some(existing) = state
                        .locations
                        .get(location)
                        .or_else(|| state.transit.get(location))
                    {
                        if existing != owner {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                    } else {
                        state.locations.insert(location.clone(), *owner);
                    }
                    state.states.insert(*owner, OwnerState::Valid);
                }
                Some(OwnerState::MaybeValid) => {}
                Some(OwnerState::Uninitialized)
                    if matches!(origin, Some(OwnerOrigin::SsaValue { .. })) =>
                {
                    if let Some(existing) = state
                        .locations
                        .get(location)
                        .or_else(|| state.transit.get(location))
                    {
                        if existing != owner {
                            return Err(format!(
                                "materialización sobrescribe propietario vivo en {location:?}"
                            ));
                        }
                    } else {
                        state.locations.insert(location.clone(), *owner);
                    }
                    state.states.insert(*owner, OwnerState::Valid);
                }
                Some(other) => {
                    return Err(format!(
                        "identidad {owner:?} materializada en estado {other:?}"
                    ))
                }
                None => {
                    if state.locations.contains_key(location)
                        || state.transit.contains_key(location)
                    {
                        return Err(format!(
                            "materialización sobrescribe propietario vivo en {location:?}"
                        ));
                    }
                    state.locations.insert(location.clone(), *owner);
                    state.states.insert(*owner, OwnerState::Valid);
                }
            }
            Ok(())
        }
        OwnerAction::Read { place } => {
            let location = location_for_place(place);
            if !tracked_locations.contains(&location) {
                return Ok(());
            }
            let owner = state
                .locations
                .get(&location)
                .ok_or_else(|| format!("lectura de un lugar sin propietario: {location:?}"))?;
            if !matches!(
                state.states.get(owner),
                Some(OwnerState::Valid | OwnerState::BorrowedShared | OwnerState::BorrowedMutable)
            ) {
                return Err(format!(
                    "lectura de propietario {owner:?} en estado no válido"
                ));
            }
            Ok(())
        }
        OwnerAction::Move { place } => {
            let location = location_for_place(place);
            if !tracked_locations.contains(&location) {
                return Ok(());
            }
            let owner = take_owner_with_definitions(
                state, &location, definitions, temporary_values,
            ).map_err(|error| {
                let candidates: Vec<_> = definitions.values()
                    .filter(|definition| definition.location == location)
                    .map(|definition| (
                        definition.id,
                        definition.origin.clone(),
                        state.states.get(&definition.id).copied(),
                    ))
                    .collect();
                format!("movimiento sin propietario en {location:?}: {error}; candidatos={candidates:?}")
            })?;
            if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
                return Err(format!("movimiento de {owner:?} con préstamos activos"));
            }
            state.states.insert(owner, OwnerState::InTransit);
            state.transit.insert(location.clone(), owner);
            let parent = match &location {
                OwnerLocation::Field { base, .. }
                | OwnerLocation::VariantField { base, .. }
                | OwnerLocation::GenericPayload { base, .. }
                | OwnerLocation::DynamicPayload { base, .. }
                | OwnerLocation::DynamicIndex { base } => Some((**base).clone()),
                _ => None,
            };
            if let Some(parent_location) = parent {
                if let Some(parent_owner) = state.locations.get(&parent_location).copied() {
                    state
                        .states
                        .insert(parent_owner, OwnerState::PartiallyMoved);
                }
            }
            Ok(())
        }
        OwnerAction::AssumeVariant {
            place,
            variant,
            payloads,
        } => {
            let base = location_for_place(place);
            refine_owner_on_variant_branch(state, &base);
            let parent = *state.locations.get(&base).ok_or_else(|| {
                format!("no existe propietario del enum en {base:?} para variante {variant}")
            })?;
            for (index, ty) in payloads {
                if !ty.is_resource() {
                    continue;
                }
                let location = OwnerLocation::VariantField {
                    base: Box::new(base.clone()),
                    variant: variant.clone(),
                    index: *index,
                };
                if let Some(existing) = state.locations.get(&location).copied() {
                    identities.verify_type(existing, ty)?;
                    continue;
                }
                let owner = identities.projection(parent, variant, *index, ty)?;
                if state.states.contains_key(&owner) {
                    continue;
                }
                state.locations.insert(location, owner);
                state.states.insert(owner, OwnerState::Valid);
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
