use serde::{Deserialize, Serialize};
use std::fmt;

pub const MANIFEST_SCHEMA_VERSION: u32 = 1;
pub const SUPPORTED_C_ABI_VERSION: u32 = 2;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AbiLanguage {
    C,
}

impl fmt::Display for AbiLanguage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("C")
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
    /// Perfil del ABI C implementado por Vega: vega-c.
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
    /// Identificador del compilador C activo: gcc o clang.
    pub compiler: String,
    /// Versión exacta del compilador C.
    pub version: String,
    pub host: String,
    /// Opciones que pueden afectar al ABI o al layout. El orden importa.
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
    pub options: &'a [String],
}
