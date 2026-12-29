use serde_json::{json, Value};
use std::path::Path;

use crate::ast::{ExternAbi, ExternDecl, Item, Program, TypeRef};

use super::cargo_context::CargoContext;
use super::cargo_metadata::find_dependency;
use super::fingerprints::{mode_name, package_tree_sha256};

pub(super) fn type_descriptor(ty: &TypeRef) -> Value {
    json!({
        "name": ty.name,
        "arguments": ty.args.iter().map(type_descriptor).collect::<Vec<_>>(),
    })
}

pub(super) fn interface_descriptor(external: &ExternDecl) -> Value {
    let types = external
        .types
        .iter()
        .map(|ty| {
            json!({
                "name": ty.name,
                "opaque": ty.fields.is_empty(),
                "fields": ty.fields.iter().map(|field| json!({
                    "name": field.name,
                    "type": type_descriptor(&field.ty),
                })).collect::<Vec<_>>(),
            })
        })
        .collect::<Vec<_>>();
    let functions = external.functions.iter().map(|function| {
        let params = function.params.iter().map(|param| json!({
            "name": param.name,
            "type": param.ty.as_ref().map(type_descriptor),
            "mode": mode_name(param.mode),
            "receiver": param.name == "self",
        })).collect::<Vec<_>>();
        json!({
            "name": function.name,
            "parameters": params,
            "return_type": function.ret.as_ref().map(type_descriptor),
            "from": function.from,
            "async": function.is_async,
            "generics": function.generics.iter().map(|generic| generic.name.clone()).collect::<Vec<_>>(),
        })
    }).collect::<Vec<_>>();
    json!({
        "module": external.module,
        "types": types,
        "functions": functions,
    })
}

pub(super) fn local_package_descriptors(context: &CargoContext) -> Result<Vec<Value>, String> {
    let mut local_packages = Vec::new();
    for local_package in context.packages()?.iter().filter(|candidate| {
        candidate.get("source").is_none_or(Value::is_null)
            && candidate.get("id").and_then(Value::as_str) != Some(context.root_id.as_str())
    }) {
        let id = local_package
            .get("id")
            .and_then(Value::as_str)
            .ok_or_else(|| "Cargo devolvió un paquete local sin id".to_string())?;
        let package_manifest = local_package
            .get("manifest_path")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("el paquete local {} no tiene Cargo.toml", id))?;
        let content_sha256 = package_tree_sha256(
            Path::new(package_manifest)
                .parent()
                .ok_or_else(|| format!("no se pudo resolver el directorio del paquete {}", id))?,
        )?;
        local_packages.push(json!({
            "id": id,
            "name": local_package.get("name"),
            "version": local_package.get("version"),
            "manifest_path": package_manifest,
            "content_sha256": content_sha256,
        }));
    }
    local_packages.sort_by(|left, right| {
        left.get("id")
            .and_then(Value::as_str)
            .cmp(&right.get("id").and_then(Value::as_str))
    });
    Ok(local_packages)
}

pub(super) fn module_descriptors(
    program: &Program,
    context: &CargoContext,
) -> Result<Vec<Value>, String> {
    let packages = context.packages()?;
    let package = context.package()?;
    let root_node = context.root_node()?;
    let mut module_descriptors = Vec::new();

    for external in program.items.iter().filter_map(|item| match item {
        Item::Extern(external) => Some(external),
        _ => None,
    }) {
        if external.abi != ExternAbi::Rust {
            continue;
        }
        let alias = external.module.split('.').next().unwrap_or_default();
        let dependency = find_dependency(package, alias).ok_or_else(|| {
            format!(
                "el módulo extern Rust {} no está declarado como dependencia normal en {}",
                external.module,
                context.cargo_manifest.display()
            )
        })?;
        let resolved = root_node
            .get("deps")
            .and_then(Value::as_array)
            .and_then(|deps| {
                deps.iter()
                    .find(|dep| dep.get("name").and_then(Value::as_str) == Some(alias))
            })
            .ok_or_else(|| {
                format!(
                    "la dependencia Cargo {} no está activa en el grafo resuelto; revisa sus features y Cargo.lock",
                    alias
                )
            })?;
        let dependency_id = resolved
            .get("pkg")
            .and_then(Value::as_str)
            .ok_or_else(|| format!("Cargo no devolvió el package id de {}", alias))?;
        let dependency_package = packages
            .iter()
            .find(|candidate| candidate.get("id").and_then(Value::as_str) == Some(dependency_id))
            .ok_or_else(|| format!("Cargo no pudo resolver los metadatos del paquete {}", alias))?;
        let features = context
            .metadata
            .get("resolve")
            .and_then(|resolve| resolve.get("nodes"))
            .and_then(Value::as_array)
            .and_then(|nodes| {
                nodes
                    .iter()
                    .find(|node| node.get("id").and_then(Value::as_str) == Some(dependency_id))
            })
            .and_then(|node| node.get("features"))
            .cloned()
            .unwrap_or_else(|| json!([]));

        module_descriptors.push(json!({
            "vega_module": external.module,
            "crate_alias": alias,
            "cargo_dependency": dependency,
            "package_id": dependency_id,
            "package_name": dependency_package.get("name"),
            "package_version": dependency_package.get("version"),
            "package_source": dependency_package.get("source"),
            "features_enabled": features,
            "interface": interface_descriptor(external),
        }));
    }
    Ok(module_descriptors)
}
