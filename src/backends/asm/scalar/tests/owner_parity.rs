use super::*;

#[test]
fn owned_string_from_i64_executes_equivalently_in_c_and_asm() {
    let source = r#"
fn longitud(s: String) -> Int:
    return s.len()

fn main():
    texto = "prestamo de lectura"
    n = longitud(texto)
    print(to_string(n))
    print(to_string(n > 0))
    print(texto)
"#;
    let module = lower_verified_source(source).expect("frontend verificado");
    let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
        .expect("bundle verificado");
    let assembly = generate_from_verified_backend(&backend).expect("lowering ASM nativo");
    let c_source = crate::codegen::generate_from_verified_backend(&backend)
        .expect("generación C desde bundle verificado");

    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "vega_asm_to_string_{}_{}",
        std::process::id(),
        NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).expect("crear directorio temporal");
    let result = (|| -> Result<(), String> {
        let assembly_path = directory.join("generated.s");
        let c_path = directory.join("generated.c");
        let accounting_path = directory.join("accounting.c");
        let asm_executable = directory.join("generated_asm");
        let c_executable = directory.join("generated_c");
        std::fs::write(&assembly_path, assembly).map_err(|error| error.to_string())?;
        std::fs::write(&c_path, c_source).map_err(|error| error.to_string())?;
        std::fs::write(
            &accounting_path,
            r#"
#include <stddef.h>
#include <stdlib.h>
extern void *__real_malloc(size_t);
extern void __real_free(void *);
static size_t allocations;
static size_t frees;
void *__wrap_malloc(size_t size) {
    void *value = __real_malloc(size);
    if (value) allocations++;
    return value;
}
void __wrap_free(void *value) {
    if (value) frees++;
    __real_free(value);
}
__attribute__((destructor)) static void verify_memory_balance(void) {
    if (allocations != frees) _Exit(93);
}
"#,
        )
        .map_err(|error| error.to_string())?;
        for (source_path, executable, language) in [
            (&assembly_path, &asm_executable, "ASM"),
            (&c_path, &c_executable, "C"),
        ] {
            let mut command = Command::new("cc");
            if language == "C" {
                command.args(["-std=gnu11"]);
            }
            let compiled = command
                .args(["-Wl,--wrap=malloc", "-Wl,--wrap=free"])
                .arg("-o")
                .arg(executable)
                .arg(source_path)
                .arg(&accounting_path)
                .output()
                .map_err(|error| error.to_string())?;
            if !compiled.status.success() {
                return Err(format!(
                    "{language} no compiló:\n{}",
                    String::from_utf8_lossy(&compiled.stderr)
                ));
            }
        }
        let run_asm = Command::new(&asm_executable)
            .output()
            .map_err(|error| error.to_string())?;
        let run_c = Command::new(&c_executable)
            .output()
            .map_err(|error| error.to_string())?;
        if !run_asm.status.success() || !run_c.status.success() {
            return Err(format!(
                "ejecución fallida: ASM={} C={}",
                run_asm.status, run_c.status
            ));
        }
        if run_asm.stdout != run_c.stdout || run_asm.stdout != b"19\ntrue\nprestamo de lectura\n" {
            return Err(format!(
                "salida inesperada: C={:?}, ASM={:?}",
                run_c.stdout, run_asm.stdout
            ));
        }
        Ok(())
    })();
    let cleanup = std::fs::remove_dir_all(&directory).map_err(|error| error.to_string());
    match (result, cleanup) {
        (Ok(()), Ok(())) => {}
        (Err(error), Ok(())) => panic!("{error}"),
        (Ok(()), Err(error)) => panic!("no se pudo limpiar {}: {error}", directory.display()),
        (Err(error), Err(cleanup_error)) => panic!(
            "{error}; además, no se pudo limpiar {}: {cleanup_error}",
            directory.display()
        ),
    }
}

#[test]
fn option_result_negative_branches_execute_equivalently_in_c_and_asm() {
    let source = include_str!("../../../../../tests/seguridad/positivos/option_result.lang");
    let module = lower_verified_source(source).expect("fixture frontend verificado");
    let backend = crate::verified_backend::VerifiedBackendModule::lower_and_verify(module)
        .expect("fixture Resource verificado");
    let assembly = generate_from_verified_backend(&backend).expect("ASM nativo generado");
    let c_source = crate::codegen::generate_from_verified_backend(&backend)
        .expect("C generado desde Resource verificada");

    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "vega_option_result_{}_{}",
        std::process::id(),
        NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).expect("directorio temporal");
    let assembly_path = directory.join("fixture.s");
    let c_path = directory.join("fixture.c");
    let asm_executable = directory.join("fixture_asm");
    let c_executable = directory.join("fixture_c");
    std::fs::write(&assembly_path, assembly).expect("escribir ASM");
    std::fs::write(&c_path, c_source).expect("escribir C");
    for (path, executable, c_backend) in [
        (&assembly_path, &asm_executable, false),
        (&c_path, &c_executable, true),
    ] {
        let mut command = Command::new("cc");
        if c_backend {
            command.args(["-std=gnu11"]);
        }
        let compiled = command
            .arg("-o")
            .arg(executable)
            .arg(path)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{} compile failed: {}",
            if c_backend { "C" } else { "ASM" },
            String::from_utf8_lossy(&compiled.stderr)
        );
    }
    let run_asm = Command::new(&asm_executable)
        .output()
        .expect("ejecutar ASM");
    let run_c = Command::new(&c_executable).output().expect("ejecutar C");
    let expected = b"8\n9\npredicados positivos\npredicados negativos\n7\noption ausente\noption propagado\n42\nerror de conversion\n42\nerror propagado\n";
    assert!(run_asm.status.success(), "ASM: {:?}", run_asm);
    assert!(run_c.status.success(), "C: {:?}", run_c);
    assert_eq!(run_asm.stdout, expected);
    assert_eq!(run_c.stdout, expected);
    assert_eq!(run_asm.stdout, run_c.stdout);
    std::fs::remove_dir_all(directory).expect("limpiar directorio temporal");
}

#[test]
fn list_of_nested_owner_structs_has_c_asm_parity() {
    assert_owner_fixture_parity(
        include_str!("../../../../../tests/seguridad/positivos/destruccion_caminos.lang"),
        include_bytes!("../../../../../tests/seguridad/positivos/destruccion_caminos.expected"),
        "list_envelope",
    );
}

#[test]
fn specialized_generic_struct_and_resizing_string_map_have_c_asm_parity() {
    assert_owner_fixture_parity(
        include_str!("../../../../../tests/seguridad/positivos/estres_colecciones.lang"),
        include_bytes!("../../../../../tests/seguridad/positivos/estres_colecciones.expected"),
        "caja_int",
    );
}
