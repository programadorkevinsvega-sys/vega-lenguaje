use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::rust_toolchain::ResolvedRustToolchain;

use super::{cargo_metadata, environment};

pub(super) struct CargoContext {
    pub(super) cargo_manifest: PathBuf,
    pub(super) manifest_dir: PathBuf,
    pub(super) manifest_bytes: Vec<u8>,
    pub(super) metadata_output: Vec<u8>,
    pub(super) metadata: Value,
    pub(super) package_index: usize,
    pub(super) root_id: String,
    pub(super) root_node_index: usize,
    pub(super) workspace_root: String,
    pub(super) cargo_configuration: Vec<Value>,
    pub(super) build_environment: Value,
    pub(super) lock_path: PathBuf,
    pub(super) lock_bytes: Vec<u8>,
}

impl CargoContext {
    pub(super) fn load(
        toolchain: &ResolvedRustToolchain,
        cargo_manifest: &Path,
    ) -> Result<Self, String> {
        let cargo_manifest = cargo_manifest.canonicalize().map_err(|error| {
            format!(
                "no se pudo resolver Cargo.toml {}: {}",
                cargo_manifest.display(),
                error
            )
        })?;
        let manifest_dir = cargo_manifest
            .parent()
            .ok_or_else(|| "Cargo.toml no tiene un directorio padre".to_string())?
            .to_path_buf();
        let manifest_bytes = fs::read(&cargo_manifest)
            .map_err(|error| format!("no se pudo leer {}: {}", cargo_manifest.display(), error))?;

        let metadata_output =
            cargo_metadata::run_cargo_metadata(&toolchain.cargo_command, &cargo_manifest)?;
        let metadata: Value = serde_json::from_slice(&metadata_output)
            .map_err(|error| format!("cargo metadata produjo JSON inválido: {}", error))?;
        let packages = metadata
            .get("packages")
            .and_then(Value::as_array)
            .ok_or_else(|| "cargo metadata no devolvió packages".to_string())?;
        let package_index = packages
            .iter()
            .position(|package| {
                package
                    .get("manifest_path")
                    .and_then(Value::as_str)
                    .is_some_and(|path| Path::new(path) == cargo_manifest)
            })
            .ok_or_else(|| {
                "el Cargo.toml indicado debe pertenecer a un paquete compilable; no basta un workspace virtual".to_string()
            })?;
        let package = packages
            .get(package_index)
            .ok_or_else(|| "cargo metadata no devolvió packages".to_string())?;
        if package.get("autobins").and_then(Value::as_bool) == Some(false) {
            return Err("el paquete Cargo establece autobins = false; Vega no insertará un target binario fuera de su manifiesto".to_string());
        }

        let workspace_root = metadata
            .get("workspace_root")
            .and_then(Value::as_str)
            .ok_or_else(|| "cargo metadata no devolvió workspace_root".to_string())?
            .to_string();
        let cargo_configuration =
            environment::cargo_configuration_inputs(&manifest_dir, Path::new(&workspace_root));
        let build_environment = environment::build_environment_fingerprint();
        let lock_path = Path::new(&workspace_root).join("Cargo.lock");
        let lock_bytes = fs::read(&lock_path).map_err(|error| {
            format!(
                "se requiere el Cargo.lock existente en {}: {}",
                lock_path.display(),
                error
            )
        })?;

        let root_id = package
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "cargo metadata no devolvió el id del paquete raíz".to_string())?
            .to_string();
        let nodes = metadata
            .get("resolve")
            .and_then(|resolve| resolve.get("nodes"))
            .and_then(Value::as_array)
            .ok_or_else(|| "Cargo no devolvió el nodo resuelto del paquete raíz".to_string())?;
        let root_node_index = nodes
            .iter()
            .position(|node| node.get("id").and_then(Value::as_str) == Some(root_id.as_str()))
            .ok_or_else(|| "Cargo no devolvió el nodo resuelto del paquete raíz".to_string())?;

        Ok(Self {
            cargo_manifest,
            manifest_dir,
            manifest_bytes,
            metadata_output,
            metadata,
            package_index,
            root_id,
            root_node_index,
            workspace_root,
            cargo_configuration,
            build_environment,
            lock_path,
            lock_bytes,
        })
    }

    pub(super) fn packages(&self) -> Result<&[Value], String> {
        self.metadata
            .get("packages")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .ok_or_else(|| "cargo metadata no devolvió packages".to_string())
    }

    pub(super) fn package(&self) -> Result<&Value, String> {
        self.packages()?
            .get(self.package_index)
            .ok_or_else(|| "cargo metadata no devolvió packages".to_string())
    }

    pub(super) fn root_node(&self) -> Result<&Value, String> {
        self.metadata
            .get("resolve")
            .and_then(|resolve| resolve.get("nodes"))
            .and_then(Value::as_array)
            .and_then(|nodes| nodes.get(self.root_node_index))
            .ok_or_else(|| "Cargo no devolvió el nodo resuelto del paquete raíz".to_string())
    }

    pub(super) fn target_directory(&self) -> Result<PathBuf, String> {
        self.metadata
            .get("target_directory")
            .and_then(Value::as_str)
            .map(PathBuf::from)
            .ok_or_else(|| "cargo metadata no devolvió target_directory".to_string())
    }
}
