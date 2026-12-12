mod asm_codegen;
mod asm_string_codegen;
mod ast;
mod checker;
mod codegen;
mod contracts;
pub mod drop_glue;
mod ffi_manifest;
mod ffi_toolchain;
#[cfg(test)]
mod ir;
mod ir_lowering;
mod lexer;
mod monomorphize;
pub mod multi_function_drop;
pub mod owner_model;
pub mod ownership_cfg;
mod parser;
mod resource_c_codegen;
pub mod resource_ir;
pub mod runtime_semantics;
mod rust_codegen;
mod rust_manifest;
mod rust_toolchain;
mod typeck;
pub mod verified_ir;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process,
};

const USO: &str = "uso: lenguaje --rust-toolchain [--rustc COMPILADOR] [--cargo CARGO] | lenguaje [--seal-ffi-manifest borrador.json | --check-ffi-manifest archivo.json] [--cc COMPILADOR] <programa.lang> | lenguaje [--backend=c|asm] [--tokens | --ast | --emit-c | --emit-asm | --emit-rust | --emit-ffi-header | --build] [--cargo-manifest Cargo.toml] [-o salida] [--cc COMPILADOR] [--link-arg ARG ...] <programa.lang>";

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
    let mut link_args: Vec<String> = Vec::new();
    let mut manifest_path: Option<String> = None;
    let mut seal_manifest_path: Option<String> = None;
    let mut c_compiler: Option<String> = None;
    let mut cargo_manifest_path: Option<String> = None;
    let mut show_rust_toolchain = false;
    let mut rustc_override: Option<String> = None;
    let mut cargo_override: Option<String> = None;

    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tokens" => solo_tokens = true,
            "--ast" => solo_ast = true,
            "--emit-c" => emitir_c = true,
            "--emit-asm" => emitir_asm = true,
            "--backend" => backend = Some(required_arg(&mut args, "--backend")),
            s if s.starts_with("--backend=") => backend = Some(s[10..].to_string()),
            "--emit-rust" => emitir_rust = true,
            "--emit-ffi-header" => emitir_ffi_header = true,
            "--build" => compilar = true,
            "--rust-toolchain" => show_rust_toolchain = true,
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
            eprintln!("no pude leer {}: {}", path, e);
            process::exit(1);
        }
    };

    let tokens = match lexer::Lexer::new(&src).tokenize() {
        Ok(t) => t,
        Err(e) => {
            eprintln!("{}", e);
            process::exit(1);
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
            eprintln!("{}", e);
            process::exit(1);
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
        for e in &errores_tipos {
            eprintln!("{}", e);
        }
        process::exit(1);
    }

    // 2) Ownership
    let (errores, ownership_facts) = checker::check_program_with_facts(&programa, hechos.clone());
    if !errores.is_empty() {
        for e in &errores {
            eprintln!("{}", e);
        }
        process::exit(1);
    }

    // Todas las rutas de generación pasan por el mismo lowering y el mismo
    // verificador independiente. Los backends todavía consumen sus entradas
    // históricas durante esta migración, pero no pueden emitir sin este gate.
    let verified_module = match ir_lowering::lower(&programa, &hechos, &ownership_facts) {
        Ok(module) => module,
        Err(errors) => {
            for error in errors {
                eprintln!("error al bajar Vega a IR: {}", error.message);
            }
            process::exit(1);
        }
    };
    let verified_resources = match verified_module.frontend.as_ref() {
        Some(frontend) => match resource_ir::lower_and_verify(frontend) {
            Ok(resources) => resources,
            Err(errors) => {
                for error in errors {
                    eprintln!(
                        "Resource SSA/OwnerId inválida en '{}': {}",
                        error.function, error.message
                    );
                }
                process::exit(1);
            }
        },
        None => {
            eprintln!("IR de Vega no contiene el módulo frontend verificado");
            process::exit(1);
        }
    };
    if let Err(errors) = verified_ir::verify_with_resources(&verified_module, &verified_resources) {
        for error in errors {
            eprintln!(
                "IR/OwnerId de Vega no verificada en '{}': {}",
                error.function, error.message
            );
        }
        process::exit(1);
    }

    // Conectar los tipos concretos tras monomorfización con los layouts físicos
    // y planes Drop recursivos. Rust-native y Future mantienen sus layouts
    // delegados; no se inventan offsets físicos para esos tipos.
    let verified_drop_plans = match verified_module.frontend.as_ref() {
        Some(frontend) => match drop_glue::build_module_drop_plans(
            frontend,
            &drop_glue::TargetDataLayout::x86_64_sysv(),
        ) {
            Ok(plans) => plans,
            Err(errors) => {
                for error in errors {
                    eprintln!("planes Drop/layout no verificables: {error}");
                }
                process::exit(1);
            }
        },
        None => {
            eprintln!("IR de Vega no contiene el módulo frontend verificado");
            process::exit(1);
        }
    };

    if !emitir_c && !emitir_asm && !emitir_rust && !emitir_ffi_header && !compilar {
        println!("ok: sin errores de tipos ni de ownership");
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
            Ok(result) => println!(
                "compilado: {} (Rust nativo; manifiesto {}; fingerprint {})",
                result.executable.display(),
                result.manifest.display(),
                result.fingerprint
            ),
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
        match asm_codegen::generate_verified_with_resources(
            &verified_module,
            &verified_resources,
            &verified_drop_plans,
        ) {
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
        let assembly = match asm_codegen::generate_verified_with_resources(
            &verified_module,
            &verified_resources,
            &verified_drop_plans,
        ) {
            Ok(assembly) => assembly,
            Err(errors) => {
                for error in errors {
                    eprintln!("{}", error);
                }
                process::exit(1);
            }
        };
        let executable = salida.unwrap_or_else(|| "a.out".to_string());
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
            Ok(result) if result.success() => println!(
                "compilado: {} (ensamblador x86-64; fuente {})",
                executable, asm_file
            ),
            Ok(_) => {
                eprintln!("el driver GCC/Clang no pudo ensamblar/enlazar {}", asm_file);
                process::exit(1);
            }
            Err(error) => {
                eprintln!("no pude ejecutar el driver GCC/Clang: {}", error);
                process::exit(1);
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
    let c = match codegen::generate_verified_with_resources(
        &verified_module,
        &verified_resources,
        &verified_drop_plans,
    ) {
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

    let exe = salida.unwrap_or_else(|| "a.out".to_string());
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
        Ok(s) if s.success() => println!("compilado: {} (C en {})", exe, cfile),
        Ok(_) => {
            eprintln!("`cc` devolvió un error; revisa {}", cfile);
            process::exit(1);
        }
        Err(e) => {
            eprintln!("no pude ejecutar `cc` ({}); el C está en {}", e, cfile);
            process::exit(1);
        }
    }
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
