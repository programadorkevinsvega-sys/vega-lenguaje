#[path = "backends/asm/abi.rs"]
mod asm_abi;
#[path = "backends/asm/scalar.rs"]
mod asm_codegen;
#[path = "backends/asm/resource.rs"]
mod asm_string_codegen;
mod ast;
mod checker;
#[path = "backends/c/scalar.rs"]
mod codegen;
mod contracts;
pub(crate) mod drop_glue;
mod dxax;
mod ffi_manifest;
mod ffi_toolchain;
mod frontend_model;
#[cfg(test)]
mod ir;
mod ir_lowering;
mod ir_pipeline;
mod layout_contracts;
mod lexer;
mod mcp_server;
mod monomorphize;
#[cfg(test)]
mod multi_function_drop;
pub(crate) mod owner_model;
pub(crate) mod ownership_cfg;
mod parser;
#[path = "backends/c/resource.rs"]
mod resource_c_codegen;
pub(crate) mod resource_ir;
mod runtime_semantics;
mod rust_codegen;
mod rust_manifest;
mod rust_toolchain;
mod typeck;
mod verified_backend;
pub(crate) mod verified_ir;

#[path = "main/asm_backend.rs"]
mod cli_asm_backend;
#[path = "main/c_backend.rs"]
mod cli_c_backend;
#[path = "main/cli_ffi_manifest.rs"]
mod cli_ffi_manifest;
#[path = "main/options.rs"]
mod cli_options;
#[path = "main/cli.rs"]
mod cli_runner;
#[path = "main/rust_backend.rs"]
mod cli_rust_backend;
#[path = "main/source.rs"]
mod cli_source;

use std::{fs, process};

const USO: &str = "uso: lenguaje --rust-toolchain [--rustc COMPILADOR] [--cargo CARGO] | lenguaje --capabilities --format=json | lenguaje --agent-context --format=json <programa.lang> | lenguaje [--format=json] [--seal-ffi-manifest borrador.json | --check-ffi-manifest archivo.json] [--cc COMPILADOR] <programa.lang> | lenguaje [--backend=c|asm] [--tokens | --ast | --emit-c | --emit-asm | --emit-rust | --emit-ffi-header | --build] [--cargo-manifest Cargo.toml] [-o salida] [--cc COMPILADOR] [--link-arg ARG ...] <programa.lang>";

fn main() {
    cli_runner::run();
}

fn emit_check_failure(
    json_format: bool,
    diagnostic_schema: Option<u8>,
    build_mode: bool,
    build_backend: &str,
    diagnostics: Vec<serde_json::Value>,
    legacy_messages: Vec<String>,
) -> ! {
    if json_format {
        if let Some(1) = diagnostic_schema {
            if let Some(diagnostic) = diagnostics.first() {
                println!("{}", dxax::diagnostic_v1(diagnostic));
            } else {
                eprintln!("no hay diagnóstico para emitir");
            }
        } else if build_mode {
            println!(
                "{}",
                dxax::failed_build_result(build_backend, "unresolved", diagnostics)
            );
        } else {
            println!(
                "{}",
                dxax::check_result_with_diagnostics(false, diagnostics, 1)
            );
        }
    } else {
        for message in legacy_messages {
            eprintln!("{message}");
        }
    }
    process::exit(1)
}

fn emit_build_failure(
    json_format: bool,
    backend: &str,
    target: &str,
    code: &str,
    message: &str,
) -> ! {
    if json_format {
        let diagnostic = dxax::diagnostic_v2(
            code,
            "backend",
            "Falló la construcción del artefacto",
            message,
            "backend",
            "toolchain",
            None,
        );
        println!(
            "{}",
            dxax::failed_build_result(backend, target, vec![diagnostic])
        );
    } else {
        eprintln!("{message}");
    }
    process::exit(1)
}

fn temporary_test_executable() -> String {
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir()
        .join(format!("vega-smoke-{}-{nonce}", process::id()))
        .to_string_lossy()
        .into_owned()
}

fn print_test_result(
    executable: &str,
    generated_source: &str,
    backend: &str,
    target: &str,
    source: &str,
) -> ! {
    use std::process::Stdio;
    let started = std::time::Instant::now();
    let mut child = match process::Command::new(executable)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            let response = dxax::test_result(
                source,
                "failed",
                backend,
                target,
                started.elapsed().as_millis(),
                1,
                &format!("No se pudo iniciar el ejecutable de prueba: {error}"),
            );
            println!("{response}");
            let _ = fs::remove_file(executable);
            let _ = fs::remove_file(generated_source);
            process::exit(1);
        }
    };
    let deadline = started + std::time::Duration::from_secs(30);
    let exit_code = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code().unwrap_or(1),
            Ok(None) if std::time::Instant::now() < deadline => {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                break 124;
            }
            Err(_) => break 1,
        }
    };
    let passed = exit_code == 0;
    let message = if passed {
        "El programa compiló y terminó con código 0 dentro del límite de 30 segundos."
    } else if exit_code == 124 {
        "El programa superó el límite de ejecución de 30 segundos."
    } else {
        "El programa terminó con un código distinto de cero."
    };
    let response = dxax::test_result(
        source,
        if passed { "passed" } else { "failed" },
        backend,
        target,
        started.elapsed().as_millis(),
        exit_code,
        message,
    );
    println!("{response}");
    let _ = fs::remove_file(executable);
    let _ = fs::remove_file(generated_source);
    process::exit(if passed { 0 } else { 1 });
}

fn required_arg(args: &mut impl Iterator<Item = String>, flag: &str) -> String {
    match args.next() {
        Some(value) if !value.is_empty() => value,
        _ => {
            eprintln!("falta el argumento de {flag}\n{USO}");
            process::exit(2);
        }
    }
}

fn load_checked_program(path: &str) -> Result<ast::Program, String> {
    let source =
        fs::read_to_string(path).map_err(|err| format!("no pude leer {}: {}", path, err))?;
    let tokens = lexer::Lexer::new(&source)
        .tokenize()
        .map_err(|err| err.to_string())?;
    let program = parser::Parser::new(tokens)
        .parse_program()
        .map_err(|err| err.to_string())?;

    let contracts = load_contracts()?;
    let (type_errors, facts) = typeck::analyze_with_contracts(&program, contracts);
    if !type_errors.is_empty() {
        return Err(type_errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let ownership_errors = checker::check_program_with(&program, facts);
    if !ownership_errors.is_empty() {
        return Err(ownership_errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n"));
    }
    Ok(program)
}

fn manifest_module(json: &str) -> Result<String, String> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|err| format!("JSON de manifiesto FFI inválido: {err}"))?;
    let library = value
        .get("library")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| "falta library en el borrador del manifiesto".to_string())?;
    let module = library
        .get("module")
        .and_then(serde_json::Value::as_str)
        .filter(|module| !module.trim().is_empty())
        .or_else(|| library.get("name").and_then(serde_json::Value::as_str))
        .ok_or_else(|| {
            "library debe declarar module o name para relacionarlo con extern".to_string()
        })?;
    Ok(module.to_string())
}

fn load_contracts() -> Result<contracts::ContractRegistry, String> {
    match fs::read_to_string("contracts/externals.vgc") {
        Ok(source) => contracts::ContractRegistry::parse(&source)
            .map_err(|error| format!("manifiesto de contratos externos inválido: {error}")),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Ok(contracts::ContractRegistry::default())
        }
        Err(error) => Err(format!("no pude leer contracts/externals.vgc: {error}")),
    }
}
