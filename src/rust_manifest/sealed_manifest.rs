use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::rust_toolchain::ResolvedRustToolchain;

use super::cargo_context::CargoContext;
use super::fingerprints::sha256_hex;

pub(super) fn write_sealed_manifest(
    context: &CargoContext,
    target_directory: &Path,
    toolchain: &ResolvedRustToolchain,
    module_descriptors: Vec<Value>,
    local_packages: Vec<Value>,
    rust_source: &str,
) -> Result<(PathBuf, String), String> {
    let package = context.package()?;
    let package_descriptor = json!({
        "id": context.root_id,
        "name": package.get("name"),
        "version": package.get("version"),
        "edition": package.get("edition"),
        "manifest_path": context.cargo_manifest.display().to_string(),
        "workspace_root": context.workspace_root,
    });
    let mut sealed = json!({
        "schema": "vega.rust-abi-manifest",
        "schema_version": 1,
        "package": package_descriptor,
        "cargo": {
            "manifest_sha256": sha256_hex(&context.manifest_bytes),
            "lockfile_path": context.lock_path.display().to_string(),
            "lockfile_sha256": sha256_hex(&context.lock_bytes),
            "metadata_sha256": sha256_hex(&context.metadata_output),
            "configuration_files": context.cargo_configuration,
            "build_environment": context.build_environment,
            "locked_resolution": true,
            "generated_source_sha256": sha256_hex(rust_source.as_bytes()),
            "profile": "dev",
            "target": toolchain.host,
        },
        "toolchain": {
            "rustc_release": toolchain.release,
            "rustc_commit": toolchain.commit_hash,
            "target": toolchain.host,
            "cargo_version": toolchain.cargo_version,
        },
        "modules": module_descriptors,
        "local_packages": local_packages,
    });
    let canonical = serde_json::to_vec(&sealed)
        .map_err(|error| format!("no se pudo normalizar el manifiesto Rust: {}", error))?;
    let fingerprint = sha256_hex(&canonical);
    sealed
        .as_object_mut()
        .ok_or_else(|| "manifiesto Rust interno inválido".to_string())?
        .insert(
            "fingerprint".to_string(),
            Value::String(fingerprint.clone()),
        );

    let manifest_dir_out = target_directory.join("vega").join("rust-manifests");
    std::fs::create_dir_all(&manifest_dir_out)
        .map_err(|error| format!("no se pudo crear {}: {}", manifest_dir_out.display(), error))?;
    let sealed_path = manifest_dir_out.join(format!("{}.json", fingerprint));
    let sealed_json = serde_json::to_string_pretty(&sealed)
        .map_err(|error| format!("no se pudo serializar el manifiesto Rust: {}", error))?;
    std::fs::write(&sealed_path, sealed_json).map_err(|error| {
        format!(
            "no se pudo guardar el manifiesto Rust {}: {}",
            sealed_path.display(),
            error
        )
    })?;

    Ok((sealed_path, fingerprint))
}
