use super::super::capability_inventory::{
    classify_asm_type, classify_resource_instruction, classify_resource_value, AsmCapability,
};
use super::super::imports::Type;
use super::option;
use crate::resource_ir::{ResourceAccess, ResourceValue, ResourceValueOperation};
use crate::resource_ir::{ResourceInstruction, ResourceInstructionKind};
use std::collections::BTreeMap;

#[test]
fn symbol_inventory_matches_the_only_symbol_lowered_by_resource_asm() {
    let none = ResourceValue {
        id: crate::verified_ir::ValueId(0),
        ty: option(Type::I64),
        access: ResourceAccess::Own,
        kind: ResourceValueOperation::Symbol("None".into()),
    };
    assert_eq!(classify_resource_value(&none), AsmCapability::Supported);

    let named = ResourceValue {
        kind: ResourceValueOperation::Symbol("Some".into()),
        ..none.clone()
    };
    assert!(matches!(
        classify_resource_value(&named),
        AsmCapability::Unsupported(_)
    ));

    let unsupported_option = ResourceValue {
        ty: option(Type::F64),
        ..none
    };
    assert!(matches!(
        classify_resource_value(&unsupported_option),
        AsmCapability::Unsupported(_)
    ));
}

#[test]
fn instruction_inventory_classifies_resource_operations() {
    assert!(matches!(
        classify_resource_instruction(&ResourceInstruction {
            result: None,
            kind: ResourceInstructionKind::Allocate {
                allocation: crate::resource_ir::AllocationId(0),
                value: crate::verified_ir::ValueId(0),
                owner_slot: None,
                kind: crate::resource_ir::ContainerKind::List,
                capacity: 0,
            },
        }),
        AsmCapability::Supported
    ));
}

#[test]
fn type_inventory_covers_supported_and_rejected_type_variants() {
    use crate::verified_ir::BorrowKind;

    let plans = BTreeMap::new();
    let vega = |head: &str, args: Vec<Type>| Type::Vega {
        head: head.into(),
        args,
        ownership: crate::verified_ir::ValueOwnership::Owned,
    };
    let supported = [
        Type::Unit,
        Type::Bool,
        Type::I64,
        Type::String,
        Type::Resource("Error".into()),
        vega("Unit", vec![]),
        vega("Bool", vec![]),
        vega("Int", vec![]),
        vega("String", vec![]),
        vega("Error", vec![]),
        vega("List", vec![Type::I64]),
        vega("List", vec![Type::Bool]),
        vega("Map", vec![Type::I64, Type::String]),
        vega("Option", vec![Type::I64]),
    ];
    for ty in supported {
        assert_eq!(
            classify_asm_type(&ty, &plans),
            AsmCapability::Supported,
            "Type expected in Supported inventory: {ty:?}"
        );
    }

    let unsupported = [
        Type::F64,
        Type::Resource("Mutex".into()),
        vega("List", vec![Type::F64]),
        vega("Map", vec![Type::Bool, Type::I64]),
        vega("Option", vec![Type::F64]),
        vega("Result", vec![Type::I64, Type::Resource("Error".into())]),
        vega("Envelope", vec![]),
        Type::Function {
            params: vec![Type::I64],
            result: Box::new(Type::I64),
        },
        Type::Unknown("T".into()),
        Type::AnyRead,
        Type::Ref {
            kind: BorrowKind::Shared,
            pointee: Box::new(Type::I64),
        },
    ];
    for ty in unsupported {
        assert!(
            matches!(
                classify_asm_type(&ty, &plans),
                AsmCapability::Unsupported(_)
            ),
            "Type outside Supported inventory unexpectedly admitted: {ty:?}"
        );
    }
}
