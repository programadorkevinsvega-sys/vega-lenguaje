use std::path::PathBuf;

use super::cli_options::CliOptions;
use crate::cli_source::Compilation;

pub(crate) fn run(options: &CliOptions, compilation: &Compilation) {
    if options.emitir_rust {
        match crate::rust_codegen::generate(&compilation.program) {
            Ok(source) => print!("{source}"),
            Err(error) => {
                eprintln!("error del backend Rust nativo: {}", error);
                std::process::exit(1);
            }
        }
        std::process::exit(0);
    }
    let has_rust_abi = compilation.program.items.iter().any(
        |item| matches!(item, crate::ast::Item::Extern(external) if external.abi == crate::ast::ExternAbi::Rust),
    );
    if options.compilar && has_rust_abi && options.backend.is_none() {
        if options.c_compiler.is_some() || !options.link_args.is_empty() {
            eprintln!("--cc y --link-arg no se aplican al backend Rust nativo; declara las dependencias C desde Cargo/build.rs");
            std::process::exit(2);
        }
        let rust_source = match crate::rust_codegen::generate(&compilation.program) {
            Ok(source) => source,
            Err(error) => {
                eprintln!("error del backend Rust nativo: {}", error);
                std::process::exit(1);
            }
        };
        let cargo_manifest = match options.cargo_manifest_path.as_deref() {
            Some(path) => PathBuf::from(path),
            None => match crate::rust_manifest::discover_manifest(std::path::Path::new(
                &compilation.path,
            )) {
                Ok(manifest) => manifest,
                Err(error) => {
                    eprintln!("{}", error);
                    std::process::exit(1);
                }
            },
        };
        let toolchain = match crate::rust_toolchain::resolve_rust_toolchain(None, None) {
            Ok(toolchain) => toolchain,
            Err(error) => {
                eprintln!("{}", error);
                std::process::exit(1);
            }
        };
        let executable = PathBuf::from(
            options
                .salida
                .clone()
                .unwrap_or_else(|| "a.out".to_string()),
        );
        match crate::rust_manifest::build_native(
            &compilation.program,
            std::path::Path::new(&compilation.path),
            &cargo_manifest,
            &rust_source,
            &executable,
            &toolchain,
        ) {
            Ok(result) => {
                if options.json_format {
                    let response = crate::dxax::build_result(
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
                std::process::exit(1);
            }
        }
        std::process::exit(0);
    }
}
