use super::model::{add_module_path, module_layer, ImportEdge, ModuleGraph, ModuleInfo};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use syn::parse::Parser;
use syn::{Attribute, Item, ItemMod, ItemUse, Meta, UseTree};

fn cfg_test_attr(attribute: &Attribute) -> Result<bool, String> {
    if attribute.path().is_ident("cfg_attr") {
        return Err("#[cfg_attr] no se analiza para clasificar dependencias".into());
    }
    if !attribute.path().is_ident("cfg") {
        return Ok(false);
    }
    fn possibilities(meta: &Meta, test_enabled: bool) -> Result<(bool, bool), String> {
        match meta {
            Meta::Path(path) if path.is_ident("test") => Ok((test_enabled, !test_enabled)),
            Meta::Path(_) | Meta::NameValue(_) => Ok((true, true)),
            Meta::List(list) => {
                let parser = syn::punctuated::Punctuated::<Meta, syn::Token![,]>::parse_terminated;
                let items = parser
                    .parse2(list.tokens.clone())
                    .map_err(|error| format!("cfg inválido: {error}"))?;
                let possibilities = items
                    .iter()
                    .map(|item| possibilities(item, test_enabled))
                    .collect::<Result<Vec<_>, _>>()?;
                if list.path.is_ident("all") {
                    Ok((
                        possibilities.iter().all(|item| item.0),
                        possibilities.iter().any(|item| item.1),
                    ))
                } else if list.path.is_ident("any") {
                    Ok((
                        possibilities.iter().any(|item| item.0),
                        possibilities.iter().all(|item| item.1),
                    ))
                } else if list.path.is_ident("not") {
                    if possibilities.len() != 1 {
                        return Err("cfg(not(...)) requiere exactamente un operando".into());
                    }
                    Ok((possibilities[0].1, possibilities[0].0))
                } else {
                    Err(format!(
                        "operador cfg no analizado: {}",
                        list.path.get_ident().map_or_else(
                            || "<ruta compuesta>".to_owned(),
                            |ident| ident.to_string()
                        )
                    ))
                }
            }
        }
    }
    let meta = attribute
        .parse_args::<Meta>()
        .map_err(|error| format!("cfg inválido: {error}"))?;
    let test_can_enable = possibilities(&meta, true)?.0;
    let production_can_enable = possibilities(&meta, false)?.0;
    Ok(test_can_enable && !production_can_enable)
}

fn is_test_only(attributes: &[Attribute], inherited: bool) -> Result<bool, String> {
    if inherited {
        return Ok(true);
    }
    for attribute in attributes {
        if cfg_test_attr(attribute)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn flatten_use(tree: &UseTree, prefix: &mut Vec<String>, output: &mut Vec<String>) {
    match tree {
        UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            flatten_use(&path.tree, prefix, output);
            prefix.pop();
        }
        UseTree::Name(name) => {
            prefix.push(name.ident.to_string());
            output.push(prefix.join("::"));
            prefix.pop();
        }
        UseTree::Rename(rename) => {
            prefix.push(rename.ident.to_string());
            output.push(prefix.join("::"));
            prefix.pop();
        }
        UseTree::Glob(_) => output.push(format!("{}::*", prefix.join("::"))),
        UseTree::Group(group) => {
            for item in &group.items {
                flatten_use(item, prefix, output);
            }
        }
    }
}

fn use_paths(item: &ItemUse) -> Vec<String> {
    let mut paths = Vec::new();
    flatten_use(&item.tree, &mut Vec::new(), &mut paths);
    paths
}

pub(super) fn parse_file(path: &Path) -> Result<syn::File, String> {
    let source = fs::read_to_string(path)
        .map_err(|error| format!("no se pudo leer {}: {error}", path.display()))?;
    syn::parse_file(&source)
        .map_err(|error| format!("error de sintaxis en {}: {error}", path.display()))
}

fn resolve_child_file(
    parent_dir: &Path,
    parent_file: &Path,
    module: &ItemMod,
) -> Result<(PathBuf, PathBuf), String> {
    let name = module.ident.to_string();
    let explicit = module
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("path"));
    let source = if let Some(attribute) = explicit {
        let syn::Meta::NameValue(value) = &attribute.meta else {
            return Err(format!("#[path] de mod {name} debe usar #[path = \"...\"]"));
        };
        let syn::Expr::Lit(expression) = &value.value else {
            return Err(format!(
                "#[path] de mod {name} requiere un literal de texto"
            ));
        };
        let syn::Lit::Str(literal) = &expression.lit else {
            return Err(format!(
                "#[path] de mod {name} requiere un literal de texto"
            ));
        };
        let local = parent_dir.join(literal.value());
        if local.is_file() {
            local
        } else {
            parent_file
                .parent()
                .unwrap_or(parent_dir)
                .join(literal.value())
        }
    } else {
        let flat = parent_dir.join(format!("{name}.rs"));
        let nested = parent_dir.join(&name).join("mod.rs");
        if flat.is_file() {
            flat
        } else if nested.is_file() {
            nested
        } else {
            return Err(format!(
                "no se encontró el archivo de mod {name} en {}",
                parent_dir.display()
            ));
        }
    };
    if !source.is_file() {
        return Err(format!(
            "no existe el archivo de módulo {}",
            source.display()
        ));
    }
    let child_dir = if source.file_name().is_some_and(|name| name == "mod.rs") {
        source.parent().unwrap_or(parent_dir).to_path_buf()
    } else {
        let stem = source.file_stem().unwrap_or_default();
        source.parent().unwrap_or(parent_dir).join(stem)
    };
    Ok((source, child_dir))
}

pub(super) fn collect_items(
    items: &[Item],
    source_file: &Path,
    module_dir: &Path,
    module: &str,
    test_parent: bool,
    roots: &BTreeMap<String, String>,
    graph: &mut ModuleGraph,
) -> Result<(), String> {
    graph
        .modules
        .entry(module.to_string())
        .or_insert(ModuleInfo {
            file: source_file.to_path_buf(),
            layer: module_layer(module, roots),
        });

    for item in items {
        match item {
            Item::Use(import) => {
                let test_only = is_test_only(&import.attrs, test_parent)?;
                graph
                    .edges
                    .extend(use_paths(import).into_iter().map(|path| ImportEdge {
                        from: module.to_string(),
                        import: path,
                        to: String::new(),
                        test_only,
                    }));
            }
            Item::Mod(child) => collect_module(
                child,
                source_file,
                module_dir,
                module,
                test_parent,
                roots,
                graph,
            )?,
            _ => {}
        }
    }
    Ok(())
}

fn collect_module(
    declaration: &ItemMod,
    parent_file: &Path,
    parent_dir: &Path,
    parent_module: &str,
    test_parent: bool,
    roots: &BTreeMap<String, String>,
    graph: &mut ModuleGraph,
) -> Result<(), String> {
    let name = declaration.ident.to_string();
    let module = add_module_path(parent_module, &name);
    let test_only = is_test_only(&declaration.attrs, test_parent)?;
    if let Some((_, items)) = &declaration.content {
        return collect_items(
            items,
            parent_file,
            &parent_dir.join(&name),
            &module,
            test_only,
            roots,
            graph,
        );
    }

    let (child_file, child_dir) = resolve_child_file(parent_dir, parent_file, declaration)?;
    let parsed = parse_file(&child_file)?;
    collect_items(
        &parsed.items,
        &child_file,
        &child_dir,
        &module,
        test_only,
        roots,
        graph,
    )
}
