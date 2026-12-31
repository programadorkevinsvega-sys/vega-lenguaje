use sha2::{Digest, Sha256};

use crate::ffi_toolchain::ResolvedCToolchain;

use super::*;

impl FfiManifest {
    pub(crate) fn parse_and_validate(json: &str) -> Result<Self, String> {
        let manifest: Self = serde_json::from_str(json)
            .map_err(|err| format!("JSON de manifiesto FFI inválido: {err}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Sella un borrador usando el toolchain C detectado en el entorno y la
    /// interfaz derivada directamente del AST del programa Vega.
    pub(crate) fn seal_c_json(
        json: &str,
        toolchain: &ResolvedCToolchain,
        interface: InterfaceDescriptor,
    ) -> Result<String, String> {
        let mut manifest: Self = serde_json::from_str(json)
            .map_err(|err| format!("JSON de manifiesto FFI inválido: {err}"))?;
        manifest.abi = AbiDescriptor {
            language: AbiLanguage::C,
            profile: "vega-c".into(),
            version: Some(SUPPORTED_C_ABI_VERSION),
        };
        manifest.target.triple = toolchain.target.clone();
        manifest.toolchain.compiler = toolchain.compiler.clone();
        manifest.toolchain.version = toolchain.version.clone();
        manifest.toolchain.host = toolchain.host.clone();
        manifest.toolchain.options = toolchain.abi_options.clone();
        manifest.interface = interface;
        manifest.refresh_fingerprint()?;
        manifest.validate()?;
        manifest.to_json_pretty()
    }

    pub(crate) fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|err| format!("no se pudo serializar el manifiesto FFI: {err}"))
    }

    /// Calcula SHA-256 sobre el manifiesto tipado con fingerprint vacío.
    /// El orden de campos está definido por las estructuras Rust y el orden
    /// de arrays es significativo.
    pub(crate) fn calculate_fingerprint(&self) -> Result<String, String> {
        let mut normalized = self.clone();
        normalized.fingerprint.clear();
        let bytes = serde_json::to_vec(&normalized)
            .map_err(|err| format!("no se pudo canonicalizar el manifiesto FFI: {err}"))?;
        let digest = Sha256::digest(bytes);
        Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub(crate) fn refresh_fingerprint(&mut self) -> Result<(), String> {
        self.fingerprint = self.calculate_fingerprint()?;
        Ok(())
    }
}
