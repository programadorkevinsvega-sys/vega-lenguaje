mod ast;
mod checker;
mod codegen;
mod ffi_manifest;
mod lexer;
mod parser;
mod typeck;

use std::{env, fs, process};

const USO: &str = "uso: lenguaje [--check-ffi-manifest archivo.json --ffi-target TRIPLE --ffi-toolchain ID --ffi-toolchain-version VERSION --ffi-profile PERFIL [--ffi-abi-version N] | --tokens | --ast | --emit-c | --emit-ffi-header | --build [-o salida] [--link-arg ARG ...]] <archivo>";

fn main() {
    let mut path: Option<String> = None;
    let mut salida: Option<String> = None;
    let mut solo_tokens = false;
    let mut solo_ast = false;
    let mut emitir_c = false;
    let mut emitir_ffi_header = false;
    let mut compilar = false;
    let mut link_args: Vec<String> = Vec::new();
    let mut manifest_path: Option<String> = None;
    let mut ffi_target: Option<String> = None;
    let mut ffi_toolchain: Option<String> = None;
    let mut ffi_toolchain_version: Option<String> = None;
    let mut ffi_profile: Option<String> = None;
    let mut ffi_abi_version: Option<u32> = None;

    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tokens" => solo_tokens = true,
            "--ast" => solo_ast = true,
            "--emit-c" => emitir_c = true,
            "--emit-ffi-header" => emitir_ffi_header = true,
            "--build" => compilar = true,
            "-o" => salida = args.next(),
            "--check-ffi-manifest" => {
                manifest_path = Some(required_arg(&mut args, "--check-ffi-manifest"));
            }
            "--ffi-target" => {
                ffi_target = Some(required_arg(&mut args, "--ffi-target"));
            }
            "--ffi-toolchain" => {
                ffi_toolchain = Some(required_arg(&mut args, "--ffi-toolchain"));
            }
            "--ffi-toolchain-version" => {
                ffi_toolchain_version = Some(required_arg(&mut args, "--ffi-toolchain-version"));
            }
            "--ffi-profile" => {
                ffi_profile = Some(required_arg(&mut args, "--ffi-profile"));
            }
            "--ffi-abi-version" => {
                let value = required_arg(&mut args, "--ffi-abi-version");
                ffi_abi_version = match value.parse::<u32>() {
                    Ok(version) => Some(version),
                    Err(_) => {
                        eprintln!("versión ABI inválida: {value}");
                        process::exit(2);
                    }
                };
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
    if let Some(manifest_path) = manifest_path {
        if path.is_some() || solo_tokens || solo_ast || emitir_c || emitir_ffi_header || compilar {
            eprintln!("--check-ffi-manifest no se combina con la compilación de archivos Vega");
            process::exit(2);
        }
        let expected = match (
            ffi_target.as_deref(),
            ffi_toolchain.as_deref(),
            ffi_toolchain_version.as_deref(),
            ffi_profile.as_deref(),
        ) {
            (Some(target), Some(compiler), Some(version), Some(profile)) => {
                ffi_manifest::CompatibilityRequest {
                    target,
                    compiler,
                    compiler_version: version,
                    profile,
                    abi_version: ffi_abi_version,
                }
            }
            _ => {
                eprintln!(
                    "--check-ffi-manifest requiere --ffi-target, --ffi-toolchain, --ffi-toolchain-version y --ffi-profile\n{}",
                    USO
                );
                process::exit(2);
            }
        };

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
        if let Err(err) = manifest.verify_compatibility(expected) {
            eprintln!("{err}");
            process::exit(1);
        }
        println!(
            "manifiesto FFI compatible: {} {} [{}] para {}",
            manifest.library.name,
            manifest.library.version,
            manifest.abi.language,
            manifest.target.triple
        );
        return;
    }

    if ffi_target.is_some()
        || ffi_toolchain.is_some()
        || ffi_toolchain_version.is_some()
        || ffi_profile.is_some()
        || ffi_abi_version.is_some()
    {
        eprintln!("las opciones --ffi-* solo se usan con --check-ffi-manifest");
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

    // 1) Tipos (de paso, produce los hechos que usa el verificador de ownership)
    let (errores_tipos, hechos) = typeck::analyze(&programa);
    if !errores_tipos.is_empty() {
        for e in &errores_tipos {
            eprintln!("{}", e);
        }
        process::exit(1);
    }

    // 2) Ownership
    let errores = checker::check_program_with(&programa, hechos);
    if !errores.is_empty() {
        for e in &errores {
            eprintln!("{}", e);
        }
        process::exit(1);
    }

    if !emitir_c && !emitir_ffi_header && !compilar {
        println!("ok: sin errores de tipos ni de ownership");
        return;
    }

    // 3) Cabecera ABI para el adaptador C, sin exigir un main Vega.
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
    let c = match codegen::generate(&programa) {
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
    let estado = process::Command::new("cc")
        .arg("-std=gnu11")
        .arg("-O2")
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
