//! Manifiesto sellado y compilación de programas Vega con dependencias Rust.
//!
//! El manifiesto vincula la interfaz extern Rust con el paquete Cargo, el
//! Cargo.lock, el grafo resuelto, las features, el toolchain y el fuente
//! generado. El backend se compila dentro del paquete Cargo para que rustc
//! resuelva llamadas y tipos Rust directamente, sin un ABI C intermedio.

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::ast::{ExternAbi, ExternDecl, Mode, Program, TypeRef};
use crate::rust_toolchain::ResolvedRustToolchain;

pub struct RustBuildResult {
    pub executable: PathBuf,
    pub manifest: PathBuf,
    pub fingerprint: String,
}

pub fn discover_manifest(source: &Path) -> Result<PathBuf, String> {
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

pub fn build_native(
    program: &Program,
    source_path: &Path,
    cargo_manifest: &Path,
    rust_source: &str,
    output_path: &Path,
    toolchain: &ResolvedRustToolchain,
) -> Result<RustBuildResult, String> {
    let cargo_manifest = cargo_manifest.canonicalize().map_err(|error| {
        format!(
            "no se pudo resolver Cargo.toml {}: {}",
            cargo_manifest.display(),
            error
        )
    })?;
    let manifest_dir = cargo_manifest
        .parent()
        .ok_or_else(|| "Cargo.toml no tiene un directorio padre".to_string())?;
    let manifest_bytes = fs::read(&cargo_manifest)
        .map_err(|error| format!("no se pudo leer {}: {}", cargo_manifest.display(), error))?;

    let metadata_output = run_cargo_metadata(&toolchain.cargo_command, &cargo_manifest)?;
    let metadata: Value = serde_json::from_slice(&metadata_output)
        .map_err(|error| format!("cargo metadata produjo JSON inválido: {}", error))?;
    let packages = metadata
        .get("packages")
        .and_then(Value::as_array)
        .ok_or_else(|| "cargo metadata no devolvió packages".to_string())?;
    let package = packages.iter().find(|package| {
        package.get("manifest_path").and_then(Value::as_str)
            .is_some_and(|path| Path::new(path) == cargo_manifest)
    }).ok_or_else(|| {
        "el Cargo.toml indicado debe pertenecer a un paquete compilable; no basta un workspace virtual".to_string()
    })?;

    if package.get("autobins").and_then(Value::as_bool) == Some(false) {
        return Err("el paquete Cargo establece autobins = false; Vega no insertará un target binario fuera de su manifiesto".to_string());
    }

    let workspace_root = metadata
        .get("workspace_root")
        .and_then(Value::as_str)
        .ok_or_else(|| "cargo metadata no devolvió workspace_root".to_string())?;
    let cargo_configuration = cargo_configuration_inputs(manifest_dir, Path::new(workspace_root));
    let build_environment = build_environment_fingerprint();
    let lock_path = Path::new(workspace_root).join("Cargo.lock");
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
        .ok_or_else(|| "cargo metadata no devolvió el id del paquete raíz".to_string())?;
    let root_node = metadata
        .get("resolve")
        .and_then(|resolve| resolve.get("nodes"))
        .and_then(Value::as_array)
        .and_then(|nodes| {
            nodes
                .iter()
                .find(|node| node.get("id").and_then(Value::as_str) == Some(root_id))
        })
        .ok_or_else(|| "Cargo no devolvió el nodo resuelto del paquete raíz".to_string())?;

    let mut local_packages = Vec::new();
    for local_package in packages.iter().filter(|candidate| {
        candidate.get("source").is_none_or(Value::is_null)
            && candidate.get("id").and_then(Value::as_str) != Some(root_id)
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

    let mut module_descriptors = Vec::new();
    for external in program.items.iter().filter_map(|item| match item {
        crate::ast::Item::Extern(external) => Some(external),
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
                cargo_manifest.display()
            )
        })?;
        let resolved = root_node.get("deps").and_then(Value::as_array)
            .and_then(|deps| deps.iter().find(|dep| {
                dep.get("name").and_then(Value::as_str) == Some(alias)
            }))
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
        let features = metadata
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

    let target_directory = metadata
        .get("target_directory")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .ok_or_else(|| "cargo metadata no devolvió target_directory".to_string())?;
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
    let nonce = std::process::id();
    let binary_name = format!("vega_generated_{}_{}", &source_digest[..12], nonce);
    let generated_dir = manifest_dir.join("src").join("bin");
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

    let package_descriptor = json!({
        "id": root_id,
        "name": package.get("name"),
        "version": package.get("version"),
        "edition": package.get("edition"),
        "manifest_path": cargo_manifest.display().to_string(),
        "workspace_root": workspace_root,
    });
    let mut sealed = json!({
        "schema": "vega.rust-abi-manifest",
        "schema_version": 1,
        "package": package_descriptor,
        "cargo": {
            "manifest_sha256": sha256_hex(&manifest_bytes),
            "lockfile_path": lock_path.display().to_string(),
            "lockfile_sha256": sha256_hex(&lock_bytes),
            "metadata_sha256": sha256_hex(&metadata_output),
            "configuration_files": cargo_configuration,
            "build_environment": build_environment,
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
    fs::create_dir_all(&manifest_dir_out)
        .map_err(|error| format!("no se pudo crear {}: {}", manifest_dir_out.display(), error))?;
    let sealed_path = manifest_dir_out.join(format!("{}.json", fingerprint));
    let sealed_json = serde_json::to_string_pretty(&sealed)
        .map_err(|error| format!("no se pudo serializar el manifiesto Rust: {}", error))?;
    fs::write(&sealed_path, sealed_json).map_err(|error| {
        format!(
            "no se pudo guardar el manifiesto Rust {}: {}",
            sealed_path.display(),
            error
        )
    })?;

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
        .arg(&cargo_manifest)
        .arg("--target")
        .arg(&toolchain.host)
        .arg("--bin")
        .arg(&binary_name);

    let build_output = command.output().map_err(|error| {
        let _ = fs::remove_file(&generated_file);
        format!("no se pudo ejecutar Cargo: {}", error)
    })?;
    let _ = fs::remove_file(&generated_file);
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
        .join(&binary_name);
    if cfg!(windows) {
        built_executable.set_extension("exe");
    }
    if !built_executable.is_file() {
        return Err(format!(
            "Cargo terminó correctamente, pero no apareció el ejecutable esperado {}",
            built_executable.display()
        ));
    }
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

fn run_cargo_metadata(cargo_command: &str, manifest: &Path) -> Result<Vec<u8>, String> {
    let parts = cargo_command.split_whitespace().collect::<Vec<_>>();
    let executable = parts
        .first()
        .ok_or_else(|| "no se resolvió Cargo".to_string())?;
    let output = Command::new(executable)
        .args(&parts[1..])
        .arg("metadata")
        .arg("--format-version")
        .arg("1")
        .arg("--locked")
        .arg("--manifest-path")
        .arg(manifest)
        .output()
        .map_err(|error| format!("no se pudo ejecutar cargo metadata: {}", error))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata --locked no pudo validar Cargo.toml/Cargo.lock:\n{}",
            tail(&String::from_utf8_lossy(&output.stderr), 35)
        ));
    }
    Ok(output.stdout)
}

fn find_dependency<'a>(package: &'a Value, alias: &str) -> Option<&'a Value> {
    package
        .get("dependencies")?
        .as_array()?
        .iter()
        .find(|dependency| {
            let kind = dependency.get("kind").and_then(Value::as_str);
            if kind.is_some_and(|kind| kind != "normal") {
                return false;
            }
            let name = dependency
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let renamed = dependency.get("rename").and_then(Value::as_str);
            renamed.unwrap_or(name).replace('-', "_") == alias
        })
}

fn type_descriptor(ty: &TypeRef) -> Value {
    json!({
        "name": ty.name,
        "arguments": ty.args.iter().map(type_descriptor).collect::<Vec<_>>(),
    })
}

fn interface_descriptor(external: &ExternDecl) -> Value {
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

fn cargo_configuration_inputs(manifest_dir: &Path, workspace_root: &Path) -> Vec<Value> {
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

fn build_environment_fingerprint() -> Value {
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

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Read => "read",
        Mode::Mut => "mut",
        Mode::Own => "own",
    }
}

fn package_tree_sha256(root: &Path) -> Result<String, String> {
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory).map_err(|error| {
            format!(
                "no se pudo recorrer el crate Rust local {}: {}",
                directory.display(),
                error
            )
        })?;
        for entry in entries {
            let entry = entry
                .map_err(|error| format!("entrada de crate Rust local inválida: {}", error))?;
            let path = entry.path();
            let file_type = entry.file_type().map_err(|error| {
                format!("no se pudo inspeccionar {}: {}", path.display(), error)
            })?;
            if file_type.is_dir() {
                let name = entry.file_name();
                if name == "target" || name == ".git" {
                    continue;
                }
                pending.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();

    let mut digest = Sha256::new();
    for path in files {
        let relative = path
            .strip_prefix(root)
            .map_err(|error| format!("ruta de crate Rust local fuera de su raíz: {}", error))?;
        digest.update(relative.to_string_lossy().as_bytes());
        digest.update([0]);
        let metadata = fs::symlink_metadata(&path)
            .map_err(|error| format!("no se pudo inspeccionar {}: {}", path.display(), error))?;
        if metadata.file_type().is_symlink() {
            let target = fs::read_link(&path).map_err(|error| {
                format!("no se pudo leer el enlace {}: {}", path.display(), error)
            })?;
            digest.update(b"symlink:");
            digest.update(target.to_string_lossy().as_bytes());
        } else {
            let bytes = fs::read(&path).map_err(|error| {
                format!(
                    "no se pudo leer fuente del crate Rust local {}: {}",
                    path.display(),
                    error
                )
            })?;
            digest.update((bytes.len() as u64).to_le_bytes());
            digest.update(bytes);
        }
        digest.update([0xff]);
    }
    let bytes = digest.finalize();
    Ok(bytes.iter().map(|byte| format!("{:02x}", byte)).collect())
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{:02x}", byte)).collect()
}

fn tail(input: &str, lines: usize) -> String {
    let all = input.lines().collect::<Vec<_>>();
    let start = all.len().saturating_sub(lines);
    all[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_fingerprint_cubre_el_contenido_de_crates_path() {
        let root = std::env::temp_dir().join(format!("vega-rust-manifest-{}", std::process::id()));
        let source_dir = root.join("src");
        fs::create_dir_all(&source_dir).expect("create source tree");
        let source = source_dir.join("lib.rs");
        fs::write(&source, "pub fn value() -> i32 { 1 }").expect("write source");
        let first = package_tree_sha256(&root).expect("first fingerprint");
        fs::write(&source, "pub fn value() -> i32 { 2 }").expect("change source");
        let second = package_tree_sha256(&root).expect("second fingerprint");
        let _ = fs::remove_dir_all(&root);
        assert_ne!(
            first, second,
            "un cambio en un crate path debe invalidar su fingerprint"
        );
    }

    #[test]
    fn calcula_fingerprint_sha256_estable() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn el_alias_cargo_usa_rename_y_normaliza_guiones() {
        let package = json!({
            "dependencies": [
                {"name": "rust-math", "rename": "rust_math", "kind": null},
                {"name": "dev-only", "rename": null, "kind": "dev"}
            ]
        });
        assert!(find_dependency(&package, "rust_math").is_some());
        assert!(find_dependency(&package, "dev_only").is_none());
    }

    #[test]
    fn el_manifiesto_conserva_genericos_y_origen_from() {
        let source = r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    fn prefix(text: read String) -> str from text
    fn checked(text: read String) -> Result[Int, rust_math.Failure]
fn main():
    return
"#;
        let tokens = crate::lexer::Lexer::new(source).tokenize().expect("lexer");
        let program = crate::parser::Parser::new(tokens)
            .parse_program()
            .expect("parser");
        let external = program
            .items
            .iter()
            .find_map(|item| match item {
                crate::ast::Item::Extern(external) => Some(external),
                _ => None,
            })
            .expect("extern");
        let descriptor = interface_descriptor(external);
        let functions = descriptor
            .get("functions")
            .and_then(Value::as_array)
            .expect("functions");
        assert_eq!(
            functions[0].get("from").and_then(Value::as_str),
            Some("text")
        );
        assert_eq!(
            functions[1]
                .get("return_type")
                .and_then(|ty| ty.get("arguments"))
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(2)
        );
        assert!(descriptor.to_string().contains("rust_math.Failure"));
    }

    #[test]
    fn el_manifiesto_registra_modos_de_ownership() {
        let source = r#"
import rust_math
extern "Rust" rust_math:
    type Counter
    fn read_counter(counter: read rust_math.Counter) -> Int
    fn update_counter(counter: mut rust_math.Counter) -> Unit
    fn consume_counter(counter: own rust_math.Counter) -> Int
fn main():
    return
"#;
        let tokens = crate::lexer::Lexer::new(source).tokenize().expect("lexer");
        let program = crate::parser::Parser::new(tokens)
            .parse_program()
            .expect("parser");
        let external = program
            .items
            .iter()
            .find_map(|item| match item {
                crate::ast::Item::Extern(external) => Some(external),
                _ => None,
            })
            .expect("extern");
        let descriptor = interface_descriptor(external);
        let json = descriptor.to_string();
        assert!(json.contains("read"));
        assert!(json.contains("mut"));
        assert!(json.contains("own"));
    }
}
