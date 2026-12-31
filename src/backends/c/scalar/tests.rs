use super::*;
use crate::lexer::Lexer;
use crate::parser::Parser;
use std::process::Command;

fn parse(src: &str) -> Program {
    let tokens = Lexer::new(src).tokenize().expect("lexer");
    Parser::new(tokens).parse_program().expect("parser")
}

fn genera(src: &str) -> Result<String, Vec<CodegenError>> {
    generate(&parse(src))
}

fn verified_backend(
    frontend: crate::verified_ir::FrontendModule,
) -> crate::verified_backend::VerifiedBackendModule {
    crate::verified_backend::VerifiedBackendModule::lower_and_verify_unchecked_frontend(frontend)
        .expect("backend verificado")
}

/// Verifica, genera, compila con `cc` y ejecuta. `None` si no hay `cc`.
/// Devuelve (stdout, stderr, éxito). Con `asan`, compila con AddressSanitizer
/// (si el compilador no lo soporta, vuelve a compilar sin él).
fn construye_y_ejecuta(src: &str, nombre: &str, asan: bool) -> Option<(String, String, bool)> {
    if Command::new("cc").arg("--version").output().is_err() {
        return None;
    }
    let programa = parse(src);
    let (terr, facts) = crate::typeck::analyze(&programa);
    assert!(terr.is_empty(), "{:?}", terr);
    let oerr = crate::checker::check_program_with(&programa, facts);
    assert!(oerr.is_empty(), "{:?}", oerr);
    let c = generate(&programa).expect("codegen");

    let dir = std::env::temp_dir().join(format!("lenguaje_test_{}_{}", nombre, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cpath = dir.join(format!("{}.c", nombre));
    let exe = dir.join(nombre);
    std::fs::write(&cpath, &c).unwrap();

    let mut compilado = false;
    if asan {
        let out = Command::new("cc")
            .args(["-std=gnu11", "-g", "-fsanitize=address,undefined", "-o"])
            .arg(&exe)
            .arg(&cpath)
            .output()
            .unwrap();
        compilado = out.status.success();
    }
    if !compilado {
        let out = Command::new("cc")
            .args(["-std=gnu11", "-O1", "-o"])
            .arg(&exe)
            .arg(&cpath)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "cc falló:\n{}\n--- C generado ---\n{}",
            String::from_utf8_lossy(&out.stderr),
            c
        );
    }
    let run = Command::new(&exe)
        .env("ASAN_OPTIONS", "detect_leaks=1")
        .output()
        .unwrap();
    Some((
        String::from_utf8_lossy(&run.stdout).to_string(),
        String::from_utf8_lossy(&run.stderr).to_string(),
        run.status.success(),
    ))
}

/// Verifica, genera y compila; devuelve la ruta del ejecutable (None si no hay `cc`).
fn construye_exe(src: &str, nombre: &str, asan: bool) -> Option<std::path::PathBuf> {
    if Command::new("cc").arg("--version").output().is_err() {
        return None;
    }
    let programa = parse(src);
    let (terr, facts) = crate::typeck::analyze(&programa);
    assert!(terr.is_empty(), "{:?}", terr);
    let oerr = crate::checker::check_program_with(&programa, facts);
    assert!(oerr.is_empty(), "{:?}", oerr);
    let c = generate(&programa).expect("codegen");
    let dir = std::env::temp_dir().join(format!("lenguaje_exe_{}_{}", nombre, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cpath = dir.join(format!("{}.c", nombre));
    let exe = dir.join(nombre);
    std::fs::write(&cpath, &c).unwrap();
    let mut compilado = false;
    if asan {
        let out = Command::new("cc")
            .args(["-std=gnu11", "-g", "-fsanitize=address,undefined", "-o"])
            .arg(&exe)
            .arg(&cpath)
            .output()
            .unwrap();
        compilado = out.status.success();
    }
    if !compilado {
        let out = Command::new("cc")
            .args(["-std=gnu11", "-O1", "-o"])
            .arg(&exe)
            .arg(&cpath)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "cc falló:\n{}\n--- C generado ---\n{}",
            String::from_utf8_lossy(&out.stderr),
            c
        );
    }
    Some(exe)
}

#[path = "tests/core.rs"]
mod core;

#[path = "tests/backend.rs"]
mod backend;

#[path = "tests/collections.rs"]
mod collections;
#[path = "tests/runtime_ids.rs"]
mod runtime_ids;

#[path = "tests/io_ffi.rs"]
mod io_ffi;
