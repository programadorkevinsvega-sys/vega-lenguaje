use super::*;

#[test]
fn emits_and_runs_map_operations_from_verified_resource_ssa() {
    let source = r#"
fn build() -> Map[Int, Int]:
    var values: Map[Int, Int] = {}
    values.insert(1, 10)
    values.insert(2, 20)
    values.insert(3, 30)
    values.insert(4, 40)
    values.insert(5, 50)
    values.insert(6, 60)
    values.insert(7, 70)
    values.insert(8, 80)
    values.insert(9, 90)
    return values

fn size(values: Map[Int, Int]) -> Int:
    return values.len()

fn consume(values: own Map[Int, Int]) -> Int:
    return values.len()

fn main():
    var values: Map[Int, Int] = build()
    print(size(values))
    values.insert(1, 11)
    found = values.get(1)
    print(values.len())
    print(values.contains_key(2))
    print(found.unwrap())
    removed = values.remove(2)
    print(removed.unwrap())
    print(values.contains_key(2))
    values.clear()
    print(values.is_empty())
    print(consume(values))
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
    let c_source =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &drop_plans)
            .unwrap();
    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "vega_asm_map_{}_{}",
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
        let compile_asm = Command::new("cc")
            .args(["-fsanitize=address,undefined"])
            .arg("-o")
            .arg(&asm_executable)
            .arg(&assembly_path)
            .output()
            .map_err(|error| error.to_string())?;
        if !compile_asm.status.success() {
            return Err(format!(
                "ASM Map no compiló:\n{}",
                String::from_utf8_lossy(&compile_asm.stderr)
            ));
        }
        let compile_c = Command::new("cc")
            .args(["-std=gnu11", "-fsanitize=address,undefined", "-o"])
            .arg(&c_executable)
            .arg(&c_path)
            .output()
            .map_err(|error| error.to_string())?;
        if !compile_c.status.success() {
            return Err(format!(
                "C Map no compiló:\n{}",
                String::from_utf8_lossy(&compile_c.stderr)
            ));
        }
        let run_asm = Command::new(&asm_executable)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .env("UBSAN_OPTIONS", "halt_on_error=1")
            .output()
            .map_err(|error| error.to_string())?;
        if !run_asm.status.success() {
            return Err(format!(
                "ASM Map falló (stdout {:?}):\n{}",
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
                "C Map falló (stdout {:?}):\n{}",
                String::from_utf8_lossy(&run_c.stdout),
                String::from_utf8_lossy(&run_c.stderr)
            ));
        }
        if run_asm.stdout != run_c.stdout {
            return Err(format!(
                "salidas C/ASM Map distintas: C={:?}, ASM={:?}",
                run_c.stdout, run_asm.stdout
            ));
        }
        if run_asm.stdout != b"9\n9\ntrue\n11\n20\nfalse\ntrue\n0\n" {
            return Err(format!("salida ASM Map inesperada: {:?}", run_asm.stdout));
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
fn emits_owned_map_keys_and_values_in_insertion_order() {
    let source = r#"
fn main():
    var empty: Map[Int, Int] = {}
    empty_keys = empty.keys()
    empty_values = empty.values()
    print(empty_keys.len())
    print(empty_values.len())
    var source: Map[Int, Int] = {}
    source.insert(30, 300)
    source.insert(10, 100)
    source.insert(20, 200)
    source.insert(40, 400)
    source.insert(50, 500)
    source.insert(60, 600)
    source.insert(70, 700)
    source.insert(80, 800)
    source.insert(90, 900)
    source.insert(30, 301)
    removed = source.remove(10)
    source.insert(10, 101)
    keys = source.keys()
    values = source.values()
    print(keys[0])
    print(keys[1])
    print(keys[2])
    print(keys[3])
    print(keys[4])
    print(keys[5])
    print(keys[6])
    print(keys[7])
    print(keys[8])
    print(values[0])
    print(values[1])
    print(values[2])
    print(values[3])
    print(values[4])
    print(values[5])
    print(values[6])
    print(values[7])
    print(values[8])
    source.clear()
    source.clear()
    print(source.is_empty())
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
    let c_source =
        crate::codegen::generate_verified_with_resources(&resources, &low_level, &drop_plans)
            .unwrap();
    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "vega_asm_map_projection_{}_{}",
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
                    "{name} Map keys/values no compiló:\n{}",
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
                "ASM Map keys/values falló (stdout {:?}):\n{}",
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
                "C Map keys/values falló (stdout {:?}):\n{}",
                String::from_utf8_lossy(&run_c.stdout),
                String::from_utf8_lossy(&run_c.stderr)
            ));
        }
        if run_asm.stdout != run_c.stdout {
            return Err(format!(
                "salidas C/ASM Map keys/values distintas: C={:?}, ASM={:?}",
                run_c.stdout, run_asm.stdout
            ));
        }
        if run_asm.stdout
                != b"0\n0\n30\n20\n40\n50\n60\n70\n80\n90\n10\n301\n200\n400\n500\n600\n700\n800\n900\n101\ntrue\n"
            {
                return Err(format!(
                    "salida ASM Map keys/values inesperada: {:?}",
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
