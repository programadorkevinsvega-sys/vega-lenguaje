use super::compile_and_run_verified_c;
use super::lower_and_verify_source;

#[test]
fn resource_ssa_c_backend_owns_string_map_keys_and_keys_results() {
    let source = r#"
fn main():
    var values: Map[String, Int] = {}
    values.insert("uno", 1)
    values.insert("dos", 2)
    values.insert("uno", 11)
    found = values.get("uno")
    removed = values.remove("dos")
    keys = values.keys()
    copied_values = values.values()
    print(values.len())
    print(values.contains_key("dos"))
    print(found.unwrap())
    print(keys.len())
    print(keys.contains("uno"))
    print(keys.contains("dos"))
    print(copied_values.len())
    print(copied_values.contains(11))
    print(removed.unwrap())
    values.clear()
    print(values.is_empty())
"#;
    let mut frontend = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("lowering de Map[String, Int]: {errors:#?}"));
    let mut resources = crate::resource_ir::lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA Map[String, Int]: {errors:#?}"));
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .unwrap_or_else(|errors| panic!("instancias Runtime Map[String, Int]: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let plans = crate::drop_glue::build_module_drop_plans(
        &frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("Drop plans Map[String, Int]: {errors:#?}"));
    let generated =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
            .unwrap_or_else(|errors| panic!("C desde Resource SSA Map[String, Int]: {errors:#?}"));
    let generated = format!(
            "#define LG_TEST_MEMORY_ACCOUNTING\n{generated}\n\
             static void __attribute__((destructor)) verify_string_map_runtime_accounting(void) {{\n\
                 if (lg_test_allocations != lg_test_frees || lg_test_dynamic_ids_created != lg_test_dynamic_ids_retired) {{\n\
                     fprintf(stderr, \"String Map accounting mismatch: allocations=%zu frees=%zu ids_created=%llu ids_retired=%llu\\n\", lg_test_allocations, lg_test_frees, (unsigned long long)lg_test_dynamic_ids_created, (unsigned long long)lg_test_dynamic_ids_retired);\n\
                     _Exit(2);\n\
                 }}\n\
             }}\n"
        );
    assert!(generated.contains("lg_Map_Str_Int_set"));
    let (stdout, stderr, success) =
        compile_and_run_verified_c(&generated, "map_string_keys_resource_ssa")
            .unwrap_or_else(|error| panic!("C runtime Map[String, Int]: {error}"));
    assert!(success, "C generado falló:\n{stderr}");
    assert_eq!(stdout, "1\nfalse\n11\n1\ntrue\nfalse\n1\ntrue\n2\ntrue\n");
}

#[test]
fn resource_ssa_c_backend_owns_nested_and_specialized_map_values() {
    let source = r#"
fn relay[T](value: own T) -> T:
    return value

fn main():
    var values: Map[String, String] = {}
    values.insert("owned" + "", "first" + " value")
    values.insert("owned" + "", "updated" + " value")
    print(values.len())
    copied_values = values.values()
    print(copied_values.contains("updated" + " value"))
    found = values.get("owned")
    print(found.is_some())
    print(found.unwrap())
    removed = values.remove("owned")
    print(removed.is_some())
    print(removed.unwrap())
    values.insert("drop" + "", "on clear" + "")
    var transferred = relay(values)
    transferred.clear()

    var nested: Map[Int, List[Int]] = {}
    var first: List[Int] = []
    first.push(1)
    nested.insert(1, first)
    var second: List[Int] = []
    second.push(2)
    nested.insert(1, second)
    found_nested_list = nested.get(1)
    print(found_nested_list.is_some())
    found_nested_list_value = found_nested_list.unwrap()
    print(found_nested_list_value.len())
    print(found_nested_list_value.contains(2))
    var third: List[Int] = []
    third.push(3)
    nested.insert(2, third)
    removed_nested_list = nested.remove(2)
    print(removed_nested_list.is_some())
    removed_nested_list_value = removed_nested_list.unwrap()
    print(removed_nested_list_value.len())
    print(removed_nested_list_value.contains(3))
    nested.clear()

    var specialized: Map[String, List[Int]] = {}
    var fourth: List[Int] = []
    fourth.push(4)
    specialized.insert("list", fourth)
    var fifth: List[Int] = []
    fifth.push(5)
    specialized.insert("list", fifth)
    specialized_values = specialized.values()
    print(specialized_values.len())
    found_specialized = specialized.get("list")
    found_specialized_value = found_specialized.unwrap()
    print(found_specialized_value.contains(5))
    removed_specialized = specialized.remove("list")
    removed_specialized_value = removed_specialized.unwrap()
    print(removed_specialized_value.contains(5))
    var sixth: List[Int] = []
    sixth.push(6)
    specialized.insert("clear", sixth)
    var transferred_specialized = relay(specialized)
    transferred_specialized.clear()

    var flags: Map[Int, Bool] = {}
    flags.insert(1, true)
    flags.insert(1, false)
    found_flag = flags.get(1)
    print(found_flag.unwrap())
    flags.insert(2, true)
    flag_values = flags.values()
    print(flag_values.len())
    removed_flag = flags.remove(2)
    print(removed_flag.unwrap())
    flags.clear()

    var inner_map: Map[Int, String] = {}
    inner_map.insert(7, "nested" + " value")
    var outer_map: Map[Int, Map[Int, String]] = {}
    outer_map.insert(1, inner_map)
    outer_values = outer_map.values()
    print(outer_values.len())
    found_inner_map = outer_map.get(1)
    print(found_inner_map.is_some())
    found_inner_map_value = found_inner_map.unwrap()
    found_nested_string = found_inner_map_value.get(7)
    print(found_nested_string.unwrap())
    var removable_inner_map: Map[Int, String] = {}
    removable_inner_map.insert(8, "remove nested")
    outer_map.insert(2, removable_inner_map)
    removed_inner_map = outer_map.remove(2)
    print(removed_inner_map.is_some())
    removed_inner_map_value = removed_inner_map.unwrap()
    removed_nested_string = removed_inner_map_value.get(8)
    print(removed_nested_string.unwrap())
    outer_map.clear()
"#;
    let mut frontend = lower_and_verify_source(source)
        .unwrap_or_else(|errors| panic!("lowering de Map propietario/anidado: {errors:#?}"));
    let mut resources = crate::resource_ir::lower_and_verify(&frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA Map propietario/anidado: {errors:#?}"));
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources)
        .unwrap_or_else(|errors| panic!("instancias Runtime: {errors:#?}"));
    let plans = crate::drop_glue::build_module_drop_plans(
        &frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap_or_else(|errors| panic!("Drop plans Map propietario/anidado: {errors:#?}"));
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let generated =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &plans)
            .unwrap_or_else(|errors| {
                panic!("C desde Resource SSA Map propietario/anidado: {errors:#?}")
            });
    let generated = format!(
            "#define LG_TEST_MEMORY_ACCOUNTING\n{generated}\n\
             static void __attribute__((destructor)) verify_owned_map_runtime_accounting(void) {{\n\
                 if (lg_test_allocations != lg_test_frees || lg_test_dynamic_ids_created != lg_test_dynamic_ids_retired) {{\n\
                     fprintf(stderr, \"Owned Map accounting mismatch: allocations=%zu frees=%zu ids_created=%llu ids_retired=%llu\\n\", lg_test_allocations, lg_test_frees, (unsigned long long)lg_test_dynamic_ids_created, (unsigned long long)lg_test_dynamic_ids_retired);\n\
                     _Exit(2);\n\
                 }}\n\
             }}\n"
        );
    assert!(generated.contains("lg_Map_Str_Str_set"));
    assert!(generated.contains("lg_Map_Int_List_Int_set"));
    assert!(generated.contains("lg_Map_Int_Map_Int_Str_set"));
    let (stdout, stderr, success) =
        compile_and_run_verified_c(&generated, "map_owned_nested_resource_ssa")
            .unwrap_or_else(|error| panic!("C runtime Map propietario/anidado: {error}"));
    assert!(success, "C generado falló:\n{stderr}");
    assert_eq!(
            stdout,
            "1\ntrue\ntrue\nupdated value\ntrue\nupdated value\ntrue\n1\ntrue\ntrue\n1\ntrue\n1\ntrue\ntrue\nfalse\n2\ntrue\n1\ntrue\nnested value\ntrue\nremove nested\n"
        );
}

#[test]
fn resource_ssa_c_backend_rejects_map_keys_without_verified_hash_eq() {
    let module = lower_and_verify_source(
        "fn main():\n    var values: Map[Int, Int] = {}\n    values.insert(1, 2)\n",
    )
    .unwrap_or_else(|errors| panic!("lowering de Map[Int, Int]: {errors:#?}"));
    let frontend = &module;
    let mut resources = crate::resource_ir::lower_and_verify(frontend)
        .unwrap_or_else(|errors| panic!("Resource SSA Map: {errors:#?}"));
    let map_type = crate::verified_ir::Type::Vega {
        head: "Map".into(),
        args: vec![
            crate::verified_ir::Type::Bool,
            crate::verified_ir::Type::I64,
        ],
        ownership: crate::verified_ir::ValueOwnership::Owned,
    };
    let (_, ty, _) = resources.functions[0]
        .locals
        .iter_mut()
        .find(
            |(_, ty, _)| matches!(ty, crate::verified_ir::Type::Vega { head, .. } if head == "Map"),
        )
        .expect("Map local");
    *ty = map_type;
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let error = crate::resource_c_codegen::generate(&resources, &low_level)
        .expect_err("Map con clave Bool debe rechazarse");
    assert!(
        error.message.contains("no verified Hash/Eq implementation"),
        "{}",
        error.message
    );
}

#[test]
fn resource_ssa_c_emitter_rejects_low_level_from_another_resource_module() {
    let first = lower_and_verify_source("fn main():\n    print(\"a\")\n")
        .unwrap_or_else(|errors| panic!("lowering de String: {errors:#?}"));
    let resources = crate::resource_ir::lower_and_verify(&first)
        .unwrap_or_else(|errors| panic!("Resource SSA String: {errors:#?}"));
    let second = lower_and_verify_source("fn main():\n    print(\"b\")\n")
        .unwrap_or_else(|errors| panic!("segundo frontend String: {errors:#?}"));
    let second_resources =
        crate::resource_ir::lower_and_verify(&second).expect("segunda Resource SSA String");
    let second_low_level = crate::resource_ir::lower_to_low_level(&second_resources);
    let error = crate::resource_c_codegen::generate(&resources, &second_low_level)
        .expect_err("el emisor debe rechazar Resource SSA con low-level ajeno");
    assert!(
        error
            .message
            .contains("no corresponden a la Resource SSA enlazada"),
        "{}",
        error.message
    );
}
