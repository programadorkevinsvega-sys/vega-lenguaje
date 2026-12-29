use super::*;

#[test]
fn every_resource_instruction_variant_has_an_explicit_inventory_decision() {
    use crate::owner_model::{OwnerId, OwnerIdentityKind};
    use crate::ownership_cfg::{LoanId, OwnershipTerminator, PlacePath};
    use crate::resource_ir::{
        AllocationId, ContainerKind, DynamicElementId, ElementRole, ListOperation,
        ListReadOperation, ListReadSignature, MapOperation, MapReadOperation,
    };
    use crate::verified_ir::InstructionKind as I;
    use crate::verified_ir::{
        BinarySemantics, BorrowKind, FrontendPattern, OverflowMode, UnaryOp, ValueId,
    };

    let value = ValueId(0);
    let local = crate::verified_ir::LocalId(0);
    let place = PlacePath::root(local);
    let list_element = DynamicElementId {
        container: value,
        ordinal: 0,
        role: ElementRole::ListValue,
    };
    let map_key = DynamicElementId {
        container: value,
        ordinal: 0,
        role: ElementRole::MapKey,
    };
    let map_value = DynamicElementId {
        container: value,
        ordinal: 1,
        role: ElementRole::MapValue,
    };
    let owner = OwnerId {
        function: 0,
        index: 0,
        kind: OwnerIdentityKind::SsaValue,
    };
    let list_type = Type::Vega {
        head: "List".into(),
        args: vec![Type::I64],
        ownership: crate::verified_ir::ValueOwnership::Owned,
    };
    let result_signature = ListReadSignature {
        container_type: list_type,
        argument_types: vec![Type::I64],
        result_type: option(Type::I64),
    };
    let supported = [
        I::Allocate {
            allocation: AllocationId(0),
            value,
            owner_slot: Some(local),
            kind: ContainerKind::List,
            capacity: 4,
        },
        I::Allocate {
            allocation: AllocationId(1),
            value,
            owner_slot: Some(local),
            kind: ContainerKind::Map,
            capacity: 4,
        },
        I::AllocateString {
            allocation: AllocationId(2),
            value,
            owner_slot: Some(local),
            owner,
            bytes: vec![b'x'],
            byte_len: 1,
            capacity: 1,
        },
        I::ConstructStruct {
            value,
            name: "Envelope".into(),
            arguments: vec![value],
            owner_slot: Some(local),
        },
        I::ConstructResult {
            value,
            variant: "Ok".into(),
            payload: value,
            owner_slot: Some(local),
        },
        I::ListInsert {
            container: value,
            element: value,
            id: list_element,
        },
        I::ListClone {
            call: value,
            source: value,
            owner_slot: Some(local),
        },
        I::MapInsert {
            container: value,
            key: value,
            value,
            key_id: map_key,
            value_id: map_value,
        },
        I::MapRead {
            call: value,
            container: value,
            operation: MapReadOperation::Len,
            arguments: vec![],
        },
        I::ListMutate {
            call: value,
            container: value,
            operation: ListOperation::Push,
            arguments: vec![value],
            inserted_id: Some(list_element),
        },
        I::ListRead {
            call: value,
            container: value,
            operation: ListReadOperation::Get,
            arguments: vec![value],
            signature: result_signature,
        },
        I::MapMutate {
            call: value,
            container: value,
            operation: MapOperation::Clear,
            arguments: vec![],
            inserted_key_id: None,
            inserted_value_id: None,
        },
        I::InitializeOwner {
            place: place.clone(),
        },
        I::ReadOwner {
            place: place.clone(),
        },
        I::MoveOwner {
            place: place.clone(),
        },
        I::BorrowOwner {
            place: place.clone(),
            mutable: true,
        },
        I::EndResourceBorrow { loan: LoanId(0) },
        I::DropOwner {
            place: place.clone(),
            ty: Type::String,
            conditional: true,
        },
        I::AssignOwner {
            local,
            value,
            replaces_owner: true,
        },
        I::AssignLocal { local, value },
        I::BindPattern {
            source: place.clone(),
            local,
        },
        I::AssignPlace {
            target: value,
            value,
        },
        I::Invoke { call: value },
        I::Evaluate(value),
        I::AssumeVariant {
            place,
            variant: "Some".into(),
        },
    ];
    for instruction in supported {
        assert_eq!(
            classify_resource_instruction(&instruction),
            AsmCapability::Supported,
            "Resource instruction unexpectedly absent from Supported inventory: {instruction:?}"
        );
    }

    let unsupported = I::MapClone {
        call: value,
        source: value,
        owner_slot: Some(local),
    };
    assert!(matches!(
        classify_resource_instruction(&unsupported),
        AsmCapability::Unsupported(_)
    ));

    let scalar_unsupported = [
        I::Const {
            value: Constant::I64(1),
        },
        I::LoadCopy { local },
        I::Store { local, value },
        I::MoveOut { local },
        I::Borrow {
            local,
            kind: BorrowKind::Shared,
        },
        I::EndBorrow { borrow: value },
        I::Unary {
            op: UnaryOp::Negate,
            operand: value,
            integer_overflow: Some(OverflowMode::Checked),
        },
        I::Binary {
            op: crate::verified_ir::BinaryOp::Add,
            left: value,
            right: value,
            semantics: BinarySemantics::Integer {
                overflow: OverflowMode::Checked,
            },
        },
        I::Call {
            callee: "f".into(),
            args: vec![value],
        },
        I::Print { value },
        I::Drop { local },
    ];
    for instruction in scalar_unsupported {
        assert!(
            matches!(
                classify_resource_instruction(&instruction),
                AsmCapability::Unsupported(_)
            ),
            "Scalar instruction must not be admitted through Resource inventory: {instruction:?}"
        );
    }

    let terminators = [
        OwnershipTerminator::Jump(0),
        OwnershipTerminator::Branch {
            condition: value,
            then_block: 0,
            else_block: 1,
        },
        OwnershipTerminator::Match {
            scrutinee: value,
            arms: vec![(FrontendPattern::Wildcard, 0)],
            otherwise: 1,
        },
        OwnershipTerminator::ForNext {
            iterable: value,
            pattern: FrontendPattern::Wildcard,
            mutable: false,
            body: 0,
            exit: 1,
        },
        OwnershipTerminator::Try {
            operand: value,
            result: value,
            error_conversion: None,
            success: 0,
            error: 1,
        },
        OwnershipTerminator::Return(Some(value)),
        OwnershipTerminator::Propagate {
            operand: value,
            result: value,
            error_conversion: None,
        },
        OwnershipTerminator::Unreachable,
    ];
    for terminator in terminators {
        assert_eq!(
            classify_resource_terminator(&terminator),
            AsmCapability::Supported,
            "CFG terminator unexpectedly absent from ASM inventory: {terminator:?}"
        );
    }
}
