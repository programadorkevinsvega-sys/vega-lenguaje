//! Formato versionado y validación de manifiestos FFI multi-ABI.
//!
//! El fingerprint detecta cambios accidentales o incompatibles en los
//! metadatos; no es una firma de confianza ni autentica al proveedor.

mod interface;
mod interface_types;
mod interface_validation;
mod manifest_validation;
mod model;
mod operations;

#[cfg(test)]
#[path = "ffi_manifest/tests.rs"]
mod tests;

pub(crate) use interface::interface_from_program;
pub(crate) use interface_types::ffi_drop_symbol;
pub(crate) use model::*;
