//! Backend C: emite desde IR verificada (Resource SSA o low-level scalar SSA).
//! La generación de producción nunca reconstruye semántica desde el AST.
//!
//! Subconjunto soportado:
//! - Tipos: Int (int64_t), Float (double), Bool, String/str, Unit, Error,
//!   structs y enums con datos (no genéricos), Option[T] y Result[T, E].
//! - Funciones y métodos (no async), `main`.
//! - Genéricos: funciones libres con `[T]` y structs/enums con `[T]` se compilan
//!   creando una copia por cada combinación de tipos usada (monomorfización);
//!   los tipos de `T` se infieren de los argumentos (o del tipo esperado). Los
//!   métodos de un trait sobre `T: Trait` se resuelven al tipo concreto.
//! - Métodos por defecto de los traits.
//! - let / var / asignación, return (y valor final implícito), if/elif/else,
//!   while, break/continue, match (enums, Option, Result, literales),
//!   `?` (con conversión de error vía `impl From[E] for E2`).
//! - Parámetros: lectura y `own` van por valor; `mut` va por puntero.
//! - Texto: literales, `+` (concatena), `==`/`!=`, `print`, `to_string`, `clone`.
//! - Librería estándar de confianza: `import fs` (leer/escribir archivos) e
//!   `import net` (servidor TCP/HTTP básico). Ver `runtime.h`.
//! - Frontera FFI C síncrona: contratos `extern`, símbolos ABI deterministas,
//!   generación de cabecera, wrappers opacos y destructores por módulo.
//! - Map[K, V] (claves Int o String, orden de inserción): `{k: v}`, `m[k]`,
//!   `m[k] = v`, `len`, `is_empty`, `get`, `insert`, `remove`, `contains_key`,
//!   `keys`, `values`, `clear`, `clone`.
//! - List[T]: literal `[a, b]`, `xs[i]`, `xs[i] = v`, `len`, `is_empty`, `push`,
//!   `pop`, `get`, `clear`, `contains` (Int/Float/Bool/String), `clone`, y
//!   `for x in xs` / `for x in mut xs`.
//!
//! No soportado todavía (se informa como error): `for` directo sobre un Map
//! (usa `m.keys()`), `impl` genéricos, async/await, lambdas, FFI externo
//! asíncrono, métodos FFI genéricos y callbacks C con valores función,
//! comparar structs/enums, números de otros tamaños y mover un campo temporal.
//!
//! MEMORIA (liberación determinista, sin recolector):
//! - Cada tipo propietario tiene `lg_drop_T`; solo los tipos clonables
//!   reciben `lg_clone_T`. Los handles opacos externos tienen solo destructor.
//! - Cada variable local o parámetro `own` de un tipo así lleva una bandera de
//!   dueño `d_x`. Mover la variable (asignarla, pasarla a un parámetro `own`,
//!   devolverla, guardarla en un struct/enum) apaga la bandera; si la bandera
//!   ya estaba apagada (la variable era una vista prestada), se CLONA solo si el
//!   tipo lo permite. Los handles FFI son no clonables y el frontend impide
//!   transferir desde un préstamo. Así nunca hay doble liberación ni uso tras liberar.
//! - Al salir de un ámbito (fin de bloque, `return`, `break`, `continue`, o el
//!   `?` que retorna) se liberan, en orden inverso, las variables cuya bandera
//!   siga encendida.
//! - Los temporales que solo se leen (`print(a + b)`) se liberan justo después
//!   de usarse, dentro de la misma expresión.
//!
//! Limitaciones de memoria conocidas: si un `?` retorna dentro de una expresión
//! que tiene temporales intermedios vivos, esos temporales se filtran en ese
//! camino de error (no hay uso tras liberar, solo una fuga acotada).
//!
//! El C generado usa expresiones de sentencia (`({ ... })`): requiere GCC o
//! Clang.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::*;

