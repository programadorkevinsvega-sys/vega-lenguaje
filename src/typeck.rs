//! Verificador de tipos (v0), sobre el AST.
//!
//! Qué hace:
//! - Inferencia local por unificación (variables de tipo, sin anotaciones en
//!   variables locales; las firmas de funciones y los campos llevan tipo).
//! - Structs, enums (con datos) y generics en funciones, structs y enums.
//! - Traits: métodos por impl, cuerpo por defecto, impls completos y cotas
//!   (`T: Trait`) comprobadas en cada llamada (solo traits del programa).
//! - `Result` / `Option` con `?`; el error se convierte si existe
//!   `impl From[E] for E2`.
//! - `match` exhaustivo sobre enums (incluye Option y Result).
//! - El valor de una función es su `return` o su última expresión/`match`/`if`.
//! - `async fn` devuelve `Future[T]`; `await` lo desenvuelve.
//!
//! LIMITACIONES (v0, deliberadas):
//! - Los módulos importados (`import http`) y tipos con punto (`db.Conn`) son
//!   opacos: lo que viene de ellos es `dyn` y unifica con todo, sin error,
//!   hasta que exista FFI con firmas. Lo mismo para métodos de la stdlib que
//!   aún no están en la tabla `builtin_method`.
//! - Solo `Int` y `Float` son numéricos (sin `Int32` ni conversiones).
//! - `String` y `str` son tipos distintos: propietario y vista prestada.
//!   No se unifican ni se convierten implícitamente.
//! - Los patrones anidados cuentan como cubiertos por su variante externa.
//! - Sin `impl[T]` genérico, sin tipos asociados, sin `dyn Trait`.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::*;
use crate::contracts::ContractRegistry;

const BUILTIN_TYPES: [&str; 26] = [
    "Int", "Int8", "Int16", "Int32", "Int64", "UInt", "UInt8", "UInt16", "UInt32", "UInt64",
    "Float", "Float32", "Float64", "Bool", "Char", "String", "str", "Unit", "List", "Map",
    "Option", "Result", "Shared", "Weak", "Mutex", "Slice",
];

const COPY_NAMES: [&str; 17] = [
    "Int", "Int8", "Int16", "Int32", "Int64", "UInt", "UInt8", "UInt16", "UInt32", "UInt64",
    "Float", "Float32", "Float64", "Bool", "Char", "str", "Unit",
];

const STD_TRAITS: [&str; 9] = [
    "Clone", "Eq", "Copy", "Send", "Json", "Error", "From", "Hash", "Ord",
];

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Type {
    Con(String, Vec<Type>),
    Fn(Vec<Type>, Box<Type>),
    Var(usize),
    /// Tipo de una expresión que no termina (`return`, `break`).
    Never,
    /// Valor de origen externo o aún no tipado; unifica con todo.
    Dyn,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TypeError {
    pub(crate) func: String,
    pub(crate) line: usize,
    pub(crate) msg: String,
}

impl fmt::Display for TypeError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "error de tipos en `{}` (línea {}): {}",
                self.func, self.line, self.msg
            )
        } else {
            write!(f, "error de tipos en `{}`: {}", self.func, self.msg)
        }
    }
}

impl std::error::Error for TypeError {}

/// Clase de una variable según su tipo inferido (la usa el verificador de
/// ownership para saber qué se copia y qué se mueve).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum VarKind {
    Copy,
    Owned,
    Unknown,
}

