//! Resolución del toolchain C real usado por Vega.
//!
//! Solo se habilitan GCC y Clang en esta primera etapa del manifiesto C.
//! El target se obtiene del propio driver C (-dumpmachine), no del JSON.

use std::env;
use std::process::{Command, Output};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ResolvedCToolchain {
    command: Vec<String>,
    pub(crate) compiler: String,
    pub(crate) version: String,
    pub(crate) target: String,
    pub(crate) host: String,
    /// Opciones ABI declaradas para el proceso de build.
    pub(crate) abi_options: Vec<String>,
}

impl ResolvedCToolchain {
    pub(crate) fn command(&self) -> Command {
        let mut command = Command::new(&self.command[0]);
        command.args(&self.command[1..]);
        command
    }

    pub(crate) fn compatibility_options(&self) -> &[String] {
        &self.abi_options
    }
}

pub(crate) fn resolve_c_toolchain(
    override_command: Option<&str>,
) -> Result<ResolvedCToolchain, String> {
    let command_text = match override_command {
        Some(value) if !value.trim().is_empty() => value.to_string(),
        Some(_) => return Err("el argumento --cc no puede estar vacío".into()),
        None => env::var("CC").unwrap_or_else(|_| "cc".to_string()),
    };
    let command: Vec<String> = command_text
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if command.is_empty() {
        return Err("no se pudo resolver el ejecutable C desde CC/--cc".into());
    }

    let version_output = run(&command, &["--version"])?;
    let verbose_output = run(&command, &["-v", "-fsyntax-only", "/dev/null"])?;
    let mut diagnostic = String::from_utf8_lossy(&version_output.stdout).into_owned();
    diagnostic.push_str(&String::from_utf8_lossy(&version_output.stderr));
    diagnostic.push_str(&String::from_utf8_lossy(&verbose_output.stdout));
    diagnostic.push_str(&String::from_utf8_lossy(&verbose_output.stderr));

    let lower = diagnostic.to_ascii_lowercase();
    let (compiler, version) = if lower.contains("clang version") {
        (
            "clang".to_string(),
            parse_version_after(&diagnostic, "clang version")?,
        )
    } else if lower.contains("gcc version") || lower.contains("free software foundation") {
        let version = match parse_version_after(&diagnostic, "gcc version") {
            Ok(version) => version,
            Err(_) => parse_last_version(&diagnostic)?,
        };
        ("gcc".to_string(), version)
    } else {
        return Err(format!(
            "toolchain C no soportado: solo GCC y Clang están habilitados; CC devolvió: {}",
            first_line(&diagnostic)
        ));
    };

    let target_output = run(&command, &["-dumpmachine"])?;
    let target = String::from_utf8_lossy(&target_output.stdout)
        .trim()
        .to_string();
    validate_target(&target)?;

    let host = host_triple()?;
    let abi_options = match env::var("VEGA_C_ABI_OPTIONS") {
        Ok(value) => {
            let options = value
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>();
            validate_abi_options(&options)?;
            options
        }
        Err(env::VarError::NotPresent) => Vec::new(),
        Err(err) => return Err(format!("no se pudo leer VEGA_C_ABI_OPTIONS: {err}")),
    };

    Ok(ResolvedCToolchain {
        command,
        compiler,
        version,
        target,
        host,
        abi_options,
    })
}

fn run(command: &[String], args: &[&str]) -> Result<Output, String> {
    let mut process = Command::new(&command[0]);
    process.args(&command[1..]).args(args);
    let output = process.output().map_err(|err| {
        format!(
            "no se pudo ejecutar el compilador C {}: {err}",
            command.join(" ")
        )
    })?;
    if !output.status.success() {
        return Err(format!(
            "el compilador C {} rechazó {}: {}",
            command.join(" "),
            args.join(" "),
            first_line(&String::from_utf8_lossy(&output.stderr))
        ));
    }
    Ok(output)
}