const RUNTIME: &str = concat!(
    include_str!("../../runtime_c/core.h"),
    include_str!("../../runtime_c/filesystem.h"),
    include_str!("../../runtime_c/network.h"),
    include_str!("../../runtime_c/http_request.h"),
    include_str!("../../runtime_c/http_response.h"),
    include_str!("../../runtime_c/owner.h"),
);
const RUNTIME_LIST_I64: &str = include_str!("../../runtime_list_i64.h");
const RUNTIME_OWNED_LIST_I64: &str = include_str!("../../runtime_owned_list_i64.h");
const RUNTIME_LIST_OWNED_STR: &str = include_str!("../../runtime_list_owned_str.h");
const RUNTIME_OWNED_LIST_OWNED_STR: &str = include_str!("../../runtime_owned_list_owned_str.h");
const MAP_TEMPLATE: &str = include_str!("../../map_template.h");
#[path = "scalar/resource_module.rs"]
mod resource_module;
#[path = "scalar/resource_module_emission.rs"]
mod resource_module_emission;
#[path = "scalar/resource_module_helpers.rs"]
mod resource_module_helpers;
#[path = "scalar/resource_module_validation.rs"]
mod resource_module_validation;
use resource_module::emit_resource_module;
#[path = "scalar/api.rs"]
mod api;
pub(crate) use api::generate_from_verified_backend;
#[cfg(test)]
pub(crate) use api::{generate, generate_verified_ir, generate_verified_with_resources};
#[path = "scalar/resource_manifest.rs"]
mod resource_manifest;
#[path = "scalar/utilities.rs"]
mod utilities;
use utilities::*;
#[path = "scalar/verified_scalar_functions.rs"]
mod verified_scalar_functions;
#[path = "scalar/verified_scalar_instruction.rs"]
mod verified_scalar_instruction;
use verified_scalar_functions::emit_scalar_function_bodies;
use verified_scalar_instruction::emit_scalar_instruction;
#[path = "scalar/drop_layout.rs"]
mod drop_layout;
use drop_layout::*;
#[path = "scalar/drop_rewrite.rs"]
mod drop_rewrite;
use drop_rewrite::*;
#[path = "scalar/ffi_header.rs"]
mod ffi_header;
pub(crate) use ffi_header::generate_ffi_header;
#[path = "scalar/scalar_ssa.rs"]
mod scalar_ssa;
use scalar_ssa::generate_low_level_verified;
#[path = "scalar/builtins.rs"]
mod builtins;
#[path = "scalar/calls.rs"]
mod calls;
#[path = "scalar/constructors.rs"]
mod constructors;
#[path = "scalar/container_helpers.rs"]
mod container_helpers;
#[path = "scalar/drop_glue.rs"]
mod drop_glue;
#[path = "scalar/expression_places.rs"]
mod expression_places;
#[path = "scalar/expressions.rs"]
mod expressions;
#[path = "scalar/generic_calls.rs"]
mod generic_calls;
#[path = "scalar/generic_types.rs"]
mod generic_types;
#[path = "scalar/match_patterns.rs"]
mod match_patterns;
#[path = "scalar/method_collections.rs"]
mod method_collections;
#[path = "scalar/method_handle.rs"]
mod method_handle;
#[path = "scalar/method_nominal.rs"]
mod method_nominal;
#[path = "scalar/method_results.rs"]
mod method_results;
#[path = "scalar/model.rs"]
mod model;
use model::*;
#[path = "scalar/function_emission.rs"]
mod function_emission;
#[path = "scalar/function_signatures.rs"]
mod function_signatures;
#[path = "scalar/output_helpers.rs"]
mod output_helpers;
#[path = "scalar/place_dispatch.rs"]
mod place_dispatch;
#[path = "scalar/program_run.rs"]
mod program_run;
#[path = "scalar/scope_management.rs"]
mod scope_management;
#[path = "scalar/standard_library.rs"]
mod standard_library;
#[path = "scalar/state.rs"]
mod state;
#[path = "scalar/statements.rs"]
mod statements;
#[path = "scalar/type_layout.rs"]
mod type_layout;
#[path = "scalar/type_semantics.rs"]
mod type_semantics;
#[path = "scalar/value_ownership.rs"]
mod value_ownership;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CodegenError {
    pub(crate) func: String,
    pub(crate) msg: String,
}

impl fmt::Display for CodegenError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "error del backend C en `{}`: {}", self.func, self.msg)
    }
}

impl std::error::Error for CodegenError {}

type R<T> = Result<T, CodegenError>;

#[cfg(test)]
#[path = "scalar/tests.rs"]
mod tests;
