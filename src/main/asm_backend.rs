use super::cli_options::CliOptions;
use crate::cli_source::Compilation;

pub(crate) fn run(options: &CliOptions, compilation: &Compilation) {
    if options.emitir_asm {
        match crate::asm_codegen::generate_from_verified_backend(&compilation.verified_backend) {
            Ok(assembly) => print!("{assembly}"),
            Err(errors) => {
                for error in errors {
                    eprintln!("{error}");
                }
                std::process::exit(1);
            }
        }
        std::process::exit(0);
    }
    if options.compilar && options.backend.as_deref() == Some("asm") {
        let assembly =
            match crate::asm_codegen::generate_from_verified_backend(&compilation.verified_backend)
            {
                Ok(assembly) => assembly,
                Err(errors) => {
                    for error in errors {
                        eprintln!("{error}");
                    }
                    std::process::exit(1);
                }
            };
        let executable = if options.test_mode {
            crate::temporary_test_executable()
        } else {
            options
                .salida
                .clone()
                .unwrap_or_else(|| "a.out".to_string())
        };
        let asm_file = format!("{}.s", executable);
        if let Err(error) = std::fs::write(&asm_file, &assembly) {
            eprintln!("no pude escribir {}: {}", asm_file, error);
            std::process::exit(1);
        }
        let toolchain =
            match crate::ffi_toolchain::resolve_c_toolchain(options.c_compiler.as_deref()) {
                Ok(toolchain) => toolchain,
                Err(error) => {
                    eprintln!("{error}");
                    std::process::exit(1);
                }
            };
        if !toolchain.target.starts_with("x86_64-") || !toolchain.target.contains("linux") {
            eprintln!(
                "backend ASM actual requiere x86-64 Linux (SysV/GNU as); el driver C informa target {}",
                toolchain.target
            );
            std::process::exit(2);
        }
        let mut linker = toolchain.command();
        let status = linker
            .arg("-o")
            .arg(&executable)
            .arg(&asm_file)
            .args(&options.link_args)
            .status();
        match status {
            Ok(result) if result.success() => {
                if options.test_mode {
                    crate::print_test_result(
                        &executable,
                        &asm_file,
                        "asm",
                        &toolchain.target,
                        &compilation.path,
                    );
                } else if options.json_format {
                    let response = crate::dxax::build_result(
                        "asm",
                        &toolchain.target,
                        std::path::Path::new(&executable),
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
            Ok(_) => crate::emit_build_failure(
                options.json_format,
                "asm",
                &toolchain.target,
                "VEGA-E-BACKEND-003",
                "El driver no pudo ensamblar o enlazar el artefacto ASM.",
            ),
            Err(error) => crate::emit_build_failure(
                options.json_format,
                "asm",
                &toolchain.target,
                "VEGA-E-BACKEND-003",
                &format!("No pude ejecutar el driver GCC/Clang: {error}"),
            ),
        }
        std::process::exit(0);
    }
}
