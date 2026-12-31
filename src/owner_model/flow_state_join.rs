use std::collections::{BTreeMap, BTreeSet};

use super::{OwnerId, OwnerIdentityRegistry, OwnerLocation, OwnerState};
use crate::ownership_cfg::{LoanId, OwnershipTerminator};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct FlowState {
    pub(super) locations: BTreeMap<OwnerLocation, OwnerId>,
    pub(super) transit: BTreeMap<OwnerLocation, OwnerId>,
    pub(super) states: BTreeMap<OwnerId, OwnerState>,
    pub(super) loans: BTreeMap<LoanId, (OwnerId, bool)>,
}

pub(super) fn active_owner_ids(state: &FlowState) -> impl Iterator<Item = &OwnerId> {
    state
        .states
        .keys()
        .chain(state.locations.values())
        .chain(state.transit.values())
}

pub(super) fn take_owner(
    state: &mut FlowState,
    location: &OwnerLocation,
) -> Result<OwnerId, String> {
    let in_transit = state.transit.contains_key(location);
    let owner = state
        .transit
        .get(location)
        .or_else(|| state.locations.get(location))
        .copied()
        .ok_or_else(|| format!("no existe propietario válido en {location:?}"))?;
    if state.loans.values().any(|(borrowed, _)| *borrowed == owner) {
        return Err(format!(
            "no se puede transferir {owner:?} mientras tiene préstamos activos"
        ));
    }
    if in_transit {
        if state.states.get(&owner) != Some(&OwnerState::InTransit) {
            return Err(format!(
                "el propietario en tránsito {owner:?} tiene un estado inválido"
            ));
        }
        state.transit.remove(location);
        return Ok(owner);
    }
    if !matches!(
        state.states.get(&owner),
        Some(OwnerState::Valid | OwnerState::BorrowedShared)
    ) {
        return Err(format!(
            "el propietario {owner:?} no está disponible para transferencia"
        ));
    }
    state.locations.remove(location);
    state.states.insert(owner, OwnerState::InTransit);
    Ok(owner)
}

pub(super) fn successors(terminator: &OwnershipTerminator) -> Vec<u32> {
    match terminator {
        OwnershipTerminator::Jump(target) => vec![*target],
        OwnershipTerminator::Branch {
            then_block,
            else_block,
            ..
        } => vec![*then_block, *else_block],
        OwnershipTerminator::Match {
            arms, otherwise, ..
        } => arms
            .iter()
            .map(|(_, target)| *target)
            .chain(std::iter::once(*otherwise))
            .collect(),
        OwnershipTerminator::ForNext { body, exit, .. } => vec![*body, *exit],
        OwnershipTerminator::Try { success, error, .. } => vec![*success, *error],
        OwnershipTerminator::Return(_)
        | OwnershipTerminator::Propagate { .. }
        | OwnershipTerminator::Unreachable => Vec::new(),
    }
}

pub(super) fn join_states(
    left: &FlowState,
    right: &FlowState,
    function: u32,
    block: u32,
    identities: &mut OwnerIdentityRegistry,
) -> Result<FlowState, String> {
    if left == right {
        return Ok(left.clone());
    }
    let mut joined = FlowState::default();
    let mut locations = BTreeSet::new();
    locations.extend(left.locations.keys().cloned());
    locations.extend(right.locations.keys().cloned());
    locations.extend(left.transit.keys().cloned());
    locations.extend(right.transit.keys().cloned());
    let mut remap = BTreeMap::new();

    for location in locations {
        let left_owner = left
            .locations
            .get(&location)
            .or_else(|| left.transit.get(&location))
            .copied();
        let right_owner = right
            .locations
            .get(&location)
            .or_else(|| right.transit.get(&location))
            .copied();
        match (left_owner, right_owner) {
            (Some(a), Some(b)) if a == b => {
                joined.locations.insert(location, a);
                let sa = left
                    .states
                    .get(&a)
                    .copied()
                    .unwrap_or(OwnerState::Uninitialized);
                let sb = right
                    .states
                    .get(&b)
                    .copied()
                    .unwrap_or(OwnerState::Uninitialized);
                let merged = match (sa, sb) {
                    (OwnerState::Valid, OwnerState::Valid) => OwnerState::Valid,
                    (OwnerState::InTransit, OwnerState::InTransit) => OwnerState::InTransit,
                    (OwnerState::Valid, OwnerState::InTransit)
                    | (OwnerState::InTransit, OwnerState::Valid) => OwnerState::MaybeValid,
                    (OwnerState::BorrowedShared, OwnerState::BorrowedShared) => {
                        OwnerState::BorrowedShared
                    }
                    (OwnerState::BorrowedMutable, OwnerState::BorrowedMutable) => {
                        OwnerState::BorrowedMutable
                    }
                    (x, y) if x == y => x,
                    _ => OwnerState::MaybeValid,
                };
                joined.states.insert(a, merged);
            }
            (Some(a), Some(b)) => {
                let phi = identities.phi(function, block, &location, [Some(a), Some(b)])?;
                if phi == a || phi == b {
                    let merged = OwnerState::Valid;
                    joined.locations.insert(location, phi);
                    joined.states.insert(phi, merged);
                    remap.insert(a, phi);
                    remap.insert(b, phi);
                    if a != phi {
                        joined.states.insert(a, OwnerState::Moved);
                    }
                    if b != phi {
                        joined.states.insert(b, OwnerState::Moved);
                    }
                    continue;
                }
                let sa = left
                    .states
                    .get(&a)
                    .copied()
                    .unwrap_or(OwnerState::Uninitialized);
                let sb = right
                    .states
                    .get(&b)
                    .copied()
                    .unwrap_or(OwnerState::Uninitialized);
                let merged = if matches!(
                    sa,
                    OwnerState::Valid | OwnerState::InTransit | OwnerState::BorrowedShared
                ) && matches!(
                    sb,
                    OwnerState::Valid | OwnerState::InTransit | OwnerState::BorrowedShared
                ) {
                    OwnerState::Valid
                } else {
                    OwnerState::MaybeValid
                };
                joined.locations.insert(location, phi);
                joined.states.insert(phi, merged);
                remap.insert(a, phi);
                remap.insert(b, phi);
                joined.states.insert(a, OwnerState::Moved);
                joined.states.insert(b, OwnerState::Moved);
            }
            (Some(owner), None) | (None, Some(owner)) => {
                let phi = identities.phi(function, block, &location, [Some(owner), None])?;
                joined.locations.insert(location, phi);
                joined.states.insert(phi, OwnerState::MaybeValid);
                remap.insert(owner, phi);
                if owner != phi {
                    joined.states.insert(owner, OwnerState::Moved);
                }
            }
            (None, None) => {}
        }
    }

    let mut loans = BTreeMap::new();
    for (loan, (owner, mutable)) in left.loans.iter().chain(right.loans.iter()) {
        let mapped = remap.get(owner).copied().unwrap_or(*owner);
        loans.entry(*loan).or_insert((mapped, *mutable));
    }
    joined.loans = loans;

    let mut owners = BTreeSet::new();
    owners.extend(left.states.keys().copied());
    owners.extend(right.states.keys().copied());
    for owner in owners {
        joined.states.entry(owner).or_insert_with(|| {
            let a = left
                .states
                .get(&owner)
                .copied()
                .unwrap_or(OwnerState::Uninitialized);
            let b = right
                .states
                .get(&owner)
                .copied()
                .unwrap_or(OwnerState::Uninitialized);
            if a == b {
                a
            } else {
                OwnerState::MaybeValid
            }
        });
    }
    Ok(joined)
}
