use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Deserialize)]
pub(super) struct Manifest {
    pub(super) root_layers: BTreeMap<String, String>,
    #[serde(default)]
    pub(super) forbidden_dependencies: Vec<LayerRule>,
    #[serde(default)]
    pub(super) forbidden_edges: Vec<EdgeRule>,
}

#[derive(Deserialize)]
pub(super) struct LayerRule {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) rule: String,
    #[serde(default = "production_scope")]
    pub(super) scope: String,
}

#[derive(Deserialize)]
pub(super) struct EdgeRule {
    pub(super) from: String,
    pub(super) to: String,
    pub(super) rule: String,
    #[serde(default = "production_scope")]
    pub(super) scope: String,
}

#[derive(Clone)]
pub(super) struct ModuleInfo {
    pub(super) file: PathBuf,
    pub(super) layer: Option<String>,
}

#[derive(Clone)]
pub(super) struct ImportEdge {
    pub(super) from: String,
    pub(super) import: String,
    pub(super) to: String,
    pub(super) test_only: bool,
}

#[derive(Default)]
pub(super) struct ModuleGraph {
    pub(super) modules: BTreeMap<String, ModuleInfo>,
    pub(super) edges: Vec<ImportEdge>,
}

fn production_scope() -> String {
    "production".to_string()
}

pub(super) fn add_module_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}::{name}")
    }
}

pub(super) fn path_parts(path: &str) -> Vec<&str> {
    path.split("::")
        .filter(|part| !part.is_empty() && *part != "*")
        .collect()
}

pub(super) fn module_layer(module: &str, roots: &BTreeMap<String, String>) -> Option<String> {
    if module.is_empty() {
        return Some("composition".into());
    }
    roots.get(module.split("::").next()?).cloned()
}
