use super::super::{
    checked_index, checked_payload_index, join_states, take_owner, verify_function_model,
    verify_module, FlowState, OwnerBlock, OwnerDefinition, OwnerFunction, OwnerId,
    OwnerIdentityKind, OwnerIdentityRegistry, OwnerLocation, OwnerModule, OwnerOrigin, OwnerState,
};
use super::support::owner;
use crate::ownership_cfg::{LoanId, OwnershipTerminator};
use crate::verified_ir::{LocalId, Type, ValueId};

#[test]
fn owner_registry_reuses_typed_projection_ids_for_the_same_payload() {
    let parent = owner(0, 0);
    let mut identities = OwnerIdentityRegistry::default();
    identities.types.insert(parent, Type::String);

    let first = identities
        .projection(parent, "Some", 0, &Type::String)
        .expect("identidad del payload");
    let repeated = identities
        .projection(parent, "Some", 0, &Type::String)
        .expect("misma identidad del payload");
    let other_field = identities
        .projection(parent, "Some", 1, &Type::String)
        .expect("identidad de otro campo");

    assert_eq!(first, repeated);
    assert_ne!(first, other_field);
    assert_eq!(first.kind, OwnerIdentityKind::Projection);
}

#[test]
fn phi_and_active_states_reject_cross_function_owner_ids() {
    let location = OwnerLocation::Local(LocalId(9));
    let local = owner(0, 10);
    let foreign = OwnerId {
        function: 1,
        index: 11,
        kind: OwnerIdentityKind::SsaValue,
    };
    let mut identities = OwnerIdentityRegistry::default();
    identities.types.insert(local, Type::String);
    identities.types.insert(foreign, Type::String);
    assert!(identities
        .phi(0, 2, &location, [Some(local), Some(foreign)])
        .is_err());

    let mut state = FlowState::default();
    state.states.insert(foreign, OwnerState::Valid);
    assert!(identities
        .verify_known_types(super::super::flow_state_join::active_owner_ids(&state), 0)
        .is_err());
}

#[test]
fn location_indices_fail_closed_and_dynamic_indices_are_distinct() {
    assert_eq!(checked_payload_index(3, 2, 1, "map value").unwrap(), 7);
    assert!(checked_payload_index(usize::MAX, 2, 1, "map value").is_err());
    if usize::BITS > 32 {
        assert!(checked_index(usize::MAX, "list element").is_err());
    } else {
        assert_eq!(checked_index(usize::MAX, "list element").unwrap(), u32::MAX);
    }

    let base = OwnerLocation::Local(LocalId(1));
    let dynamic_index = OwnerLocation::DynamicIndex {
        base: Box::new(base.clone()),
    };
    let max_payload = OwnerLocation::GenericPayload {
        base: Box::new(base.clone()),
        index: u32::MAX,
    };
    let first_call_payload = OwnerLocation::DynamicPayload {
        base: Box::new(base.clone()),
        operation: ValueId(10),
        index: 0,
    };
    let second_call_payload = OwnerLocation::DynamicPayload {
        base: Box::new(base),
        operation: ValueId(11),
        index: 0,
    };
    assert_ne!(dynamic_index, max_payload);
    assert_ne!(first_call_payload, second_call_payload);
}

#[test]
fn verifier_rejects_owner_ids_with_wrong_category_or_non_deterministic_index() {
    let verify_bad_definition = |id: OwnerId| {
        let function = OwnerFunction {
            name: "invalid_identity".into(),
            function_index: 0,
            return_type: Type::Unit,
            parameters: Vec::new(),
            temporary_values: Vec::new(),
            value_bindings: Vec::new(),
            definitions: vec![OwnerDefinition {
                id,
                ty: Type::String,
                origin: OwnerOrigin::SsaValue { value: ValueId(0) },
                location: OwnerLocation::Temporary(ValueId(0)),
            }],
            tracked_locations: vec![OwnerLocation::Temporary(ValueId(0))],
            tracked_loans: Vec::new(),
            external_calls: Vec::new(),
            blocks: vec![OwnerBlock {
                id: 0,
                actions: Vec::new(),
                terminator: OwnershipTerminator::Unreachable,
            }],
            entry: 0,
        };
        verify_function_model(&function)
    };
    let wrong_category = OwnerId {
        function: 0,
        index: 0,
        kind: OwnerIdentityKind::Parameter,
    };
    let unstable_index = OwnerId {
        function: 0,
        index: 9,
        kind: OwnerIdentityKind::SsaValue,
    };
    assert!(verify_bad_definition(wrong_category)
        .unwrap_err()
        .contains("categoría"));
    assert!(verify_bad_definition(unstable_index)
        .unwrap_err()
        .contains("determinista"));
}

