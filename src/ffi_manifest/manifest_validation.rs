use super::interface_validation::{validate_interface, validate_link};
use super::*;

impl FfiManifest {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.schema_version != MANIFEST_SCHEMA_VERSION {
            return Err(format!(
                "versión de esquema FFI no soportada: {}; esta versión admite {}",
                self.schema_version, MANIFEST_SCHEMA_VERSION
            ));
        }

        require_text("library.name", &self.library.name)?;
        if let Some(module) = &self.library.module {
            require_text("library.module", module)?;
        }
        require_text("library.version", &self.library.version)?;
        if let Some(artifact) = &self.library.artifact {
            require_text("library.artifact", artifact)?;
        }
        validate_target(&self.target.triple)?;
        require_text("toolchain.compiler", &self.toolchain.compiler)?;
        validate_target(&self.toolchain.host)?;
        require_text("toolchain.version", &self.toolchain.version)?;
        require_text("abi.profile", &self.abi.profile)?;

        if self.abi.profile != "vega-c" {
            return Err("el perfil del ABI C debe ser vega-c".to_string());
        }
        if self.abi.version != Some(SUPPORTED_C_ABI_VERSION) {
            return Err(format!(
                "versión ABI C incompatible: {:?}; el compilador admite {}",
                self.abi.version, SUPPORTED_C_ABI_VERSION
            ));
        }
        if !matches!(self.toolchain.compiler.as_str(), "gcc" | "clang") {
            return Err(format!(
                "compilador C no reconocido en el manifiesto: {}",
                self.toolchain.compiler
            ));
        }

        validate_interface(&self.interface)?;
        validate_link(&self.link)?;

        if self.fingerprint.len() != 64
            || !self
                .fingerprint
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return Err(
                "fingerprint inválido: se requiere SHA-256 hexadecimal en minúsculas".into(),
            );
        }
        let expected = self.calculate_fingerprint()?;
        if self.fingerprint != expected {
            return Err(format!(
                "fingerprint FFI no coincide: el manifiesto fue modificado o está desactualizado (esperado {expected})"
            ));
        }

        Ok(())
    }

    pub(crate) fn verify_interface(&self, expected: &InterfaceDescriptor) -> Result<(), String> {
        self.validate()?;
        validate_interface(expected)?;
        if self.interface.symbols != expected.symbols {
            return Err(
                "interfaz FFI incompatible: símbolos, firmas, parámetros, ownership o retornos distintos"
                    .to_string(),
            );
        }
        if self.interface.types != expected.types {
            return Err(
                "interfaz FFI incompatible: tipos, representaciones, campos o destructores distintos"
                    .to_string(),
            );
        }
        Ok(())
    }

    pub(crate) fn verify_compatibility(
        &self,
        expected: CompatibilityRequest<'_>,
    ) -> Result<(), String> {
        self.validate()?;
        let mut mismatches = Vec::new();

        compare(
            &mut mismatches,
            "target",
            &self.target.triple,
            expected.target,
        );
        compare(
            &mut mismatches,
            "toolchain.compiler",
            &self.toolchain.compiler,
            expected.compiler,
        );
        compare(
            &mut mismatches,
            "toolchain.version",
            &self.toolchain.version,
            expected.compiler_version,
        );
        compare(
            &mut mismatches,
            "abi.profile",
            &self.abi.profile,
            expected.profile,
        );
        compare(
            &mut mismatches,
            "toolchain.host",
            &self.toolchain.host,
            expected.host,
        );
        if self.toolchain.options != expected.options {
            mismatches.push(format!(
                "toolchain.options: manifiesto {:?}, destino {:?}",
                self.toolchain.options, expected.options
            ));
        }

        if self.abi.version != expected.abi_version {
            mismatches.push(format!(
                "abi.version: manifiesto {:?}, destino esperado {:?}",
                self.abi.version, expected.abi_version
            ));
        }

        if mismatches.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "manifiesto FFI incompatible:\n- {}",
                mismatches.join("\n- ")
            ))
        }
    }
}

fn compare(mismatches: &mut Vec<String>, field: &str, actual: &str, expected: &str) {
    if actual != expected {
        mismatches.push(format!("{field}: manifiesto {actual}, destino {expected}"));
    }
}

pub(super) fn require_text(field: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        Err(format!("campo obligatorio vacío: {field}"))
    } else if value.chars().any(char::is_control) {
        Err(format!("el campo {field} contiene caracteres de control"))
    } else {
        Ok(())
    }
}

pub(super) fn require_optional_text(field: &str, value: Option<&str>) -> Result<(), String> {
    match value {
        Some(value) => require_text(field, value),
        None => Err(format!("falta el campo obligatorio {field}")),
    }
}

fn validate_target(triple: &str) -> Result<(), String> {
    require_text("target.triple", triple)?;
    if triple.split('-').count() < 3
        || !triple
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
    {
        return Err(format!("target triple inválido: {triple}"));
    }
    Ok(())
}
