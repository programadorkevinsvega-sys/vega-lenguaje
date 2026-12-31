use std::collections::{BTreeMap, BTreeSet};

use super::{
    rebase_descendants, take_owner_with_definitions, FlowState, OwnerAction, OwnerDefinition,
    OwnerId, OwnerIdentityKind, OwnerIdentityRegistry, OwnerLocation, OwnerOrigin, OwnerState,
};
use crate::ownership_cfg::LoanId;
use crate::verified_ir::{LocalId, ValueId};

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_action_fields(
    action: &OwnerAction,
    state: &mut FlowState,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    _tracked_locations: &BTreeSet<OwnerLocation>,
    _tracked_loans: &BTreeSet<LoanId>,
    temporary_values: &[(ValueId, LocalId)],
    _identities: &mut OwnerIdentityRegistry,
) -> Result<(), String> {
    match action {
        OwnerAction::StoreField {
            source,
            destination,
        } => {
            if let Some(existing) = state
                .locations
                .get(destination)
                .copied()
                .or_else(|| state.transit.get(destination).copied())
            {
                let source_still_owns = state
                    .locations
                    .get(source)
                    .copied()
                    .or_else(|| state.transit.get(source).copied())
                    == Some(existing);
                let same_transfer = definitions
                    .get(&existing)
                    .is_some_and(|definition| definition.location == *source);
                if !source_still_owns && (same_transfer || existing.kind == OwnerIdentityKind::Phi)
                {
                    // El worklist puede volver a evaluar el mismo bloque con
                    // el estado de una iteración anterior. Un Phi en el mismo
                    // slot representa la transferencia ya fusionada.
                    return Ok(());
                }
                return Err(format!(
                    "almacenamiento en campo sobrescribe propietario vivo {destination:?}"
                ));
            }
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| {
                format!("StoreField {source:?} -> {destination:?}: {error}")
            })?;
            rebase_descendants(state, source, destination)?;
            state.locations.insert(destination.clone(), owner);
            state.states.insert(owner, OwnerState::Valid);
            Ok(())
        }
        OwnerAction::Wrap {
            source,
            wrapper,
            variant,
            field_index,
        } => {
            let owner = take_owner_with_definitions(state, source, definitions, temporary_values)
                .map_err(|error| format!("Wrap {source:?}: {error}"))?;
            let base = definitions
                .values()
                .find(|definition| definition.origin == (OwnerOrigin::SsaValue { value: *wrapper }))
                .map(|definition| definition.location.clone())
                .ok_or_else(|| {
                    format!(
                        "wrapper ValueId {} no tiene identidad propietaria",
                        wrapper.0
                    )
                })?;
            let destination = OwnerLocation::VariantField {
                base: Box::new(base),
                variant: variant.clone(),
                index: *field_index,
            };
            if state.locations.contains_key(&destination) {
                return Err(format!(
                    "payload de variante ya contiene propietario en {destination:?}"
                ));
            }
            rebase_descendants(state, source, &destination)?;
            state.locations.insert(destination, owner);
            state.states.insert(owner, OwnerState::Valid);
            Ok(())
        }
        _ => Ok(()),
    }
}
