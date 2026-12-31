//! Manifiesto sellado y compilación de programas Vega con dependencias Rust.
//!
//! El manifiesto vincula la interfaz extern Rust con el paquete Cargo, el
//! Cargo.lock, el grafo resuelto, las features, el toolchain y el fuente
//! generado. El backend se compila dentro del paquete Cargo para que rustc
//! resuelva llamadas y tipos Rust directamente, sin un ABI C intermedio.

use std::path::{Path, PathBuf};

mod build;
mod cargo_context;
mod cargo_metadata;
mod descriptors;
mod environment;
mod fingerprints;
mod sealed_manifest;

#[cfg(test)]
#[path = "rust_manifest/tests.rs"]
mod tests;

pub(crate) struct RustBuildResult {
    pub(crate) executable: PathBuf,
    pub(crate) manifest: PathBuf,
    pub(crate) fingerprint: String,
}

pub(crate) fn discover_manifest(source: &Path) -> Result<PathBuf, String> {
    let start = source.parent().unwrap_or_else(|| Path::new("."));
    for directory in start.ancestors() {
        let candidate = directory.join("Cargo.toml");
        if candidate.is_file() {
            return candidate.canonicalize().map_err(|error| {
                format!("no se pudo resolver {}: {}", candidate.display(), error)
            });
        }
    }
    Err(format!(
        "no se encontró Cargo.toml desde {}; usa --cargo-manifest RUTA",
        source.display()
    ))
}

pub(crate) use build::build_native;
