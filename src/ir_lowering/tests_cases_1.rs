use super::{compile_and_run_verified_c, verified_ir};
use super::{lower_and_verify_source, verify_source};

#[test]
fn lowers_calls_and_implicit_scalar_returns() {
    let source = r#"
fn answer() -> Int:
    40 + 2

fn main():
    print(answer())
"#;
    verify_source(source).unwrap_or_else(|errors| panic!("{errors:#?}"));
}

#[test]
fn resource_ssa_preserves_scalar_local_assignments_across_loop_backedges() {
    let source = r#"
fn main():
    var i = 0
    while i < 2:
        i = i + 1
    print(i)
"#;
    let module = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("lowering escalar: {errors:#?}"));
    let frontend = &module;
    let resource = crate::resource_ir::lower_and_verify(frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
    let assignments = resource
        .functions
        .iter()
        .flat_map(|function| &function.blocks)
        .flat_map(|block| &block.instructions)
        .filter(|instruction| {
            matches!(
                instruction,
                crate::resource_ir::ResourceInstruction {
                    kind: crate::resource_ir::ResourceInstructionKind::AssignLocal { .. },
                    ..
                }
            )
        })
        .count();
    assert!(
            assignments >= 2,
            "Resource SSA debe conservar inicialización y actualización del local; obtuvo {assignments}"
        );
}

