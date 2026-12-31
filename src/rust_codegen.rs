//! Backend Rust nativo para programas Vega que importan bibliotecas Rust.
//!
//! Las llamadas se emiten como llamadas Rust normales a dependencias Cargo.
//! No se generan thunks C ni se convierten handles en punteros. rustc verifica
//! firmas, movimientos, préstamos y destrucción mediante Drop.
//!
//! Subconjunto inicial: main, escalares, handles externos opacos, llamadas
//! externas libres y métodos, variables, asignación, if y while. Lo demás se
//! rechaza explícitamente hasta que tenga una traducción verificada.

use std::collections::HashMap;

use crate::ast::{ExternDecl, TypeRef};

mod expressions;
mod scope;
mod statements;
mod types;
mod validation;

use types::{
    is_copy_type, is_rust_ident, is_supported_abi_type, plain_type, rust_ident, rust_path,
    rust_type,
};

#[cfg(test)]
#[path = "rust_codegen/tests.rs"]
mod tests;

struct Generator<'a> {
    externs: Vec<&'a ExternDecl>,
    scopes: Vec<HashMap<String, TypeRef>>,
    output: String,
    indent: usize,
    main_returns_result: bool,
}

pub(crate) use validation::generate;
