use super::*;
use crate::resource_ir::{ResourceCallable, ResourceSsaModule, ResourceValueOperation};
use crate::verified_ir::{ParamMode, Type, UnaryOp, ValueId};

fn edge_kinds(first: ValueId, second: ValueId) -> Vec<ResourceValueOperation> {
    use crate::verified_ir::FrontendBinaryOp::Add;
    vec![
        ResourceValueOperation::Unary {
            op: UnaryOp::Negate,
            operand: first,
        },
        ResourceValueOperation::Binary {
            op: Add,
            left: first,
            right: second,
        },
        ResourceValueOperation::Binary {
            op: Add,
            left: second,
            right: first,
        },
        ResourceValueOperation::Call {
            callee: ResourceCallable::Named("print".into()),
            arguments: vec![first],
            argument_modes: vec![ParamMode::Read],
            expected_argument_types: vec![Type::I64],
            receiver_mode: None,
        },
        ResourceValueOperation::Call {
            callee: ResourceCallable::Value(first),
            arguments: vec![second],
            argument_modes: vec![ParamMode::Read],
            expected_argument_types: vec![Type::I64],
            receiver_mode: None,
        },
        ResourceValueOperation::Call {
            callee: ResourceCallable::Method {
                receiver: first,
                name: "len".into(),
            },
            arguments: vec![second],
            argument_modes: vec![ParamMode::Read],
            expected_argument_types: vec![Type::I64],
            receiver_mode: Some(ParamMode::Read),
        },
        ResourceValueOperation::Field {
            base: first,
            name: "value".into(),
        },
        ResourceValueOperation::Index {
            base: first,
            index: second,
        },
        ResourceValueOperation::Index {
            base: second,
            index: first,
        },
        ResourceValueOperation::Try(first),
        ResourceValueOperation::Await(first),
        ResourceValueOperation::Lambda {
            parameters: Vec::new(),
            body: first,
        },
        ResourceValueOperation::List(vec![first]),
        ResourceValueOperation::Map(vec![(first, second)]),
        ResourceValueOperation::Map(vec![(second, first)]),
    ]
}

fn replace_value(resources: &mut ResourceSsaModule, id: ValueId, kind: ResourceValueOperation) {
    resources.functions[0].values[id.0 as usize].kind = kind;
}

fn remap_operand(
    kind: ResourceValueOperation,
    from: ValueId,
    to: ValueId,
) -> ResourceValueOperation {
    let map = |id| if id == from { to } else { id };
    match kind {
        ResourceValueOperation::Unary { op, operand } => ResourceValueOperation::Unary {
            op,
            operand: map(operand),
        },
        ResourceValueOperation::Binary { op, left, right } => ResourceValueOperation::Binary {
            op,
            left: map(left),
            right: map(right),
        },
        ResourceValueOperation::Call {
            callee,
            arguments,
            argument_modes,
            expected_argument_types,
            receiver_mode,
        } => ResourceValueOperation::Call {
            callee: match callee {
                ResourceCallable::Named(name) => ResourceCallable::Named(name),
                ResourceCallable::Value(value) => ResourceCallable::Value(map(value)),
                ResourceCallable::Method { receiver, name } => ResourceCallable::Method {
                    receiver: map(receiver),
                    name,
                },
            },
            arguments: arguments.into_iter().map(map).collect(),
            argument_modes,
            expected_argument_types,
            receiver_mode,
        },
        ResourceValueOperation::Field { base, name } => ResourceValueOperation::Field {
            base: map(base),
            name,
        },
        ResourceValueOperation::Index { base, index } => ResourceValueOperation::Index {
            base: map(base),
            index: map(index),
        },
        ResourceValueOperation::Try(value) => ResourceValueOperation::Try(map(value)),
        ResourceValueOperation::Await(value) => ResourceValueOperation::Await(map(value)),
        ResourceValueOperation::Lambda { parameters, body } => ResourceValueOperation::Lambda {
            parameters,
            body: map(body),
        },
        ResourceValueOperation::List(values) => {
            ResourceValueOperation::List(values.into_iter().map(map).collect())
        }
        ResourceValueOperation::Map(entries) => ResourceValueOperation::Map(
            entries
                .into_iter()
                .map(|(key, value)| (map(key), map(value)))
                .collect(),
        ),
        other => other,
    }
}

