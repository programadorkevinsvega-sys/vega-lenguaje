use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::fingerprints::sha256_hex;

pub(super) fn cargo_configuration_inputs(manifest_dir: &Path, workspace_root: &Path) -> Vec<Value> {
    let mut directories = BTreeSet::new();
    let current_dir = env::current_dir().ok();
    for start in [
        Some(manifest_dir),
        Some(workspace_root),
        current_dir.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        for directory in start.ancestors() {
            directories.insert(directory.join(".cargo").join("config"));
            directories.insert(directory.join(".cargo").join("config.toml"));
        }
    }
    if let Some(cargo_home) = env::var_os("CARGO_HOME") {
        let home = PathBuf::from(cargo_home);
        directories.insert(home.join("config"));
        directories.insert(home.join("config.toml"));
    }
    directories
        .into_iter()
        .filter_map(|path| {
            fs::read(&path).ok().map(|contents| {
                json!({
                    "path": path.display().to_string(),
                    "sha256": sha256_hex(&contents),
                })
            })
        })
        .collect()
}

pub(super) fn build_environment_fingerprint() -> Value {
    const VARIABLES: &[&str] = &[
        "RUSTFLAGS",
        "CARGO_ENCODED_RUSTFLAGS",
        "RUSTC",
        "RUSTC_WRAPPER",
        "RUSTC_WORKSPACE_WRAPPER",
        "CARGO_PROFILE_DEV_PANIC",
        "CARGO_BUILD_TARGET",
        "CARGO_TARGET_DIR",
    ];
    let values = VARIABLES
        .iter()
        .map(|name| {
            let value = env::var(name).ok();
            (
                name.to_string(),
                value
                    .map(|value| {
                        json!({
                            "sha256": sha256_hex(value.as_bytes()),
                            "set": true,
                        })
                    })
                    .unwrap_or_else(|| json!({"set": false})),
            )
        })
        .collect::<serde_json::Map<String, Value>>();
    Value::Object(values)
}
