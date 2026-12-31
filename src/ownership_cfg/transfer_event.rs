use super::loan_helpers::start_loan;
use super::place_availability::ensure_place_available;
use super::place_prefix::{is_prefix, places_overlap};
use super::{
    FlowState, FrontendFunction, LoanKind, LoanRequest, OwnershipEvent, ParamMode, PlacePath,
    PlaceState,
};

pub(super) fn transfer_event(
    function: &FrontendFunction,
    block: u32,
    index: usize,
    event: &OwnershipEvent,
    state: &mut FlowState,
    errors: &mut Vec<String>,
) {
    let local_exists = |place: &PlacePath| function.locals.get(place.local.0 as usize).is_some();
    match event {
        OwnershipEvent::Init { place } => {
            if !local_exists(place) {
                errors.push(format!(
                    "ownership CFG: Init referencia LocalId inexistente en bloque {block}"
                ));
                return;
            }
            if !place.projections.is_empty() {
                let root = state.root_state(place.local);
                if root != PlaceState::Initialized {
                    errors.push(format!("ownership CFG: reinicialización de campo con agregado no inicializado o posiblemente movido en bloque {block}"));
                    return;
                }
                state.places.retain(|candidate, _| {
                    candidate.local != place.local
                        || !is_prefix(place, candidate)
                        || candidate == place
                });
            } else {
                if function
                    .locals
                    .get(place.local.0 as usize)
                    .is_some_and(|local| local.ty.is_resource())
                    && matches!(
                        state.state_of(place),
                        PlaceState::Initialized | PlaceState::Maybe
                    )
                {
                    errors.push(format!(
                        "ownership CFG: Init sobrescribe el recurso '{}' sin Drop o transferencia previa en bloque {block}",
                        function.locals[place.local.0 as usize].name
                    ));
                    return;
                }
                state.variants.remove(place);
                state.places.retain(|candidate, _| {
                    candidate.local != place.local || candidate.projections.is_empty()
                });
            }
            state.places.insert(place.clone(), PlaceState::Initialized);
        }
        OwnershipEvent::Read { place } => {
            if !local_exists(place) {
                errors.push(format!(
                    "ownership CFG: Read referencia LocalId inexistente en bloque {block}"
                ));
                return;
            }
            if !ensure_place_available(state, place, function, block, index, errors) {
                return;
            }
            if state.loans.values().any(|loan| {
                loan.kind == LoanKind::Mutable
                    && loan
                        .origins
                        .iter()
                        .any(|origin| places_overlap(origin, place))
            }) {
                errors.push(format!(
                    "ownership CFG: lectura incompatible con préstamo mutable en bloque {block}"
                ));
            }
        }
        OwnershipEvent::Move { place } => {
            if !local_exists(place) {
                errors.push(format!(
                    "ownership CFG: Move referencia LocalId inexistente en bloque {block}"
                ));
                return;
            }
            if function.params.iter().any(|parameter| {
                parameter.local == place.local
                    && matches!(parameter.mode, ParamMode::Read | ParamMode::Mut)
            }) {
                errors.push(format!(
                    "ownership CFG: no se puede mover '{}' a través de un parámetro prestado",
                    function.locals[place.local.0 as usize].name
                ));
                return;
            }
            if function
                .locals
                .get(place.local.0 as usize)
                .is_some_and(|local| local.ty.is_reference())
            {
                errors.push(format!(
                    "ownership CFG: no se puede mover una vista o referencia en bloque {block}"
                ));
                return;
            }
            if place.projections.is_empty()
                && function
                    .locals
                    .get(place.local.0 as usize)
                    .is_some_and(|local| local.ty.is_copy())
            {
                errors.push(format!(
                    "ownership CFG: Move aplicado a un local Copy en bloque {block}"
                ));
                return;
            }
            if !ensure_place_available(state, place, function, block, index, errors) {
                return;
            }
            if state.loans.values().any(|loan| {
                loan.origins
                    .iter()
                    .any(|origin| places_overlap(origin, place))
            }) {
                errors.push(format!("ownership CFG: movimiento mientras existe un préstamo solapado en bloque {block}"));
            }
            state.places.insert(place.clone(), PlaceState::Moved);
            state.places.retain(|candidate, _| {
                candidate.local != place.local || !is_prefix(place, candidate) || candidate == place
            });
            if place.projections.is_empty() {
                state.variants.remove(place);
            }
        }
        OwnershipEvent::BorrowShared {
            loan,
            origin,
            holder,
        } => {
            start_loan(
                LoanRequest {
                    id: *loan,
                    origin,
                    holder: *holder,
                    kind: LoanKind::Shared,
                },
                function,
                block,
                index,
                state,
                errors,
            );
        }
        OwnershipEvent::BorrowMut {
            loan,
            origin,
            holder,
        } => {
            start_loan(
                LoanRequest {
                    id: *loan,
                    origin,
                    holder: *holder,
                    kind: LoanKind::Mutable,
                },
                function,
                block,
                index,
                state,
                errors,
            );
        }
        OwnershipEvent::EndBorrow { loan } => {
            if state.remove_loan(*loan).is_none() {
                errors.push(format!("ownership CFG: EndBorrow del préstamo {} inexistente o ya finalizado en bloque {block}", loan.0));
            }
        }
        OwnershipEvent::EndBorrowIfActive { loan } => {
            state.remove_loan(*loan);
        }
        OwnershipEvent::Drop { place, ty } => {
            let Some(local) = function.locals.get(place.local.0 as usize) else {
                errors.push(format!(
                    "ownership CFG: Drop referencia LocalId inexistente en bloque {block}"
                ));
                return;
            };
            if !ty.is_resource() {
                errors.push(format!(
                    "ownership CFG: Drop sin tipo propietario en bloque {block}"
                ));
                return;
            }
            if place.projections.is_empty() && local.ty != *ty {
                errors.push(format!(
                    "ownership CFG: tipo de Drop no coincide con el local '{}' en bloque {block}",
                    local.name
                ));
                return;
            }
            if state.loans.values().any(|loan| {
                loan.origins
                    .iter()
                    .any(|origin| places_overlap(origin, place))
            }) {
                errors.push(format!(
                    "ownership CFG: Drop mientras existe un préstamo solapado en bloque {block}"
                ));
            }
            let current = state.state_of(place);
            if current == PlaceState::Dropped {
                errors.push(format!(
                    "ownership CFG: doble Drop del mismo lugar en bloque {block}"
                ));
                return;
            }
            if matches!(current, PlaceState::Initialized | PlaceState::Maybe) {
                state.places.retain(|candidate, _| {
                    candidate.local != place.local
                        || !is_prefix(place, candidate)
                        || candidate == place
                });
                state.places.insert(place.clone(), PlaceState::Dropped);
                if place.projections.is_empty() {
                    state.variants.remove(place);
                }
            }
        }
        OwnershipEvent::AssumeVariant { place, variant } => {
            if !local_exists(place) {
                errors.push(format!(
                    "ownership CFG: variante sobre LocalId inexistente en bloque {block}"
                ));
                return;
            }
            if ensure_place_available(state, place, function, block, index, errors) {
                state.variants.insert(place.clone(), variant.clone());
            }
        }
    }
}
