use super::*;

#[test]
fn runtime_retires_each_dynamic_list_and_map_element_id_once() {
    // Este test certifica IDs dinámicos de List/Map. Los agregados
    // propietarios tienen su propia suite y no deben ampliar este fixture.
    let source = r#"fn main():
    var first: List[String] = []
    first.push("left" + "right")
    item = first.pop()

    var second: List[String] = []
    second.push("keep" + "me")

    var nested: List[List[String]] = []
    var inner: List[String] = []
    inner.push("nested" + "value")
    nested.push(inner)

    var empty: List[String] = []
    var empty_map: Map[String, String] = {}

    var values: Map[String, String] = {}
    values["key" + "1"] = "value" + "1"
    values["key" + "1"] = "value" + "2"
    values["key" + "2"] = "value" + "3"
    values["key" + "3"] = "value" + "4"
    values["key" + "4"] = "value" + "5"
    values["key" + "5"] = "value" + "6"
    removed = values.remove("key" + "2")

    var nested_values: Map[String, List[String]] = {}
    var mapped: List[String] = []
    mapped.push("map" + "value")
    nested_values["nested"] = mapped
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
    .unwrap_or_else(|errors| panic!("planes Drop: {errors:#?}"));
    assert!(plans.contains_key(&crate::verified_ir::LayoutType::Named {
        name: "List".into(),
        args: vec![crate::verified_ir::LayoutType::String],
    }));
    assert!(plans.contains_key(&crate::verified_ir::LayoutType::Named {
        name: "Map".into(),
        args: vec![
            crate::verified_ir::LayoutType::String,
            crate::verified_ir::LayoutType::String,
        ],
    }));

    assert!(plans.contains_key(&crate::verified_ir::LayoutType::Named {
        name: "List".into(),
        args: vec![crate::verified_ir::LayoutType::Named {
            name: "List".into(),
            args: vec![crate::verified_ir::LayoutType::String],
        }],
    }));
    assert!(plans.contains_key(&crate::verified_ir::LayoutType::Named {
        name: "Map".into(),
        args: vec![
            crate::verified_ir::LayoutType::String,
            crate::verified_ir::LayoutType::Named {
                name: "List".into(),
                args: vec![crate::verified_ir::LayoutType::String],
            },
        ],
    }));

    let mut frontend = module;
    let mut resources = crate::resource_ir::lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA: {errors:#?}"));
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .unwrap_or_else(|errors| panic!("instancias Runtime: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let mut generated =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
            .unwrap_or_else(|errors| panic!("backend C verificado: {errors:#?}"));
    assert!(
        generated.contains("lg_runtime_retire_id(&v->ids[i]);"),
        "{generated}"
    );
    assert!(
        generated.contains("lg_drop_List_Str(&v->ptr[i]);"),
        "{generated}"
    );
    assert!(
        generated.contains("lg_runtime_retire_id(&v->ents[i].value_id);"),
        "{generated}"
    );
    assert!(
        generated.contains("lg_drop_List_Str(&v->ents[i].val);"),
        "{generated}"
    );
    assert!(generated.contains("lg_runtime_alloc("), "{generated}");
    assert!(
        generated.contains("lg_runtime_release_map_storage(v->ents, v->idx);"),
        "{generated}"
    );
    assert!(
        generated.contains("lg_runtime_realloc(l->ptr"),
        "{generated}"
    );
    generated.insert_str(0, "#define LG_TEST_MEMORY_ACCOUNTING\n");
    generated.push_str(
        r#"
__attribute__((destructor)) static void verify_dynamic_element_ids(void) {
    printf("dynamic_ids=%llu/%llu\n",
        (unsigned long long)lg_test_dynamic_ids_created,
        (unsigned long long)lg_test_dynamic_ids_retired);
    if (lg_test_dynamic_ids_created != lg_test_dynamic_ids_retired
        || lg_test_allocations != lg_test_frees) {
        fprintf(stderr, "dynamic IDs %zu/%zu; allocations %zu/%zu\n",
            (size_t)lg_test_dynamic_ids_created,
            (size_t)lg_test_dynamic_ids_retired,
            lg_test_allocations,
            lg_test_frees);
        _Exit(97);
    }
}
"#,
    );

    if Command::new("cc").arg("--version").output().is_err() {
        return;
    }
    let directory =
        std::env::temp_dir().join(format!("vega_dynamic_container_ids_{}", std::process::id(),));
    std::fs::create_dir_all(&directory).unwrap();
    let c_path = directory.join("dynamic_ids.c");
    let executable = directory.join("dynamic_ids");
    std::fs::write(&c_path, generated).unwrap();

    let compile = Command::new("cc")
        .args(["-std=gnu11", "-O1", "-o"])
        .arg(&executable)
        .arg(&c_path)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "no se pudo compilar el runtime de contenedores:\\n{}",
        String::from_utf8_lossy(&compile.stderr),
    );
    let run = Command::new(&executable).output().unwrap();
    assert!(
        run.status.success(),
        "los IDs de elementos dinámicos quedaron sin retirar:\\n{}",
        String::from_utf8_lossy(&run.stderr),
    );
    assert_eq!(run.stdout, b"dynamic_ids=18/18\n");
}
