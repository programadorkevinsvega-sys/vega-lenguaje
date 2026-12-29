use std::path::Path;

use super::cli_options::CliOptions;

pub(crate) fn run() {
    let options = CliOptions::parse();

    if options.show_rust_toolchain {
        if options.path.is_some()
            || options.salida.is_some()
            || options.solo_tokens
            || options.solo_ast
            || options.emitir_c
            || options.emitir_asm
            || options.backend.is_some()
            || options.emitir_rust
            || options.emitir_ffi_header
            || options.compilar
            || options.manifest_path.is_some()
            || options.seal_manifest_path.is_some()
            || options.c_compiler.is_some()
            || options.cargo_manifest_path.is_some()
            || !options.link_args.is_empty()
        {
            eprintln!(
                "--rust-toolchain no se combina con un programa ni con otros modos\n{}",
                crate::USO
            );
            std::process::exit(2);
        }
        let toolchain = match crate::rust_toolchain::resolve_rust_toolchain(
            options.rustc_override.as_deref(),
            options.cargo_override.as_deref(),
        ) {
            Ok(toolchain) => toolchain,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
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
    if options.rustc_override.is_some() || options.cargo_override.is_some() {
        eprintln!("--rustc y --cargo solo se usan con --rust-toolchain");
        std::process::exit(2);
    }
    if options.test_mode && options.explicit_build {
        eprintln!("--test no se combina con --build");
        std::process::exit(2);
    }
    if options.test_mode && options.salida.is_some() {
        eprintln!("--test administra un ejecutable temporal y no acepta -o");
        std::process::exit(2);
    }
    if options.run_mcp_server {
        if options.path.is_some()
            || options.json_format
            || options.salida.is_some()
            || options.solo_tokens
            || options.solo_ast
            || options.emitir_c
            || options.emitir_asm
            || options.backend.is_some()
            || options.emitir_rust
            || options.emitir_ffi_header
            || options.compilar
            || options.manifest_path.is_some()
            || options.seal_manifest_path.is_some()
        {
            eprintln!("--mcp-server no se combina con otros modos");
            std::process::exit(2);
        }
        if let Err(error) = crate::mcp_server::serve() {
            eprintln!("Vega MCP: {error}");
            std::process::exit(1);
        }
        return;
    }
    if options.show_capabilities || options.show_agent_context || options.show_proof_status {
        if !options.json_format
            || [
                options.show_capabilities,
                options.show_agent_context,
                options.show_proof_status,
            ]
            .into_iter()
            .filter(|selected| *selected)
            .count()
                != 1
            || options.salida.is_some()
            || options.solo_tokens
            || options.solo_ast
            || options.emitir_c
            || options.emitir_asm
            || options.backend.is_some()
            || options.emitir_rust
            || options.emitir_ffi_header
            || options.compilar
            || options.manifest_path.is_some()
            || options.seal_manifest_path.is_some()
            || options.c_compiler.is_some()
            || options.cargo_manifest_path.is_some()
            || !options.link_args.is_empty()
        {
            eprintln!("--capabilities, --agent-context y --proof-status requieren --format=json y no se combinan con otros modos");
            std::process::exit(2);
        }
        if options.show_capabilities {
            if options.path.is_some() {
                eprintln!("--capabilities no recibe programa fuente");
                std::process::exit(2);
            }
            println!("{}", crate::dxax::capabilities());
        } else if options.show_agent_context {
            let Some(source_path) = options.path.as_deref() else {
                eprintln!("--agent-context requiere un programa Vega");
                std::process::exit(2);
            };
            println!("{}", crate::dxax::agent_context(Path::new(source_path)));
        } else if options.show_proof_status {
            if options.path.is_some() {
                eprintln!("--proof-status no recibe programa fuente en esta versión");
                std::process::exit(2);
            }
            println!("{}", crate::dxax::proof_status());
        }
        return;
    }
    if options.diagnostic_schema.is_some() && !options.json_format {
        eprintln!("--diagnostic-schema requiere --format=json");
        std::process::exit(2);
    }
    validate_general_modes(&options);
    if options.manifest_path.is_some() || options.seal_manifest_path.is_some() {
        run_ffi_manifest(&options);
        return;
    }
    validate_build_modes(&options);
    if options.cargo_manifest_path.is_some() && !options.compilar {
        eprintln!("--cargo-manifest solo se usa con --build");
        std::process::exit(2);
    }
    if options.compilar
        && (options.emitir_c
            || options.emitir_asm
            || options.emitir_rust
            || options.emitir_ffi_header)
    {
        eprintln!(
            "--build no se combina con --emit-c, --emit-asm, --emit-rust ni --emit-ffi-header"
        );
        std::process::exit(2);
    }
    let emission_modes = [
        options.emitir_c,
        options.emitir_asm,
        options.emitir_rust,
        options.emitir_ffi_header,
    ]
    .into_iter()
    .filter(|enabled| *enabled)
    .count();
    if emission_modes > 1 {
        eprintln!(
            "elige un solo modo de emisión: --emit-c, --emit-asm, --emit-rust o --emit-ffi-header"
        );
        std::process::exit(2);
    }
    if let Some(selected) = options.backend.as_deref() {
        if !matches!(selected, "c" | "asm") {
            eprintln!(
                "backend desconocido '{}'; los backends seleccionables son c y asm",
                selected
            );
            std::process::exit(2);
        }
        if (selected == "c" && options.emitir_asm)
            || (selected == "asm" && (options.emitir_c || options.emitir_ffi_header))
        {
            eprintln!("el modo de emisión no coincide con --backend={}", selected);
            std::process::exit(2);
        }
        if !options.compilar
            && !options.emitir_c
            && !options.emitir_asm
            && !options.emitir_ffi_header
        {
            eprintln!("--backend requiere --build, --emit-c, --emit-asm o --emit-ffi-header");
            std::process::exit(2);
        }
    }
    if options.emitir_rust && options.backend.is_some() {
        eprintln!("--emit-rust es una ruta independiente y no se combina con --backend");
        std::process::exit(2);
    }
    if !options.link_args.is_empty() && !options.compilar {
        eprintln!("--link-arg solo se usa con --build");
        std::process::exit(2);
    }
    if options.c_compiler.is_some() && !options.compilar {
        eprintln!("--cc solo se usa con --build o con comandos de manifiesto");
        std::process::exit(2);
    }
    let Some(path) = options.path.as_deref() else {
        eprintln!("{}", crate::USO);
        std::process::exit(2);
    };
    super::cli_source::run(path, &options);
}

fn validate_general_modes(options: &CliOptions) {
    if options.json_format
        && (options.solo_tokens
            || options.solo_ast
            || options.emitir_c
            || options.emitir_asm
            || options.emitir_rust
            || options.emitir_ffi_header
            || (options.backend.is_some() && !options.compilar)
            || options.manifest_path.is_some()
            || options.seal_manifest_path.is_some()
            || (options.diagnostic_schema.is_some() && options.compilar))
    {
        eprintln!("--format=json solo se admite para check/build, capabilities, symbols, proof-status y agent-context");
        std::process::exit(2);
    }
    if options.show_symbols
        && (!options.json_format
            || options.salida.is_some()
            || options.solo_tokens
            || options.solo_ast
            || options.emitir_c
            || options.emitir_asm
            || options.backend.is_some()
            || options.emitir_rust
            || options.emitir_ffi_header
            || options.compilar
            || options.manifest_path.is_some()
            || options.seal_manifest_path.is_some())
    {
        eprintln!("--symbols requiere --format=json y un único archivo fuente");
        std::process::exit(2);
    }
}

fn validate_build_modes(options: &CliOptions) {
    if options.manifest_path.is_some() || options.seal_manifest_path.is_some() {}
}

include!("cli_ffi_manifest.rs");
