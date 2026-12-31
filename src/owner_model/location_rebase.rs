use super::{FlowState, OwnerLocation, OwnerState};

pub(super) fn is_descendant(candidate: &OwnerLocation, parent: &OwnerLocation) -> bool {
    match candidate {
        OwnerLocation::Field { base, .. }
        | OwnerLocation::VariantField { base, .. }
        | OwnerLocation::GenericPayload { base, .. }
        | OwnerLocation::DynamicPayload { base, .. }
        | OwnerLocation::DynamicIndex { base } => {
            base.as_ref() == parent || is_descendant(base, parent)
        }
        OwnerLocation::Local(_) | OwnerLocation::Temporary(_) => false,
    }
}

fn rebase_location(
    candidate: &OwnerLocation,
    from: &OwnerLocation,
    to: &OwnerLocation,
) -> Option<OwnerLocation> {
    if candidate == from {
        return Some(to.clone());
    }
    match candidate {
        OwnerLocation::Field { base, name } => {
            rebase_location(base, from, to).map(|base| OwnerLocation::Field {
                base: Box::new(base),
                name: name.clone(),
            })
        }
        OwnerLocation::VariantField {
            base,
            variant,
            index,
        } => rebase_location(base, from, to).map(|base| OwnerLocation::VariantField {
            base: Box::new(base),
            variant: variant.clone(),
            index: *index,
        }),
        OwnerLocation::GenericPayload { base, index } => {
            rebase_location(base, from, to).map(|base| OwnerLocation::GenericPayload {
                base: Box::new(base),
                index: *index,
            })
        }
        OwnerLocation::DynamicPayload {
            base,
            operation,
            index,
        } => rebase_location(base, from, to).map(|base| OwnerLocation::DynamicPayload {
            base: Box::new(base),
            operation: *operation,
            index: *index,
        }),
        OwnerLocation::DynamicIndex { base } => {
            rebase_location(base, from, to).map(|base| OwnerLocation::DynamicIndex {
                base: Box::new(base),
            })
        }
        OwnerLocation::Local(_) | OwnerLocation::Temporary(_) => None,
    }
}

pub(super) fn rebase_descendants(
    state: &mut FlowState,
    from: &OwnerLocation,
    to: &OwnerLocation,
) -> Result<(), String> {
    let descendants: Vec<_> = state
        .locations
        .keys()
        .chain(state.transit.keys())
        .filter(|candidate| is_descendant(candidate, from))
        .cloned()
        .collect();
    let mut rebased = Vec::new();
    for old in descendants {
        let new = rebase_location(&old, from, to)
            .ok_or_else(|| format!("no se pudo reubicar el propietario anidado {old:?}"))?;
        let owner = state
            .locations
            .remove(&old)
            .or_else(|| state.transit.remove(&old))
            .ok_or_else(|| {
                format!("propietario anidado desapareció durante transferencia: {old:?}")
            })?;
        rebased.push((new, owner));
    }
    for (location, owner) in rebased {
        if state.locations.insert(location.clone(), owner).is_some() {
            return Err(format!(
                "colisión al transferir propietario anidado a {location:?}"
            ));
        }
        if matches!(state.states.get(&owner), Some(OwnerState::PartiallyMoved)) {
            state.states.insert(owner, OwnerState::Valid);
        }
    }
    Ok(())
}

pub(super) fn transfer_descendants(
    state: &mut FlowState,
    parent: &OwnerLocation,
    terminal: OwnerState,
) {
    let descendants: Vec<_> = state
        .locations
        .keys()
        .chain(state.transit.keys())
        .filter(|candidate| is_descendant(candidate, parent))
        .cloned()
        .collect();
    for location in descendants {
        if let Some(owner) = state
            .locations
            .remove(&location)
            .or_else(|| state.transit.remove(&location))
        {
            state.states.insert(owner, terminal);
        }
    }
}
