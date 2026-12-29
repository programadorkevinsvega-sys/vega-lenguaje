#[path = "backends/asm/scalar.rs"]
mod asm_codegen;
#[path = "backends/asm/resource.rs"]
mod asm_string_codegen;
mod ast;
mod checker;
#[path = "backends/c/scalar.rs"]
mod codegen;
mod contracts;
pub mod drop_glue;
mod dxax;
mod ffi_manifest;
mod ffi_toolchain;
#[cfg(test)]
mod ir;
mod ir_lowering;
mod lexer;
mod mcp_server;
mod monomorphize;
pub mod multi_function_drop;
pub mod owner_model;
pub mod ownership_cfg;
mod parser;
#[path = "backends/c/resource.rs"]
mod resource_c_codegen;
pub mod resource_ir;
pub mod runtime_semantics;
mod rust_codegen;
mod rust_manifest;
mod rust_toolchain;
mod typeck;
mod verified_backend;
pub mod verified_ir;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
};

const USO: &str = "uso: lenguaje --rust-toolchain [--rustc COMPILADOR] [--cargo CARGO] | lenguaje --capabilities --format=json | lenguaje --agent-context --format=json <programa.lang> | lenguaje [--format=json] [--seal-ffi-manifest borrador.json | --check-ffi-manifest archivo.json] [--cc COMPILADOR] <programa.lang> | lenguaje [--backend=c|asm] [--tokens | --ast | --emit-c | --emit-asm | --emit-rust | --emit-ffi-header | --build] [--cargo-manifest Cargo.toml] [-o salida] [--cc COMPILADOR] [--link-arg ARG ...] <programa.lang>";

