use std::collections::{BTreeMap, BTreeSet};

use super::{
    drop_location, location_for_place, FlowState, OwnerAction, OwnerDefinition, OwnerId,
    OwnerIdentityRegistry, OwnerLocation, OwnerState,
};
use crate::ownership_cfg::LoanId;
use crate::verified_ir::{LocalId, ValueId};

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_action_loans(
    action: &OwnerAction,
    state: &mut FlowState,
    definitions: &BTreeMap<OwnerId, OwnerDefinition>,
    tracked_locations: &BTreeSet<OwnerLocation>,
    tracked_loans: &BTreeSet<LoanId>,
    _temporary_values: &[(ValueId, LocalId)],
    _identities: &mut OwnerIdentityRegistry,
) -> Result<(), String> {
    match action {
        OwnerAction::Borrow {
            place,
            loan,
            mutable,
        } => {
            let location = location_for_place(place);
            if !tracked_locations.contains(&location) {
                return Ok(());
            }
            if !state.locations.contains_key(&location) {
                if let Some(definition) = definitions.values().find(|definition| {
                    definition.location == location
                        && !matches!(
                            state.states.get(&definition.id),
                            Some(
                                OwnerState::Moved
                                    | OwnerState::Destroyed
                                    | OwnerState::Transferred
                                    | OwnerState::Returned
                                    | OwnerState::InTransit
                            )
                        )
                }) {
                    state.locations.insert(location.clone(), definition.id);
                    state.states.insert(definition.id, OwnerState::Valid);
                }
            }
            let owner = *state
                .locations
                .get(&location)
                .ok_or_else(|| format!("préstamo de un lugar sin propietario: {location:?}"))?;
            if state
                .loans
                .values()
                .any(|(other, other_mut)| *other == owner && (*mutable || *other_mut))
            {
                return Err(format!("préstamo incompatible del propietario {owner:?}"));
            }
            state.loans.insert(*loan, (owner, *mutable));
            state.states.insert(
                owner,
                if *mutable {
                    OwnerState::BorrowedMutable
                } else {
                    OwnerState::BorrowedShared
                },
            );
            Ok(())
        }
        OwnerAction::EndBorrow { loan, conditional } => {
            if !tracked_loans.contains(loan) {
                return Ok(());
            }
            if let Some((owner, _)) = state.loans.remove(loan) {
                let still_borrowed = state.loans.values().any(|(other, _)| *other == owner);
                if !still_borrowed {
                    state.states.insert(owner, OwnerState::Valid);
                }
            } else if !conditional {
                return Err(format!("fin de préstamo inexistente {loan:?}"));
            }
            Ok(())
        }
        OwnerAction::Drop { place, conditional } => {
            let location = location_for_place(place);
            if !tracked_locations.contains(&location) {
                return Ok(());
            }
            drop_location(state, &location, *conditional)?;
            Ok(())
        }
        OwnerAction::DropLocation {
            location,
            conditional,
        } => {
            drop_location(state, location, *conditional)?;
            Ok(())
        }
        _ => Ok(()),
    }
}