#[test]
fn direct_cycles_in_every_operand_position_fail_before_backend_emission() {
    let baseline = lower_resources();
    let literals = baseline.functions[0]
        .values
        .iter()
        .filter_map(|value| {
            matches!(value.kind, ResourceValueOperation::I64(_)).then_some(value.id)
        })
        .take(2)
        .collect::<Vec<_>>();
    let [first, second] = literals.as_slice() else {
        panic!("se necesitan dos literales");
    };
    for kind in edge_kinds(*first, *second) {
        let mut resources = baseline.clone();
        replace_value(&mut resources, *first, kind);
        assert_resource_cycle_rejected_before_emission(&resources);
    }
}

#[test]
fn indirect_cycles_in_every_operand_position_fail_before_backend_emission() {
    let baseline = lower_resources();
    let literals = baseline.functions[0]
        .values
        .iter()
        .filter_map(|value| {
            matches!(value.kind, ResourceValueOperation::I64(_)).then_some(value.id)
        })
        .take(2)
        .collect::<Vec<_>>();
    let [first, second] = literals.as_slice() else {
        panic!("se necesitan dos literales");
    };
    for kind in edge_kinds(*first, *second) {
        let mut resources = baseline.clone();
        replace_value(&mut resources, *first, remap_operand(kind, *first, *second));
        replace_value(
            &mut resources,
            *second,
            ResourceValueOperation::Unary {
                op: UnaryOp::Negate,
                operand: *first,
            },
        );
        assert_resource_cycle_rejected_before_emission(&resources);
    }
}

#[test]
fn invalid_value_id_does_not_resolve_from_another_function() {
    let frontend =
        lower_source("fn main():\n    print(1)\nfn other():\n    print((((1 + 2) + 3) + 4) + 5)\n");
    let mut resources =
        crate::resource_ir::lower_and_verify(&frontend).expect("Resource SSA inicial");
    let main_index = resources
        .functions
        .iter()
        .position(|function| function.name == "main")
        .expect("main");
    let other_index = resources
        .functions
        .iter()
        .position(|function| function.name == "other")
        .expect("other");
    let foreign_id = resources.functions[other_index]
        .values
        .last()
        .expect("valor de other")
        .id;
    assert!(foreign_id.0 as usize >= resources.functions[main_index].values.len());
    let main_literal = resources.functions[main_index]
        .values
        .iter()
        .find(|value| matches!(value.kind, ResourceValueOperation::I64(_)))
        .expect("literal main");
    let id = main_literal.id;
    resources.functions[main_index].values[id.0 as usize].kind = ResourceValueOperation::Unary {
        op: UnaryOp::Negate,
        operand: foreign_id,
    };

    let errors = crate::resource_ir::verify(&resources).expect_err("ValueId ajeno debe rechazarse");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("referencias inconsistentes")));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    assert!(crate::resource_c_codegen::generate_verified(&resources, &low_level).is_err());
    assert!(crate::asm_codegen::generate_verified_with_resources(
        &resources,
        &low_level,
        &std::collections::BTreeMap::new(),
    )
    .is_err());
}

#[test]
fn nonexistent_value_id_is_rejected_before_backend_emission() {
    let mut resources = lower_resources();
    let value = resources.functions[0]
        .values
        .iter()
        .find(|value| matches!(value.kind, ResourceValueOperation::I64(_)))
        .expect("literal Int");
    let id = value.id;
    resources.functions[0].values[id.0 as usize].kind = ResourceValueOperation::Unary {
        op: UnaryOp::Negate,
        operand: ValueId(u32::MAX),
    };
    let errors =
        crate::resource_ir::verify(&resources).expect_err("ValueId inexistente debe rechazarse");
    assert!(errors
        .iter()
        .any(|error| error.message.contains("referencias inconsistentes")));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    assert!(crate::resource_c_codegen::generate_verified(&resources, &low_level).is_err());
    assert!(crate::asm_codegen::generate_verified_with_resources(
        &resources,
        &low_level,
        &std::collections::BTreeMap::new(),
    )
    .is_err());
}
