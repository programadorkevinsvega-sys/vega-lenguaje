use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::ast::Program;
use crate::rust_toolchain::ResolvedRustToolchain;

use super::cargo_context::CargoContext;
use super::cargo_metadata::tail;
use super::descriptors::{local_package_descriptors, module_descriptors};
use super::fingerprints::sha256_hex;
use super::sealed_manifest::write_sealed_manifest;
use super::RustBuildResult;

pub(crate) fn build_native(
    program: &Program,
    source_path: &Path,
    cargo_manifest: &Path,
    rust_source: &str,
    output_path: &Path,
    toolchain: &ResolvedRustToolchain,
) -> Result<RustBuildResult, String> {
    let context = CargoContext::load(toolchain, cargo_manifest)?;
    let local_packages = local_package_descriptors(&context)?;
    let module_descriptors = module_descriptors(program, &context)?;
    let target_directory = context.target_directory()?;

    let source_digest = sha256_hex(
        format!(
            "{}\n{}\n{}",
            source_path.display(),
            fs::read(source_path)
                .map_err(|error| {
                    format!(
                        "no se pudo leer el programa Vega {}: {}",
                        source_path.display(),
                        error
                    )
                })
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())?,
            rust_source
        )
        .as_bytes(),
    );
    let binary_name = format!(
        "vega_generated_{}_{}",
        &source_digest[..12],
        std::process::id()
    );
    let generated_dir = context.manifest_dir.join("src").join("bin");
    fs::create_dir_all(&generated_dir)
        .map_err(|error| format!("no se pudo crear {}: {}", generated_dir.display(), error))?;
    let generated_file = generated_dir.join(format!("{}.rs", binary_name));
    fs::write(&generated_file, rust_source).map_err(|error| {
        format!(
            "no se pudo escribir el backend Rust {}: {}",
            generated_file.display(),
            error
        )
    })?;

    let (sealed_path, fingerprint) = write_sealed_manifest(
        &context,
        &target_directory,
        toolchain,
        module_descriptors,
        local_packages,
        rust_source,
    )?;
    let built_executable = compile_generated_binary(
        &context,
        toolchain,
        &binary_name,
        &generated_file,
        &target_directory,
    )?;
    if let Some(parent) = output_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent).map_err(|error| {
            format!(
                "no se pudo crear el directorio de salida {}: {}",
                parent.display(),
                error
            )
        })?;
    }
    fs::copy(&built_executable, output_path).map_err(|error| {
        format!(
            "no se pudo copiar {} a {}: {}",
            built_executable.display(),
            output_path.display(),
            error
        )
    })?;

    Ok(RustBuildResult {
        executable: output_path.to_path_buf(),
        manifest: sealed_path,
        fingerprint,
    })
}

fn compile_generated_binary(
    context: &CargoContext,
    toolchain: &ResolvedRustToolchain,
    binary_name: &str,
    generated_file: &Path,
    target_directory: &Path,
) -> Result<PathBuf, String> {
    let cargo_parts = toolchain
        .cargo_command
        .split_whitespace()
        .collect::<Vec<_>>();
    let cargo_program = cargo_parts
        .first()
        .ok_or_else(|| "no se resolvió el ejecutable Cargo".to_string())?;
    let mut command = Command::new(cargo_program);
    command
        .args(&cargo_parts[1..])
        .arg("build")
        .arg("--locked")
        .arg("--manifest-path")
        .arg(&context.cargo_manifest)
        .arg("--target")
        .arg(&toolchain.host)
        .arg("--bin")
        .arg(binary_name);

    let build_output = command.output().map_err(|error| {
        let _ = fs::remove_file(generated_file);
        format!("no se pudo ejecutar Cargo: {}", error)
    })?;
    let _ = fs::remove_file(generated_file);
    if !build_output.status.success() {
        let stderr = String::from_utf8_lossy(&build_output.stderr);
        let stdout = String::from_utf8_lossy(&build_output.stdout);
        return Err(format!(
            "cargo build --locked falló para el backend Rust nativo:\n{}\n{}",
            tail(&stdout, 25),
            tail(&stderr, 45)
        ));
    }

    let mut built_executable = target_directory
        .join(&toolchain.host)
        .join("debug")
        .join(binary_name);
    if cfg!(windows) {
        built_executable.set_extension("exe");
    }
    if built_executable.is_file() {
        Ok(built_executable)
    } else {
        Err(format!(
            "Cargo terminó correctamente, pero no apareció el ejecutable esperado {}",
            built_executable.display()
        ))
    }
}
