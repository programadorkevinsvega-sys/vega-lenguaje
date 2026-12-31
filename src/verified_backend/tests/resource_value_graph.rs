use super::*;
use crate::resource_ir::{ResourceSsaModule, ResourceValueOperation};
use crate::verified_ir::{UnaryOp, ValueId};

#[path = "resource_value_graph_operand_edges.rs"]
mod operand_edges;
#[path = "resource_value_graph_shapes.rs"]
mod shapes;

const SOURCE: &str = "fn main():\n    marker = \"resource path\"\n    print((1 + 2) + 3)\n";

pub(super) fn lower_resources() -> ResourceSsaModule {
    let frontend = lower_source(SOURCE);
    crate::resource_ir::lower_and_verify(&frontend).expect("Resource SSA inicial verificada")
}

fn assert_resource_cycle_rejected_before_emission(resources: &ResourceSsaModule) {
    let low_level = crate::resource_ir::lower_to_low_level(resources);
    let errors = crate::verified_backend::verify_resource_bundle(resources, &low_level)
        .expect_err("el gate low-level debe rechazar Resource SSA cíclica");
    assert!(errors.iter().any(|error| error.message.contains("ciclo")));

    let c_errors = crate::resource_c_codegen::generate_verified(resources, &low_level)
        .expect_err("C debe rechazar Resource SSA cíclica antes de emitir");
    assert!(c_errors.message.contains("ciclo"));

    let asm_errors = crate::asm_codegen::generate_verified_with_resources(
        resources,
        &low_level,
        &std::collections::BTreeMap::new(),
    )
    .expect_err("ASM debe rechazar Resource SSA cíclica antes de emitir");
    assert!(asm_errors.iter().any(|error| error.contains("ciclo")));
}

#[test]
fn resource_ssa_accepts_acyclic_expression_graph_from_source() {
    let resources = lower_resources();
    crate::resource_ir::verify(&resources).expect("el grafo de expresiones es acíclico");
}

#[test]
fn resource_ssa_rejects_direct_expression_cycle() {
    let mut resources = lower_resources();
    let value = resources.functions[0]
        .values
        .iter_mut()
        .find(|value| matches!(value.kind, ResourceValueOperation::I64(_)))
        .expect("literal Int");
    let id = value.id;
    value.kind = ResourceValueOperation::Unary {
        op: UnaryOp::Negate,
        operand: id,
    };

    let errors = crate::resource_ir::verify(&resources)
        .expect_err("un Resource ValueId no puede depender de sí mismo");
    assert!(errors.iter().any(|error| error.message.contains("ciclo")));
    assert_resource_cycle_rejected_before_emission(&resources);
}

#[test]
fn resource_ssa_rejects_indirect_expression_cycle() {
    let mut resources = lower_resources();
    let ids: Vec<ValueId> = resources.functions[0]
        .values
        .iter()
        .filter(|value| matches!(value.kind, ResourceValueOperation::I64(_)))
        .take(2)
        .map(|value| value.id)
        .collect();
    assert_eq!(ids.len(), 2);

    for (id, operand) in ids.iter().zip(ids.iter().rev()) {
        resources.functions[0].values[id.0 as usize].kind = ResourceValueOperation::Unary {
            op: UnaryOp::Negate,
            operand: *operand,
        };
    }

    let errors = crate::resource_ir::verify(&resources)
        .expect_err("el Resource SSA no puede contener ciclos de expresiones");
    assert!(errors.iter().any(|error| error.message.contains("ciclo")));
    assert_resource_cycle_rejected_before_emission(&resources);
}
