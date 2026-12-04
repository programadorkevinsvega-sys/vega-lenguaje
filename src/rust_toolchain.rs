//! Detección reproducible del toolchain Rust requerido por el puente ABI.
//!
//! Esta etapa solo identifica las herramientas y valida el target host. No
//! declara todavía que el backend o el puente Rust estén habilitados.

use std::env;
use std::path::Path;
use std::process::{Command, Output};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedRustToolchain {
    pub rustc_command: String,
    pub cargo_command: String,
    pub release: String,
    pub commit_hash: Option<String>,
    pub host: String,
    pub cargo_version: String,
    /// Edición fijada para los puentes generados por Vega en esta etapa.
    pub bridge_edition: String,
    /// Política solicitada para el puente; no describe la estrategia de la
    /// biblioteca dependiente hasta que se inspeccione su artefacto.
    pub bridge_panic_strategy: String,
}

pub fn resolve_rust_toolchain(
    rustc_override: Option<&str>,
    cargo_override: Option<&str>,
) -> Result<ResolvedRustToolchain, String> {
    let rustc_command = resolve_command(rustc_override, "RUSTC", "rustc")?;
    let cargo_command = resolve_command(cargo_override, "CARGO", "cargo")?;

    let verbose = run(&rustc_command, &["-vV"])?;
    let verbose_text = String::from_utf8_lossy(&verbose.stdout);
    let release = required_field(&verbose_text, "release")?;
    let host = required_field(&verbose_text, "host")?;
    validate_target(&host)?;
    let commit_hash = field(&verbose_text, "commit-hash")
        .filter(|value| !value.is_empty() && *value != "unknown")
        .map(str::to_string);

    let target_libdir = run(&rustc_command, &["--print", "target-libdir"])?;
    let target_libdir = String::from_utf8_lossy(&target_libdir.stdout).trim().to_string();
    if target_libdir.is_empty() || !Path::new(&target_libdir).is_dir() {
        return Err(format!(
            "rustc {} no tiene instalada la biblioteca estándar para el target host {} (directorio: {})",
            rustc_command.join(" "),
            host,
            if target_libdir.is_empty() { "(vacío)" } else { &target_libdir }
        ));
    }

    let cargo_output = run(&cargo_command, &["--version"])?;
    let cargo_text = String::from_utf8_lossy(&cargo_output.stdout);
    let cargo_version = parse_cargo_version(&cargo_text)?;

    let bridge_panic_strategy = env::var("VEGA_RUST_PANIC_STRATEGY")
        .unwrap_or_else(|_| "unwind".to_string());
    if bridge_panic_strategy != "unwind" && bridge_panic_strategy != "abort" {
        return Err(format!(
            "VEGA_RUST_PANIC_STRATEGY debe ser unwind o abort, no {}",
            bridge_panic_strategy
        ));
    }

    Ok(ResolvedRustToolchain {
        rustc_command: rustc_command.join(" "),
        cargo_command: cargo_command.join(" "),
        release,
        commit_hash,
        host,
        cargo_version,
        bridge_edition: "2021".to_string(),
        bridge_panic_strategy,
    })
}

fn resolve_command(
    override_command: Option<&str>,
    variable: &str,
    default: &str,
) -> Result<Vec<String>, String> {
    let text = match override_command {
        Some(value) if !value.trim().is_empty() => value.to_string(),
        Some(_) => return Err(format!("el argumento --{} no puede estar vacío", variable.to_ascii_lowercase())),
        None => env::var(variable).unwrap_or_else(|_| default.to_string()),
    };
    let command = text.split_whitespace().map(str::to_string).collect::<Vec<_>>();
    if command.is_empty() {
        return Err(format!("no se pudo resolver {} desde {} o --{}", variable, variable, variable.to_ascii_lowercase()));
    }
    Ok(command)
}

fn run(command: &[String], args: &[&str]) -> Result<Output, String> {
    let mut process = Command::new(&command[0]);
    process.args(&command[1..]).args(args);
    let output = process.output().map_err(|error| {
        format!("no se pudo ejecutar {}: {}", command.join(" "), error)
    })?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "{} rechazó {}: {}",
            command.join(" "),
            args.join(" "),
            first_line(&stderr)
        ));
    }
    Ok(output)
}

fn first_line(text: &str) -> &str {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("(sin salida)")
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        line.strip_prefix(key)
            .and_then(|rest| rest.strip_prefix(':'))
            .map(str::trim)
    })
}

fn required_field(text: &str, key: &str) -> Result<String, String> {
    field(text, key)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("rustc -vV no devolvió el campo obligatorio {}:", key))
}

fn parse_cargo_version(text: &str) -> Result<String, String> {
    let mut parts = text.split_whitespace();
    if parts.next() != Some("cargo") {
        return Err(format!("no se reconoció la salida de cargo --version: {}", first_line(text)));
    }
    let version = parts.next().unwrap_or_default();
    if version.is_empty() || !version.chars().any(|character| character.is_ascii_digit()) {
        return Err(format!("no se pudo identificar la versión de Cargo: {}", first_line(text)));
    }
    Ok(version.to_string())
}

fn validate_target(target: &str) -> Result<(), String> {
    if target.split('-').count() < 3
        || !target
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(format!("rustc devolvió un target triple inválido: {}", target));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrae_identidad_de_rustc_verbose() {
        let output = "rustc 1.85.0 (4d91de4e4 2025-02-17)\nbinary: rustc\nrelease: 1.85.0\ncommit-hash: 4d91de4e4a\nhost: x86_64-unknown-linux-gnu\n";
        assert_eq!(required_field(output, "release").unwrap(), "1.85.0");
        assert_eq!(required_field(output, "host").unwrap(), "x86_64-unknown-linux-gnu");
        assert_eq!(field(output, "commit-hash"), Some("4d91de4e4a"));
    }

    #[test]
    fn acepta_commit_hash_desconocido_como_opcional() {
        let output = "release: 1.85.0\nhost: x86_64-unknown-linux-gnu\ncommit-hash: unknown\n";
        assert_eq!(field(output, "commit-hash"), Some("unknown"));
        assert!(field(output, "commit-hash").is_some_and(|value| value == "unknown"));
    }

    #[test]
    fn valida_versiones_de_cargo_y_target() {
        assert_eq!(parse_cargo_version("cargo 1.85.0 (d73d2caf9 2024-12-31)").unwrap(), "1.85.0");
        assert!(parse_cargo_version("rustc 1.85.0").is_err());
        assert!(validate_target("x86_64-unknown-linux-gnu").is_ok());
        assert!(validate_target("linux").is_err());
    }
}
