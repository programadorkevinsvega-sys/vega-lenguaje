use crate::verified_ir;
use crate::{checker, lexer::Lexer, parser::Parser};

use super::lower;

fn lower_and_verify_source(source: &str) -> Result<verified_ir::FrontendModule, Vec<String>> {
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
        checker::check_program_with_facts(&program, type_facts.clone());
    if !ownership_errors.is_empty() {
        return Err(ownership_errors
            .into_iter()
            .map(|error| error.msg)
            .collect());
    }

    let mut frontend = lower(&program, &type_facts, &ownership_facts).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<String>>()
    })?;
    verified_ir::verify_frontend(&frontend).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<String>>()
    })?;
    let mut resources = crate::resource_ir::lower_and_verify(&frontend).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.message)
            .collect::<Vec<String>>()
    })?;
    crate::ir_pipeline::attach_runtime_instances(&mut frontend, &mut resources).map_err(
        |errors| {
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<_>>()
        },
    )?;
    let resource_low_level = crate::resource_ir::lower_to_low_level(&resources);
    crate::verified_backend::verify_resource_bundle(&resources, &resource_low_level).map_err(
        |errors| {
            errors
                .into_iter()
                .map(|error| error.message)
                .collect::<Vec<String>>()
        },
    )?;
    Ok(frontend)
}

fn verify_source(source: &str) -> Result<(), Vec<String>> {
    lower_and_verify_source(source).map(|_| ())
}

fn compile_and_run_verified_c(
    c_source: &str,
    name: &str,
) -> Result<(String, String, bool), String> {
    static NEXT_TEMP_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    let directory = std::env::temp_dir().join(format!(
        "vega_{name}_{}_{}",
        std::process::id(),
        NEXT_TEMP_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    std::fs::create_dir(&directory).map_err(|error| error.to_string())?;
    let result = (|| {
        let source_path = directory.join("generated.c");
        let executable = directory.join("generated");
        std::fs::write(&source_path, c_source).map_err(|error| error.to_string())?;
        let compile = std::process::Command::new("cc")
            .args(["-std=gnu11", "-g", "-fsanitize=address,undefined", "-o"])
            .arg(&executable)
            .arg(&source_path)
            .output()
            .map_err(|error| format!("no se pudo ejecutar cc: {error}"))?;
        if !compile.status.success() {
            return Err(format!(
                "cc falló al compilar C generado:\n{}",
                String::from_utf8_lossy(&compile.stderr)
            ));
        }
        let run = std::process::Command::new(&executable)
            .env("ASAN_OPTIONS", "detect_leaks=1")
            .env("UBSAN_OPTIONS", "halt_on_error=1")
            .output()
            .map_err(|error| format!("no se pudo ejecutar C generado: {error}"))?;
        Ok((
            String::from_utf8_lossy(&run.stdout).into_owned(),
            String::from_utf8_lossy(&run.stderr).into_owned(),
            run.status.success(),
        ))
    })();
    let cleanup = std::fs::remove_dir_all(&directory)
        .map_err(|error| format!("no se pudo limpiar {}: {error}", directory.display()));
    match (result, cleanup) {
        (Ok(output), Ok(())) => Ok(output),
        (Err(error), Ok(())) => Err(error),
        (Ok(_), Err(error)) => Err(error),
        (Err(error), Err(cleanup_error)) => Err(format!("{error}; además, {cleanup_error}")),
    }
}

#[path = "tests_cases_1.rs"]
mod cases_1;
#[path = "tests_cases_2.rs"]
mod cases_2;
#[path = "tests_cases_3.rs"]
mod cases_3;
#[path = "tests_cases_4.rs"]
mod cases_4;
#[path = "tests_cases_5.rs"]
mod cases_5;
#[path = "tests/ownership_pipeline.rs"]
mod ownership_pipeline;
#[path = "tests/ownership_pipeline_support.rs"]
mod ownership_pipeline_support;
#[path = "tests/preservation.rs"]
mod preservation;
