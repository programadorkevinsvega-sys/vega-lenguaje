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

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::*;
use crate::contracts::{ContractOrigin, ContractRegistry, ExternalContract};
use crate::typeck::{TypeFacts, VarKind};

const COPY_BUILTINS: [&str; 15] = [
    "Int", "Int8", "Int16", "Int32", "Int64", "UInt", "UInt8", "UInt16", "UInt32", "UInt64",
    "Float", "Float32", "Float64", "Bool", "Char",
];

#[derive(Debug, Clone, PartialEq)]
pub struct CheckError {
    pub func: String,
    pub line: usize,
    pub msg: String,
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.line > 0 {
            write!(
                f,
                "error de ownership en `{}` (línea {}): {}",
                self.func, self.line, self.msg
            )
        } else {
            write!(f, "error de ownership en `{}`: {}", self.func, self.msg)
        }
    }
}

impl std::error::Error for CheckError {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ty {
    Copy,
    Owned,
    View,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Live,
    Moved,
    MaybeMoved,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Var {
    mutable: bool,
    ty: Ty,
    borrowed: bool,
    state: State,
}

#[derive(Clone, Default, PartialEq)]
struct Env {
    vars: HashMap<String, Var>,
    loans: Vec<Loan>,
    callables: HashMap<String, FnSig>,
    places: HashMap<PlacePath, State>,
}

#[derive(Clone, Debug, PartialEq)]
struct FnSig {
    params: Vec<Mode>,
    self_mode: Option<Mode>,
    ret: Ty,
    ret_head: Option<String>,
    from: Option<usize>,
    from_self: bool,
}

enum Callee {
    Func(FnSig),
    Method(FnSig),
    Ctor(String),
    Unknown,
}

#[derive(Clone, Copy, PartialEq)]
enum Ctx {
    Read,
    Move,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Access {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnershipAccess {
    Read,
    Mut,
    Own,
}

#[derive(Clone, Debug, Default)]
pub struct OwnershipFacts {
    /// Acceso decidido por el checker para cada Expr del AST actual. Las
    /// claves son identidades efímeras del nodo y no forman parte de la IR.
    pub expression_accesses: HashMap<usize, OwnershipAccess>,
    /// Funciones y métodos cuyo cuerpo recorrió el checker sin errores propios.
    pub checked_functions: HashSet<String>,
}

struct ArgUse<'a> {
    expr: &'a Expr,
    access: Access,
}

/// Proyección de un lugar de memoria. Los índices no se consideran disjuntos
/// hasta que el checker pueda demostrarlo.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Projection {
    Field(String),
    IndexUnknown,
}

/// Identidad estructural de un lugar prestable: raíz más sus proyecciones.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct PlacePath {
    root: String,
    projections: Vec<Projection>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LoanKind {
    Shared,
    Mutable,
    Owned,
}

/// Préstamo registrado en el entorno. `holder` identifica el binding cuya
/// última utilización determina el fin del préstamo.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Loan {
    place: PlacePath,
    kind: LoanKind,
    holder: Option<String>,
}

/// Contratos intrínsecos de funciones incorporadas. No se extienden por
/// coincidencia de nombre: cada símbolo y modo está enumerado explícitamente.
fn builtin_fn_sig(name: &str) -> Option<FnSig> {
    let (params, ret) = match name {
        "print" => (vec![Mode::Read], Ty::Copy),
        "env" => (vec![Mode::Read], Ty::Owned),
        "to_string" => (vec![Mode::Read], Ty::Owned),
        "error" => (vec![Mode::Read], Ty::Owned),
        "unit" => (vec![], Ty::Copy),
        _ => return None,
    };
    Some(FnSig {
        params,
        self_mode: None,
        ret,
        ret_head: match name {
            "env" | "to_string" => Some("String".to_string()),
            "error" => Some("Error".to_string()),
            "unit" | "print" => Some("Unit".to_string()),
            _ => None,
        },
        from: None,
        from_self: false,
    })
}

/// Contratos intrínsecos completos de métodos de colecciones y String.
/// Un método que no figure aquí necesita una firma declarada o contrato externo.
fn builtin_method_sig(head: &str, name: &str) -> Option<FnSig> {
    let (self_mode, params, ret) = match (head, name) {
        ("List", "push") => (Mode::Mut, vec![Mode::Own], Ty::Copy),
        ("List", "contains") => (Mode::Read, vec![Mode::Read], Ty::Copy),
        ("List", "get") => (Mode::Read, vec![Mode::Read], Ty::Owned),
        ("List", "len") | ("List", "is_empty") => (Mode::Read, vec![], Ty::Copy),
        ("List", "pop") => (Mode::Mut, vec![], Ty::Owned),
        ("List", "clear") => (Mode::Mut, vec![], Ty::Copy),
        ("List", "clone") => (Mode::Read, vec![], Ty::Owned),
        ("Map", "insert") => (Mode::Mut, vec![Mode::Own, Mode::Own], Ty::Copy),
        ("Map", "get") | ("Map", "contains_key") => (Mode::Read, vec![Mode::Read], Ty::Unknown),
        ("Map", "remove") => (Mode::Mut, vec![Mode::Read], Ty::Owned),
        ("Map", "keys") | ("Map", "values") | ("Map", "clone") => (Mode::Read, vec![], Ty::Owned),
        ("Map", "len") | ("Map", "is_empty") => (Mode::Read, vec![], Ty::Copy),
        ("Map", "clear") => (Mode::Mut, vec![], Ty::Copy),
        ("String", "push") | ("String", "push_str") => (Mode::Mut, vec![Mode::Read], Ty::Copy),
        ("String", "clear") => (Mode::Mut, vec![], Ty::Copy),
        ("String", "insert") => (Mode::Mut, vec![Mode::Read, Mode::Read], Ty::Copy),
        ("String", "truncate") => (Mode::Mut, vec![Mode::Read], Ty::Copy),
        ("String", "len") | ("String", "is_empty") | ("str", "len") | ("str", "is_empty") => {
            (Mode::Read, vec![], Ty::Copy)
        }
        ("String", "to_int") | ("str", "to_int") => (Mode::Read, vec![], Ty::Owned),
        ("String", "clone") => (Mode::Read, vec![], Ty::Owned),
        ("Option", "is_some") | ("Option", "is_none") => (Mode::Read, vec![], Ty::Copy),
        ("Option", "unwrap") => (Mode::Own, vec![], Ty::Owned),
        ("Result", "is_ok") | ("Result", "is_err") => (Mode::Read, vec![], Ty::Copy),
        ("Result", "unwrap") => (Mode::Own, vec![], Ty::Owned),
        _ => return None,
    };
    Some(FnSig {
        params,
        self_mode: Some(self_mode),
        ret,
        ret_head: builtin_method_ret_head(head, name),
        from: None,
        from_self: false,
    })
}

fn builtin_method_ret_head(head: &str, name: &str) -> Option<String> {
    let result = match (head, name) {
        ("List", "push" | "clear")
        | ("Map", "insert" | "clear")
        | ("String", "push" | "push_str" | "clear" | "insert" | "truncate") => "Unit",
        ("List", "contains" | "is_empty")
        | ("Map", "contains_key" | "is_empty")
        | ("String", "is_empty")
        | ("Option", "is_some" | "is_none")
        | ("Result", "is_ok" | "is_err") => "Bool",
        ("List", "len") | ("Map", "len") | ("String", "len") => "Int",
        ("List", "get" | "pop") | ("Map", "get" | "remove") => "Option",
        ("Map", "keys") | ("Map", "values") => "List",
        ("Map", "clone") => "Map",
        ("String", "to_int") | ("str", "to_int") => "Result",
        ("String", "clone") => "String",
        ("Option", "unwrap") | ("Result", "unwrap") => return None,
        _ => return None,
    };
    Some(result.to_string())
}

fn places_overlap(a: &PlacePath, b: &PlacePath) -> bool {
    if a.root != b.root {
        return false;
    }
    a.projections
        .iter()
        .zip(&b.projections)
        .all(|(left, right)| left == right)
}

/// Verifica el ownership usando los hechos de tipos ya calculados.
pub fn check_program_with(program: &Program, facts: TypeFacts) -> Vec<CheckError> {
    check_program_with_facts(program, facts).0
}

/// Ejecuta el checker y devuelve además las decisiones de acceso que tomó
/// sobre las expresiones. La IR consume estos hechos; no vuelve a adivinar
/// parámetros read/mut/own a partir de los nombres de las funciones.
pub fn check_program_with_facts(
    program: &Program,
    facts: TypeFacts,
) -> (Vec<CheckError>, OwnershipFacts) {
    let mut checker = Checker::new(program, facts);
    checker.run(program);
    (checker.errors, checker.ownership_facts)
}

/// Igual que `check_program_with`, calculando los tipos por su cuenta.
#[allow(dead_code)]
pub fn check_program(program: &Program) -> Vec<CheckError> {
    let (_, facts) = crate::typeck::analyze(program);
    check_program_with(program, facts)
}

struct Checker {
    fns: HashMap<String, FnSig>,
    external_fns: HashMap<(String, String), FnSig>,
    methods_by_type: HashMap<(String, String), FnSig>,
    trait_methods: HashMap<(String, String), FnSig>,
    generic_traits: HashMap<(String, String), Vec<String>>,
    copy_types: HashSet<String>,
    field_types: HashMap<(String, String), TypeRef>,
    errors: Vec<CheckError>,
    cur_fn: String,
    cur_line: usize,
    frozen: Vec<String>,
    live_after: HashMap<usize, HashSet<String>>,
    cur_return_from: Option<String>,
    cur_return_view: bool,
    facts: TypeFacts,
    contracts: ContractRegistry,
    ownership_facts: OwnershipFacts,
}

include!("checker/initialization.rs");
include!("checker/access_state.rs");
include!("checker/block.rs");
include!("checker/statement_blocks.rs");
include!("checker/statements.rs");
include!("checker/loop.rs");
include!("checker/expressions.rs");
include!("checker/places.rs");
include!("checker/calls.rs");
include!("checker/resolution.rs");
include!("checker/views_and_inference.rs");

include!("checker/liveness_support.rs");

include!("checker/liveness.rs");

// ---------- utilidades ----------

include!("checker/analysis_helpers.rs");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    include!("checker/tests_support.rs");

    include!("checker/tests_cases_flow.rs");

    include!("checker/tests_cases_paths.rs");

    include!("checker/tests_cases_calls_views.rs");

    include!("checker/tests_cases_partial_moves.rs");
}
