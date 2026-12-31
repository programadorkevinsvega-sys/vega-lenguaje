use super::*;

#[test]
fn emits_owned_and_nested_map_specializations_from_resource_ssa() {
    let source = r#"
fn main():
    var labels: Map[String, List[Int]] = {}
    var first: List[Int] = []
    first.push(7)
    labels.insert("items", first)
    label_keys = labels.keys()
    label_values = labels.values()
    print(label_keys.len())
    print(label_values.len())
    labels.clear()

    var flags: Map[Int, Bool] = {}
    flags.insert(4, true)
    flag_values = flags.values()
    print(flag_values.len())
    removed_flag = flags.remove(4)
    print(removed_flag.unwrap())
    flags.clear()

    var inner: Map[Int, String] = {}
    inner.insert(3, "nested")
    inner_keys = inner.keys()
    print(inner_keys[0])
    print(inner.contains_key(3))
    var nested: Map[Int, Map[Int, String]] = {}
    nested.insert(1, inner)
    nested_keys = nested.keys()
    nested_values = nested.values()
    print(nested_keys[0])
    print(nested_values.len())
    print(nested.contains_key(1))
    found = nested.get(1)
    found_map = found.unwrap()
    print(found_map.len())
    print(found_map.contains_key(3))
    found_keys = found_map.keys()
    print(found_keys[0])
    found_text = found_map.get(3)
    print(found_text.unwrap())
    removed = nested.remove(1)
    var removed_map = removed.unwrap()
    print(removed_map.contains_key(3))
    removed_text = removed_map.get(3)
    print(removed_text.unwrap())
    removed_map.clear()
    nested.clear()
"#;
    let mut frontend = lower_verified_source(source).unwrap();
    let mut resources = crate::resource_ir::lower_and_verify(&frontend).unwrap();
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources).unwrap();
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let drop_plans = crate::drop_glue::build_module_drop_plans(
        &frontend,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap();
    let assembly = generate_verified_with_resources(&resources, &low_level, &drop_plans).unwrap();
    assert!(assembly.contains("lg_map_string_list_i64"));
    assert!(assembly.contains("lg_map_i64_map_i64_string"));
    assert!(
        assembly.contains(".type lg_map_i64_string_init, @function"),
        "falta especialización para Map[Int, String]: {:?}",
        frontend
            .functions
            .iter()
            .flat_map(|function| function.locals.iter().map(|local| local.ty.clone()))
            .collect::<Vec<_>>()
    );
    let c_source =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &drop_plans)
            .unwrap();
    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "vega_asm_map_owned_nested_{}_{}",
        std::process::id(),
        NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).unwrap();
    let result = (|| -> Result<(), String> {
        let assembly_path = directory.join("generated.s");
        let c_path = directory.join("generated.c");
        let asm_executable = directory.join("generated_asm");
        let c_executable = directory.join("generated_c");
        std::fs::write(&assembly_path, assembly).map_err(|error| error.to_string())?;
        std::fs::write(&c_path, c_source).map_err(|error| error.to_string())?;
        for (name, source_path, executable, flags) in [
            (
                "ASM",
                assembly_path.as_path(),
                asm_executable.as_path(),
                vec!["-fsanitize=address,undefined"],
            ),
            (
                "C",
                c_path.as_path(),
                c_executable.as_path(),
                vec!["-std=gnu11", "-fsanitize=address,undefined"],
            ),
        ] {
            let compile = Command::new("cc")
                .args(flags)
                .arg("-o")
                .arg(executable)
                .arg(source_path)
                .output()
                .map_err(|error| error.to_string())?;
            if !compile.status.success() {
                return Err(format!(
                    "{name} owned/nested Map no compiló:\n{}",
                    String::from_utf8_lossy(&compile.stderr)
                ));
            }
        }
        let run_asm = Command::new(&asm_executable)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .env("UBSAN_OPTIONS", "halt_on_error=1")
            .output()
            .map_err(|error| error.to_string())?;
        if !run_asm.status.success() {
            return Err(format!(
                "ASM owned/nested Map falló (stdout {:?}):\n{}",
                String::from_utf8_lossy(&run_asm.stdout),
                String::from_utf8_lossy(&run_asm.stderr)
            ));
        }
        let run_c = Command::new(&c_executable)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .env("UBSAN_OPTIONS", "halt_on_error=1")
            .output()
            .map_err(|error| error.to_string())?;
        if !run_c.status.success() {
            return Err(format!(
                "C owned/nested Map falló (stdout {:?}):\n{}",
                String::from_utf8_lossy(&run_c.stdout),
                String::from_utf8_lossy(&run_c.stderr)
            ));
        }
        if run_asm.stdout != run_c.stdout {
            return Err(format!(
                "salidas C/ASM owned/nested Map distintas: C={:?}, ASM={:?}",
                run_c.stdout, run_asm.stdout
            ));
        }
        if run_asm.stdout
            != b"1\n1\n1\ntrue\n3\ntrue\n1\n1\ntrue\n1\ntrue\n3\nnested\ntrue\nnested\n"
        {
            return Err(format!(
                "salida ASM owned/nested Map inesperada: {:?}",
                run_asm.stdout
            ));
        }
        Ok(())
    })();
    let cleanup = std::fs::remove_dir_all(&directory).map_err(|error| error.to_string());
    match (result, cleanup) {
        (Ok(()), Ok(())) => {}
        (Err(error), Ok(())) => panic!("{error}"),
        (Ok(()), Err(error)) => panic!("no se pudo limpiar {}: {error}", directory.display()),
        (Err(error), Err(cleanup_error)) => {
            panic!(
                "{error}; además, no se pudo limpiar {}: {cleanup_error}",
                directory.display()
            )
        }
    }
}

#[test]
fn rejects_map_bool_keys_without_falling_back_to_c() {
    let source = r#"
fn main():
    var values: Map[Bool, Int] = {}
"#;
    let module = lower_verified_source(source).unwrap();
    let drop_plans = crate::drop_glue::build_module_drop_plans(
        &module,
        &crate::drop_glue::TargetDataLayout::x86_64_sysv(),
    )
    .unwrap();
    let resources = crate::resource_ir::lower_and_verify(&module).unwrap();
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let errors = generate_verified_with_resources(&resources, &low_level, &drop_plans).unwrap_err();
    assert!(
        errors
            .join("\n")
            .contains("Hash/Eq ASM no está verificado para la clave Bool"),
        "ASM debe rechazar explícitamente Map[Bool, Int] sin fallback: {errors:?}"
    );
}

#[test]
fn rejects_unimplemented_types_in_string_programs_without_fallback() {
    let source = "fn main():\n    print(\"String ASM\")\n    print(1.25)\n";
    let module = lower_verified_source(source).unwrap();
    let resources = crate::resource_ir::lower_and_verify(&module).unwrap();
    let low_level = crate::resource_ir::lower_to_low_level(&resources);
    let errors = generate_verified_with_resources(
        &resources,
        &low_level,
        &std::collections::BTreeMap::new(),
    )
    .unwrap_err();
    assert!(
        errors
            .join("\n")
            .contains("Float no tiene lowering ASM String"),
        "el backend debe rechazar Float explícitamente sin fallback: {errors:?}"
    );
}
