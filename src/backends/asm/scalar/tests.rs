use super::*;
use crate::{lexer::Lexer, parser::Parser};
use std::process::Command;

#[path = "tests/dispatch.rs"]
mod dispatch;
#[path = "tests/owner_parity.rs"]
mod owner_parity;
#[path = "tests/rejections.rs"]
mod rejections;
#[path = "tests/resource_maps.rs"]
mod resource_maps;
#[path = "tests/scalar_ssa.rs"]
mod scalar_ssa;
#[path = "tests/specialized_maps.rs"]
mod specialized_maps;
#[path = "tests/wrapping_parity.rs"]
mod wrapping_parity;

fn assert_owner_fixture_parity(source: &str, expected: &[u8], label: &str) {
    let module = lower_verified_source(source).expect("fixture frontend verificado");
    let backend = verified_backend(module);
    let assembly = generate_from_verified_backend(&backend).expect("ASM nativo generado");
    let c_source = crate::codegen::generate_from_verified_backend(&backend)
        .expect("C generado desde Resource verificada");
    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let directory = std::env::temp_dir().join(format!(
        "vega_owner_parity_{}_{}_{}",
        label,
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
    assert!(run_asm.status.success(), "ASM: {:?}", run_asm);
    assert!(run_c.status.success(), "C: {:?}", run_c);
    assert_eq!(run_asm.stdout, expected);
    assert_eq!(run_c.stdout, expected);
    assert_eq!(run_asm.stdout, run_c.stdout);
    std::fs::remove_dir_all(directory).expect("limpiar directorio temporal");
}

fn lower_verified_source(source: &str) -> Result<crate::verified_ir::FrontendModule, Vec<String>> {
    let tokens = Lexer::new(source)
        .tokenize()
        .map_err(|error| vec![error.to_string()])?;
    let program = Parser::new(tokens)
        .parse_program()
        .map_err(|error| vec![error.to_string()])?;
    let (type_errors, type_facts) = crate::typeck::analyze(&program);
    if !type_errors.is_empty() {
        return Err(type_errors.iter().map(ToString::to_string).collect());
    }
    let (ownership_errors, ownership_facts) =
        crate::checker::check_program_with_facts(&program, type_facts.clone());
    if !ownership_errors.is_empty() {
        return Err(ownership_errors
            .into_iter()
            .map(|error| error.msg)
            .collect());
    }
    let frontend =
        crate::ir_lowering::lower(&program, &type_facts, &ownership_facts).map_err(|errors| {
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<_>>()
        })?;
    crate::verified_ir::verify_frontend(&frontend).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<_>>()
    })?;
    Ok(frontend)
}

fn verified_backend(
    frontend: crate::verified_ir::FrontendModule,
) -> crate::verified_backend::VerifiedBackendModule {
    crate::verified_backend::VerifiedBackendModule::lower_and_verify_unchecked_frontend(frontend)
        .expect("backend verificado")
}
