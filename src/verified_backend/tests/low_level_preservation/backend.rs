use super::*;
use crate::resource_ir::ResourceValueOperation;

#[test]
fn c_and_asm_emitters_reject_a_forged_low_level_pair_before_emission() {
    let backend = backend_for("fn main():\n    value = \"verified\"\n    print(value)\n");
    let mut low_level = backend.resource_low_level().clone();
    let literal = low_level.functions[0]
        .values
        .iter_mut()
        .find(|value| matches!(value.kind, ResourceValueOperation::String(_)))
        .expect("literal String");
    literal.kind = ResourceValueOperation::String("forged".into());

    let c_errors = crate::codegen::generate_verified_with_resources(
        backend.resources(),
        &low_level,
        backend.drop_plans(),
    )
    .expect_err("C debe validar el par antes de emitir");
    assert!(
        c_errors
            .iter()
            .any(|error| error.msg.contains("no corresponden") && error.msg.contains("ValueId")),
        "C debe comunicar el fallo de relación: {c_errors:#?}"
    );

    let asm_errors = crate::asm_codegen::generate_verified_with_resources(
        backend.resources(),
        &low_level,
        backend.drop_plans(),
    )
    .expect_err("ASM debe validar el par antes de emitir");
    assert!(
        asm_errors
            .iter()
            .any(|error| error.contains("no corresponden") && error.contains("ValueId")),
        "ASM debe comunicar el fallo de relación: {asm_errors:#?}"
    );
}
