use super::*;
use crate::resource_ir::{ResourceAccess, ResourceValue, ResourceValueOperation};
use crate::verified_ir::{Constant, InstructionKind};

fn fixture_resources(path: &std::path::Path) -> crate::resource_ir::ResourceSsaModule {
    let source = std::fs::read_to_string(path).expect("read fixture");
    let tokens = crate::lexer::Lexer::new(&source)
        .tokenize()
        .expect("fixture tokens");
    let program = crate::parser::Parser::new(tokens)
        .parse_program()
        .expect("fixture AST");
    let contracts = std::fs::read_to_string("contracts/externals.vgc")
        .ok()
        .map(|text| crate::contracts::ContractRegistry::parse(&text).expect("contracts"))
        .unwrap_or_default();
    let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
    assert!(type_errors.is_empty(), "{path:?}: {type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, facts.clone());
    assert!(
        ownership_errors.is_empty(),
        "{path:?}: {ownership_errors:#?}"
    );
    crate::ir_lowering::lower(&program, &facts, &ownership_facts)
        .expect("verified IR")
        .resource_ssa
        .expect("Resource SSA")
}

fn instruction_tag(instruction: &InstructionKind) -> &'static str {
    use InstructionKind as I;
    match instruction {
        I::Allocate {
            kind: crate::resource_ir::ContainerKind::List,
            ..
        } => "Allocate.List",
        I::Allocate {
            kind: crate::resource_ir::ContainerKind::Map,
            ..
        } => "Allocate.Map",
        I::AllocateString { .. } => "AllocateString",
        I::ConstructStruct { .. } => "ConstructStruct",
        I::ConstructResult { .. } => "ConstructResult",
        I::ListInsert { .. } => "ListInsert",
        I::ListClone { .. } => "ListClone",
        I::MapInsert { .. } => "MapInsert",
        I::MapRead { .. } => "MapRead",
        I::ListMutate { .. } => "ListMutate",
        I::ListRead { .. } => "ListRead",
        I::MapMutate { .. } => "MapMutate",
        I::InitializeOwner { .. } => "InitializeOwner",
        I::ReadOwner { .. } => "ReadOwner",
        I::MoveOwner { .. } => "MoveOwner",
        I::BorrowOwner { .. } => "BorrowOwner",
        I::EndResourceBorrow { .. } => "EndResourceBorrow",
        I::DropOwner { .. } => "DropOwner",
        I::AssignOwner { .. } => "AssignOwner",
        I::AssignLocal { .. } => "AssignLocal",
        I::AssignPlace { .. } => "AssignPlace",
        I::BindPattern { .. } => "BindPattern",
        I::Invoke { .. } => "Invoke",
        I::Evaluate(_) => "Evaluate",
        I::AssumeVariant { .. } => "AssumeVariant",
        I::MapClone { .. } => "MapClone",
        I::Const { .. } => "Const",
        I::LoadCopy { .. } => "LoadCopy",
        I::Store { .. } => "Store",
        I::MoveOut { .. } => "MoveOut",
        I::Borrow { .. } => "Borrow",
        I::EndBorrow { .. } => "EndBorrow",
        I::Unary { .. } => "Unary",
        I::Binary { .. } => "Binary",
        I::Call { .. } => "Call",
        I::Print { .. } => "Print",
        I::Drop { .. } => "Drop",
    }
}

fn value_tag(value: &ResourceValue) -> String {
    use ResourceValueOperation as V;
    match &value.kind {
        V::Bool(_) => "Value.Bool".into(),
        V::I64(_) => "Value.I64".into(),
        V::F64Bits(_) => "Value.F64Bits".into(),
        V::String(_) => "Value.String".into(),
        V::Local(_) => "Value.Local".into(),
        V::Symbol(name) if name == "None" => "Value.Symbol.None".into(),
        V::Symbol(name) if name == "unit" => "Value.Symbol.unit".into(),
        V::Symbol(_) => "Value.Symbol.other".into(),
        V::Unary { .. } => "Value.Unary".into(),
        V::Binary { .. } => "Value.Binary".into(),
        V::Call { .. } => "Value.Call".into(),
        V::Field { .. } => "Value.Field".into(),
        V::Index { .. } => "Value.Index".into(),
        V::Try(_) => "Value.Try".into(),
        V::Await(_) => "Value.Await".into(),
        V::Lambda { .. } => "Value.Lambda".into(),
        V::List(_) => "Value.List".into(),
        V::Map(_) => "Value.Map".into(),
    }
}

