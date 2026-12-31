use std::collections::BTreeSet;

use super::super::join_place_state::join_place_state;
use super::super::place_prefix::places_overlap;
use super::super::{
    ActiveLoan, FlowState, LoanId, LoanKind, LocalId, PlacePath, PlaceState, Projection,
};

#[test]
fn projections_of_different_struct_fields_do_not_overlap() {
    let root = PlacePath::root(LocalId(0));
    let a = root.project(Projection::Field("a".into()));
    let b = root.project(Projection::Field("b".into()));
    assert!(!places_overlap(&a, &b));
    assert!(places_overlap(&root, &a));
}

#[test]
fn dynamic_indexes_are_conservatively_overlapping() {
    let root = PlacePath::root(LocalId(0));
    let a = root.project(Projection::DynamicIndex);
    let b = root.project(Projection::DynamicIndex);
    assert!(places_overlap(&a, &b));
}

#[test]
fn flow_join_marks_partial_initialization_as_maybe() {
    assert_eq!(
        join_place_state(PlaceState::Initialized, PlaceState::Moved),
        PlaceState::Maybe
    );
    assert_eq!(
        join_place_state(PlaceState::Moved, PlaceState::Moved),
        PlaceState::Moved
    );
}

#[test]
fn flow_join_preserves_all_origins_for_a_persistent_holder_loan() {
    let mut left = FlowState::default();
    let mut right = FlowState::default();
    let id = LoanId(7);
    left.loans.insert(
        id,
        ActiveLoan {
            origins: BTreeSet::from([PlacePath::root(LocalId(0))]),
            kind: LoanKind::Shared,
            holder: Some(LocalId(2)),
            ids: BTreeSet::from([id]),
        },
    );
    right.loans.insert(
        id,
        ActiveLoan {
            origins: BTreeSet::from([PlacePath::root(LocalId(1))]),
            kind: LoanKind::Shared,
            holder: Some(LocalId(2)),
            ids: BTreeSet::from([id]),
        },
    );

    let joined = left.join(&right);
    let loan = joined.loans.get(&id).expect("loan survives join");
    assert_eq!(loan.origins.len(), 2);
    assert_eq!(loan.ids, BTreeSet::from([id]));
    assert!(!joined.incompatible_loans);
}

#[test]
fn flow_join_merges_distinct_branch_loan_ids_for_the_same_persistent_holder() {
    let mut left = FlowState::default();
    let mut right = FlowState::default();
    let left_id = LoanId(2);
    let right_id = LoanId(9);
    left.loans.insert(
        left_id,
        ActiveLoan {
            origins: BTreeSet::from([PlacePath::root(LocalId(0))]),
            kind: LoanKind::Shared,
            holder: Some(LocalId(2)),
            ids: BTreeSet::from([left_id]),
        },
    );
    right.loans.insert(
        right_id,
        ActiveLoan {
            origins: BTreeSet::from([PlacePath::root(LocalId(1))]),
            kind: LoanKind::Shared,
            holder: Some(LocalId(2)),
            ids: BTreeSet::from([right_id]),
        },
    );

    let mut joined = left.join(&right);
    assert!(!joined.incompatible_loans);
    assert_eq!(joined.loans.len(), 1);
    let active = joined.loans.values().next().expect("merged loan");
    assert_eq!(
        active.origins,
        BTreeSet::from([PlacePath::root(LocalId(0)), PlacePath::root(LocalId(1)),])
    );
    assert_eq!(active.ids, BTreeSet::from([left_id, right_id]));
    assert!(joined.remove_loan(right_id).is_some());
    assert!(
        joined.loans.is_empty(),
        "cualquiera de los IDs de rama finaliza la vista fusionada"
    );
}

#[test]
fn flow_join_rejects_branch_loans_with_different_modes_or_missing_paths() {
    let mut left = FlowState::default();
    let mut right = FlowState::default();
    let left_id = LoanId(3);
    let right_id = LoanId(4);
    left.loans.insert(
        left_id,
        ActiveLoan {
            origins: BTreeSet::from([PlacePath::root(LocalId(0))]),
            kind: LoanKind::Shared,
            holder: Some(LocalId(2)),
            ids: BTreeSet::from([left_id]),
        },
    );
    right.loans.insert(
        right_id,
        ActiveLoan {
            origins: BTreeSet::from([PlacePath::root(LocalId(1))]),
            kind: LoanKind::Mutable,
            holder: Some(LocalId(2)),
            ids: BTreeSet::from([right_id]),
        },
    );
    assert!(left.join(&right).incompatible_loans);

    let mut missing_path = FlowState::default();
    missing_path.loans.insert(
        left_id,
        ActiveLoan {
            origins: BTreeSet::from([PlacePath::root(LocalId(0))]),
            kind: LoanKind::Shared,
            holder: Some(LocalId(2)),
            ids: BTreeSet::from([left_id]),
        },
    );
    assert!(missing_path.join(&FlowState::default()).incompatible_loans);
}
