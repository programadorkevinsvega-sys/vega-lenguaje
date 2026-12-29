use super::*;

fn owner(function: u32, index: u32) -> OwnerId {
    OwnerId {
        function,
        index,
        kind: OwnerIdentityKind::SsaValue,
    }
}

fn projection_model(index: u32) -> OwnerFunction {
    let parent = owner(0, 0);
    let parent_location = OwnerLocation::Local(LocalId(0));
    OwnerFunction {
        name: "projection".into(),
        function_index: 0,
        return_type: Type::Unit,
        parameters: Vec::new(),
        temporary_values: Vec::new(),
        value_bindings: vec![OwnerValueBinding {
            value: ValueId(0),
            ty: Type::String,
            location: parent_location.clone(),
            owner: Some(parent),
        }],
        definitions: vec![
            OwnerDefinition {
                id: parent,
                ty: Type::String,
                origin: OwnerOrigin::SsaValue { value: ValueId(0) },
                location: parent_location.clone(),
            },
            OwnerDefinition {
                id: OwnerId {
                    function: 0,
                    index,
                    kind: OwnerIdentityKind::Projection,
                },
                ty: Type::String,
                origin: OwnerOrigin::GenericPayload {
                    parent: ValueId(0),
                    index: 0,
                },
                location: OwnerLocation::GenericPayload {
                    base: Box::new(parent_location.clone()),
                    index: 0,
                },
            },
        ],
        tracked_locations: vec![parent_location],
        tracked_loans: Vec::new(),
        external_calls: Vec::new(),
        blocks: vec![OwnerBlock {
            id: 0,
            actions: Vec::new(),
            terminator: OwnershipTerminator::Return(None),
        }],
        entry: 0,
    }
}