fn terminator_tag(terminator: &OwnershipTerminator) -> &'static str {
    match terminator {
        OwnershipTerminator::Jump(_) => "Terminator.Jump",
        OwnershipTerminator::Branch { .. } => "Terminator.Branch",
        OwnershipTerminator::Match { .. } => "Terminator.Match",
        OwnershipTerminator::ForNext { .. } => "Terminator.ForNext",
        OwnershipTerminator::Try { .. } => "Terminator.Try",
        OwnershipTerminator::Return(_) => "Terminator.Return",
        OwnershipTerminator::Propagate { .. } => "Terminator.Propagate",
        OwnershipTerminator::Unreachable => "Terminator.Unreachable",
    }
}

fn instruction_mentions_type(
    instruction: &InstructionKind,
    function: &crate::resource_ir::ResourceSsaFunction,
    specialization: &str,
) -> bool {
    let value_has_type = |id: crate::verified_ir::ValueId| {
        function
            .values
            .iter()
            .find(|value| value.id == id)
            .is_some_and(|value| type_key(&value.ty) == specialization)
    };
    let local_has_type = |id: crate::verified_ir::LocalId| {
        function
            .locals
            .iter()
            .find(|(local, _, _)| *local == id)
            .is_some_and(|(_, ty, _)| type_key(ty) == specialization)
    };
    let function_has_type = function
        .locals
        .iter()
        .any(|(_, ty, _)| type_key(ty) == specialization)
        || function
            .values
            .iter()
            .any(|value| type_key(&value.ty) == specialization);
    use InstructionKind as I;
    match instruction {
        I::Allocate { value, .. } | I::AllocateString { value, .. } => value_has_type(*value),
        I::ConstructStruct {
            value, arguments, ..
        } => value_has_type(*value) || arguments.iter().copied().any(value_has_type),
        I::ConstructResult { value, payload, .. } => {
            value_has_type(*value) || value_has_type(*payload)
        }
        I::ListInsert {
            container, element, ..
        } => value_has_type(*container) || value_has_type(*element),
        I::ListClone { call, source, .. } | I::MapClone { call, source, .. } => {
            value_has_type(*call) || value_has_type(*source)
        }
        I::MapInsert {
            container,
            key,
            value,
            ..
        } => value_has_type(*container) || value_has_type(*key) || value_has_type(*value),
        I::MapRead {
            call,
            container,
            arguments,
            ..
        }
        | I::ListMutate {
            call,
            container,
            arguments,
            ..
        }
        | I::ListRead {
            call,
            container,
            arguments,
            ..
        }
        | I::MapMutate {
            call,
            container,
            arguments,
            ..
        } => {
            value_has_type(*call)
                || value_has_type(*container)
                || arguments.iter().copied().any(value_has_type)
        }
        I::InitializeOwner { place }
        | I::ReadOwner { place }
        | I::MoveOwner { place }
        | I::BorrowOwner { place, .. }
        | I::BindPattern { source: place, .. }
        | I::AssumeVariant { place, .. } => local_has_type(place.local) || function_has_type,
        I::EndResourceBorrow { .. } => function_has_type,
        I::DropOwner { ty, place, .. } => {
            type_key(ty) == specialization || local_has_type(place.local)
        }
        I::AssignOwner { local, value, .. } | I::AssignLocal { local, value } => {
            local_has_type(*local) || value_has_type(*value) || function_has_type
        }
        I::AssignPlace { target, value } => {
            value_has_type(*target) || value_has_type(*value) || function_has_type
        }
        I::Invoke { call } | I::Evaluate(call) => value_has_type(*call),
        I::Const { .. }
        | I::LoadCopy { .. }
        | I::Store { .. }
        | I::MoveOut { .. }
        | I::Borrow { .. }
        | I::EndBorrow { .. }
        | I::Unary { .. }
        | I::Binary { .. }
        | I::Call { .. }
        | I::Print { .. }
        | I::Drop { .. } => false,
    }
}

fn type_key(ty: &Type) -> String {
    match ty {
        Type::Unit => "Unit".into(),
        Type::Bool => "Bool".into(),
        Type::I64 => "Int".into(),
        Type::F64 => "Float".into(),
        Type::String => "String".into(),
        Type::Resource(name) => name.clone(),
        Type::Vega { head, args, .. } if args.is_empty() => head.clone(),
        Type::Vega { head, args, .. } => format!(
            "{}[{}]",
            head,
            args.iter().map(type_key).collect::<Vec<_>>().join(", ")
        ),
        other => format!("{other:?}"),
    }
}

