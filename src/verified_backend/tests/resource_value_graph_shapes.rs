use super::*;
use crate::resource_ir::{ResourceValue, ResourceValueOperation};
use crate::verified_ir::{Type, ValueId};

fn verify_resources(resources: &ResourceSsaModule) {
    crate::resource_ir::verify(resources).expect("Resource SSA del grafo");
    let low_level = crate::resource_ir::lower_to_low_level(resources);
    crate::verified_backend::verify_resource_bundle(resources, &low_level)
        .expect("Resource Low-Level del grafo");
    let c = crate::resource_c_codegen::generate_verified(resources, &low_level);
    assert!(c.is_ok(), "emisión C del grafo: {c:?}");
    let asm = crate::asm_codegen::generate_verified_with_resources(
        resources,
        &low_level,
        &std::collections::BTreeMap::new(),
    );
    assert!(asm.is_ok(), "emisión ASM del grafo: {asm:?}");
}

fn append_int(function: &mut crate::resource_ir::ResourceSsaFunction, value: i64) -> ValueId {
    let id = ValueId(u32::try_from(function.values.len()).expect("ValueId capacity"));
    function.values.push(ResourceValue {
        id,
        ty: Type::I64,
        access: function.values[0].access,
        kind: ResourceValueOperation::I64(value),
    });
    id
}

#[test]
fn wide_list_operand_graph_verifies_and_reaches_both_backends() {
    let frontend = lower_source(
        "fn main():\n    marker = \"resource path\"\n    var values: List[Int] = [1, 2]\n    print(3)\n",
    );
    let mut resources =
        crate::resource_ir::lower_and_verify(&frontend).expect("Resource SSA inicial");
    let function = resources
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("main");
    let list_id = function
        .values
        .iter()
        .find_map(|value| matches!(value.kind, ResourceValueOperation::List(_)).then_some(value.id))
        .expect("literal List");
    let items = (0..2_048)
        .map(|value| append_int(function, value))
        .collect();
    let ResourceValueOperation::List(existing) = &mut function.values[list_id.0 as usize].kind
    else {
        unreachable!()
    };
    *existing = items;

    verify_resources(&resources);
}

#[test]
fn shared_subexpression_diamond_and_repeated_value_id_verify_iteratively() {
    let mut resources = lower_resources();
    let function = resources
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("main");
    let literals = function
        .values
        .iter()
        .filter_map(|value| {
            matches!(value.kind, ResourceValueOperation::I64(_)).then_some(value.id)
        })
        .take(2)
        .collect::<Vec<_>>();
    let [left, right] = literals.as_slice() else {
        panic!("se necesitan dos literales");
    };
    let access = function.values[left.0 as usize].access;
    let shared = ValueId(u32::try_from(function.values.len()).expect("ValueId capacity"));
    function.values.push(ResourceValue {
        id: shared,
        ty: Type::I64,
        access,
        kind: ResourceValueOperation::Binary {
            op: crate::verified_ir::FrontendBinaryOp::Add,
            left: *left,
            right: *right,
        },
    });
    let branch_left = ValueId(u32::try_from(function.values.len()).expect("ValueId capacity"));
    function.values.push(ResourceValue {
        id: branch_left,
        ty: Type::I64,
        access,
        kind: ResourceValueOperation::Binary {
            op: crate::verified_ir::FrontendBinaryOp::Add,
            left: shared,
            right: *left,
        },
    });
    let branch_right = ValueId(u32::try_from(function.values.len()).expect("ValueId capacity"));
    function.values.push(ResourceValue {
        id: branch_right,
        ty: Type::I64,
        access,
        kind: ResourceValueOperation::Binary {
            op: crate::verified_ir::FrontendBinaryOp::Add,
            left: shared,
            right: *right,
        },
    });
    let root = ValueId(u32::try_from(function.values.len()).expect("ValueId capacity"));
    function.values.push(ResourceValue {
        id: root,
        ty: Type::I64,
        access,
        kind: ResourceValueOperation::Binary {
            op: crate::verified_ir::FrontendBinaryOp::Add,
            left: branch_left,
            right: branch_right,
        },
    });
    let call = function
        .values
        .iter_mut()
        .find(|value| matches!(&value.kind, ResourceValueOperation::Call { callee: crate::resource_ir::ResourceCallable::Named(name), .. } if name == "print"))
        .expect("print");
    let ResourceValueOperation::Call { arguments, .. } = &mut call.kind else {
        unreachable!()
    };
    arguments[0] = root;

    verify_resources(&resources);
}

#[test]
fn disconnected_acyclic_values_are_verified_without_backend_recursion() {
    let mut resources = lower_resources();
    let function = resources
        .functions
        .iter_mut()
        .find(|function| function.name == "main")
        .expect("main");
    for value in 0..2_048 {
        append_int(function, value);
    }

    verify_resources(&resources);
}
