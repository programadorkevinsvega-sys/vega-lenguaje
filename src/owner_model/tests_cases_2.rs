use std::collections::BTreeMap;

use super::super::{
    rebase_descendants, take_owner_with_definitions, transfer_descendants, FlowState,
    OwnerDefinition, OwnerId, OwnerIdentityKind, OwnerIdentityRegistry, OwnerLocation, OwnerOrigin,
    OwnerState,
};
use super::support::owner;
use crate::verified_ir::{LocalId, Type, ValueId, ValueOwnership};

#[test]
fn dynamic_identity_allocator_skips_reserved_ids() {
    let reserved = OwnerId {
        function: 0,
        index: 0,
        kind: OwnerIdentityKind::Phi,
    };
    let a = owner(0, 10);
    let b = owner(0, 20);
    let mut identities = OwnerIdentityRegistry::default();
    identities.types.insert(reserved, Type::Bool);
    identities.types.insert(a, Type::String);
    identities.types.insert(b, Type::String);
    let phi = identities
        .phi(0, 5, &OwnerLocation::Local(LocalId(2)), [Some(a), Some(b)])
        .unwrap();
    assert_ne!(phi, reserved);
    assert_eq!(identities.types.get(&phi), Some(&Type::String));
}

#[test]
fn distinct_phi_keys_receive_distinct_collision_free_ids() {
    let first = OwnerLocation::Local(LocalId(3));
    let second = OwnerLocation::Local(LocalId(4));
    let a = owner(0, 10);
    let b = owner(0, 20);
    let mut identities = OwnerIdentityRegistry::default();
    identities.types.insert(a, Type::String);
    identities.types.insert(b, Type::String);

    let first_phi = identities.phi(0, 7, &first, [Some(a), Some(b)]).unwrap();
    let second_phi = identities.phi(0, 7, &second, [Some(a), Some(b)]).unwrap();
    let repeated = identities.phi(0, 7, &first, [Some(a), Some(b)]).unwrap();
    assert_ne!(first_phi, second_phi);
    assert_eq!(first_phi, repeated);
    assert_eq!(identities.types.get(&first_phi), Some(&Type::String));
}

#[test]
fn distinct_projection_keys_receive_distinct_collision_free_ids() {
    let parent = owner(0, 5);
    let other_parent = owner(0, 6);
    let mut identities = OwnerIdentityRegistry::default();
    identities.types.insert(parent, Type::String);
    identities.types.insert(other_parent, Type::String);
    let left = identities
        .projection(parent, "Some", 0, &Type::String)
        .unwrap();
    let right = identities
        .projection(parent, "Some", 1, &Type::String)
        .unwrap();
    let other = identities
        .projection(other_parent, "Some", 0, &Type::String)
        .unwrap();
    let repeated = identities
        .projection(parent, "Some", 0, &Type::String)
        .unwrap();
    assert_ne!(left, right);
    assert_ne!(left, other);
    assert_eq!(left, repeated);
    assert_eq!(left.index, 0);
    assert_eq!(right.index, 1);
    assert_eq!(other.index, 2);
    assert_eq!(identities.types.get(&left), Some(&Type::String));
}

#[test]
fn phi_rejects_incompatible_incoming_owner_types() {
    let location = OwnerLocation::Local(LocalId(8));
    let a = owner(0, 10);
    let b = owner(0, 20);
    let mut identities = OwnerIdentityRegistry::default();
    identities.types.insert(a, Type::String);
    identities.types.insert(
        b,
        Type::Vega {
            head: "List".into(),
            args: vec![Type::String],
            ownership: ValueOwnership::Owned,
        },
    );
    assert!(identities.phi(0, 9, &location, [Some(a), Some(b)]).is_err());
}

#[test]
fn nested_owner_locations_follow_parent_rebinding() {
    let from = OwnerLocation::Local(LocalId(1));
    let to = OwnerLocation::Local(LocalId(2));
    let child = OwnerLocation::Field {
        base: Box::new(from.clone()),
        name: "text".into(),
    };
    let id = owner(0, 5);
    let mut state = FlowState::default();
    state.locations.insert(child, id);
    state.states.insert(id, OwnerState::Valid);

    rebase_descendants(&mut state, &from, &to).expect("rebase child");
    let expected = OwnerLocation::Field {
        base: Box::new(to),
        name: "text".into(),
    };
    assert_eq!(state.locations.get(&expected), Some(&id));
    assert_eq!(state.states.get(&id), Some(&OwnerState::Valid));
}

#[test]
fn reused_temporary_slot_selects_a_fresh_ssa_owner() {
    let location = OwnerLocation::Local(LocalId(4));
    let old = owner(0, 1);
    let fresh = owner(0, 2);
    let mut definitions = BTreeMap::new();
    definitions.insert(
        old,
        OwnerDefinition {
            id: old,
            ty: Type::String,
            origin: OwnerOrigin::SsaValue { value: ValueId(1) },
            location: location.clone(),
        },
    );
    definitions.insert(
        fresh,
        OwnerDefinition {
            id: fresh,
            ty: Type::String,
            origin: OwnerOrigin::SsaValue { value: ValueId(2) },
            location: location.clone(),
        },
    );
    let mut state = FlowState::default();
    state.states.insert(old, OwnerState::Destroyed);

    let selected = take_owner_with_definitions(&mut state, &location, &definitions, &[])
        .expect("next SSA owner in reused slot");
    assert_eq!(selected, fresh);
    assert_eq!(state.states.get(&fresh), Some(&OwnerState::InTransit));
}

#[test]
fn dropping_a_parent_retires_nested_owner_once() {
    let parent = OwnerLocation::Local(LocalId(0));
    let child_location = OwnerLocation::GenericPayload {
        base: Box::new(parent.clone()),
        index: 2,
    };
    let id = owner(0, 8);
    let mut state = FlowState::default();
    state.locations.insert(child_location.clone(), id);
    state.states.insert(id, OwnerState::Valid);

    transfer_descendants(&mut state, &parent, OwnerState::Destroyed);
    assert!(!state.locations.contains_key(&child_location));
    assert_eq!(state.states.get(&id), Some(&OwnerState::Destroyed));
    transfer_descendants(&mut state, &parent, OwnerState::Destroyed);
    assert_eq!(state.states.get(&id), Some(&OwnerState::Destroyed));
}
