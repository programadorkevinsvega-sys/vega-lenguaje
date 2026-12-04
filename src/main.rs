mod ast;
mod checker;
mod codegen;
mod contracts;
mod lexer;
mod parser;
mod typeck;

use std::{env, fs, process};

const USO: &str = "uso: lenguaje [--tokens | --ast | --emit-c | --build [-o salida]] <archivo>";

fn main() {
    let mut path: Option<String> = None;
    let mut salida: Option<String> = None;
    let mut solo_tokens = false;
    let mut solo_ast = false;
    let mut emitir_c = false;
    let mut compilar = false;

    let mut args = env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tokens" => solo_tokens = true,
            "--ast" => solo_ast = true,
            "--emit-c" => emitir_c = true,
            "--build" => compilar = true,
            "-o" => salida = args.next(),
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

    // Los contratos externos son un manifiesto exacto del proyecto. Si falta,
    // las llamadas externas quedan sin contrato y el ownership checker las rechaza.
    let contratos = match fs::read_to_string("contracts/externals.vgc") {
        Ok(source) => match contracts::ContractRegistry::parse(&source) {
            Ok(registry) => registry,
            Err(error) => {
                eprintln!("manifiesto de contratos externos inválido: {}", error);
                process::exit(1);
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            contracts::ContractRegistry::default()
        }
        Err(error) => {
            eprintln!("no pude leer contracts/externals.vgc: {}", error);
            process::exit(1);
        }
    };

    // 1) Tipos y firmas externas (produce los hechos usados por ownership).
    let (errores_tipos, hechos) = typeck::analyze_with_contracts(&programa, contratos);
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

    if !emitir_c && !compilar {
        println!("ok: sin errores de tipos ni de ownership");
        return;
    }

    // 3) Backend C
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
