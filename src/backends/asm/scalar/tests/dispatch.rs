use super::*;

#[test]
fn resource_dispatch_uses_verified_resource_types_without_frontend_expressions() {
    let mut frontend = lower_verified_source(
            "fn main():\n    var values: Map[Int, Int] = {1: 2}\n    text = \"owned\"\n    print(text)\n",
        )
        .expect("frontend verificado");
    let mut resources =
        crate::resource_ir::lower_and_verify(&frontend).expect("Resource SSA autocontenida");
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .expect("instancias Runtime");
    let drop_plans = crate::drop_glue::build_resource_module_drop_plans(
        &resources,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .expect("layouts verificados desde metadata Resource");
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let assembly = generate_with_resources(&resources, &low_level, &drop_plans)
        .expect("dispatch desde instrucciones Resource low-level");
    assert!(assembly.contains(".type lg_map_i64_init"), "{assembly}");
    assert!(assembly.contains(".type lg_string_drop"), "{assembly}");
}

#[test]
fn asm_resource_generation_uses_low_level_value_metadata_without_frontend_expressions() {
    let module = lower_verified_source("fn main():\n    value = \"verified\"\n    print(value)\n")
        .expect("frontend verificado");
    let backend = verified_backend(module);
    let low_level = backend.resource_low_level().clone();
    let expected =
        crate::asm_string_codegen::generate(backend.resources(), &low_level, backend.drop_plans())
            .expect("ASM generado desde metadata Resource");

    let actual =
        crate::asm_string_codegen::generate(backend.resources(), &low_level, backend.drop_plans())
            .expect("ASM no consulta el frontend");
    assert_eq!(actual, expected);
}
