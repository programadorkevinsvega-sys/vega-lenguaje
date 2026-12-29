use std::path::Path;
use std::process::Command;

use serde_json::Value;

pub(super) fn run_cargo_metadata(cargo_command: &str, manifest: &Path) -> Result<Vec<u8>, String> {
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

pub(super) fn find_dependency<'a>(package: &'a Value, alias: &str) -> Option<&'a Value> {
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

pub(super) fn tail(input: &str, lines: usize) -> String {
    let all = input.lines().collect::<Vec<_>>();
    let start = all.len().saturating_sub(lines);
    all[start..].join("\n")
}