fn main() {
    let mut path: Option<String> = None;
    let mut salida: Option<String> = None;
    let mut solo_tokens = false;
    let mut solo_ast = false;
    let mut emitir_c = false;
    let mut emitir_asm = false;
    let mut backend: Option<String> = None;
    let mut emitir_rust = false;
    let mut emitir_ffi_header = false;
    let mut compilar = false;
    let mut explicit_build = false;
    let mut test_mode = false;
    let mut link_args: Vec<String> = Vec::new();
    let mut manifest_path: Option<String> = None;
    let mut seal_manifest_path: Option<String> = None;
    let mut c_compiler: Option<String> = None;
    let mut cargo_manifest_path: Option<String> = None;
    let mut show_rust_toolchain = false;
    let mut rustc_override: Option<String> = None;
    let mut cargo_override: Option<String> = None;
    let mut json_format = false;
    let mut show_capabilities = false;
    let mut show_agent_context = false;
    let mut show_symbols = false;
    let mut show_proof_status = false;
    let mut run_mcp_server = false;
    let mut diagnostic_schema: Option<u8> = None;

    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--format=json" => json_format = true,
            "--tokens" => solo_tokens = true,
            "--ast" => solo_ast = true,
            "--emit-c" => emitir_c = true,
            "--emit-asm" => emitir_asm = true,
            "--backend" => backend = Some(required_arg(&mut args, "--backend")),
            s if s.starts_with("--backend=") => backend = Some(s[10..].to_string()),
            "--emit-rust" => emitir_rust = true,
            "--emit-ffi-header" => emitir_ffi_header = true,
            "--build" => {
                explicit_build = true;
                compilar = true;
            }
            "--test" => {
                test_mode = true;
                compilar = true;
            }
            "--rust-toolchain" => show_rust_toolchain = true,
            "--format" => {
                let format = required_arg(&mut args, "--format");
                if format != "json" {
                    eprintln!("formato no soportado: {format}");
                    process::exit(2);
                }
                json_format = true;
            }
            "--capabilities" => show_capabilities = true,
            "--agent-context" => show_agent_context = true,
            "--symbols" => show_symbols = true,
            "--proof-status" => show_proof_status = true,
            "--mcp-server" => run_mcp_server = true,
            "--diagnostic-schema" => {
                diagnostic_schema = Some(
                    match required_arg(&mut args, "--diagnostic-schema").as_str() {
                        "v1" => 1,
                        "v2" => 2,
                        other => {
                            eprintln!("schema de diagnóstico no soportado: {other}");
                            process::exit(2);
                        }
                    },
                );
            }
            "--rustc" => rustc_override = Some(required_arg(&mut args, "--rustc")),
            "--cargo" => cargo_override = Some(required_arg(&mut args, "--cargo")),
            "-o" => salida = args.next(),
            "--check-ffi-manifest" => {
                manifest_path = Some(required_arg(&mut args, "--check-ffi-manifest"));
            }
            "--seal-ffi-manifest" => {
                seal_manifest_path = Some(required_arg(&mut args, "--seal-ffi-manifest"));
            }
            "--cc" => {
                c_compiler = Some(required_arg(&mut args, "--cc"));
            }
            "--cargo-manifest" => {
                cargo_manifest_path = Some(required_arg(&mut args, "--cargo-manifest"));
            }
            "--link-arg" => match args.next() {
                Some(arg) => link_args.push(arg),
                None => {
                    eprintln!("falta el argumento de --link-arg\n{}", USO);
                    process::exit(2);
                }
            },
            s if s.starts_with("--") => {
                eprintln!("opción desconocida: {}\n{}", s, USO);
                process::exit(2);
            }
            otro => path = Some(otro.to_string()),
        }
    }
    if show_rust_toolchain {
        if path.is_some()
            || salida.is_some()
            || solo_tokens
            || solo_ast
            || emitir_c
            || emitir_asm
            || backend.is_some()
            || emitir_rust
            || emitir_ffi_header
            || compilar
            || manifest_path.is_some()
            || seal_manifest_path.is_some()
            || c_compiler.is_some()
            || cargo_manifest_path.is_some()
            || !link_args.is_empty()
        {
            eprintln!(
                "--rust-toolchain no se combina con un programa ni con otros modos\n{}",
                USO
            );
            process::exit(2);
        }
        let toolchain = match rust_toolchain::resolve_rust_toolchain(
            rustc_override.as_deref(),
            cargo_override.as_deref(),
        ) {
            Ok(toolchain) => toolchain,
            Err(error) => {
                eprintln!("{error}");
                process::exit(1);
            }
        };
        println!("rustc: {} {}", toolchain.rustc_command, toolchain.release);
        println!(
            "rustc commit: {}",
            toolchain.commit_hash.as_deref().unwrap_or("no disponible")
        );
        println!("host/target nativo: {}", toolchain.host);
        println!(
            "Cargo: {} ({})",
            toolchain.cargo_version, toolchain.cargo_command
        );
        println!("ABI: llamadas Rust nativas compiladas por el toolchain detectado.");
        return;
    }
    if rustc_override.is_some() || cargo_override.is_some() {
        eprintln!("--rustc y --cargo solo se usan con --rust-toolchain");
        process::exit(2);
    }
    if test_mode && explicit_build {
        eprintln!("--test no se combina con --build");
        process::exit(2);
    }
    if test_mode && salida.is_some() {
        eprintln!("--test administra un ejecutable temporal y no acepta -o");
        process::exit(2);
    }

    if run_mcp_server {
        if path.is_some()
            || json_format
            || salida.is_some()
            || solo_tokens
            || solo_ast
            || emitir_c
            || emitir_asm
            || backend.is_some()
            || emitir_rust
            || emitir_ffi_header
            || compilar
            || manifest_path.is_some()
            || seal_manifest_path.is_some()
        {
            eprintln!("--mcp-server no se combina con otros modos");
            process::exit(2);
        }
        if let Err(error) = mcp_server::serve() {
            eprintln!("Vega MCP: {error}");
            process::exit(1);
        }
        return;
    }

    if show_capabilities || show_agent_context || show_proof_status {
        if !json_format
            || [show_capabilities, show_agent_context, show_proof_status]
                .into_iter()
                .filter(|selected| *selected)
                .count()
                != 1
            || salida.is_some()
            || solo_tokens
            || solo_ast
            || emitir_c
            || emitir_asm
            || backend.is_some()
            || emitir_rust
            || emitir_ffi_header
            || compilar
            || manifest_path.is_some()
            || seal_manifest_path.is_some()
            || c_compiler.is_some()
            || cargo_manifest_path.is_some()
            || !link_args.is_empty()
        {
            eprintln!("--capabilities, --agent-context y --proof-status requieren --format=json y no se combinan con otros modos");
            process::exit(2);
        }
        if show_capabilities {
            if path.is_some() {
                eprintln!("--capabilities no recibe programa fuente");
                process::exit(2);
            }
            println!("{}", dxax::capabilities());
        } else if show_agent_context {
            let Some(source_path) = path.as_deref() else {
                eprintln!("--agent-context requiere un programa Vega");
                process::exit(2);
            };
            println!("{}", dxax::agent_context(Path::new(source_path)));
        } else if show_proof_status {
            if path.is_some() {
                eprintln!("--proof-status no recibe programa fuente en esta versión");
                process::exit(2);
            }
            println!("{}", dxax::proof_status());
        }
        return;
    }

    if diagnostic_schema.is_some() && !json_format {
        eprintln!("--diagnostic-schema requiere --format=json");
        process::exit(2);
    }

    if json_format
        && (solo_tokens
            || solo_ast
            || emitir_c
            || emitir_asm
            || emitir_rust
            || emitir_ffi_header
            || (backend.is_some() && !compilar)
            || manifest_path.is_some()
            || seal_manifest_path.is_some()
            || show_rust_toolchain
            || diagnostic_schema.is_some() && compilar)
    {
        eprintln!("--format=json solo se admite para check/build, capabilities, symbols, proof-status y agent-context");
        process::exit(2);
    }
    if show_symbols
        && (!json_format
            || salida.is_some()
            || solo_tokens
            || solo_ast
            || emitir_c
            || emitir_asm
            || backend.is_some()
            || emitir_rust
            || emitir_ffi_header
            || compilar
            || manifest_path.is_some()
            || seal_manifest_path.is_some())
    {
        eprintln!("--symbols requiere --format=json y un único archivo fuente");
        process::exit(2);
    }

    if manifest_path.is_some() || seal_manifest_path.is_some() {
        if manifest_path.is_some() && seal_manifest_path.is_some() {
            eprintln!("elige --seal-ffi-manifest o --check-ffi-manifest, no ambos");
            process::exit(2);
        }
        if path.is_none()
            || salida.is_some()
            || solo_tokens
            || solo_ast
            || emitir_c
            || emitir_asm
            || backend.is_some()
            || emitir_ffi_header
            || compilar
            || !link_args.is_empty()
        {
            eprintln!("los comandos de manifiesto requieren un programa Vega como argumento posicional y no se combinan con otros modos");
            process::exit(2);
        }

        let source_path = path.as_deref().unwrap_or_default();
        let program = match load_checked_program(source_path) {
            Ok(program) => program,
            Err(err) => {
                eprintln!("{err}");
                process::exit(1);
            }
        };
        let toolchain = match ffi_toolchain::resolve_c_toolchain(c_compiler.as_deref()) {
            Ok(toolchain) => toolchain,
            Err(err) => {
                eprintln!("{err}");
                process::exit(1);
            }
        };

        if let Some(draft_path) = seal_manifest_path {
            let json = match fs::read_to_string(&draft_path) {
                Ok(json) => json,
                Err(err) => {
                    eprintln!(
                        "no pude leer el borrador de manifiesto {}: {}",
                        draft_path, err
                    );
                    process::exit(1);
                }
            };
            let module = match manifest_module(&json) {
                Ok(module) => module,
                Err(err) => {
                    eprintln!("{err}");
                    process::exit(1);
                }
            };
            let interface = match ffi_manifest::interface_from_program(&program, &module) {
                Ok(interface) => interface,
                Err(err) => {
                    eprintln!("{err}");
                    process::exit(1);
                }
            };
            match ffi_manifest::FfiManifest::seal_c_json(&json, &toolchain, interface) {
                Ok(sealed) => print!("{sealed}"),
                Err(err) => {
                    eprintln!("{err}");
                    process::exit(1);
                }
            }
            return;
        }

        let manifest_path = manifest_path.unwrap_or_default();
        let json = match fs::read_to_string(&manifest_path) {
            Ok(json) => json,
            Err(err) => {
                eprintln!("no pude leer el manifiesto {}: {}", manifest_path, err);
                process::exit(1);
            }
        };
        let manifest = match ffi_manifest::FfiManifest::parse_and_validate(&json) {
            Ok(manifest) => manifest,
            Err(err) => {
                eprintln!("{err}");
                process::exit(1);
            }
        };
        let module = manifest
            .library
            .module
            .as_deref()
            .unwrap_or(&manifest.library.name);
        let interface = match ffi_manifest::interface_from_program(&program, module) {
            Ok(interface) => interface,
            Err(err) => {
                eprintln!("{err}");
                process::exit(1);
            }
        };
        if let Err(err) = manifest.verify_interface(&interface) {
            eprintln!("{err}");
            process::exit(1);
        }
        let expected = ffi_manifest::CompatibilityRequest {
            target: &toolchain.target,
            compiler: &toolchain.compiler,
            compiler_version: &toolchain.version,
            profile: "vega-c",
            abi_version: Some(ffi_manifest::SUPPORTED_C_ABI_VERSION),
            host: &toolchain.host,
            options: toolchain.compatibility_options(),
        };
        if let Err(err) = manifest.verify_compatibility(expected) {
            eprintln!("{err}");
            process::exit(1);
        }
        println!(
            "manifiesto FFI compatible: {} {} [C ABI v2, {} {}] para {}",
            manifest.library.name,
            manifest.library.version,
            toolchain.compiler,
            toolchain.version,
            toolchain.target
        );
        return;
    }

    if cargo_manifest_path.is_some() && !compilar {
        eprintln!("--cargo-manifest solo se usa con --build");
        process::exit(2);
    }
    if compilar && (emitir_c || emitir_asm || emitir_rust || emitir_ffi_header) {
        eprintln!(
            "--build no se combina con --emit-c, --emit-asm, --emit-rust ni --emit-ffi-header"
        );
        process::exit(2);
    }
    let emission_modes = [emitir_c, emitir_asm, emitir_rust, emitir_ffi_header]
        .into_iter()
        .filter(|enabled| *enabled)
        .count();
    if emission_modes > 1 {
        eprintln!(
            "elige un solo modo de emisión: --emit-c, --emit-asm, --emit-rust o --emit-ffi-header"
        );
        process::exit(2);
    }
    if let Some(selected) = backend.as_deref() {
        if !matches!(selected, "c" | "asm") {
            eprintln!(
                "backend desconocido '{}'; los backends seleccionables son c y asm",
                selected
            );
            process::exit(2);
        }
        if (selected == "c" && emitir_asm) || (selected == "asm" && (emitir_c || emitir_ffi_header))
        {
            eprintln!("el modo de emisión no coincide con --backend={}", selected);
            process::exit(2);
        }
        if !compilar && !emitir_c && !emitir_asm && !emitir_ffi_header {
            eprintln!("--backend requiere --build, --emit-c, --emit-asm o --emit-ffi-header");
            process::exit(2);
        }
    }
    if emitir_rust && backend.is_some() {
        eprintln!("--emit-rust es una ruta independiente y no se combina con --backend");
        process::exit(2);
    }
    if !link_args.is_empty() && !compilar {
        eprintln!("--link-arg solo se usa con --build");
        process::exit(2);
    }
    if c_compiler.is_some() && !compilar {
        eprintln!("--cc solo se usa con --build o con comandos de manifiesto");
        process::exit(2);
    }

    let path = match path {
        Some(p) => p,
        None => {
            eprintln!("{}", USO);
            process::exit(2);
        }
    };

    let src = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            let message = format!("no pude leer {}: {}", path, e);
            emit_check_failure(
                json_format,
                diagnostic_schema,
                compilar,
                backend.as_deref().unwrap_or("c"),
                vec![dxax::diagnostic_v2(
                    "VEGA-E-PROJECT-001",
                    "project",
                    "No se pudo leer el archivo",
                    &message,
                    "project",
                    "source-loading",
                    None,
                )],
                vec![message],
            );
        }
    };

    let tokens = match lexer::Lexer::new(&src).tokenize() {
        Ok(t) => t,
        Err(e) => {
            let message = e.to_string();
            emit_check_failure(
                json_format,
                diagnostic_schema,
                compilar,
                backend.as_deref().unwrap_or("c"),
                vec![dxax::diagnostic_v2_at(
                    "VEGA-E-SYNTAX-001",
                    "syntax",
                    "Error léxico",
                    &message,
                    "lexer",
                    "tokenization",
                    dxax::DiagnosticSourceLocation {
                        file: Path::new(&path),
                        source: &src,
                        line: e.line,
                        column: Some(e.col),
                    },
                )],
                vec![message],
            );
        }
    };

    if solo_tokens {
        for t in tokens {
            println!("{}:{}\t{:?}", t.line, t.col, t.kind);
        }
        return;
    }

    let programa = match parser::Parser::new(tokens).parse_program() {
        Ok(p) => p,
        Err(e) => {
            let message = e.to_string();
            emit_check_failure(
                json_format,
                diagnostic_schema,
                compilar,
                backend.as_deref().unwrap_or("c"),
                vec![dxax::diagnostic_v2_at(
                    "VEGA-E-SYNTAX-002",
                    "syntax",
                    "Error de sintaxis",
                    &message,
                    "parser",
                    "parsing",
                    dxax::DiagnosticSourceLocation {
                        file: Path::new(&path),
                        source: &src,
                        line: e.line,
                        column: Some(e.col),
                    },
                )],
                vec![message],
            );
        }
    };

    if solo_ast {
        println!("{:#?}", programa);
        return;
    }

    // Los contratos intrínsecos se cargan desde el manifiesto versionado de Vega.
    let contratos = match load_contracts() {
        Ok(contracts) => contracts,
        Err(error) => {
            eprintln!("{error}");
            process::exit(1);
        }
    };
    // 1) Tipos y contratos (produce los hechos que usa ownership).
    let (errores_tipos, hechos) = typeck::analyze_with_contracts(&programa, contratos);
    if !errores_tipos.is_empty() {
        let diagnostics = errores_tipos
            .iter()
            .map(|error| {
                dxax::diagnostic_v2_at(
                    "VEGA-E-TYPE-004",
                    "type",
                    "Error de análisis de tipos",
                    &error.to_string(),
                    "typeck",
                    "type-analysis",
                    dxax::DiagnosticSourceLocation {
                        file: Path::new(&path),
                        source: &src,
                        line: error.line,
                        column: None,
                    },
                )
            })
            .collect();
        let legacy = errores_tipos.iter().map(ToString::to_string).collect();
        emit_check_failure(
            json_format,
            diagnostic_schema,
            compilar,
            backend.as_deref().unwrap_or("c"),
            diagnostics,
            legacy,
        );
    }

    // 2) Ownership
    let (errores, ownership_facts) = checker::check_program_with_facts(&programa, hechos.clone());
    if !errores.is_empty() {
        let diagnostics = errores
            .iter()
            .map(|error| {
                dxax::diagnostic_v2_at(
                    "VEGA-E-OWN-003",
                    "ownership",
                    "Error de ownership",
                    &error.to_string(),
                    "ownership",
                    "ownership-check",
                    dxax::DiagnosticSourceLocation {
                        file: Path::new(&path),
                        source: &src,
                        line: error.line,
                        column: None,
                    },
                )
            })
            .collect();
        let legacy = errores.iter().map(ToString::to_string).collect();
        emit_check_failure(
            json_format,
            diagnostic_schema,
            compilar,
            backend.as_deref().unwrap_or("c"),
            diagnostics,
            legacy,
        );
    }

    // Todas las rutas de generación pasan por el mismo lowering y el mismo
    // verificador independiente. Los backends todavía consumen sus entradas
    // históricas durante esta migración, pero no pueden emitir sin este gate.
    let verified_module = match ir_lowering::lower(&programa, &hechos, &ownership_facts) {
        Ok(module) => module,
        Err(errors) => {
            let diagnostics = errors
                .iter()
                .map(|error| {
                    dxax::diagnostic_v2(
                        "VEGA-E-IR-001",
                        "ir",
                        "Error al bajar a IR",
                        &error.message,
                        "ir-lowering",
                        "lowering",
                        None,
                    )
                })
                .collect();
            let legacy = errors
                .into_iter()
                .map(|error| format!("error al bajar Vega a IR: {}", error.message))
                .collect();
            emit_check_failure(
                json_format,
                diagnostic_schema,
                compilar,
                backend.as_deref().unwrap_or("c"),
                diagnostics,
                legacy,
            );
        }
    };
    let verified_backend =
        match verified_backend::VerifiedBackendModule::lower_and_verify(verified_module) {
            Ok(module) => module,
            Err(errors) => {
                let diagnostics = errors
                    .iter()
                    .map(|error| {
                        dxax::diagnostic_v2(
                            "VEGA-E-IR-002",
                            "ir",
                            "IR no verificada",
                            error,
                            "verified-backend",
                            "verification",
                            None,
                        )
                    })
                    .collect();
                let legacy = errors
                    .into_iter()
                    .map(|error| format!("IR de backend no verificada: {error}"))
                    .collect();
                emit_check_failure(
                    json_format,
                    diagnostic_schema,
                    compilar,
                    backend.as_deref().unwrap_or("c"),
                    diagnostics,
                    legacy,
                );
            }
        };

    if show_symbols {
        println!("{}", dxax::symbols(&programa, Path::new(&path)));
        return;
    }

    if !emitir_c && !emitir_asm && !emitir_rust && !emitir_ffi_header && !compilar {
        if json_format {
            println!("{}", dxax::check_result());
        } else {
            println!("ok: sin errores de tipos ni de ownership");
        }
        return;
    }

    let has_rust_abi = programa.items.iter().any(
        |item| matches!(item, ast::Item::Extern(external) if external.abi == ast::ExternAbi::Rust),
    );

    if emitir_rust {
        match rust_codegen::generate(&programa) {
            Ok(source) => print!("{}", source),
            Err(error) => {
                eprintln!("error del backend Rust nativo: {}", error);
                process::exit(1);
            }
        }
        return;
    }

    if compilar && has_rust_abi && backend.is_none() {
        if c_compiler.is_some() || !link_args.is_empty() {
            eprintln!("--cc y --link-arg no se aplican al backend Rust nativo; declara las dependencias C desde Cargo/build.rs");
            process::exit(2);
        }
        let rust_source = match rust_codegen::generate(&programa) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("error del backend Rust nativo: {}", error);
                process::exit(1);
            }
        };
        let cargo_manifest = match cargo_manifest_path {
            Some(path) => PathBuf::from(path),
            None => match rust_manifest::discover_manifest(Path::new(&path)) {
                Ok(manifest) => manifest,
                Err(error) => {
                    eprintln!("{}", error);
                    process::exit(1);
                }
            },
        };
        let toolchain = match rust_toolchain::resolve_rust_toolchain(None, None) {
            Ok(toolchain) => toolchain,
            Err(error) => {
                eprintln!("{}", error);
                process::exit(1);
            }
        };
        let executable = PathBuf::from(salida.unwrap_or_else(|| "a.out".to_string()));
        match rust_manifest::build_native(
            &programa,
            Path::new(&path),
            &cargo_manifest,
            &rust_source,
            &executable,
            &toolchain,
        ) {
            Ok(result) => {
                if json_format {
                    let response = dxax::build_result(
                        "rust-native",
                        &toolchain.host,
                        &result.executable,
                        "executable",
                    )
                    .expect("the just-built Rust executable is readable");
                    println!("{response}");
                } else {
                    println!(
                        "compilado: {} (Rust nativo; manifiesto {}; fingerprint {})",
                        result.executable.display(),
                        result.manifest.display(),
                        result.fingerprint
                    );
                }
            }
            Err(error) => {
                eprintln!("{}", error);
                process::exit(1);
            }
        }
        return;
    }

    if cargo_manifest_path.is_some() {
        eprintln!("--cargo-manifest solo tiene sentido cuando el programa declara extern Rust");
        process::exit(2);
    }

    // 3) Backend de ensamblador nativo. La IR escalar rechaza cualquier
    // construcción sin representación probada; nunca cae al backend C.
    if emitir_asm {
        match asm_codegen::generate_from_verified_backend(&verified_backend) {
            Ok(assembly) => print!("{}", assembly),
            Err(errors) => {
                for error in errors {
                    eprintln!("{}", error);
                }
                process::exit(1);
            }
        }
        return;
    }

    if compilar && backend.as_deref() == Some("asm") {
        let assembly = match asm_codegen::generate_from_verified_backend(&verified_backend) {
            Ok(assembly) => assembly,
            Err(errors) => {
                for error in errors {
                    eprintln!("{}", error);
                }
                process::exit(1);
            }
        };
        let executable = if test_mode {
            temporary_test_executable()
        } else {
            salida.unwrap_or_else(|| "a.out".to_string())
        };
        let asm_file = format!("{}.s", executable);
        if let Err(error) = fs::write(&asm_file, &assembly) {
            eprintln!("no pude escribir {}: {}", asm_file, error);
            process::exit(1);
        }
        let toolchain = match ffi_toolchain::resolve_c_toolchain(c_compiler.as_deref()) {
            Ok(toolchain) => toolchain,
            Err(error) => {
                eprintln!("{}", error);
                process::exit(1);
            }
        };
        if !toolchain.target.starts_with("x86_64-") || !toolchain.target.contains("linux") {
            eprintln!(
                "backend ASM actual requiere x86-64 Linux (SysV/GNU as); el driver C informa target {}",
                toolchain.target
            );
            process::exit(1);
        }
        let mut linker = toolchain.command();
        let status = linker
            .arg("-o")
            .arg(&executable)
            .arg(&asm_file)
            .args(&link_args)
            .status();
        match status {
            Ok(result) if result.success() => {
                if test_mode {
                    print_test_result(&executable, &asm_file, "asm", &toolchain.target, &path);
                } else if json_format {
                    let response = dxax::build_result(
                        "asm",
                        &toolchain.target,
                        Path::new(&executable),
                        "executable",
                    )
                    .expect("the just-built ASM executable is readable");
                    println!("{response}");
                } else {
                    println!(
                        "compilado: {} (ensamblador x86-64; fuente {})",
                        executable, asm_file
                    );
                }
            }
            Ok(_) => {
                emit_build_failure(
                    json_format,
                    "asm",
                    &toolchain.target,
                    "VEGA-E-BACKEND-003",
                    "El driver no pudo ensamblar o enlazar el artefacto ASM.",
                );
            }
            Err(error) => {
                emit_build_failure(
                    json_format,
                    "asm",
                    &toolchain.target,
                    "VEGA-E-BACKEND-003",
                    &format!("No pude ejecutar el driver GCC/Clang: {error}"),
                );
            }
        }
        return;
    }

    // 4) Cabecera ABI para el adaptador C, sin exigir un main Vega.
    if emitir_ffi_header {
        let header = match codegen::generate_ffi_header(&programa) {
            Ok(header) => header,
            Err(errs) => {
                for e in &errs {
                    eprintln!("{}", e);
                }
                process::exit(1);
            }
        };
        print!("{}", header);
        return;
    }

    // 4) Backend C ejecutable.
    let c = match codegen::generate_from_verified_backend(&verified_backend) {
        Ok(c) => c,
        Err(errs) => {
            for e in &errs {
                eprintln!("{}", e);
            }
            process::exit(1);
        }
    };

    if emitir_c {
        print!("{}", c);
        return;
    }

    let exe = if test_mode {
        temporary_test_executable()
    } else {
        salida.unwrap_or_else(|| "a.out".to_string())
    };
    let cfile = format!("{}.c", exe);
    if let Err(e) = fs::write(&cfile, &c) {
        eprintln!("no pude escribir {}: {}", cfile, e);
        process::exit(1);
    }
    let resolved_toolchain = match ffi_toolchain::resolve_c_toolchain(c_compiler.as_deref()) {
        Ok(toolchain) => toolchain,
        Err(err) => {
            eprintln!("{err}");
            process::exit(1);
        }
    };
    let mut compiler = resolved_toolchain.command();
    let estado = compiler
        .arg("-std=gnu11")
        .arg("-O2")
        .args(&resolved_toolchain.abi_options)
        .arg("-o")
        .arg(&exe)
        .arg(&cfile)
        .args(&link_args)
        .status();
    match estado {
        Ok(s) if s.success() => {
            if test_mode {
                print_test_result(&exe, &cfile, "c", &resolved_toolchain.target, &path);
            } else if json_format {
                let response = dxax::build_result(
                    "c",
                    &resolved_toolchain.target,
                    Path::new(&exe),
                    "executable",
                )
                .expect("the just-built C executable is readable");
                println!("{response}");
            } else {
                println!("compilado: {} (C en {})", exe, cfile);
            }
        }
        Ok(_) => {
            emit_build_failure(
                json_format,
                "c",
                &resolved_toolchain.target,
                "VEGA-E-BACKEND-003",
                &format!("`cc` devolvió un error; revisa {cfile}"),
            );
        }
        Err(e) => {
            emit_build_failure(
                json_format,
                "c",
                &resolved_toolchain.target,
                "VEGA-E-BACKEND-003",
                &format!("No pude ejecutar `cc` ({e}); el C está en {cfile}"),
            );
        }
    }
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
