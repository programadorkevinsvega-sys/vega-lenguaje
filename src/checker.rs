//! Verificador de ownership (v0), sobre el AST.
//!
//! Reglas que comprueba:
//! - Uso después de mover, y "pudo haberse movido" al unir ramas y al
//!   calcular el punto fijo de los estados que recorren los bucles.
//! - Mover: valores completos y campos de structs con estado independiente;
//!   pasar a `own`, constructores, retornos y receptores `own self`.
//! - No se puede mover un préstamo (parámetros de lectura o `mut`).
//! - Mutabilidad: reasignar, modificar campos o pasar `mut` exige `var`
//!   (o un parámetro `mut`/`own`).
//! - Exclusividad en una llamada: una variable pasada más de una vez, y al
//!   menos una como `mut` o `own`, es error.
//! - Un `mut` en la llamada cuyo parámetro no es `mut` es error.
//! - Durante `for x in lista` la `lista` queda congelada (sin mover ni mutar).
//!
//! Usa los tipos que infiere `typeck` y firmas declaradas o contratos intrínsecos
//! explícitos. Toda llamada sin firma verificable se rechaza; nunca se infiere
//! que una llamada opaca sea de solo lectura.
//! - Los movimientos parciales de campos se rastrean por proyección; los
//!   índices dinámicos y los movimientos a través de préstamos se rechazan.
//! - Los mensajes no llevan línea: el AST aún no guarda posiciones.

mod builtin_signatures;
mod model;
mod public_api;

pub(crate) use model::{CheckError, OwnershipAccess, OwnershipFacts};
pub(crate) use public_api::{check_program, check_program_with, check_program_with_facts};

#[cfg(test)]
pub(in crate::checker) use analysis_helpers::places_overlap;
pub(crate) use builtin_signatures::COPY_BUILTINS;
pub(in crate::checker) use builtin_signatures::{builtin_fn_sig, builtin_method_sig};
pub(in crate::checker) use model::{
    Access, ArgUse, Callee, Checker, Ctx, Env, FnSig, Loan, LoanKind, PlacePath, Projection, State,
    Ty, Var,
};

const _: fn(&crate::ast::Program) -> Vec<CheckError> = check_program;

mod access_state;
mod analysis_helpers;
mod block;
mod calls;
mod expressions;
mod initialization;
mod liveness;
mod liveness_support;
#[path = "checker/loop.rs"]
mod loop_flow;
mod places;
mod resolution;
mod statement_blocks;
mod statements;
mod views_and_inference;

#[cfg(test)]
#[path = "checker/tests.rs"]
mod tests;
