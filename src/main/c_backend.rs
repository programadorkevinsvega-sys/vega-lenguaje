use super::cli_options::CliOptions;
use crate::cli_source::Compilation;

pub(crate) fn run(options: &CliOptions, compilation: &Compilation) {
    if options.emitir_ffi_header {
        let header = match crate::codegen::generate_ffi_header(&compilation.program) {
            Ok(header) => header,
            Err(errors) => {
                for error in &errors {
                    eprintln!("{}", error);
                }
                std::process::exit(1);
            }
        };
        print!("{}", header);
        std::process::exit(0);
    }
    let c = match crate::codegen::generate_from_verified_backend(&compilation.verified_backend) {
        Ok(c) => c,
        Err(errors) => {
            for error in &errors {
                eprintln!("{}", error);
            }
            std::process::exit(1);
        }
    };
    if options.emitir_c {
        print!("{}", c);
        std::process::exit(0);
    }
    let executable = if options.test_mode {
        crate::temporary_test_executable()
    } else {
        options
            .salida
            .clone()
            .unwrap_or_else(|| "a.out".to_string())
    };
    let cfile = format!("{}.c", executable);
    if let Err(error) = std::fs::write(&cfile, &c) {
        eprintln!("no pude escribir {}: {}", cfile, error);
        std::process::exit(1);
    }
    let toolchain = match crate::ffi_toolchain::resolve_c_toolchain(options.c_compiler.as_deref()) {
        Ok(toolchain) => toolchain,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };
    let mut compiler = toolchain.command();
    let status = compiler
        .arg("-std=gnu11")
        .arg("-O2")
        .args(&toolchain.abi_options)
        .arg("-o")
        .arg(&executable)
        .arg(&cfile)
        .args(&options.link_args)
        .status();
    match status {
        Ok(result) if result.success() => {
            if options.test_mode {
                crate::print_test_result(
                    &executable,
                    &cfile,
                    "c",
                    &toolchain.target,
                    &compilation.path,
                );
            } else if options.json_format {
                let response = crate::dxax::build_result(
                    "c",
                    &toolchain.target,
                    std::path::Path::new(&executable),
                    "executable",
                )
                .expect("the just-built C executable is readable");
                println!("{response}");
            } else {
                println!("compilado: {} (C en {})", executable, cfile);
            }
        }
        Ok(_) => crate::emit_build_failure(
            options.json_format,
            "c",
            &toolchain.target,
            "VEGA-E-BACKEND-003",
            &format!("`cc` devolvió un error; revisa {cfile}"),
        ),
        Err(error) => crate::emit_build_failure(
            options.json_format,
            "c",
            &toolchain.target,
            "VEGA-E-BACKEND-003",
            &format!("No pude ejecutar `cc` ({error}); el C está en {cfile}"),
        ),
    }
}
