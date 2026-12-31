use serde::{Deserialize, Serialize};
use std::fmt;

pub(crate) const MANIFEST_SCHEMA_VERSION: u32 = 1;
pub(crate) const SUPPORTED_C_ABI_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AbiLanguage {
    C,
}

impl fmt::Display for AbiLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("C")
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum LibraryKind {
    Static,
    Shared,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum TypeRepresentation {
    Opaque,
    Record,
    View,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ResourceOwnership {
    Owned,
    Borrowed,
    Trivial,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ParameterMode {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum ReturnOwnership {
    Owned,
    Borrowed,
    Trivial,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum SymbolKind {
    Function,
    Method,
    Destructor,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FfiManifest {
    pub(crate) schema_version: u32,
    pub(crate) library: LibraryIdentity,
    pub(crate) abi: AbiDescriptor,
    pub(crate) target: TargetDescriptor,
    pub(crate) toolchain: ToolchainDescriptor,
    pub(crate) interface: InterfaceDescriptor,
    pub(crate) link: LinkDescriptor,
    /// SHA-256 de la representación JSON tipada y determinista de los campos
    /// anteriores. No acredita al proveedor ni sustituye una firma digital.
    #[serde(default)]
    pub(crate) fingerprint: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LibraryIdentity {
    pub(crate) name: String,
    /// Módulo Vega del bloque extern asociado; por defecto se usa name.
    #[serde(default)]
    pub(crate) module: Option<String>,
    pub(crate) version: String,
    pub(crate) kind: LibraryKind,
    pub(crate) artifact: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AbiDescriptor {
    pub(crate) language: AbiLanguage,
    /// Perfil del ABI C implementado por Vega: vega-c.
    pub(crate) profile: String,
    /// Solo ABI con versionado propio, como el ABI C de Vega.
    pub(crate) version: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TargetDescriptor {
    /// Target triple exacto, por ejemplo x86_64-unknown-linux-gnu.
    pub(crate) triple: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ToolchainDescriptor {
    /// Identificador del compilador C activo: gcc o clang.
    pub(crate) compiler: String,
    /// Versión exacta del compilador C.
    pub(crate) version: String,
    pub(crate) host: String,
    /// Opciones que pueden afectar al ABI o al layout. El orden importa.
    #[serde(default)]
    pub(crate) options: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct InterfaceDescriptor {
    /// El orden de declaraciones forma parte del fingerprint.
    pub(crate) symbols: Vec<SymbolDescriptor>,
    pub(crate) types: Vec<TypeDescriptor>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SymbolDescriptor {
    pub(crate) name: String,
    pub(crate) kind: SymbolKind,
    pub(crate) receiver: Option<ParameterDescriptor>,
    pub(crate) parameters: Vec<ParameterDescriptor>,
    pub(crate) return_type: Option<String>,
    pub(crate) return_ownership: ReturnOwnership,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ParameterDescriptor {
    pub(crate) name: String,
    pub(crate) ty: String,
    pub(crate) mode: ParameterMode,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TypeDescriptor {
    pub(crate) name: String,
    pub(crate) representation: TypeRepresentation,
    pub(crate) ownership: ResourceOwnership,
    pub(crate) destructor: Option<String>,
    #[serde(default)]
    pub(crate) fields: Vec<FieldDescriptor>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct FieldDescriptor {
    pub(crate) name: String,
    pub(crate) ty: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LinkDescriptor {
    pub(crate) libraries: Vec<String>,
    pub(crate) search_paths: Vec<String>,
    /// Metadatos solamente. El verificador nunca ejecuta argumentos del JSON.
    pub(crate) arguments: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CompatibilityRequest<'a> {
    pub(crate) target: &'a str,
    pub(crate) compiler: &'a str,
    pub(crate) compiler_version: &'a str,
    pub(crate) profile: &'a str,
    pub(crate) abi_version: Option<u32>,
    pub(crate) host: &'a str,
    pub(crate) options: &'a [String],
}
