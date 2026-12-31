use super::*;

fn diamond_resources() -> ResourceSsaModule {
    let frontend = lower_source("fn main():\n    marker = \"resource path\"\n    print(1 + 2)\n");
    let mut resources =
        crate::resource_ir::lower_and_verify(&frontend).expect("Resource SSA inicial");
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
    let append_add = |function: &mut crate::resource_ir::ResourceSsaFunction, left, right| {
        let id = ValueId(u32::try_from(function.values.len()).expect("ValueId capacity"));
        function.values.push(ResourceValue {
            id,
            ty: Type::I64,
            access,
            kind: ResourceValueOperation::Binary {
                op: crate::verified_ir::FrontendBinaryOp::Add,
                left,
                right,
            },
        });
        id
    };
    let shared = append_add(function, *left, *right);
    let branch_left = append_add(function, shared, *left);
    let branch_right = append_add(function, shared, *right);
    let root = append_add(function, branch_left, branch_right);
    let call = function
        .values
        .iter_mut()
        .find(|value| {
            matches!(
                &value.kind,
                ResourceValueOperation::Call {
                    callee: crate::resource_ir::ResourceCallable::Named(name),
                    ..
                } if name == "print"
            )
        })
        .expect("print");
    let ResourceValueOperation::Call { arguments, .. } = &mut call.kind else {
        unreachable!()
    };
    arguments[0] = root;
    resources
}

fn verify_and_build(resources: &ResourceSsaModule) -> crate::resource_ir::ResourceLowLevelModule {
    crate::resource_ir::verify(resources).expect("Resource SSA diamante");
    let low_level = crate::resource_ir::lower_to_low_level(resources);
    crate::verified_backend::verify_resource_bundle(resources, &low_level)
        .expect("Resource Low-Level diamante");
    low_level
}

#[test]
fn shared_diamond_c_child_executes_with_expected_result() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        return;
    }
    let resources = diamond_resources();
    let low_level = verify_and_build(&resources);
    let plans = crate::drop_glue::build_resource_module_drop_plans(
        &resources,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .expect("planes Drop");
    let c = crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
        .expect("C del diamante");
    assert_eq!(
        compile_and_run(&c, "c", "diamond_c").expect("ejecutar C del diamante"),
        "9\n"
    );
}

#[test]
fn shared_diamond_asm_child_executes_with_expected_result() {
    if std::env::var_os(CHILD_MARKER).is_none() {
        return;
    }
    let resources = diamond_resources();
    let low_level = verify_and_build(&resources);
    let plans = crate::drop_glue::build_resource_module_drop_plans(
        &resources,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .expect("planes Drop");
    let asm = crate::asm_codegen::generate_verified_with_resources(&resources, &low_level, &plans)
        .expect("ASM del diamante");
    assert_eq!(
        compile_and_run(&asm, "s", "diamond_asm").expect("ejecutar ASM del diamante"),
        "9\n"
    );
}

#[test]
fn c_backend_executes_shared_diamond() {
    assert_child_succeeded(
        "verified_backend::tests::resource_value_graph_codegen_depth::shared_codegen::shared_diamond_c_child_executes_with_expected_result",
    );
}

#[test]
fn asm_backend_executes_shared_diamond() {
    assert_child_succeeded(
        "verified_backend::tests::resource_value_graph_codegen_depth::shared_codegen::shared_diamond_asm_child_executes_with_expected_result",
    );
}
