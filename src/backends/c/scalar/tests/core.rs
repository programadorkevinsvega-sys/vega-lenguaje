use super::*;

#[test]
fn reemplazo_de_drop_ignora_el_prototipo_y_reconoce_el_parametro() {
    let mut generated = String::from(
            "static inline void lg_drop_Box(lg_Box *value);\nstatic inline void lg_drop_Box(lg_Box *value) { old(); }\n",
        );
    assert!(
        replace_c_function_body(&mut generated, "lg_drop_Box", "value->field = 0;\n")
            .expect("reemplazo de Drop")
    );
    assert!(
        generated.contains("static inline void lg_drop_Box(lg_Box *value) {\nvalue->field = 0;\n}")
    );
}

#[test]
fn verified_resource_emission_does_not_consult_provenance_frontend() {
    let program = parse(
            "struct Item:\n    value: String\n\nfn main():\n    item = Item(\"kept\")\n    print(item.value)\n",
        );
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
        .expect("frontend verificado");
    let backend = verified_backend(module);
    let expected = generate_from_verified_backend(&backend).expect("C canónico");

    let resources = backend.resources().clone();
    let low_level = backend.resource_low_level().clone();
    let detached = emit_resource_module(&resources, backend.drop_plans(), &low_level)
        .expect("la emisión consume únicamente Resource verificada");
    assert_eq!(detached, expected);
}

#[test]
fn ast_free_c_backend_emits_from_verified_scalar_ir_only() {
    let program = parse("fn main():\n    print(42)\n");
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");
    let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
        .unwrap_or_else(|errors| panic!("lowering verificado: {errors:#?}"));

    let scalar =
        crate::verified_ir::lower_scalar_frontend(&module).expect("SSA escalar verificada");
    let generated = generate_verified_ir(&scalar, &std::collections::BTreeMap::new())
        .unwrap_or_else(|errors| panic!("backend C AST-free: {errors:#?}"));
    assert!(generated.contains("int main(void)"), "{generated}");
    assert!(generated.contains("printf(\"%lld\\n\""), "{generated}");
    assert!(!generated.contains("lg_drop_"), "{generated}");
}

#[test]
fn verified_c_backend_binds_opaque_ffi_drop_to_the_manifest_symbol() {
    let source = r#"import store
extern store:
    type Buffer
    fn create(value: Int) -> store.Buffer
fn main():
    buffer = store.create(10)
"#;
    let program = parse(source);
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    assert!(type_errors.is_empty(), "{type_errors:#?}");
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, type_facts.clone());
    assert!(ownership_errors.is_empty(), "{ownership_errors:#?}");

    let module = crate::ir_lowering::lower(&program, &type_facts, &ownership_facts)
        .unwrap_or_else(|errors| panic!("lowering verificado: {errors:#?}"));
    crate::verified_ir::verify_frontend(&module).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let frontend = &module;
    let plans = crate::drop_glue::build_module_drop_plans(
        frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("planes Drop FFI: {errors:#?}"));
    let mut frontend = module;
    let mut resources = crate::resource_ir::lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA FFI: {errors:#?}"));
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .unwrap_or_else(|errors| panic!("instancias Runtime FFI: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);

    let root = crate::verified_ir::LayoutType::Named {
        name: "store.Buffer".into(),
        args: Vec::new(),
    };
    let plan = plans.get(&root).expect("plan Drop para Buffer opaco");
    assert!(plan.functions.values().any(|body| matches!(
        body,
        crate::drop_glue::DropGlueBody::External(
            crate::verified_ir::DestructorContract::C { symbol }
        ) if symbol == "vega_store_Buffer_drop"
    )));

    let generated = generate_verified_with_resources(&resources, &low_level, &plans)
        .unwrap_or_else(|errors| panic!("backend C verificado: {errors:#?}"));
    assert!(
        generated.contains("extern void vega_store_Buffer_drop(void *)"),
        "{}",
        generated
    );
    assert!(
        generated.contains("static inline void lg_drop_store_Buffer("),
        "{}",
        generated
    );
    assert!(
        generated.contains("lg_runtime_drop_external(&v->ptr, vega_store_Buffer_drop)"),
        "{}",
        generated
    );

    let error = generate_verified_with_resources(
        &resources,
        &low_level,
        &std::collections::BTreeMap::new(),
    )
    .expect_err("el backend C no debe emitir un recurso FFI sin su plan Drop");
    assert!(
        error
            .iter()
            .any(|diagnostic| diagnostic.msg.contains("falta DropGluePlan concreto")),
        "{error:#?}"
    );

    if Command::new("cc").arg("--version").output().is_ok() {
        let mut linked_source = generated;
        linked_source.push_str(
            r#"
static int ffi_drop_count = 0;
lg_store_Buffer vega_store_create(int64_t value) {
    lg_store_Buffer result = {0};
    int64_t *payload = (int64_t *)lg_alloc(sizeof(int64_t));
    *payload = value;
    result.ptr = payload;
    return result;
}
void vega_store_Buffer_drop(void *ptr) {
    if (ptr != NULL) {
        ffi_drop_count++;
        lg_free(ptr);
    }
}
__attribute__((destructor)) static void verify_ffi_drop_count(void) {
    printf("ffi_drop_count=%d\\n", ffi_drop_count);
}
"#,
        );
        let directory =
            std::env::temp_dir().join(format!("vega_verified_ffi_drop_{}", std::process::id(),));
        std::fs::create_dir_all(&directory).unwrap();
        let c_path = directory.join("ffi_drop.c");
        let executable = directory.join("ffi_drop");
        std::fs::write(&c_path, linked_source).unwrap();
        let compile = Command::new("cc")
            .args(["-std=gnu11", "-O1", "-o"])
            .arg(&executable)
            .arg(&c_path)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "cc falló al enlazar el destructor FFI:\\n{}",
            String::from_utf8_lossy(&compile.stderr),
        );
        let run = Command::new(&executable).output().unwrap();
        assert!(
            run.status.success(),
            "la ejecución FFI falló:\\n{}",
            String::from_utf8_lossy(&run.stderr),
        );
        assert_eq!(String::from_utf8_lossy(&run.stdout), "ffi_drop_count=1\\n",);
    }
}
