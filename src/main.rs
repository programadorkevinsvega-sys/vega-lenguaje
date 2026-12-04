mod ast;
mod checker;
mod codegen;
mod lexer;
mod parser;
mod typeck;

use std::{env, fs, process};

const USO: &str = "uso: lenguaje [--tokens | --ast | --emit-c | --emit-ffi-header | --build [-o salida] [--link-arg ARG ...]] <archivo>";

fn main() {
    let mut path: Option<String> = None;
    let mut salida: Option<String> = None;
    let mut solo_tokens = false;
    let mut solo_ast = false;
    let mut emitir_c = false;
    let mut emitir_ffi_header = false;
    let mut compilar = false;
    let mut link_args: Vec<String> = Vec::new();

    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tokens" => solo_tokens = true,
            "--ast" => solo_ast = true,
            "--emit-c" => emitir_c = true,
            "--emit-ffi-header" => emitir_ffi_header = true,
            "--build" => compilar = true,
            "-o" => salida = args.next(),
            "--link-arg" => match args.next() {
                Some(arg) => link_args.push(arg),
                None => {
                    eprintln!("falta el argumento de --link-arg\\n{}", USO);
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
