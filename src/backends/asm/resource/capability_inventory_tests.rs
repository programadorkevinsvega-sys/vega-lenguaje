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

#[path = "capability_inventory_tests/instruction_matrix.rs"]
mod instruction_matrix;
#[path = "capability_inventory_tests/supported_cases.rs"]
mod supported_cases;
#[path = "capability_inventory_tests/symbol_and_type.rs"]
mod symbol_and_type;
#[path = "capability_inventory_tests/unsupported_values.rs"]
mod unsupported_values;
