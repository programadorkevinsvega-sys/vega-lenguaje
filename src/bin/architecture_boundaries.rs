use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use syn::{Item, ItemMod, ItemUse, UseTree};

#[derive(Deserialize)]
struct Manifest {
    backend_destination_prefixes: Vec<String>,
    upper_layers: BTreeMap<String, Vec<String>>,
    forbidden_self_edges: Vec<String>,
}

#[derive(Clone)]
struct ModuleInfo {
    imports: Vec<String>,
}

fn flatten_use(tree: &UseTree, prefix: &mut Vec<String>, out: &mut Vec<String>) {
    match tree {
        UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            flatten_use(&path.tree, prefix, out);
            prefix.pop();
        }
        UseTree::Name(name) => {
            prefix.push(name.ident.to_string());
            out.push(prefix.join("::"));
            prefix.pop();
        }
        UseTree::Rename(rename) => {
            prefix.push(rename.ident.to_string());
            out.push(prefix.join("::"));
            prefix.pop();
        }
        UseTree::Glob(_) => out.push(format!("{}::*", prefix.join("::"))),
        UseTree::Group(group) => {
            for item in &group.items {
                flatten_use(item, prefix, out);
            }
        }
    }
}

fn collect_imports(file: &Path) -> Vec<String> {
    let text = fs::read_to_string(file).unwrap_or_default();
    let file_ast = match syn::parse_file(&text) {
        Ok(ast) => ast,
        Err(error) => {
            eprintln!("{}: {}", file.display(), error);
            std::process::exit(2);
        }
    };
    let mut out = Vec::new();
    for item in file_ast.items {
        if let Item::Use(ItemUse { tree, .. }) = item {
            let mut prefix = Vec::new();
            flatten_use(&tree, &mut prefix, &mut out);
        }
    }
    out
}

fn mod_file(base: &Path, name: &str, module: &ItemMod) -> Option<PathBuf> {
    let path_attr = module
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("path"));
    if let Some(attr) = path_attr {
        if let Ok(literal) = attr.parse_args::<syn::LitStr>() {
            return Some(base.join(literal.value()));
        }
    }
    let stem = base.join(format!("{name}.rs"));
    if stem.exists() {
        return Some(stem);
    }
    let dir_stem = base.join(name).join("mod.rs");
    dir_stem.exists().then_some(dir_stem)
}

fn walk_modules(file: &Path, base_name: &str, modules: &mut BTreeMap<String, ModuleInfo>) {
    let text = fs::read_to_string(file).unwrap_or_default();
    let ast = syn::parse_file(&text).unwrap();
    modules.entry(base_name.to_string()).or_insert(ModuleInfo {
        imports: collect_imports(file),
    });
    for item in ast.items {
        if let Item::Mod(module) = item {
            let name = module.ident.to_string();
            let full_name = if base_name.is_empty() {
                name.clone()
            } else {
                format!("{base_name}::{name}")
            };
            if let Some((_, items)) = module.content {
                let mut imports = Vec::new();
                for child in items {
                    if let Item::Use(ItemUse { tree, .. }) = child {
                        let mut prefix = Vec::new();
                        flatten_use(&tree, &mut prefix, &mut imports);
                    }
                }
                modules.insert(full_name.clone(), ModuleInfo { imports });
            } else if let Some(child) =
                mod_file(file.parent().unwrap_or(Path::new("")), &name, &module)
            {
                let text = fs::read_to_string(&child).unwrap_or_default();
                if !text.is_empty() {
                    walk_modules(&child, &full_name, modules);
                }
            }
        }
    }
}

fn resolve_dest(import: &str, _source: &str) -> Option<String> {
    let parts = import
        .strip_prefix("crate::")
        .or_else(|| import.strip_prefix("super::"))?;
    Some(parts.split("::").next().unwrap_or(parts).to_string())
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut root = PathBuf::from("src");
    let mut manifest = PathBuf::from("tests/architecture/boundaries.json");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--root" => root = PathBuf::from(args.next().unwrap()),
            "--manifest" => manifest = PathBuf::from(args.next().unwrap()),
            _ => {}
        }
    }
    let rules: Manifest = serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    let mut modules = BTreeMap::new();
    let main = root.join("main.rs");
    walk_modules(&main, "", &mut modules);
    let mut violations = Vec::new();
    let mut graph: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (source, info) in &modules {
        for import in &info.imports {
            if let Some(dest) = resolve_dest(import, source) {
                graph
                    .entry(source.clone())
                    .or_default()
                    .insert(dest.clone());
                if source.starts_with("backends")
                    && rules.backend_destination_prefixes.contains(&dest)
                {
                    violations.push(format!("{source} -> {dest}: backends_import_ast_or_parser"));
                }
                for (upper, forbidden_dest) in &rules.upper_layers {
                    if source.starts_with(upper) && forbidden_dest.contains(&dest) {
                        violations.push(format!(
                            "{source} -> {dest}: dependency_towards_upper_or_builder"
                        ));
                    }
                }
            }
        }
    }
    for edge in &rules.forbidden_self_edges {
        let parts: Vec<_> = edge.split("->").collect();
        if graph
            .get(parts[0].trim())
            .is_some_and(|dest| dest.contains(parts[1].trim()))
        {
            violations.push(format!(
                "{} -> {}: forbidden_architectural_edge",
                parts[0].trim(),
                parts[1].trim()
            ));
        }
        let mut visiting = BTreeSet::new();
        let mut visited = BTreeSet::new();
        fn cycle_dfs(
            node: &str,
            graph: &BTreeMap<String, BTreeSet<String>>,
            visiting: &mut BTreeSet<String>,
            visited: &mut BTreeSet<String>,
            violations: &mut Vec<String>,
        ) {
            if visiting.contains(node) {
                violations.push(format!("{node}: architectural_dependency_cycle"));
                return;
            }
            if visited.contains(node) {
                return;
            }
            visiting.insert(node.to_string());
            if let Some(edges) = graph.get(node) {
                for edge in edges {
                    cycle_dfs(edge, graph, visiting, visited, violations);
                }
            }
            visiting.remove(node);
            visited.insert(node.to_string());
        }
        for node in graph.keys() {
            cycle_dfs(node, &graph, &mut visiting, &mut visited, &mut violations);
        }
    }
    for violation in &violations {
        eprintln!("ARCHITECTURE ERROR: {violation}");
    }
    if !violations.is_empty() {
        std::process::exit(1);
    }
    println!("architecture: {} modules, graph verified", modules.len());
}
