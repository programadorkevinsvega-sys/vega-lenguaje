use std::collections::BTreeSet;

use super::place_availability::ensure_place_available;
use super::place_prefix::places_overlap;
use super::{ActiveLoan, FlowState, FrontendFunction, LoanKind, LoanRequest};

pub(super) fn start_loan(
    request: LoanRequest<'_>,
    function: &FrontendFunction,
    block: u32,
    index: usize,
    state: &mut FlowState,
    errors: &mut Vec<String>,
) {
    if state.contains_loan(request.id) {
        errors.push(format!(
            "ownership CFG: LoanId {} reutilizado en bloque {block}",
            request.id.0
        ));
        return;
    }
    if !ensure_place_available(state, request.origin, function, block, index, errors) {
        return;
    }
    let conflict = state.loans.values().any(|active| {
        active
            .origins
            .iter()
            .any(|active_origin| places_overlap(active_origin, request.origin))
            && (request.kind == LoanKind::Mutable || active.kind == LoanKind::Mutable)
    });
    if conflict {
        errors.push(format!("ownership CFG: préstamo {:?} incompatible con otro préstamo solapado en bloque {block}", request.kind));
        return;
    }
    state.loans.insert(
        request.id,
        ActiveLoan {
            origins: BTreeSet::from([request.origin.clone()]),
            kind: request.kind,
            holder: request.holder,
            ids: BTreeSet::from([request.id]),
        },
    );
}
