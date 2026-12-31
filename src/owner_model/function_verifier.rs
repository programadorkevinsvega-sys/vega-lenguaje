use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::function_verifier_setup::{verify_owner_bindings, verify_owner_definitions};
use super::{
    apply_action, join_states, successors, FlowState, OwnerAction, OwnerFunction,
    OwnerIdentityRegistry, OwnerState,
};
use crate::ownership_cfg::OwnershipTerminator;

pub(super) fn verify_function_model(owner_function: &OwnerFunction) -> Result<(), String> {
    let definitions = verify_owner_definitions(owner_function)?;
    verify_owner_bindings(owner_function, &definitions)?;
    let tracked_locations: BTreeSet<_> = owner_function.tracked_locations.iter().cloned().collect();
    let tracked_loans: BTreeSet<_> = owner_function.tracked_loans.iter().copied().collect();
    let mut identities = OwnerIdentityRegistry::from_definitions(&owner_function.definitions)?;
    let max_iterations = owner_function
        .blocks
        .len()
        .checked_mul(64)
        .ok_or_else(|| {
            "CFG demasiado grande para verificar identidades de propietarios".to_string()
        })?
        .max(64);
    let mut incoming: BTreeMap<u32, FlowState> = BTreeMap::new();
    incoming.insert(owner_function.entry, FlowState::default());
    let mut queue = VecDeque::from([owner_function.entry]);
    let mut reported_joins = BTreeSet::new();
    let mut iterations = 0usize;
    let mut errors = Vec::new();

    while let Some(block_id) = queue.pop_front() {
        iterations += 1;
        if iterations > max_iterations {
            errors.push(format!(
                "el análisis de propietarios no converge en bloque {block_id}; se rechaza el CFG"
            ));
            break;
        }
        let Some(block) = owner_function.blocks.get(block_id as usize) else {
            errors.push(format!("bloque de propietarios inexistente: {block_id}"));
            continue;
        };
        let mut state = incoming.get(&block_id).cloned().unwrap_or_default();
        for action in &block.actions {
            if let Err(message) = apply_action(
                owner_function,
                block_id,
                action,
                &mut state,
                &definitions,
                &tracked_locations,
                &tracked_loans,
                &owner_function.temporary_values,
                &mut identities,
            ) {
                errors.push(format!("bloque {block_id}: {message}"));
            }
        }
        if let Err(message) = identities.verify_known_types(
            super::flow_state_join::active_owner_ids(&state),
            owner_function.function_index,
        ) {
            errors.push(format!("bloque {block_id}: {message}"));
        }
        if matches!(
            block.terminator,
            OwnershipTerminator::Return(_)
                | OwnershipTerminator::Propagate { .. }
                | OwnershipTerminator::Unreachable
        ) {
            if !state.transit.is_empty() {
                errors.push(format!("bloque {block_id}: la función termina con propietarios en tránsito sin transferir ni retornar: {:?}", state.transit));
            }
            if !state.loans.is_empty() {
                errors.push(format!(
                    "bloque {block_id}: la función termina con préstamos activos"
                ));
            }
            let live: Vec<_> = state
                .locations
                .iter()
                .filter(|(_, owner)| {
                    matches!(
                        state.states.get(owner),
                        Some(
                            OwnerState::Valid
                                | OwnerState::BorrowedShared
                                | OwnerState::BorrowedMutable
                                | OwnerState::PartiallyMoved
                                | OwnerState::MaybeValid
                        )
                    )
                })
                .map(|(location, owner)| {
                    (location.clone(), *owner, state.states.get(owner).copied())
                })
                .collect();
            if !live.is_empty() {
                errors.push(format!("bloque {block_id}: propietarios vivos sin Drop, transferencia o retorno: {live:?}"));
            }
        }
        for successor in successors(&block.terminator) {
            if successor as usize >= owner_function.blocks.len() {
                errors.push(format!(
                    "bloque {block_id}: arista hacia bloque inexistente {successor}"
                ));
                continue;
            }
            match incoming.get(&successor) {
                None => {
                    incoming.insert(successor, state.clone());
                    queue.push_back(successor);
                }
                Some(previous) => match join_states(
                    previous,
                    &state,
                    owner_function.function_index,
                    successor,
                    &mut identities,
                ) {
                    Ok(joined) if &joined != previous => {
                        incoming.insert(successor, joined);
                        queue.push_back(successor);
                    }
                    Ok(_) => {}
                    Err(message) => {
                        if reported_joins.insert(successor) {
                            errors.push(format!("bloque {successor}: {message}"));
                        }
                    }
                },
            }
        }
    }

    for block in &owner_function.blocks {
        for action in &block.actions {
            let referenced = match action {
                OwnerAction::AcquireParameter { owner, .. } => Some(*owner),
                OwnerAction::Materialize { owner, .. } => Some(*owner),
                _ => None,
            };
            if referenced.is_some_and(|id| !definitions.contains_key(&id)) {
                errors.push(format!(
                    "bloque {}: acción refiere identidad de propietario no declarada: {:?}",
                    block.id, referenced
                ));
            }
            if let OwnerAction::Return { value, .. } = action {
                if !owner_function.return_type.is_resource() {
                    errors.push(format!(
                        "bloque {}: retorna propietario ValueId {} desde función no propietaria",
                        block.id, value.0
                    ));
                }
            }
        }
    }
    for state in incoming.values() {
        if let Err(message) = identities.verify_known_types(
            super::flow_state_join::active_owner_ids(state),
            owner_function.function_index,
        ) {
            errors.push(message);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("; "))
    }
}
