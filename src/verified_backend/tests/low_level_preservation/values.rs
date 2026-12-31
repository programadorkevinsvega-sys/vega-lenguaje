use super::*;
use crate::resource_ir::{ResourceCallable, ResourceValueOperation};
use crate::verified_ir::ValueId;

#[test]
fn relation_rejects_a_removed_value_definition() {
    let backend = backend_for("fn main():\n    print(1)\n");
    let mut low_level = backend.resource_low_level().clone();
    low_level.functions[0].values.pop();

    rejects_low_level_change(&backend, &low_level, "definición/usos de ValueId");
}

#[test]
fn relation_rejects_a_changed_value_type() {
    let backend = backend_for("fn main():\n    print(1)\n");
    let mut low_level = backend.resource_low_level().clone();
    let value = low_level.functions[0]
        .values
        .iter_mut()
        .find(|value| matches!(value.kind, ResourceValueOperation::I64(1)))
        .expect("literal entero");
    value.ty = crate::verified_ir::Type::Bool;

    rejects_low_level_change(&backend, &low_level, "tipo de ValueId");
}

#[test]
fn relation_rejects_an_incompatible_call_reference() {
    let backend =
        backend_for("fn answer() -> Int:\n    return 42\n\nfn main():\n    print(answer())\n");
    let mut low_level = backend.resource_low_level().clone();
    let call = low_level
        .functions
        .iter_mut()
        .flat_map(|function| &mut function.values)
        .find(|value| matches!(value.kind, ResourceValueOperation::Call { .. }))
        .expect("llamada tipada");
    let ResourceValueOperation::Call { callee, .. } = &mut call.kind else {
        unreachable!()
    };
    *callee = ResourceCallable::Named("missing".into());

    rejects_low_level_change(&backend, &low_level, "callee, firma o argumentos");
}

#[test]
fn relation_rejects_a_changed_call_signature_contract() {
    let backend = backend_for(
        "fn identity(value: Int) -> Int:\n    return value\n\nfn main():\n    print(identity(7))\n",
    );
    let mut low_level = backend.resource_low_level().clone();
    let call = low_level
        .functions
        .iter_mut()
        .flat_map(|function| &mut function.values)
        .find(|value| matches!(value.kind, ResourceValueOperation::Call { .. }))
        .expect("llamada tipada");
    let ResourceValueOperation::Call {
        expected_argument_types,
        ..
    } = &mut call.kind
    else {
        unreachable!()
    };
    expected_argument_types[0] = crate::verified_ir::Type::Bool;

    rejects_low_level_change(&backend, &low_level, "callee, firma o argumentos");
}

#[test]
fn relation_rejects_an_unmapped_low_level_value() {
    let backend = backend_for("fn main():\n    print(1)\n");
    let mut low_level = backend.resource_low_level().clone();
    let mut extra = low_level.functions[0].values[0].clone();
    extra.id = ValueId(u32::MAX);
    low_level.functions[0].values.push(extra);

    rejects_low_level_change(&backend, &low_level, "no tiene definición Resource SSA");
}

#[test]
fn relation_rejects_an_unmatched_low_level_operation() {
    let backend = backend_for("fn main():\n    print(1)\n");
    let mut low_level = backend.resource_low_level().clone();
    let instruction = low_level.functions[0].blocks[0]
        .instructions
        .first()
        .expect("instrucción existente")
        .clone();
    low_level.functions[0].blocks[0]
        .instructions
        .push(instruction);

    rejects_low_level_change(&backend, &low_level, "se omitió o añadió una operación");
}

#[test]
fn relation_accepts_value_table_reordering_by_stable_value_id() {
    let backend = backend_for("fn main():\n    print(1 + 2)\n");
    let mut low_level = backend.resource_low_level().clone();
    let values = &mut low_level.functions[0].values;
    assert!(values.len() > 1, "fixture requiere varios ValueId");
    values.reverse();

    crate::verified_backend::verify_resource_bundle(backend.resources(), &low_level)
        .expect("el orden del catálogo no cambia identidad, tipo ni dependencias");
}
