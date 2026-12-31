use std::collections::{BTreeMap, BTreeSet};

use super::super::{
    apply_action_loans::apply_action_loans, apply_action_transfers::apply_action_transfers,
    take_owner_with_definitions, FlowState, OwnerAction, OwnerDefinition, OwnerIdentityRegistry,
    OwnerLocation, OwnerOrigin, OwnerState,
};
use super::support::owner;
use crate::ownership_cfg::LoanId;
use crate::verified_ir::{LocalId, Type, ValueId, ValueOwnership};

fn result_type() -> Type {
    Type::Vega {
        head: "Result".into(),
        args: vec![Type::String, Type::String],
        ownership: ValueOwnership::Owned,
    }
}

#[test]
fn owner_lookup_rejects_two_active_parent_candidates() {
    let location = OwnerLocation::Local(LocalId(4));
    let first = owner(0, 0);
    let second = owner(0, 1);
    let definitions = BTreeMap::from([
        (
            first,
            OwnerDefinition {
                id: first,
                ty: Type::String,
                origin: OwnerOrigin::SsaValue { value: ValueId(0) },
                location: location.clone(),
            },
        ),
        (
            second,
            OwnerDefinition {
                id: second,
                ty: Type::String,
                origin: OwnerOrigin::SsaValue { value: ValueId(1) },
                location: location.clone(),
            },
        ),
    ]);
    let mut state = FlowState::default();
    state.locations.insert(location.clone(), first);
    state
        .locations
        .insert(OwnerLocation::Temporary(ValueId(9)), second);
    state.states.insert(first, OwnerState::Valid);
    state.states.insert(second, OwnerState::Valid);
    let before = state.clone();

    let error = take_owner_with_definitions(&mut state, &location, &definitions, &[])
        .expect_err("dos padres activos no pueden resolverse por orden de ID");
    assert!(error.contains("ambigua"));
    assert_eq!(state, before);
}

#[test]
fn projection_id_reuse_rejects_a_different_payload_type() {
    let parent = owner(0, 0);
    let mut identities = OwnerIdentityRegistry::default();
    identities.types.insert(parent, result_type());
    let first = identities
        .projection(parent, "Ok", 0, &Type::String)
        .expect("payload String");

    assert!(identities.projection(parent, "Ok", 0, &Type::I64).is_err());
    assert_eq!(identities.types.get(&first), Some(&Type::String));
}

#[test]
fn unwrap_try_rejects_an_unmaterialized_result_parent() {
    let source = OwnerLocation::Temporary(ValueId(0));
    let parent = owner(0, 0);
    let definition = OwnerDefinition {
        id: parent,
        ty: result_type(),
        origin: OwnerOrigin::SsaValue { value: ValueId(0) },
        location: source.clone(),
    };
    let definitions = BTreeMap::from([(parent, definition.clone())]);
    let mut identities = OwnerIdentityRegistry::from_definitions(&[definition]).unwrap();
    let mut state = FlowState::default();

    let error = apply_action_transfers(
        &OwnerAction::UnwrapTry {
            source: source.clone(),
            result: OwnerLocation::Local(LocalId(2)),
            payload_type: Type::String,
        },
        &mut state,
        &definitions,
        &BTreeSet::new(),
        &BTreeSet::<LoanId>::new(),
        &[],
        &mut identities,
    )
    .expect_err("UnwrapTry no debe fabricar un padre ausente");

    assert!(error.contains("padre activo"));
    assert!(state.locations.is_empty());
    assert!(state.states.is_empty());
}

#[test]
fn unwrap_try_preserves_payload_identity_and_drop_destroys_it() {
    let source = OwnerLocation::Temporary(ValueId(0));
    let result = OwnerLocation::Local(LocalId(2));
    let parent = owner(0, 0);
    let definition = OwnerDefinition {
        id: parent,
        ty: result_type(),
        origin: OwnerOrigin::SsaValue { value: ValueId(0) },
        location: source.clone(),
    };
    let definitions = BTreeMap::from([(parent, definition.clone())]);
    let mut identities = OwnerIdentityRegistry::from_definitions(&[definition]).unwrap();
    let payload = identities
        .projection(parent, "Ok", 0, &Type::String)
        .expect("identidad de payload derivada del Result activo");
    let payload_location = OwnerLocation::VariantField {
        base: Box::new(source.clone()),
        variant: "Ok".into(),
        index: 0,
    };
    let mut state = FlowState::default();
    state.locations.insert(source.clone(), parent);
    state.states.insert(parent, OwnerState::Valid);
    state.locations.insert(payload_location, payload);
    state.states.insert(payload, OwnerState::Valid);

    apply_action_transfers(
        &OwnerAction::UnwrapTry {
            source: source.clone(),
            result: result.clone(),
            payload_type: Type::String,
        },
        &mut state,
        &definitions,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &[],
        &mut identities,
    )
    .expect("el payload Ok conserva su OwnerId al salir del wrapper");
    assert_eq!(state.locations.get(&result), Some(&payload));
    assert_eq!(state.states.get(&parent), Some(&OwnerState::Destroyed));
    assert_eq!(state.states.get(&payload), Some(&OwnerState::Valid));

    apply_action_loans(
        &OwnerAction::DropLocation {
            location: result.clone(),
            conditional: false,
        },
        &mut state,
        &definitions,
        &BTreeSet::new(),
        &BTreeSet::new(),
        &[],
        &mut identities,
    )
    .expect("Drop del resultado destruye su payload");
    assert!(!state.locations.contains_key(&result));
    assert_eq!(state.states.get(&payload), Some(&OwnerState::Destroyed));
}