fn option(inner: Type) -> Type {
    Type::Vega {
        head: "Option".into(),
        args: vec![inner],
        ownership: crate::verified_ir::ValueOwnership::Owned,
    }
}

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
fn instruction_inventory_rejects_scalar_variants_outside_resource_dispatch() {
    assert!(matches!(
        classify_resource_instruction(&InstructionKind::Allocate {
            allocation: crate::resource_ir::AllocationId(0),
            value: crate::verified_ir::ValueId(0),
            owner_slot: None,
            kind: crate::resource_ir::ContainerKind::List,
            capacity: 0,
        }),
        AsmCapability::Supported
    ));
    assert!(matches!(
        classify_resource_instruction(&InstructionKind::Const {
            value: Constant::I64(1),
        }),
        AsmCapability::Unsupported(_)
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

#[test]
fn supported_inventory_cases_are_bound_to_lowered_specializations() {
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string("tests/seguridad/asm-supported-execution-v1.json")
            .expect("ASM execution inventory"),
    )
    .expect("valid ASM execution inventory JSON");
    assert_eq!(manifest["schema"], "vega.asm-supported-execution.v1");
    let cases = manifest["cases"].as_array().expect("case array");
    let mut covered =
        std::collections::BTreeMap::<String, std::collections::BTreeSet<String>>::new();
    for case in cases {
        let kind = case["kind"].as_str().unwrap_or("instruction");
        let variant = case["variant"].as_str().expect("variant");
        let fixture_name = case["fixture"].as_str().expect("fixture");
        let specialization = case["specialization"].as_str().expect("specialization");
        let path = std::path::Path::new("tests/seguridad/positivos").join(fixture_name);
        let resources = fixture_resources(&path);
        let mut observed_variant = false;
        let mut specialization_type = None;
        for function in &resources.functions {
            if type_key(&function.return_type) == specialization {
                specialization_type = Some(&function.return_type);
            }
            for (_, ty, _) in &function.locals {
                if type_key(ty) == specialization {
                    specialization_type = Some(ty);
                }
            }
            for value in &function.values {
                if type_key(&value.ty) == specialization {
                    specialization_type = Some(&value.ty);
                }
            }
            if kind == "value" {
                for value in &function.values {
                    if value_tag(value) == variant && type_key(&value.ty) == specialization {
                        assert_eq!(
                                classify_resource_value(value),
                                AsmCapability::Supported,
                                "manifest claims unsupported value lowering: {variant} in {fixture_name}"
                            );
                        observed_variant = true;
                    }
                }
            }
            for block in &function.blocks {
                match kind {
                    "instruction" => {
                        for instruction in &block.instructions {
                            if instruction_tag(instruction) == variant
                                && instruction_mentions_type(instruction, function, specialization)
                            {
                                assert_eq!(
                                        classify_resource_instruction(instruction),
                                        AsmCapability::Supported,
                                        "manifest claims unsupported lowering: {variant} in {fixture_name}"
                                    );
                                observed_variant = true;
                            }
                        }
                    }
                    "terminator" if terminator_tag(&block.terminator) == variant => {
                        assert_eq!(
                                classify_resource_terminator(&block.terminator),
                                AsmCapability::Supported,
                                "manifest claims unsupported terminator lowering: {variant} in {fixture_name}"
                            );
                        observed_variant = true;
                    }
                    "type" => {}
                    "value" => {}
                    "terminator" => {}
                    other => panic!("unknown ASM inventory category {other}"),
                }
            }
        }
        if kind == "type" {
            observed_variant = specialization_type.is_some();
            assert_eq!(
                variant,
                format!("Type.{specialization}"),
                "type case must identify the exact specialization"
            );
        }
        assert!(
            observed_variant,
            "{fixture_name} does not lower {kind} {variant}"
        );
        let specialization_type = specialization_type.unwrap_or_else(|| {
            panic!("{fixture_name} does not contain declared specialization {specialization}")
        });
        let drop_plans = crate::drop_glue::build_resource_module_drop_plans(
            &resources,
            &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
        )
        .expect("fixture layouts and Drop plans");
        assert_eq!(
            classify_asm_type(specialization_type, &drop_plans),
            AsmCapability::Supported,
            "{fixture_name} does not contain declared specialization {specialization}"
        );
        assert!(
            covered
                .entry(kind.to_owned())
                .or_default()
                .insert(variant.to_owned()),
            "duplicate {kind} inventory entry for {variant}"
        );
    }
    let expected = [
        (
            "instruction",
            [
                "Allocate.List",
                "Allocate.Map",
                "AllocateString",
                "ConstructStruct",
                "ConstructResult",
                "ListInsert",
                "ListClone",
                "MapInsert",
                "MapRead",
                "ListMutate",
                "ListRead",
                "MapMutate",
                "InitializeOwner",
                "ReadOwner",
                "MoveOwner",
                "BorrowOwner",
                "EndResourceBorrow",
                "DropOwner",
                "AssignOwner",
                "AssignLocal",
                "AssignPlace",
                "BindPattern",
                "Invoke",
                "Evaluate",
                "AssumeVariant",
            ]
            .as_slice(),
        ),
        (
            "value",
            [
                "Value.Bool",
                "Value.I64",
                "Value.String",
                "Value.Local",
                "Value.Symbol.None",
                "Value.Symbol.unit",
                "Value.Unary",
                "Value.Binary",
                "Value.Call",
                "Value.Field",
                "Value.Index",
                "Value.Try",
                "Value.List",
                "Value.Map",
            ]
            .as_slice(),
        ),
        (
            "terminator",
            [
                "Terminator.Jump",
                "Terminator.Branch",
                "Terminator.Match",
                "Terminator.ForNext",
                "Terminator.Try",
                "Terminator.Return",
                "Terminator.Propagate",
                "Terminator.Unreachable",
            ]
            .as_slice(),
        ),
        (
            "type",
            [
                "Type.Unit",
                "Type.Bool",
                "Type.Int",
                "Type.String",
                "Type.Error",
                "Type.List[Int]",
                "Type.Map[String, Int]",
                "Type.Envelope",
                "Type.Result[Int, Error]",
                "Type.List[Envelope]",
                "Type.Map[String, String]",
                "Type.Map[Int, Int]",
                "Type.Option[Int]",
                "Type.Pair",
                "Type.Result[Unit, SourceError]",
                "Type.Result[Unit, ApiError]",
                "Type.List[Bool]",
                "Type.Map[Int, String]",
            ]
            .as_slice(),
        ),
    ];
    for (kind, variants) in expected {
        for variant in variants {
            assert!(
                covered
                    .get(kind)
                    .is_some_and(|items| items.contains(*variant)),
                "Supported {kind} variant lacks an execution case: {variant}"
            );
        }
    }
}

#[test]
fn unsupported_resource_value_variants_are_never_admitted() {
    use crate::resource_ir::{ResourceValue, ResourceValueOperation as V};
    use crate::verified_ir::{FrontendBinaryOp, UnaryOp, ValueId};

    let id = ValueId(0);
    let owned = crate::verified_ir::ValueOwnership::Owned;
    let make = |ty: Type, kind: V| ResourceValue {
        id,
        ty,
        access: ResourceAccess::Own,
        kind,
    };
    let unsupported = [
        make(Type::F64, V::F64Bits(0)),
        make(Type::Unit, V::Await(id)),
        make(
            Type::Unit,
            V::Lambda {
                parameters: vec![],
                body: id,
            },
        ),
        make(Type::I64, V::Symbol("Some".into())),
        make(
            Type::Vega {
                head: "Option".into(),
                args: vec![Type::F64],
                ownership: owned,
            },
            V::Symbol("None".into()),
        ),
    ];
    for value in unsupported {
        assert!(
            matches!(
                classify_resource_value(&value),
                AsmCapability::Unsupported(_)
            ),
            "Unsupported Resource value unexpectedly admitted: {value:?}"
        );
    }

    let supported = [
        make(Type::Bool, V::Bool(true)),
        make(Type::I64, V::I64(1)),
        make(Type::String, V::String("x".into())),
        make(Type::I64, V::Local(crate::verified_ir::LocalId(0))),
        make(option(Type::I64), V::Symbol("None".into())),
        make(Type::Unit, V::Symbol("unit".into())),
        make(
            Type::I64,
            V::Unary {
                op: UnaryOp::Negate,
                operand: id,
            },
        ),
        make(
            Type::I64,
            V::Binary {
                op: FrontendBinaryOp::Add,
                left: id,
                right: id,
            },
        ),
        make(
            Type::I64,
            V::Call {
                callee: crate::resource_ir::ResourceCallable::Named("f".into()),
                arguments: vec![id],
                argument_modes: vec![crate::verified_ir::ParamMode::Read],
                expected_argument_types: vec![Type::I64],
                receiver_mode: None,
            },
        ),
        make(
            Type::I64,
            V::Field {
                base: id,
                name: "field".into(),
            },
        ),
        make(
            Type::I64,
            V::Index {
                base: id,
                index: id,
            },
        ),
        make(Type::I64, V::Try(id)),
        make(Type::I64, V::List(vec![id])),
        make(Type::I64, V::Map(vec![(id, id)])),
    ];
    for value in supported {
        assert_eq!(
            classify_resource_value(&value),
            AsmCapability::Supported,
            "Resource value expected in Supported inventory: {value:?}"
        );
    }
}
