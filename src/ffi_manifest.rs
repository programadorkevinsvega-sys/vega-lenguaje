//! Formato versionado y validación de manifiestos FFI multi-ABI.
//!
//! El fingerprint detecta cambios accidentales o incompatibles en los
//! metadatos; no es una firma de confianza ni autentica al proveedor.

use crate::ast::{ExternDecl, Field, Item, Mode, Program, TypeRef};
use crate::ffi_toolchain::ResolvedCToolchain;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const SUPPORTED_C_ABI_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AbiLanguage {
    C,
    Rust,
    #[serde(rename = "c++")]
    Cxx,
}

impl fmt::Display for AbiLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::C => "C",
            Self::Rust => "Rust",
            Self::Cxx => "C++",
        })
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LibraryKind {
    Static,
    Shared,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PanicStrategy {
    Unwind,
    Abort,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum TypeRepresentation {
    Opaque,
    Record,
    View,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ResourceOwnership {
    Owned,
    Borrowed,
    Trivial,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ParameterMode {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ReturnOwnership {
    Owned,
    Borrowed,
    Trivial,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SymbolKind {
    Function,
    Method,
    Destructor,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FfiManifest {
    pub schema_version: u32,
    pub library: LibraryIdentity,
    pub abi: AbiDescriptor,
    pub target: TargetDescriptor,
    pub toolchain: ToolchainDescriptor,
    pub interface: InterfaceDescriptor,
    pub link: LinkDescriptor,
    /// SHA-256 de la representación JSON tipada y determinista de los campos
    /// anteriores. No acredita al proveedor ni sustituye una firma digital.
    #[serde(default)]
    pub fingerprint: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryIdentity {
    pub name: String,
    /// Módulo Vega del bloque extern asociado; por defecto se usa name.
    #[serde(default)]
    pub module: Option<String>,
    pub version: String,
    pub kind: LibraryKind,
    pub artifact: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct AbiDescriptor {
    pub language: AbiLanguage,
    /// C: vega-c. Rust: rust-native. C++: itanium o msvc.
    pub profile: String,
    /// Solo ABI con versionado propio, como el ABI C de Vega.
    pub version: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TargetDescriptor {
    /// Target triple exacto, por ejemplo x86_64-unknown-linux-gnu.
    pub triple: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ToolchainDescriptor {
    /// Identificador: gcc, clang, rustc, g++, clang++ o msvc.
    pub compiler: String,
    /// Versión exacta relevante para compatibilidad binaria.
    pub version: String,
    pub host: String,
    /// Commit exacto del compilador, obligatorio para Rust y recomendado para C/C++.
    pub commit: Option<String>,
    /// Obligatorio para Rust.
    pub rust_edition: Option<String>,
    /// Obligatorio para Rust.
    pub panic_strategy: Option<PanicStrategy>,
    /// Obligatorio para C++.
    pub cpp_standard: Option<String>,
    /// Obligatorio para C++ (libstdc++, libc++ o MSVC STL).
    pub standard_library: Option<String>,
    /// Versión/ABI exacta de la biblioteca estándar.
    pub standard_library_version: Option<String>,
    /// Opciones que pueden afectar ABI, layout o unwinding. El orden importa.
    #[serde(default)]
    pub options: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct InterfaceDescriptor {
    /// El orden de declaraciones forma parte del fingerprint.
    pub symbols: Vec<SymbolDescriptor>,
    pub types: Vec<TypeDescriptor>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SymbolDescriptor {
    pub name: String,
    pub kind: SymbolKind,
    pub receiver: Option<ParameterDescriptor>,
    pub parameters: Vec<ParameterDescriptor>,
    pub return_type: Option<String>,
    pub return_ownership: ReturnOwnership,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ParameterDescriptor {
    pub name: String,
    pub ty: String,
    pub mode: ParameterMode,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TypeDescriptor {
    pub name: String,
    pub representation: TypeRepresentation,
    pub ownership: ResourceOwnership,
    pub destructor: Option<String>,
    #[serde(default)]
    pub fields: Vec<FieldDescriptor>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FieldDescriptor {
    pub name: String,
    pub ty: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LinkDescriptor {
    pub libraries: Vec<String>,
    pub search_paths: Vec<String>,
    /// Metadatos solamente. El verificador nunca ejecuta argumentos del JSON.
    pub arguments: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub struct CompatibilityRequest<'a> {
    pub target: &'a str,
    pub compiler: &'a str,
    pub compiler_version: &'a str,
    pub profile: &'a str,
    pub abi_version: Option<u32>,
    pub host: &'a str,
    pub commit: Option<&'a str>,
    pub rust_edition: Option<&'a str>,
    pub panic_strategy: Option<PanicStrategy>,
    pub cpp_standard: Option<&'a str>,
    pub standard_library: Option<&'a str>,
    pub standard_library_version: Option<&'a str>,
    pub options: &'a [String],
}

impl FfiManifest {
    pub fn parse_and_validate(json: &str) -> Result<Self, String> {
        let manifest: Self = serde_json::from_str(json)
            .map_err(|err| format!("JSON de manifiesto FFI inválido: {err}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// Sella un documento JSON inicial calculando el fingerprint y validándolo.
    /// El JSON de entrada puede omitir fingerprint o dejarlo vacío.
    pub fn seal_json(json: &str) -> Result<String, String> {
        let mut manifest: Self = serde_json::from_str(json)
            .map_err(|err| format!("JSON de manifiesto FFI inválido: {err}"))?;
        manifest.refresh_fingerprint()?;
        manifest.validate()?;
        manifest.to_json_pretty()
    }

    /// Sella un borrador usando el toolchain C detectado en el entorno y la
    /// interfaz derivada directamente del AST del programa Vega.
    pub fn seal_c_json(
        json: &str,
        toolchain: &ResolvedCToolchain,
        interface: InterfaceDescriptor,
    ) -> Result<String, String> {
        let mut manifest: Self = serde_json::from_str(json)
            .map_err(|err| format!("JSON de manifiesto FFI inválido: {err}"))?;
        if manifest.abi.language != AbiLanguage::C {
            return Err("por ahora solo se pueden sellar manifiestos ABI C v2".into());
        }
        manifest.abi = AbiDescriptor {
            language: AbiLanguage::C,
            profile: "vega-c".into(),
            version: Some(SUPPORTED_C_ABI_VERSION),
        };
        manifest.target.triple = toolchain.target.clone();
        manifest.toolchain.compiler = toolchain.compiler.clone();
        manifest.toolchain.version = toolchain.version.clone();
        manifest.toolchain.host = toolchain.host.clone();
        manifest.toolchain.commit = None;
        manifest.toolchain.rust_edition = None;
        manifest.toolchain.panic_strategy = None;
        manifest.toolchain.cpp_standard = None;
        manifest.toolchain.standard_library = None;
        manifest.toolchain.standard_library_version = None;
        manifest.toolchain.options = toolchain.abi_options.clone();
        manifest.interface = interface;
        manifest.refresh_fingerprint()?;
        manifest.validate()?;
        manifest.to_json_pretty()
    }

    pub fn to_json_pretty(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self)
            .map_err(|err| format!("no se pudo serializar el manifiesto FFI: {err}"))
    }

    /// Calcula SHA-256 sobre el manifiesto tipado con fingerprint vacío.
    /// El orden de campos está definido por las estructuras Rust y el orden
    /// de arrays es significativo.
    pub fn calculate_fingerprint(&self) -> Result<String, String> {
        let mut normalized = self.clone();
        normalized.fingerprint.clear();
        let bytes = serde_json::to_vec(&normalized)
            .map_err(|err| format!("no se pudo canonicalizar el manifiesto FFI: {err}"))?;
        let digest = Sha256::digest(bytes);
        Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
    }

    pub fn refresh_fingerprint(&mut self) -> Result<(), String> {
        self.fingerprint = self.calculate_fingerprint()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), String> {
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
        if let Some(commit) = &self.toolchain.commit {
            require_text("toolchain.commit", commit)?;
        }
        require_text("toolchain.version", &self.toolchain.version)?;
        require_text("abi.profile", &self.abi.profile)?;

        match self.abi.language {
            AbiLanguage::C => {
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
                if self.toolchain.rust_edition.is_some()
                    || self.toolchain.panic_strategy.is_some()
                    || self.toolchain.cpp_standard.is_some()
                    || self.toolchain.standard_library.is_some()
                    || self.toolchain.standard_library_version.is_some()
                {
                    return Err(
                        "el manifiesto C contiene metadatos exclusivos de Rust o C++".to_string(),
                    );
                }
            }
            AbiLanguage::Rust | AbiLanguage::Cxx => {
                return Err(
                    "los ABI Rust y C++ están reservados para una etapa futura; solo C v2 está habilitado"
                        .to_string(),
                );
            }
        }

        validate_interface(&self.interface)?;
        validate_link(&self.link)?;

        if self.fingerprint.len() != 64
            || !self
                .fingerprint
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        {
            return Err("fingerprint inválido: se requiere SHA-256 hexadecimal en minúsculas".into());
        }
        let expected = self.calculate_fingerprint()?;
        if self.fingerprint != expected {
            return Err(format!(
                "fingerprint FFI no coincide: el manifiesto fue modificado o está desactualizado (esperado {expected})"
            ));
        }

        Ok(())
    }

    pub fn verify_interface(&self, expected: &InterfaceDescriptor) -> Result<(), String> {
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

    pub fn verify_interface_json(&self, json: &str) -> Result<(), String> {
        let expected: InterfaceDescriptor = serde_json::from_str(json)
            .map_err(|err| format!("JSON de interfaz FFI inválido: {err}"))?;
        self.verify_interface(&expected)
    }

    pub fn verify_compatibility(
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
        compare_optional(
            &mut mismatches,
            "toolchain.commit",
            self.toolchain.commit.as_deref(),
            expected.commit,
        );
        compare_optional(
            &mut mismatches,
            "toolchain.rust_edition",
            self.toolchain.rust_edition.as_deref(),
            expected.rust_edition,
        );
        if self.toolchain.panic_strategy != expected.panic_strategy {
            mismatches.push(format!(
                "toolchain.panic_strategy: manifiesto {:?}, destino {:?}",
                self.toolchain.panic_strategy, expected.panic_strategy
            ));
        }
        compare_optional(
            &mut mismatches,
            "toolchain.cpp_standard",
            self.toolchain.cpp_standard.as_deref(),
            expected.cpp_standard,
        );
        compare_optional(
            &mut mismatches,
            "toolchain.standard_library",
            self.toolchain.standard_library.as_deref(),
            expected.standard_library,
        );
        compare_optional(
            &mut mismatches,
            "toolchain.standard_library_version",
            self.toolchain.standard_library_version.as_deref(),
            expected.standard_library_version,
        );
        if self.toolchain.options != expected.options {
            mismatches.push(format!(
                "toolchain.options: manifiesto {:?}, destino {:?}",
                self.toolchain.options, expected.options
            ));
        }

        match (self.abi.language, self.abi.version, expected.abi_version) {
            (AbiLanguage::C, Some(manifest_version), Some(expected_version))
                if manifest_version == expected_version => {}
            (AbiLanguage::C, manifest_version, expected_version) => mismatches.push(format!(
                "abi.version: manifiesto {:?}, destino esperado {:?}",
                manifest_version, expected_version
            )),
            (AbiLanguage::Rust | AbiLanguage::Cxx, None, None) => {}
            (AbiLanguage::Rust | AbiLanguage::Cxx, manifest_version, expected_version) => {
                mismatches.push(format!(
                    "abi.version: Rust/C++ no usan versión numérica estable (manifiesto {:?}, destino {:?})",
                    manifest_version, expected_version
                ));
            }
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

fn compare_optional(
    mismatches: &mut Vec<String>,
    field: &str,
    actual: Option<&str>,
    expected: Option<&str>,
) {
    if actual != expected {
        mismatches.push(format!(
            "{field}: manifiesto {:?}, destino {:?}",
            actual, expected
        ));
    }
}

fn require_text(field: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        Err(format!("campo obligatorio vacío: {field}"))
    } else if value.chars().any(char::is_control) {
        Err(format!("el campo {field} contiene caracteres de control"))
    } else {
        Ok(())
    }
}

fn require_optional_text(field: &str, value: Option<&str>) -> Result<(), String> {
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

fn validate_interface(interface: &InterfaceDescriptor) -> Result<(), String> {
    if interface.symbols.is_empty() && interface.types.is_empty() {
        return Err("la interfaz FFI no puede estar vacía".to_string());
    }

    let mut symbol_names = std::collections::HashSet::new();
    for symbol in &interface.symbols {
        require_text("interface.symbol.name", &symbol.name)?;
        if !symbol_names.insert(&symbol.name) {
            return Err(format!("símbolo FFI duplicado: {}", symbol.name));
        }

        match symbol.kind {
            SymbolKind::Function if symbol.receiver.is_some() => {
                return Err(format!(
                    "la función {} no puede declarar receiver",
                    symbol.name
                ));
            }
            SymbolKind::Method if symbol.receiver.is_none() => {
                return Err(format!(
                    "el método {} requiere receiver",
                    symbol.name
                ));
            }
            SymbolKind::Destructor => {
                let receiver = symbol.receiver.as_ref().ok_or_else(|| {
                    format!("el destructor {} requiere receiver", symbol.name)
                })?;
                if receiver.mode != ParameterMode::Own
                    || symbol.return_type.is_some()
                    || symbol.return_ownership != ReturnOwnership::Trivial
                    || !symbol.parameters.is_empty()
                {
                    return Err(format!(
                        "el destructor {} debe recibir receiver own, sin parámetros ni retorno",
                        symbol.name
                    ));
                }
            }
            _ => {}
        }

        if symbol.return_ownership != ReturnOwnership::Trivial
            && symbol.return_type.is_none()
        {
            return Err(format!(
                "el símbolo {} declara retorno propietario/prestado sin return_type",
                symbol.name
            ));
        }

        let mut parameters = std::collections::HashSet::new();
        if let Some(receiver) = &symbol.receiver {
            validate_parameter(receiver, &mut parameters, &symbol.name)?;
        }
        for parameter in &symbol.parameters {
            validate_parameter(parameter, &mut parameters, &symbol.name)?;
        }
    }

    let mut type_names = std::collections::HashSet::new();
    for ty in &interface.types {
        require_text("interface.type.name", &ty.name)?;
        if !type_names.insert(&ty.name) {
            return Err(format!("tipo FFI duplicado: {}", ty.name));
        }
        if ty.representation == TypeRepresentation::View
            && ty.ownership != ResourceOwnership::Borrowed
        {
            return Err(format!(
                "la vista {} debe tener ownership borrowed",
                ty.name
            ));
        }
        if ty.representation == TypeRepresentation::View && ty.destructor.is_some() {
            return Err(format!(
                "la vista {} no puede declarar destructor",
                ty.name
            ));
        }
        if ty.representation == TypeRepresentation::Opaque
            && ty.ownership == ResourceOwnership::Owned
        {
            require_optional_text(
                &format!("destructor de {}", ty.name),
                ty.destructor.as_deref(),
            )?;
        }
        if let Some(destructor) = &ty.destructor {
            require_text("interface.type.destructor", destructor)?;
        }
        let mut fields = std::collections::HashSet::new();
        for field in &ty.fields {
            require_text("interface.field.name", &field.name)?;
            require_text("interface.field.ty", &field.ty)?;
            if !fields.insert(&field.name) {
                return Err(format!(
                    "campo duplicado {} en tipo {}",
                    field.name, ty.name
                ));
            }
        }
        if ty.representation != TypeRepresentation::Record && !ty.fields.is_empty() {
            return Err(format!(
                "el tipo {} solo puede declarar fields si representation es record",
                ty.name
            ));
        }
    }
    Ok(())
}

fn validate_parameter(
    parameter: &ParameterDescriptor,
    seen: &mut std::collections::HashSet<String>,
    symbol: &str,
) -> Result<(), String> {
    require_text("parameter.name", &parameter.name)?;
    require_text("parameter.ty", &parameter.ty)?;
    if !seen.insert(parameter.name.clone()) {
        return Err(format!(
            "parámetro duplicado {} en símbolo {symbol}",
            parameter.name
        ));
    }
    Ok(())
}

fn validate_link(link: &LinkDescriptor) -> Result<(), String> {
    for (field, values) in [
        ("link.libraries", &link.libraries),
        ("link.search_paths", &link.search_paths),
        ("link.arguments", &link.arguments),
    ] {
        for value in values {
            require_text(field, value)?;
        }
    }
    Ok(())
}


/// Deriva la interfaz C verificable a partir del AST, sin duplicar firmas en
/// un segundo archivo JSON. La biblioteca se asocia a un único módulo extern.
pub fn interface_from_program(
    program: &Program,
    module: &str,
) -> Result<InterfaceDescriptor, String> {
    let externs: Vec<&ExternDecl> = program
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Extern(ex) if ex.module == module => Some(ex),
            _ => None,
        })
        .collect();
    if externs.len() != 1 {
        return Err(format!(
            "el programa debe contener exactamente un bloque extern para el módulo {module}; encontrados {}",
            externs.len()
        ));
    }
    if !program.items.iter().any(|item| {
        matches!(item, Item::Import(path) if path.join(".") == module)
    }) {
        return Err(format!(
            "el programa declara extern {module}, pero no contiene import {module}"
        ));
    }
    let external = externs[0];
    let mut symbols = Vec::new();
    let mut types = Vec::new();

    for external_type in &external.types {
        let full_name = format!("{module}.{}", external_type.name);
        if external_type.fields.is_empty() {
            let destructor = ffi_drop_symbol(&full_name);
            types.push(TypeDescriptor {
                name: full_name.clone(),
                representation: TypeRepresentation::Opaque,
                ownership: ResourceOwnership::Owned,
                destructor: Some(destructor.clone()),
                fields: Vec::new(),
            });
            symbols.push(SymbolDescriptor {
                name: destructor,
                kind: SymbolKind::Destructor,
                receiver: Some(ParameterDescriptor {
                    name: "self".into(),
                    ty: full_name,
                    mode: ParameterMode::Own,
                }),
                parameters: Vec::new(),
                return_type: None,
                return_ownership: ReturnOwnership::Trivial,
            });
        } else {
            let mut fields = Vec::new();
            for field in &external_type.fields {
                fields.push(FieldDescriptor {
                    name: field.name.clone(),
                    ty: type_ref_name(&field.ty),
                });
            }
            let ownership = if external_type.fields.iter().try_fold(
                false,
                |owned, field| {
                    if owned {
                        Ok(true)
                    } else {
                        type_has_resources(program, external, &field.ty, &mut Vec::new())
                    }
                },
            )? {
                ResourceOwnership::Owned
            } else {
                ResourceOwnership::Trivial
            };
            types.push(TypeDescriptor {
                name: full_name,
                representation: TypeRepresentation::Record,
                ownership,
                destructor: None,
                fields,
            });
        }
    }

    for function in &external.functions {
        if function.is_async {
            return Err(format!(
                "no se puede verificar el manifiesto C de {module}: {} es async y el ABI C v2 es síncrono",
                function.name
            ));
        }
        if !function.generics.is_empty() {
            return Err(format!(
                "no se puede derivar todavía una interfaz C estable para la función genérica {module}.{}; sus símbolos dependen de las especializaciones concretas",
                function.name
            ));
        }
        let receiver = function.params.iter().find(|parameter| parameter.name == "self");
        let receiver_descriptor = match receiver {
            Some(parameter) => Some(parameter_descriptor(parameter)?),
            None => None,
        };
        let mut parameters = Vec::new();
        for parameter in function.params.iter().filter(|parameter| parameter.name != "self") {
            parameters.push(parameter_descriptor(parameter)?);
        }
        let receiver_type = receiver.and_then(|parameter| parameter.ty.as_ref());
        let symbol = ffi_symbol(
            module,
            receiver_type.map(|ty| ty.name.as_str()),
            &function.name,
        );
        let return_type = function
            .ret
            .as_ref()
            .ok_or_else(|| format!("la función externa {}.{} no declara retorno", module, function.name))?;
        let return_ownership = if function.from.is_some() {
            let from = function.from.as_deref().unwrap_or_default();
            if !function.params.iter().any(|parameter| parameter.name == from) {
                return Err(format!(
                    "el retorno prestado de {}.{} depende del parámetro inexistente {from}",
                    module, function.name
                ));
            }
            ReturnOwnership::Borrowed
        } else if type_has_resources(program, external, return_type, &mut Vec::new())? {
            ReturnOwnership::Owned
        } else {
            ReturnOwnership::Trivial
        };
        symbols.push(SymbolDescriptor {
            name: symbol,
            kind: if receiver_descriptor.is_some() {
                SymbolKind::Method
            } else {
                SymbolKind::Function
            },
            receiver: receiver_descriptor,
            parameters,
            return_type: Some(type_ref_name(return_type)),
            return_ownership,
        });
    }

    symbols.sort_by(|left, right| left.name.cmp(&right.name));
    types.sort_by(|left, right| left.name.cmp(&right.name));
    let interface = InterfaceDescriptor { symbols, types };
    validate_interface(&interface)?;
    Ok(interface)
}

fn parameter_descriptor(parameter: &crate::ast::Param) -> Result<ParameterDescriptor, String> {
    let ty = parameter.ty.as_ref().ok_or_else(|| {
        format!("el parámetro externo {} no declara tipo", parameter.name)
    })?;
    Ok(ParameterDescriptor {
        name: parameter.name.clone(),
        ty: type_ref_name(ty),
        mode: match parameter.mode {
            Mode::Read => ParameterMode::Read,
            Mode::Mut => ParameterMode::Mut,
            Mode::Own => ParameterMode::Own,
        },
    })
}

fn type_ref_name(ty: &TypeRef) -> String {
    if ty.args.is_empty() {
        ty.name.clone()
    } else {
        let arguments = ty.args.iter().map(type_ref_name).collect::<Vec<_>>().join(",");
        format!("{}[{}]", ty.name, arguments)
    }
}

fn c_ident(name: &str) -> String {
    let mut output = String::new();
    for (index, character) in name.chars().enumerate() {
        if character.is_ascii_alphanumeric() || character == '_' {
            if index == 0 && character.is_ascii_digit() {
                output.push('_');
            }
            output.push(character);
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        "_".to_string()
    } else {
        output
    }
}

fn ffi_symbol(module: &str, receiver: Option<&str>, name: &str) -> String {
    match receiver {
        Some(receiver) => {
            let simple = receiver.rsplit('.').next().unwrap_or(receiver);
            format!("vega_{}_{}_{}", c_ident(module), c_ident(simple), c_ident(name))
        }
        None => format!("vega_{}_{}", c_ident(module), c_ident(name)),
    }
}

fn ffi_drop_symbol(qualified_type: &str) -> String {
    let (module, name) = qualified_type
        .split_once('.')
        .unwrap_or(("", qualified_type));
    format!("vega_{}_{}_drop", c_ident(module), c_ident(name))
}

fn type_has_resources(
    program: &Program,
    external: &ExternDecl,
    ty: &TypeRef,
    stack: &mut Vec<String>,
) -> Result<bool, String> {
    match (ty.name.as_str(), ty.args.len()) {
        ("Int" | "Float" | "Bool" | "Unit", 0) => Ok(false),
        ("String" | "str" | "Error", 0) => Ok(true),
        ("List", 1) | ("Map", 2) => Ok(true),
        ("Option", 1) => type_has_resources(program, external, &ty.args[0], stack),
        ("Result", 2) => Ok(
            type_has_resources(program, external, &ty.args[0], stack)?
                || type_has_resources(program, external, &ty.args[1], stack)?,
        ),
        (name, _) if ty.args.is_empty() => {
            let key = name.to_string();
            if stack.contains(&key) {
                return Err(format!("tipo recursivo no verificable en manifiesto FFI: {key}"));
            }
            stack.push(key.clone());

            let external_type = external
                .types
                .iter()
                .find(|candidate| candidate.name == name || format!("{}.{}", external.module, candidate.name) == name);
            let result = if let Some(external_type) = external_type {
                if external_type.fields.is_empty() {
                    Ok(true)
                } else {
                    fields_have_resources(program, external, &external_type.fields, stack)
                }
            } else if let Some(structure) = program.items.iter().find_map(|item| match item {
                Item::Struct(structure) if structure.name == name => Some(structure),
                _ => None,
            }) {
                fields_have_resources(program, external, &structure.fields, stack)
            } else if let Some(enumeration) = program.items.iter().find_map(|item| match item {
                Item::Enum(enumeration) if enumeration.name == name => Some(enumeration),
                _ => None,
            }) {
                let mut owned = false;
                for variant in &enumeration.variants {
                    for field in &variant.fields {
                        if type_has_resources(program, external, &field.ty, stack)? {
                            owned = true;
                            break;
                        }
                    }
                    if owned {
                        break;
                    }
                }
                Ok(owned)
            } else {
                Err(format!(
                    "tipo {name} no se puede resolver al derivar ownership del manifiesto FFI"
                ))
            };
            stack.pop();
            result
        }
        _ => Err(format!(
            "tipo genérico o aridad no soportada en contrato FFI: {}",
            type_ref_name(ty)
        )),
    }
}

fn fields_have_resources(
    program: &Program,
    external: &ExternDecl,
    fields: &[Field],
    stack: &mut Vec<String>,
) -> Result<bool, String> {
    for field in fields {
        if type_has_resources(program, external, &field.ty, stack)? {
            return Ok(true);
        }
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c_manifest() -> FfiManifest {
        let mut manifest = FfiManifest {
            schema_version: MANIFEST_SCHEMA_VERSION,
            library: LibraryIdentity {
                name: "mathkit".into(),
                module: Some("mathkit".into()),
                version: "1.4.0".into(),
                kind: LibraryKind::Static,
                artifact: Some("libmathkit.a".into()),
            },
            abi: AbiDescriptor {
                language: AbiLanguage::C,
                profile: "vega-c".into(),
                version: Some(SUPPORTED_C_ABI_VERSION),
            },
            target: TargetDescriptor {
                triple: "x86_64-unknown-linux-gnu".into(),
            },
            toolchain: ToolchainDescriptor {
                compiler: "gcc".into(),
                version: "13.2.0".into(),
                host: "x86_64-unknown-linux-gnu".into(),
                commit: None,
                rust_edition: None,
                panic_strategy: None,
                cpp_standard: None,
                standard_library: None,
                standard_library_version: None,
                options: vec!["-O2".into()],
            },
            interface: InterfaceDescriptor {
                symbols: vec![SymbolDescriptor {
                    name: "mathkit_add".into(),
                    kind: SymbolKind::Function,
                    receiver: None,
                    parameters: vec![
                        ParameterDescriptor {
                            name: "a".into(),
                            ty: "Int".into(),
                            mode: ParameterMode::Read,
                        },
                        ParameterDescriptor {
                            name: "b".into(),
                            ty: "Int".into(),
                            mode: ParameterMode::Read,
                        },
                    ],
                    return_type: Some("Int".into()),
                    return_ownership: ReturnOwnership::Trivial,
                }],
                types: vec![],
            },
            link: LinkDescriptor {
                libraries: vec!["mathkit".into()],
                search_paths: vec!["/opt/lib".into()],
                arguments: vec!["-lm".into()],
            },
            fingerprint: String::new(),
        };
        manifest.refresh_fingerprint().unwrap();
        manifest
    }

    fn rust_manifest() -> FfiManifest {
        let mut manifest = c_manifest();
        manifest.abi = AbiDescriptor {
            language: AbiLanguage::Rust,
            profile: "rust-native".into(),
            version: None,
        };
        manifest.toolchain.compiler = "rustc".into();
        manifest.toolchain.version = "1.85.0".into();
        manifest.toolchain.commit = Some("rustc-commit-abc123".into());
        manifest.toolchain.rust_edition = Some("2021".into());
        manifest.toolchain.panic_strategy = Some(PanicStrategy::Unwind);
        manifest.toolchain.cpp_standard = None;
        manifest.toolchain.standard_library = None;
        manifest.toolchain.standard_library_version = None;
        manifest.refresh_fingerprint().unwrap();
        manifest
    }

    fn cpp_manifest() -> FfiManifest {
        let mut manifest = c_manifest();
        manifest.abi = AbiDescriptor {
            language: AbiLanguage::Cxx,
            profile: "itanium".into(),
            version: None,
        };
        manifest.toolchain.compiler = "clang++".into();
        manifest.toolchain.version = "18.1.0".into();
        manifest.toolchain.cpp_standard = Some("c++20".into());
        manifest.toolchain.standard_library = Some("libc++".into());
        manifest.toolchain.standard_library_version = Some("18.1.0".into());
        manifest.refresh_fingerprint().unwrap();
        manifest
    }

    #[test]
    fn acepta_manifest_c_v2_y_verifica_contexto() {
        let manifest = c_manifest();
        assert!(manifest.validate().is_ok());
        assert!(manifest
            .verify_compatibility(CompatibilityRequest {
                target: "x86_64-unknown-linux-gnu",
                compiler: "gcc",
                compiler_version: "13.2.0",
                profile: "vega-c",
                abi_version: Some(2),
                host: "x86_64-unknown-linux-gnu",
                commit: None,
                rust_edition: None,
                panic_strategy: None,
                cpp_standard: None,
                standard_library: None,
                standard_library_version: None,
                options: &["-O2".into()],
            })
            .is_ok());
    }

    #[test]
    fn rechaza_abi_c_no_soportado() {
        let mut manifest = c_manifest();
        manifest.abi.version = Some(1);
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().unwrap_err().contains("ABI C incompatible"));
    }

    #[test]
    fn rechaza_fingerprint_modificado() {
        let mut manifest = c_manifest();
        manifest.library.version = "1.4.1".into();
        assert!(manifest.validate().unwrap_err().contains("fingerprint FFI no coincide"));
    }

    #[test]
    fn rechaza_esquema_desconocido_y_campos_no_reconocidos() {
        let manifest = c_manifest();
        let mut value: serde_json::Value =
            serde_json::from_str(&manifest.to_json_pretty().unwrap()).unwrap();
        value["schema_version"] = serde_json::json!(99);
        let parsed = FfiManifest::parse_and_validate(&value.to_string()).unwrap_err();
        assert!(parsed.contains("esquema FFI no soportada"));

        value["schema_version"] = serde_json::json!(1);
        value["surprise"] = serde_json::json!(true);
        assert!(FfiManifest::parse_and_validate(&value.to_string())
            .unwrap_err()
            .contains("unknown field"));
    }

    #[test]
    fn rechaza_campos_abi_incompatibles() {
        let mut manifest = c_manifest();
        manifest.target.triple = "aarch64-unknown-linux-gnu".into();
        manifest.refresh_fingerprint().unwrap();
        let error = manifest
            .verify_compatibility(CompatibilityRequest {
                target: "x86_64-unknown-linux-gnu",
                host: "x86_64-unknown-linux-gnu",
                compiler: "gcc",
                compiler_version: "13.2.0",
                commit: None,
                profile: "vega-c",
                abi_version: Some(2),
                rust_edition: None,
                panic_strategy: None,
                cpp_standard: None,
                standard_library: None,
                standard_library_version: None,
                options: &["-O2".into()],
            })
            .unwrap_err();
        assert!(error.contains("target"));
    }

    #[test]
    fn rechaza_abi_rust_hasta_implementar_su_backend() {
        let manifest = rust_manifest();
        assert!(manifest.validate().unwrap_err().contains("etapa futura"));
    }

    #[test]
    fn rechaza_abi_cpp_hasta_implementar_su_backend() {
        let manifest = cpp_manifest();
        assert!(manifest.validate().unwrap_err().contains("etapa futura"));
    }

    #[test]
    fn requiere_destructor_para_recurso_opaco_propietario() {
        let mut manifest = c_manifest();
        manifest.interface.types.push(TypeDescriptor {
            name: "Connection".into(),
            representation: TypeRepresentation::Opaque,
            ownership: ResourceOwnership::Owned,
            destructor: None,
            fields: vec![],
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().unwrap_err().contains("destructor"));
    }

    #[test]
    fn destructor_debe_consumir_el_receptor() {
        let mut manifest = c_manifest();
        manifest.interface.symbols.push(SymbolDescriptor {
            name: "destroy".into(),
            kind: SymbolKind::Destructor,
            receiver: Some(ParameterDescriptor {
                name: "self".into(),
                ty: "Connection".into(),
                mode: ParameterMode::Read,
            }),
            parameters: vec![],
            return_type: None,
            return_ownership: ReturnOwnership::Trivial,
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().unwrap_err().contains("receiver own"));
    }

    #[test]
    fn sella_borrador_json_y_permite_roundtrip() {
        let mut draft = c_manifest();
        draft.fingerprint.clear();
        let json = serde_json::to_string_pretty(&draft).unwrap();
        let sealed = FfiManifest::seal_json(&json).unwrap();
        let parsed = FfiManifest::parse_and_validate(&sealed).unwrap();
        assert_eq!(parsed.fingerprint.len(), 64);
        assert!(parsed.validate().is_ok());
    }

    #[test]
    fn verifica_opciones_de_compilacion_y_host_exactos() {
        let manifest = c_manifest();
        let error = manifest
            .verify_compatibility(CompatibilityRequest {
                target: "x86_64-unknown-linux-gnu",
                host: "aarch64-unknown-linux-gnu",
                compiler: "gcc",
                compiler_version: "13.2.0",
                commit: None,
                profile: "vega-c",
                abi_version: Some(2),
                rust_edition: None,
                panic_strategy: None,
                cpp_standard: None,
                standard_library: None,
                standard_library_version: None,
                options: &["-O3".into()],
            })
            .unwrap_err();
        assert!(error.contains("toolchain.host"));
        assert!(error.contains("toolchain.options"));
    }

    #[test]
    fn verifica_estrategia_panic_de_rust() {
        let manifest = rust_manifest();
        let error = manifest
            .verify_compatibility(CompatibilityRequest {
                target: "x86_64-unknown-linux-gnu",
                host: "x86_64-unknown-linux-gnu",
                compiler: "rustc",
                compiler_version: "1.85.0",
                commit: Some("rustc-commit-abc123"),
                profile: "rust-native",
                abi_version: None,
                rust_edition: Some("2021"),
                panic_strategy: Some(PanicStrategy::Abort),
                cpp_standard: None,
                standard_library: None,
                standard_library_version: None,
                options: &["-O2".into()],
            })
            .unwrap_err();
        assert!(error.contains("panic_strategy"));
    }

    #[test]
    fn verifica_biblioteca_estandar_cpp() {
        let manifest = cpp_manifest();
        assert!(manifest.validate().is_ok());
        let error = manifest
            .verify_compatibility(CompatibilityRequest {
                target: "x86_64-unknown-linux-gnu",
                host: "x86_64-unknown-linux-gnu",
                compiler: "clang++",
                compiler_version: "18.1.0",
                commit: None,
                profile: "itanium",
                abi_version: None,
                rust_edition: None,
                panic_strategy: None,
                cpp_standard: Some("c++20"),
                standard_library: Some("libstdc++"),
                standard_library_version: Some("13.2.0"),
                options: &["-O2".into()],
            })
            .unwrap_err();
        assert!(error.contains("standard_library"));
    }

    #[test]
    fn rechaza_vista_con_ownership_propietario() {
        let mut manifest = c_manifest();
        manifest.interface.types.push(TypeDescriptor {
            name: "StringView".into(),
            representation: TypeRepresentation::View,
            ownership: ResourceOwnership::Owned,
            destructor: None,
            fields: vec![],
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().unwrap_err().contains("ownership borrowed"));
    }

    #[test]
    fn parsea_y_rechaza_triple_invalido() {
        let mut manifest = c_manifest();
        manifest.target.triple = "linux".into();
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().unwrap_err().contains("target triple inválido"));
    }

    #[test]
    fn admite_metodos_records_y_bibliotecas_compartidas() {
        let mut manifest = c_manifest();
        manifest.library.kind = LibraryKind::Shared;
        manifest.interface.types.push(TypeDescriptor {
            name: "Counter".into(),
            representation: TypeRepresentation::Record,
            ownership: ResourceOwnership::Trivial,
            destructor: None,
            fields: vec![FieldDescriptor {
                name: "value".into(),
                ty: "Int".into(),
            }],
        });
        manifest.interface.symbols.push(SymbolDescriptor {
            name: "counter_update".into(),
            kind: SymbolKind::Method,
            receiver: Some(ParameterDescriptor {
                name: "self".into(),
                ty: "Counter".into(),
                mode: ParameterMode::Mut,
            }),
            parameters: vec![ParameterDescriptor {
                name: "replacement".into(),
                ty: "Counter".into(),
                mode: ParameterMode::Own,
            }],
            return_type: Some("Counter".into()),
            return_ownership: ReturnOwnership::Owned,
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().is_ok());
    }

    #[test]
    fn los_retornos_prestados_y_propietarios_exigen_tipo() {
        for ownership in [ReturnOwnership::Owned, ReturnOwnership::Borrowed] {
            let mut manifest = c_manifest();
            manifest.interface.symbols[0].return_type = None;
            manifest.interface.symbols[0].return_ownership = ownership;
            manifest.refresh_fingerprint().unwrap();
            assert!(manifest
                .validate()
                .unwrap_err()
                .contains("sin return_type"));
        }
    }

    #[test]
    fn admite_recurso_opaco_prestado_sin_destructor() {
        let mut manifest = c_manifest();
        manifest.interface.types.push(TypeDescriptor {
            name: "BorrowedHandle".into(),
            representation: TypeRepresentation::Opaque,
            ownership: ResourceOwnership::Borrowed,
            destructor: None,
            fields: vec![],
        });
        manifest.refresh_fingerprint().unwrap();
        assert!(manifest.validate().is_ok());
    }

    #[test]
    fn deriva_interfaz_c_directamente_del_ast() {
        let source = r#"
import mathkit

extern mathkit:
    type Counter
    type Point:
        x: Int
        label: String
    fn add(a: Int, b: Int) -> Int
    fn value(self: read mathkit.Counter) -> Int
    fn set(self: mut mathkit.Counter, value: Int) -> Unit
    fn consume(self: own mathkit.Counter) -> Unit
    fn title(text: String) -> str from text
"#;
        // El ejemplo de este test no necesita una función de aplicación.
        let tokens = crate::lexer::Lexer::new(source).tokenize().unwrap();
        let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
        let interface = interface_from_program(&program, "mathkit").unwrap();
        assert!(interface.symbols.iter().any(|symbol| symbol.name == "vega_mathkit_add"));
        assert!(interface.symbols.iter().any(|symbol| symbol.name == "vega_mathkit_Counter_drop"));
        assert!(interface.types.iter().any(|ty| {
            ty.name == "mathkit.Point" && ty.ownership == ResourceOwnership::Owned
        }));
    }

    #[test]
    fn rechaza_declaraciones_genericas_para_manifiestos_hasta_resolver_especializaciones() {
        let source = r#"
import mathkit

extern mathkit:
    fn convert[T](value: T) -> T
"#;
        let tokens = crate::lexer::Lexer::new(source).tokenize().unwrap();
        let program = crate::parser::Parser::new(tokens).parse_program().unwrap();
        assert!(interface_from_program(&program, "mathkit")
            .unwrap_err()
            .contains("función genérica"));
    }

    #[test]
    fn verifica_contrato_de_interfaz_exactamente() {
        let manifest = c_manifest();
        let json = serde_json::to_string(&manifest.interface).unwrap();
        assert!(manifest.verify_interface_json(&json).is_ok());

        let mut expected = manifest.interface.clone();
        expected.symbols[0].parameters[0].mode = ParameterMode::Own;
        assert!(manifest
            .verify_interface(&expected)
            .unwrap_err()
            .contains("firmas"));
    }

    #[test]
    fn rechaza_tipos_y_destructores_distintos_en_interfaz() {
        let mut manifest = c_manifest();
        manifest.interface.types.push(TypeDescriptor {
            name: "Session".into(),
            representation: TypeRepresentation::Opaque,
            ownership: ResourceOwnership::Owned,
            destructor: Some("session_drop".into()),
            fields: vec![],
        });
        manifest.refresh_fingerprint().unwrap();

        let mut expected = manifest.interface.clone();
        expected.types[0].destructor = Some("other_drop".into());
        assert!(manifest
            .verify_interface(&expected)
            .unwrap_err()
            .contains("destructores"));
    }
}