/// Hechos que `typeck` le entrega al verificador de ownership. Se indexan por
/// (función, variable); la función es `nombre` o `Tipo.método`. Si una misma
/// variable se declara con tipos distintos en una función, queda `Unknown`.
#[derive(Default, Debug, Clone)]
pub(crate) struct TypeFacts {
    pub(crate) kinds: HashMap<(String, String), VarKind>,
    /// Nombre del tipo ("List", "User", ...) o "?" si no se conoce.
    pub(crate) heads: HashMap<(String, String), String>,
    /// Tipo concreto final por variable. Conserva argumentos genéricos además
    /// del head/kind, con Dyn cuando distintos bindings del mismo nombre se mezclan.
    pub(crate) variable_types: HashMap<(String, String), Type>,
    /// Tipo ya resuelto de cada Expr del AST actual. La clave es la identidad
    /// del nodo dentro del Program inmutable durante esta compilación; nunca se
    /// serializa ni se conserva después de destruir el AST.
    pub(crate) expression_types: HashMap<usize, Type>,
    /// Clasificación Copy/Owned ya calculada por typeck para cada expresión.
    pub(crate) expression_kinds: HashMap<usize, VarKind>,
    /// Clasificación del tipo de retorno de cada función/método.
    pub(crate) return_kinds: HashMap<String, VarKind>,
    /// Implementaciones From concretas resueltas por el análisis semántico:
    /// (head del origen, head del destino) -> etiqueta verificada del método.
    /// Las claves son nombres de tipos Vega, no decisiones reconstruidas por
    /// los backends.
    pub(crate) from_conversions: HashMap<(Type, Type), String>,
    /// Tipos esperados y su clasificación Copy/Owned, resueltos por typeck.
    pub(crate) expected_argument_types: HashMap<usize, Type>,
    pub(crate) expected_argument_kinds: HashMap<usize, VarKind>,
    /// Contratos exactos usados para verificar las llamadas externas.
    pub(crate) contracts: ContractRegistry,
}

pub(crate) fn analyze(program: &Program) -> (Vec<TypeError>, TypeFacts) {
    analyze_with_contracts(program, ContractRegistry::standard())
}

pub(crate) fn analyze_with_contracts(
    program: &Program,
    contracts: ContractRegistry,
) -> (Vec<TypeError>, TypeFacts) {
    let mut tc = Tc::new(contracts);
    tc.run(program);
    tc.resolve_expression_facts();
    tc.facts.contracts = tc.contracts.clone();
    tc.facts.from_conversions = tc.from_impls.clone();
    (tc.errors, tc.facts)
}

#[allow(dead_code)]
pub(crate) fn check_types(program: &Program) -> Vec<TypeError> {
    analyze(program).0
}

// ---------- información de declaraciones ----------

#[derive(Clone)]
struct FnInfo {
    generics: Vec<String>,
    bounds: Vec<(String, Vec<String>)>,
    params: Vec<Type>,
    ret: Type,
    is_async: bool,
}

#[derive(Clone)]
struct StructInfo {
    generics: Vec<String>,
    fields: Vec<(String, Type)>,
}

#[derive(Clone)]
struct EnumInfo {
    generics: Vec<String>,
    variants: Vec<(String, Vec<Type>)>,
}

struct Tc {
    subst: Vec<Option<Type>>,
    type_names: HashSet<String>,
    structs: HashMap<String, StructInfo>,
    enums: HashMap<String, EnumInfo>,
    /// nombre de variante -> enums que la definen
    variants: HashMap<String, Vec<String>>,
    fns: HashMap<String, FnInfo>,
    external_fns: HashMap<(String, String), FnInfo>,
    external_types: HashSet<String>,
    external_opaque_types: HashSet<String>,
    external_rust_types: HashSet<String>,
    /// trait -> método -> (firma, tiene cuerpo por defecto)
    traits: HashMap<String, HashMap<String, (FnInfo, bool)>>,
    /// tipo -> método -> firma (impls propios y de traits)
    methods: HashMap<String, HashMap<String, FnInfo>>,
    trait_impls: HashSet<(String, String)>,
    from_impls: HashMap<(Type, Type), String>,
    modules: HashSet<String>,
    errors: Vec<TypeError>,
    cur_fn: String,
    cur_line: usize,
    cur_generics: Vec<String>,
    ret: Type,
    decls: Vec<(String, Type)>,
    facts: TypeFacts,
    copy_types: HashSet<String>,
    bounds: HashMap<String, Vec<String>>,
    scopes: Vec<HashMap<String, Type>>,
    contracts: ContractRegistry,
}

mod calls;
mod expressions;
mod facts;
mod ffi;
mod functions;
mod generics;
mod helpers;
mod inference;
mod methods;
mod patterns;
mod program;
mod program_checks;
mod registration;
mod state;
mod unification;

use helpers::{
    builtin_fn_type, builtin_method, con, con0, derives_copy, is_std_trait, is_upper, names_of,
    std_module_fn, subst_names, type_ref_contains_view, unit,
};

#[cfg(test)]
#[path = "typeck/tests.rs"]
mod tests;