fn first_line(text: &str) -> &str {
    text.lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("(sin salida)")
}

fn parse_version_after(text: &str, marker: &str) -> Result<String, String> {
    let lower = text.to_ascii_lowercase();
    let position = lower
        .find(marker)
        .ok_or_else(|| format!("no se encontró {marker} en la versión del compilador C"))?;
    let rest = text[position + marker.len()..].trim_start();
    let version = rest
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '.' && ch != '-');
    if version.is_empty() || !version.chars().any(|ch| ch.is_ascii_digit()) {
        return Err(format!(
            "no se pudo interpretar la versión del compilador: {rest}"
        ));
    }
    Ok(version.to_string())
}

fn parse_last_version(text: &str) -> Result<String, String> {
    text.split_whitespace()
        .rev()
        .map(|token| {
            token.trim_matches(|ch: char| !ch.is_ascii_alphanumeric() && ch != '.' && ch != '-')
        })
        .find(|token| token.contains('.') && token.chars().any(|ch| ch.is_ascii_digit()))
        .map(str::to_string)
        .ok_or_else(|| "no se pudo identificar la versión exacta de GCC/Clang".to_string())
}

fn validate_target(target: &str) -> Result<(), String> {
    if target.split('-').count() < 3
        || !target
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(format!(
            "el compilador devolvió un target triple inválido: {target}"
        ));
    }
    Ok(())
}

fn host_triple() -> Result<String, String> {
    let arch = match env::consts::ARCH {
        "x86" => "i686",
        "x86_64" => "x86_64",
        "aarch64" => "aarch64",
        "arm" => "arm",
        "riscv64" => "riscv64",
        "powerpc64" => "powerpc64",
        other => {
            return Err(format!(
                "arquitectura host no reconocida para ABI C: {other}"
            ))
        }
    };
    let triple = match env::consts::OS {
        "linux" => {
            if cfg!(target_env = "musl") {
                format!("{arch}-unknown-linux-musl")
            } else {
                format!("{arch}-unknown-linux-gnu")
            }
        }
        "macos" => format!("{arch}-apple-darwin"),
        "windows" => {
            if cfg!(target_env = "gnu") {
                format!("{arch}-pc-windows-gnu")
            } else {
                format!("{arch}-pc-windows-msvc")
            }
        }
        "freebsd" => format!("{arch}-unknown-freebsd"),
        other => return Err(format!("sistema host no reconocido para ABI C: {other}")),
    };
    Ok(triple)
}

fn validate_abi_options(options: &[String]) -> Result<(), String> {
    for option in options {
        if option.trim().is_empty()
            || option == "-o"
            || option == "-c"
            || option == "-E"
            || option == "-S"
            || option.starts_with("-o")
            || option.starts_with("-L")
            || option.starts_with("-l")
        {
            return Err(format!(
                "opción no permitida en VEGA_C_ABI_OPTIONS: {option}"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_version_de_gcc_y_clang() {
        assert_eq!(
            parse_version_after("gcc version 13.2.0 (Debian)", "gcc version").unwrap(),
            "13.2.0"
        );
        assert_eq!(
            parse_version_after("Ubuntu clang version 18.1.8", "clang version").unwrap(),
            "18.1.8"
        );
    }

    #[test]
    fn reconoce_targets_y_rechaza_valores_no_triple() {
        assert!(validate_target("x86_64-linux-gnu").is_ok());
        assert!(validate_target("x86_64-unknown-linux-gnu").is_ok());
        assert!(validate_target("linux").is_err());
    }

    #[test]
    fn bloquea_opciones_de_linker_y_salida_en_perfil_abi() {
        assert!(validate_abi_options(&["-fshort-enums".into()]).is_ok());
        assert!(validate_abi_options(&["-o".into(), "program".into()]).is_err());
        assert!(validate_abi_options(&["-L/tmp/lib".into()]).is_err());
    }
}
