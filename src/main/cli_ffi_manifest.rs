use super::cli_options::CliOptions;

pub(crate) fn run_ffi_manifest(options: &CliOptions) {
    if options.manifest_path.is_some() && options.seal_manifest_path.is_some() {
        eprintln!("elige --seal-ffi-manifest o --check-ffi-manifest, no ambos");
        std::process::exit(2);
    }
    if options.path.is_none()
        || options.salida.is_some()
        || options.solo_tokens
        || options.solo_ast
        || options.emitir_c
        || options.emitir_asm
        || options.backend.is_some()
        || options.emitir_ffi_header
        || options.compilar
        || !options.link_args.is_empty()
    {
        eprintln!("los comandos de manifiesto requieren un programa Vega como argumento posicional y no se combinan con otros modos");
        std::process::exit(2);
    }
    let source_path = options.path.as_deref().unwrap_or_default();
    let program = match crate::load_checked_program(source_path) {
        Ok(program) => program,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let toolchain = match crate::ffi_toolchain::resolve_c_toolchain(options.c_compiler.as_deref()) {
        Ok(toolchain) => toolchain,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    if let Some(draft_path) = options.seal_manifest_path.as_deref() {
        let json = match std::fs::read_to_string(draft_path) {
            Ok(json) => json,
            Err(error) => {
                eprintln!(
                    "no pude leer el borrador de manifiesto {}: {}",
                    draft_path, error
                );
                std::process::exit(1);
            }
        };
        let module = match crate::manifest_module(&json) {
            Ok(module) => module,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        };
        let interface = match crate::ffi_manifest::interface_from_program(&program, &module) {
            Ok(interface) => interface,
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        };
        match crate::ffi_manifest::FfiManifest::seal_c_json(&json, &toolchain, interface) {
            Ok(sealed) => print!("{sealed}"),
            Err(error) => {
                eprintln!("{error}");
                std::process::exit(1);
            }
        }
        return;
    }
    let manifest_path = options.manifest_path.as_deref().unwrap_or_default();
    let json = match std::fs::read_to_string(manifest_path) {
        Ok(json) => json,
        Err(error) => {
            eprintln!("no pude leer el manifiesto {}: {}", manifest_path, error);
            std::process::exit(1);
        }
    };
    let manifest = match crate::ffi_manifest::FfiManifest::parse_and_validate(&json) {
        Ok(manifest) => manifest,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let module = manifest
        .library
        .module
        .as_deref()
        .unwrap_or(&manifest.library.name);
    let interface = match crate::ffi_manifest::interface_from_program(&program, module) {
        Ok(interface) => interface,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    if let Err(error) = manifest.verify_interface(&interface) {
        eprintln!("{error}");
        std::process::exit(1);
    }
    let expected = crate::ffi_manifest::CompatibilityRequest {
        target: &toolchain.target,
        compiler: &toolchain.compiler,
        compiler_version: &toolchain.version,
        profile: "vega-c",
        abi_version: Some(crate::ffi_manifest::SUPPORTED_C_ABI_VERSION),
        host: &toolchain.host,
        options: toolchain.compatibility_options(),
    };
    if let Err(error) = manifest.verify_compatibility(expected) {
        eprintln!("{error}");
        std::process::exit(1);
    }
    println!(
        "manifiesto FFI compatible: {} {} [C ABI v2, {} {}] para {}",
        manifest.library.name,
        manifest.library.version,
        toolchain.compiler,
        toolchain.version,
        toolchain.target
    );
}