#[test]
fn resource_ssa_models_map_accesses_and_mutations_explicitly() {
    let source = r#"
fn main():
    var values: Map[Int, Int] = {1: 2}
    values.insert(1, 3)
    present = values.contains_key(1)
    found = values.get(1)
    removed = values.remove(1)
    keys = values.keys()
    copied_values = values.values()
    length = values.len()
    empty = values.is_empty()
    values.clear()
    print(present)
"#;
    let module = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("lowering de Map: {errors:#?}"));
    let frontend = &module;
    let resource = crate::resource_ir::lower_and_verify(frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA Map: {errors:#?}"));
    let function = &frontend.functions[0];
    let resource_function = resource
        .functions
        .iter()
        .find(|candidate| candidate.name == function.name)
        .expect("Resource SSA de main");
    let instructions = resource_function
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .collect::<Vec<_>>();
    let call_id = |method: &str| {
        function.expressions.iter().find_map(|expression| {
            matches!(
                &expression.kind,
                verified_ir::FrontendExpressionKind::Call {
                    callee: verified_ir::FrontendCallable::Method { name, .. },
                    ..
                } if name == method
            )
            .then_some(expression.id)
        })
    };

    for (method, operation) in [
        (
            "contains_key",
            crate::resource_ir::MapReadOperation::ContainsKey,
        ),
        ("get", crate::resource_ir::MapReadOperation::Get),
        ("keys", crate::resource_ir::MapReadOperation::Keys),
        ("values", crate::resource_ir::MapReadOperation::Values),
        ("len", crate::resource_ir::MapReadOperation::Len),
        ("is_empty", crate::resource_ir::MapReadOperation::IsEmpty),
    ] {
        let call = call_id(method).unwrap_or_else(|| panic!("falta llamada {method}"));
        assert!(
            instructions.iter().any(|instruction| matches!(
                instruction,
                crate::resource_ir::ResourceInstruction { kind: crate::resource_ir::ResourceInstructionKind::MapRead {
                    call: lowered_call,
                    operation: lowered_operation,
                    ..
                }, .. } if *lowered_call == call && *lowered_operation == operation
            )),
            "Map Resource SSA no modela {method} como {operation:?}"
        );
    }
    for (method, operation) in [
        ("insert", crate::resource_ir::MapOperation::Insert),
        ("remove", crate::resource_ir::MapOperation::Remove),
        ("clear", crate::resource_ir::MapOperation::Clear),
    ] {
        let call = call_id(method).unwrap_or_else(|| panic!("falta llamada {method}"));
        assert!(
            instructions.iter().any(|instruction| matches!(
                instruction,
                crate::resource_ir::ResourceInstruction { kind: crate::resource_ir::ResourceInstructionKind::MapMutate {
                    call: lowered_call,
                    operation: lowered_operation,
                    ..
                }, .. } if *lowered_call == call && *lowered_operation == operation
            )),
            "Map Resource SSA no modela {method} como {operation:?}"
        );
    }
    assert!(
        instructions.iter().any(|instruction| matches!(
            instruction,
            crate::resource_ir::ResourceInstruction { kind: crate::resource_ir::ResourceInstructionKind::MapInsert {
                key_id,
                value_id,
                ..
            }, .. } if key_id.container == value_id.container
                && key_id.ordinal == value_id.ordinal
                && key_id.role == crate::resource_ir::ElementRole::MapKey
                && value_id.role == crate::resource_ir::ElementRole::MapValue
                && key_id != value_id
        )),
        "Map literal must keep distinct key and value element identities"
    );
    let insert_call = call_id("insert").expect("insert call");
    assert!(
        instructions.iter().any(|instruction| matches!(
            instruction,
            crate::resource_ir::ResourceInstruction { kind: crate::resource_ir::ResourceInstructionKind::MapMutate {
                call,
                inserted_key_id: Some(key_id),
                inserted_value_id: Some(value_id),
                ..
            }, .. } if *call == insert_call
                && key_id.ordinal == insert_call.0
                && value_id.ordinal == insert_call.0
                && key_id.role == crate::resource_ir::ElementRole::MapKey
                && value_id.role == crate::resource_ir::ElementRole::MapValue
                && key_id != value_id
        )),
        "Map insert must retain distinct key and value identities"
    );
}

#[test]
fn resource_ssa_c_backend_emits_and_runs_map_operations() {
    let source = r#"
fn main():
    var values: Map[Int, Int] = {1: 10, 2: 20}
    values.insert(3, 30)
    values.insert(4, 40)
    values.insert(5, 50)
    values.insert(6, 60)
    values.insert(7, 70)
    values.insert(8, 80)
    values.insert(9, 90)
    values.insert(10, 100)
    values.insert(1, 11)
    found = values.get(1)
    removed = values.remove(2)
    keys = values.keys()
    copied_values = values.values()
    print(values.len())
    print(values.contains_key(2))
    print(found.is_some())
    print(found.unwrap())
    print(keys.len())
    print(copied_values.len())
    print(removed.is_some())
    print(removed.unwrap())
    values.clear()
    print(values.is_empty())
"#;
    let mut frontend = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("lowering de Map: {errors:#?}"));
    let mut resources = crate::resource_ir::lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA Map: {errors:#?}"));
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .unwrap_or_else(|errors| panic!("instancias Runtime Map: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let plans = crate::drop_glue::build_module_drop_plans(
        &frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("Drop plans Map: {errors:#?}"));
    let generated =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
            .unwrap_or_else(|errors| panic!("C desde Resource SSA Map: {errors:#?}"));
    let generated = format!(
            "#define LG_TEST_MEMORY_ACCOUNTING\n{generated}\n\
             static void __attribute__((destructor)) verify_map_runtime_accounting(void) {{\n\
                 if (lg_test_allocations != lg_test_frees || lg_test_dynamic_ids_created != lg_test_dynamic_ids_retired) {{\n\
                     fprintf(stderr, \"Map runtime accounting mismatch: allocations=%zu frees=%zu ids_created=%llu ids_retired=%llu\\n\", lg_test_allocations, lg_test_frees, (unsigned long long)lg_test_dynamic_ids_created, (unsigned long long)lg_test_dynamic_ids_retired);\n\
                     _Exit(2);\n\
                 }}\n\
             }}\n"
        );

    assert!(generated.contains("C generado directamente desde Resource SSA verificada"));
    let (stdout, stderr, success) = compile_and_run_verified_c(&generated, "map_resource_ssa")
        .unwrap_or_else(|error| panic!("C runtime Map: {error}"));
    assert!(success, "C generado falló:\n{stderr}");
    assert_eq!(stdout, "9\nfalse\ntrue\n11\n9\n9\ntrue\n20\ntrue\n");
}

#[test]
fn resource_ssa_c_backend_runs_generic_enums_traits_and_option_string_under_sanitizers() {
    let source = include_str!("../../ejemplos/genericos.lang");
    let mut frontend = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("lowering de genéricos: {errors:#?}"));
    let mut resources = crate::resource_ir::lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA de genéricos: {errors:#?}"));
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .unwrap_or_else(|errors| panic!("instancias Runtime de genéricos: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let plans = crate::drop_glue::build_module_drop_plans(
        &frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("Drop plans de genéricos: {errors:#?}"));
    let generated =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
            .unwrap_or_else(|errors| panic!("C desde Resource SSA genérico: {errors:#?}"));
    let (stdout, stderr, success) =
        compile_and_run_verified_c(&generated, "generic_enum_trait_option_string")
            .unwrap_or_else(|error| panic!("C/ASan genérico: {error}"));
    assert!(success, "ejemplo genérico falló:\n{stderr}");
    assert_eq!(
        stdout,
        "2,1\ny2x1\npersona anapersona ana\n5\n9\nprimero ab\n"
    );
    assert!(!stderr.contains("AddressSanitizer"), "{stderr}");
    assert!(!stderr.contains("runtime error:"), "{stderr}");
}
