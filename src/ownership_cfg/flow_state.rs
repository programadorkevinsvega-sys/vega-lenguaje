use std::collections::{BTreeMap, BTreeSet};

use super::join_place_state::join_place_state;
use super::place_state::PlaceState;
use super::{LoanId, LocalId, PlacePath};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LoanKind {
    Shared,
    Mutable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct ActiveLoan {
    pub(super) origins: BTreeSet<PlacePath>,
    pub(super) kind: LoanKind,
    pub(super) holder: Option<LocalId>,
    /// IDs creados en ramas distintas que convergieron en la misma vista.
    pub(super) ids: BTreeSet<LoanId>,
}

#[derive(Clone, Copy)]
pub(super) struct LoanRequest<'a> {
    pub(super) id: LoanId,
    pub(super) origin: &'a PlacePath,
    pub(super) holder: Option<LocalId>,
    pub(super) kind: LoanKind,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub(super) struct FlowState {
    pub(super) places: BTreeMap<PlacePath, PlaceState>,
    pub(super) loans: BTreeMap<LoanId, ActiveLoan>,
    pub(super) variants: BTreeMap<PlacePath, String>,
    pub(super) incompatible_loans: bool,
}

impl FlowState {
    pub(super) fn root_state(&self, local: LocalId) -> PlaceState {
        self.places
            .get(&PlacePath::root(local))
            .copied()
            .unwrap_or(PlaceState::Uninitialized)
    }

    pub(super) fn state_of(&self, place: &PlacePath) -> PlaceState {
        if let Some(state) = self.places.get(place) {
            return *state;
        }
        self.root_state(place.local)
    }

    pub(super) fn join(&self, other: &Self) -> Self {
        let mut places = BTreeMap::new();
        let mut keys = BTreeSet::new();
        keys.extend(self.places.keys().cloned());
        keys.extend(other.places.keys().cloned());

        for key in keys {
            let left = self.places.get(&key).copied().unwrap_or_else(|| {
                if key.projections.is_empty() {
                    PlaceState::Uninitialized
                } else {
                    self.root_state(key.local)
                }
            });
            let right = other.places.get(&key).copied().unwrap_or_else(|| {
                if key.projections.is_empty() {
                    PlaceState::Uninitialized
                } else {
                    other.root_state(key.local)
                }
            });
            places.insert(key, join_place_state(left, right));
        }

        let mut variants = BTreeMap::new();
        for (place, variant) in &self.variants {
            if other.variants.get(place) == Some(variant) {
                variants.insert(place.clone(), variant.clone());
            }
        }

        // Fusiona IDs comunes. IDs distintos solo convergen cuando existe
        // exactamente un préstamo por camino con el mismo titular y modo.
        let mut loans = BTreeMap::new();
        let mut unmatched_left = Vec::new();
        let mut unmatched_right = Vec::new();
        let mut incompatible_loans = self.incompatible_loans || other.incompatible_loans;

        for (id, left) in &self.loans {
            if let Some(right) = other.loans.get(id) {
                if left.kind == right.kind && left.holder == right.holder {
                    let mut merged = left.clone();
                    merged.origins.extend(right.origins.iter().cloned());
                    merged.ids.extend(right.ids.iter().copied());
                    loans.insert(*id, merged);
                } else {
                    incompatible_loans = true;
                    loans.insert(*id, left.clone());
                }
            } else {
                unmatched_left.push((*id, left.clone()));
            }
        }
        for (id, right) in &other.loans {
            if !self.loans.contains_key(id) {
                unmatched_right.push((*id, right.clone()));
            }
        }

        let mut paired_right = BTreeSet::new();
        for (left_id, left) in &unmatched_left {
            let Some(holder) = left.holder else {
                incompatible_loans = true;
                loans.insert(*left_id, left.clone());
                continue;
            };
            let left_count = unmatched_left
                .iter()
                .filter(|(_, candidate)| {
                    candidate.holder == Some(holder) && candidate.kind == left.kind
                })
                .count();
            let candidates: Vec<_> = unmatched_right
                .iter()
                .enumerate()
                .filter(|(index, (_, right))| {
                    !paired_right.contains(index)
                        && right.holder == Some(holder)
                        && right.kind == left.kind
                })
                .collect();

            if left_count == 1 && candidates.len() == 1 {
                let (right_index, (right_id, right)) = candidates[0];
                paired_right.insert(right_index);
                let mut merged = left.clone();
                merged.origins.extend(right.origins.iter().cloned());
                merged.ids.extend(right.ids.iter().copied());
                loans.insert((*left_id).min(*right_id), merged);
            } else {
                incompatible_loans = true;
                loans.insert(*left_id, left.clone());
            }
        }

        for (index, (right_id, right)) in unmatched_right.iter().enumerate() {
            if !paired_right.contains(&index) {
                incompatible_loans = true;
                loans.entry(*right_id).or_insert_with(|| right.clone());
            }
        }

        Self {
            places,
            loans,
            variants,
            incompatible_loans,
        }
    }

    pub(super) fn contains_loan(&self, id: LoanId) -> bool {
        self.loans.values().any(|loan| loan.ids.contains(&id))
    }

    pub(super) fn remove_loan(&mut self, id: LoanId) -> Option<ActiveLoan> {
        let key = self
            .loans
            .iter()
            .find_map(|(key, loan)| loan.ids.contains(&id).then_some(*key))?;
        self.loans.remove(&key)
    }
}