#[test]
fn owner_definition_registry_rejects_duplicate_logical_ids() {
    let id = owner(0, 3);
    let first = OwnerDefinition {
        id,
        ty: Type::String,
        origin: OwnerOrigin::SsaValue { value: ValueId(1) },
        location: OwnerLocation::Temporary(ValueId(1)),
    };
    let duplicate = OwnerDefinition {
        id,
        ty: Type::String,
        origin: OwnerOrigin::SsaValue { value: ValueId(2) },
        location: OwnerLocation::Temporary(ValueId(2)),
    };
    assert!(OwnerIdentityRegistry::from_definitions(&[first, duplicate]).is_err());
}

#[test]
fn owner_module_rejects_duplicate_function_identity_namespaces() {
    let function = |name: &str| OwnerFunction {
        name: name.into(),
        function_index: 4,
        return_type: Type::Unit,
        parameters: Vec::new(),
        temporary_values: Vec::new(),
        value_bindings: Vec::new(),
        definitions: Vec::new(),
        tracked_locations: Vec::new(),
        tracked_loans: Vec::new(),
        external_calls: Vec::new(),
        blocks: vec![OwnerBlock {
            id: 0,
            actions: Vec::new(),
            terminator: OwnershipTerminator::Unreachable,
        }],
        entry: 0,
    };
    let errors = verify_module(&[function("first"), function("second")])
        .expect_err("function identity namespace must be unique");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("índice de función duplicado")));

    let duplicate_functions = [function("same"), function("same")];
    let duplicate_names = verify_module(&duplicate_functions)
        .expect_err("function names must be unique in the owner model");
    assert!(duplicate_names
        .iter()
        .any(|error| error.message.contains("nombre de función duplicado")));
    assert_eq!(
        crate::owner_model::verify(&OwnerModule {
            functions: duplicate_functions.to_vec(),
        })
        .expect_err("final verification must reject duplicate function names"),
        duplicate_names
    );
}

#[test]
fn taking_an_in_transit_owner_rejects_active_loans() {
    let location = OwnerLocation::Local(LocalId(3));
    let id = owner(0, 12);
    let mut state = FlowState::default();
    state.transit.insert(location.clone(), id);
    state.states.insert(id, OwnerState::InTransit);
    state.loans.insert(LoanId(4), (id, false));

    assert!(take_owner(&mut state, &location)
        .unwrap_err()
        .contains("préstamos activos"));
    assert_eq!(state.transit.get(&location), Some(&id));
    assert_eq!(state.states.get(&id), Some(&OwnerState::InTransit));
}

#[test]
fn taking_an_in_transit_owner_rejects_inconsistent_state() {
    let location = OwnerLocation::Local(LocalId(3));
    let id = owner(0, 13);
    let mut state = FlowState::default();
    state.transit.insert(location.clone(), id);
    state.states.insert(id, OwnerState::Valid);

    assert!(take_owner(&mut state, &location)
        .unwrap_err()
        .contains("estado inválido"));
    assert_eq!(state.transit.get(&location), Some(&id));
}

#[test]
fn owner_identity_survives_rebinding_between_locals() {
    let first = OwnerLocation::Local(LocalId(1));
    let second = OwnerLocation::Local(LocalId(9));
    let id = owner(2, 41);
    let mut state = FlowState::default();
    state.locations.insert(first.clone(), id);
    state.states.insert(id, OwnerState::Valid);

    let moved = take_owner(&mut state, &first).expect("move out");
    state.transit.insert(first.clone(), moved);
    let moved = take_owner(&mut state, &first).expect("take in-transit owner");
    state.locations.insert(second.clone(), moved);
    state.states.insert(moved, OwnerState::Valid);

    assert_eq!(state.locations.get(&second), Some(&id));
    assert!(!state.locations.contains_key(&first));
}

#[test]
fn owner_phi_is_stable_and_merges_distinct_branch_values() {
    let location = OwnerLocation::Local(LocalId(3));
    let a = owner(0, 10);
    let b = owner(0, 20);
    let mut left = FlowState::default();
    left.locations.insert(location.clone(), a);
    left.states.insert(a, OwnerState::Valid);
    let mut right = FlowState::default();
    right.locations.insert(location.clone(), b);
    right.states.insert(b, OwnerState::Valid);

    let mut identities = OwnerIdentityRegistry::default();
    identities.types.insert(a, Type::String);
    identities.types.insert(b, Type::String);
    let joined = join_states(&left, &right, 0, 7, &mut identities).expect("valid owner phi");
    let phi = *joined.locations.get(&location).expect("phi location");
    assert_eq!(phi.kind, OwnerIdentityKind::Phi);
    assert_eq!(joined.states.get(&phi), Some(&OwnerState::Valid));
    assert_eq!(identities.types.get(&phi), Some(&Type::String));
    let mut reversed = OwnerIdentityRegistry::default();
    reversed.types.insert(a, Type::String);
    reversed.types.insert(b, Type::String);
    assert_eq!(
        joined,
        join_states(&right, &left, 0, 7, &mut reversed).expect("deterministic phi")
    );
}
