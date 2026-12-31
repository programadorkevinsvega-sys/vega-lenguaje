use super::*;
use crate::frontend_model::{Type, ValueId};

#[test]
fn collection_allocation_requires_a_canonical_owner_identity() {
    let value = ValueId(3);
    let owner = crate::owner_model::OwnerId {
        function: 0,
        index: 0,
        kind: crate::owner_model::OwnerIdentityKind::SsaValue,
    };
    let location = crate::owner_model::OwnerLocation::Temporary(value);
    let mut function = ResourceSsaFunction {
        name: "main".into(),
        params: Vec::new(),
        generic_params: Vec::new(),
        generic_bounds: Vec::new(),
        attributes: Vec::new(),
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        owner_model: crate::owner_model::OwnerFunction {
            name: "main".into(),
            function_index: 0,
            return_type: Type::Unit,
            parameters: Vec::new(),
            temporary_values: Vec::new(),
            value_bindings: vec![crate::owner_model::OwnerValueBinding {
                value,
                ty: Type::Resource("List".into()),
                location: location.clone(),
                owner: Some(owner),
            }],
            definitions: vec![crate::owner_model::OwnerDefinition {
                id: owner,
                ty: Type::Resource("List".into()),
                origin: crate::owner_model::OwnerOrigin::SsaValue { value },
                location,
            }],
            tracked_locations: Vec::new(),
            tracked_loans: Vec::new(),
            external_calls: Vec::new(),
            blocks: Vec::new(),
            entry: 0,
        },
        locals: Vec::new(),
        values: Vec::new(),
        temporary_values: Vec::new(),
        blocks: Vec::new(),
        entry: 0,
    };

    assert!(verify_container_owner(&function, value, None, ContainerKind::List).is_ok());
    assert!(verify_container_owner(&function, value, None, ContainerKind::Map).is_err());

    function.owner_model.value_bindings[0].owner = None;
    assert!(verify_container_owner(&function, value, None, ContainerKind::List).is_err());
}

#[test]
fn string_allocation_requires_its_canonical_owner_identity() {
    let value = ValueId(4);
    let owner = crate::owner_model::OwnerId {
        function: 0,
        index: 0,
        kind: crate::owner_model::OwnerIdentityKind::SsaValue,
    };
    let location = crate::owner_model::OwnerLocation::Temporary(value);
    let function = ResourceSsaFunction {
        name: "main".into(),
        params: Vec::new(),
        generic_params: Vec::new(),
        generic_bounds: Vec::new(),
        attributes: Vec::new(),
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        owner_model: crate::owner_model::OwnerFunction {
            name: "main".into(),
            function_index: 0,
            return_type: Type::Unit,
            parameters: Vec::new(),
            temporary_values: Vec::new(),
            value_bindings: vec![crate::owner_model::OwnerValueBinding {
                value,
                ty: Type::String,
                location: location.clone(),
                owner: Some(owner),
            }],
            definitions: vec![crate::owner_model::OwnerDefinition {
                id: owner,
                ty: Type::String,
                origin: crate::owner_model::OwnerOrigin::SsaValue { value },
                location,
            }],
            tracked_locations: Vec::new(),
            tracked_loans: Vec::new(),
            external_calls: Vec::new(),
            blocks: Vec::new(),
            entry: 0,
        },
        locals: Vec::new(),
        values: Vec::new(),
        temporary_values: Vec::new(),
        blocks: Vec::new(),
        entry: 0,
    };
    assert!(verify_string_owner(&function, value, None).is_ok());
}

#[test]
fn string_allocation_rejects_missing_or_mismatched_owner_identity() {
    let value = ValueId(4);
    let mut function = ResourceSsaFunction {
        name: "main".into(),
        params: Vec::new(),
        generic_params: Vec::new(),
        generic_bounds: Vec::new(),
        attributes: Vec::new(),
        is_async: false,
        return_type: Type::Unit,
        return_origin: None,
        owner_model: crate::owner_model::OwnerFunction {
            name: "main".into(),
            function_index: 0,
            return_type: Type::Unit,
            parameters: Vec::new(),
            temporary_values: Vec::new(),
            value_bindings: Vec::new(),
            definitions: Vec::new(),
            tracked_locations: Vec::new(),
            tracked_loans: Vec::new(),
            external_calls: Vec::new(),
            blocks: Vec::new(),
            entry: 0,
        },
        locals: Vec::new(),
        values: Vec::new(),
        temporary_values: Vec::new(),
        blocks: Vec::new(),
        entry: 0,
    };
    assert!(verify_string_owner(&function, value, None).is_err());
    function
        .owner_model
        .value_bindings
        .push(crate::owner_model::OwnerValueBinding {
            value,
            ty: Type::String,
            location: crate::owner_model::OwnerLocation::Temporary(value),
            owner: None,
        });
    assert!(verify_string_owner(&function, value, None).is_err());
}

#[test]
fn string_payload_preserves_empty_and_multibyte_utf8_bytes() {
    let (empty, empty_len) = string_payload("").unwrap();
    assert!(empty.is_empty());
    assert_eq!(empty_len, 0);

    let source = "Vega — ñ 🦀";
    let (bytes, byte_len) = string_payload(source).unwrap();
    assert_eq!(bytes, source.as_bytes());
    assert_eq!(byte_len as usize, source.len());
    assert_ne!(byte_len as usize, source.chars().count());
}

#[test]
fn dynamic_element_ids_distinguish_map_key_and_value() {
    let container = ValueId(7);
    let key = DynamicElementId {
        container,
        ordinal: 0,
        role: ElementRole::MapKey,
    };
    let value = DynamicElementId {
        container,
        ordinal: 0,
        role: ElementRole::MapValue,
    };
    assert_ne!(key, value);
    assert_eq!(key.container, value.container);
    assert_eq!(key.ordinal, value.ordinal);
}

#[test]
fn allocation_ids_are_stable_for_function_and_value_pair() {
    assert_eq!(allocation_id(2, ValueId(9)), allocation_id(2, ValueId(9)));
    assert_ne!(allocation_id(2, ValueId(9)), allocation_id(3, ValueId(9)));
}

#[test]
fn dynamic_mutation_ids_are_unique_per_insert_call() {
    let container = ValueId(7);
    let first = mutation_element_id(container, ValueId(20), ElementRole::ListValue);
    let second = mutation_element_id(container, ValueId(21), ElementRole::ListValue);
    assert_ne!(first, second);

    let key = mutation_element_id(container, ValueId(22), ElementRole::MapKey);
    let value = mutation_element_id(container, ValueId(22), ElementRole::MapValue);
    assert_ne!(key, value);
    assert_eq!(key.ordinal, value.ordinal);
    assert_eq!(key.container, value.container);
}
