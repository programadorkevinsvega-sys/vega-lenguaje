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

impl Checker {
    fn new(program: &Program, facts: TypeFacts) -> Self {
        let mut copy_types: HashSet<String> = COPY_BUILTINS.iter().map(|s| s.to_string()).collect();
        for item in &program.items {
            match item {
                Item::Struct(s) if derives_copy(&s.attrs) => {
                    copy_types.insert(s.name.clone());
                }
                Item::Enum(e) if derives_copy(&e.attrs) => {
                    copy_types.insert(e.name.clone());
                }
                _ => {}
            }
        }
        let contracts = facts.contracts.clone();
        let mut field_types = HashMap::new();
        for item in &program.items {
            match item {
                Item::Struct(structure) => {
                    for field in &structure.fields {
                        field_types.insert(
                            (structure.name.clone(), field.name.clone()),
                            field.ty.clone(),
                        );
                    }
                }
                Item::Extern(external) => {
                    for external_type in &external.types {
                        for field in &external_type.fields {
                            field_types.insert(
                                (
                                    format!("{}.{}", external.module, external_type.name),
                                    field.name.clone(),
                                ),
                                field.ty.clone(),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        let mut c = Checker {
            fns: HashMap::new(),
            external_fns: HashMap::new(),
            methods_by_type: HashMap::new(),
            trait_methods: HashMap::new(),
            generic_traits: HashMap::new(),
            copy_types,
            field_types,
            errors: Vec::new(),
            cur_fn: String::new(),
            cur_line: 0,
            frozen: Vec::new(),
            live_after: HashMap::new(),
            cur_return_from: None,
            cur_return_view: false,
            facts,
            contracts,
            ownership_facts: OwnershipFacts::default(),
        };
        for item in &program.items {
            match item {
                Item::Fn(f) => {
                    let sig = c.sig_of(f);
                    c.fns.insert(f.name.clone(), sig);
                    for generic in &f.generics {
                        c.generic_traits.insert(
                            (f.name.clone(), generic.name.clone()),
                            generic
                                .bounds
                                .iter()
                                .map(|bound| bound.name.clone())
                                .collect(),
                        );
                    }
                }
                Item::Impl(i) => {
                    for f in &i.fns {
                        if i.for_type.is_some() && i.target.name == "From" && f.name == "from" {
                            continue;
                        }
                        let sig = c.sig_of(f);
                        c.methods_by_type.insert(
                            (
                                i.for_type.as_ref().unwrap_or(&i.target).name.clone(),
                                f.name.clone(),
                            ),
                            sig,
                        );
                    }
                }
                Item::Trait(t) => {
                    for f in &t.fns {
                        c.trait_methods
                            .insert((t.name.clone(), f.name.clone()), c.sig_of(f));
                    }
                }
                Item::Extern(external) => {
                    for function in &external.functions {
                        let sig = c.sig_of(function);
                        if let Some(receiver) = function.params.iter().find(|p| p.name == "self") {
                            if let Some(receiver_ty) = &receiver.ty {
                                c.methods_by_type
                                    .insert((receiver_ty.name.clone(), function.name.clone()), sig);
                            }
                        } else {
                            c.external_fns
                                .insert((external.module.clone(), function.name.clone()), sig);
                        }
                    }
                }
                _ => {}
            }
        }
        c
    }

    fn ty_of(&self, t: &TypeRef) -> Ty {
        if t.name == "str" || t.name == "Slice" {
            Ty::View
        } else if self.copy_types.contains(&t.name) {
            Ty::Copy
        } else {
            Ty::Owned
        }
    }

    fn sig_of(&self, f: &FnDecl) -> FnSig {
        FnSig {
            params: f
                .params
                .iter()
                .filter(|p| p.name != "self")
                .map(|p| p.mode)
                .collect(),
            self_mode: f.params.iter().find(|p| p.name == "self").map(|p| p.mode),
            ret: match &f.ret {
                Some(t) => self.ty_of(t),
                None => Ty::Copy,
            },
            ret_head: f.ret.as_ref().map(|t| t.name.clone()),
            from: f.from.as_ref().and_then(|name| {
                f.params
                    .iter()
                    .filter(|p| p.name != "self")
                    .position(|p| &p.name == name)
            }),
            from_self: f.from.as_deref() == Some("self"),
        }
    }

    fn run(&mut self, program: &Program) {
        for item in &program.items {
            match item {
                Item::Fn(f) => self.check_fn(f, Ty::Unknown, f.name.clone()),
                Item::Impl(i) => {
                    let self_ty = self.ty_of(i.for_type.as_ref().unwrap_or(&i.target));
                    for f in &i.fns {
                        let label = i.method_identity(f);
                        self.check_fn(f, self_ty, label);
                    }
                    if let Some(concrete_type) = &i.for_type {
                        if let Some(Item::Trait(trait_decl)) = program
                            .items
                            .iter()
                            .find(|item| matches!(item, Item::Trait(t) if t.name == i.target.name))
                        {
                            for method in &trait_decl.fns {
                                if method.body.is_some()
                                    && !i
                                        .fns
                                        .iter()
                                        .any(|implemented| implemented.name == method.name)
                                {
                                    self.check_fn(
                                        method,
                                        self.ty_of(concrete_type),
                                        format!("{}.{}", concrete_type.name, method.name),
                                    );
                                }
                            }
                        }
                    }
                }
                Item::Trait(t) => {
                    for f in &t.fns {
                        let label = format!("{}.{}", t.name, f.name);
                        self.check_fn(f, Ty::Unknown, label);
                    }
                }
                _ => {}
            }
        }
    }

    fn check_fn(&mut self, f: &FnDecl, self_ty: Ty, label: String) {
        let body = match &f.body {
            Some(b) => b,
            None => return,
        };
        self.cur_fn = label;
        self.cur_line = 0;
        self.frozen.clear();
        self.live_after.clear();
        self.cur_return_from = f.from.clone();
        self.cur_return_view = f
            .ret
            .as_ref()
            .is_some_and(|t| t.name == "str" || t.name == "Slice");
        if f.is_async
            && (self.cur_return_view
                || f.params.iter().any(|param| {
                    param
                        .ty
                        .as_ref()
                        .is_some_and(|ty| ty.name == "str" || ty.name == "Slice")
                }))
        {
            self.err("una función async no puede recibir ni retornar vistas".to_string());
        }
        compute_live_after(body, &HashSet::new(), &mut self.live_after);
        let mut env = Env::default();
        for p in &f.params {
            let ty = if p.name == "self" {
                self_ty
            } else {
                match &p.ty {
                    Some(t) => self.ty_of(t),
                    None => Ty::Unknown,
                }
            };
            let param_ty = if ty == Ty::View {
                Ty::View
            } else {
                self.fact_ty(&p.name).unwrap_or(ty)
            };
            env.vars.insert(
                p.name.clone(),
                Var {
                    mutable: p.mode != Mode::Read,
                    ty: param_ty,
                    borrowed: p.mode != Mode::Own,
                    state: State::Live,
                },
            );
            if p.mode != Mode::Own {
                env.loans.push(Loan {
                    place: PlacePath {
                        root: p.name.clone(),
                        projections: Vec::new(),
                    },
                    kind: if p.mode == Mode::Mut {
                        LoanKind::Mutable
                    } else {
                        LoanKind::Shared
                    },
                    holder: Some(p.name.clone()),
                });
            }
        }
        self.block(body, &mut env);
        self.ownership_facts
            .checked_functions
            .insert(self.cur_fn.clone());
    }

    fn record_expression_access(&mut self, expr: &Expr, access: OwnershipAccess) {
        let key = expr as *const Expr as usize;
        self.ownership_facts
            .expression_accesses
            .entry(key)
            .and_modify(|previous| {
                // Conserva la decisión más restrictiva si el checker recorre
                // una misma expresión más de una vez al resolver un bucle.
                *previous = match (*previous, access) {
                    (OwnershipAccess::Own, _) | (_, OwnershipAccess::Own) => OwnershipAccess::Own,
                    (OwnershipAccess::Mut, _) | (_, OwnershipAccess::Mut) => OwnershipAccess::Mut,
                    _ => OwnershipAccess::Read,
                };
            })
            .or_insert(access);
    }

    fn err(&mut self, msg: String) {
        let e = CheckError {
            func: self.cur_fn.clone(),
            line: self.cur_line,
            msg,
        };
        if !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    /// Clase de la variable según `typeck`, si la conoce.
    fn fact_ty(&self, name: &str) -> Option<Ty> {
        if self
            .facts
            .heads
            .get(&(self.cur_fn.clone(), name.to_string()))
            .is_some_and(|h| h == "str" || h == "Slice")
        {
            return Some(Ty::View);
        }
        match self
            .facts
            .kinds
            .get(&(self.cur_fn.clone(), name.to_string()))
        {
            Some(VarKind::Copy) => Some(Ty::Copy),
            Some(VarKind::Owned) => Some(Ty::Owned),
            _ => None,
        }
    }

    /// Nombre del tipo de una variable según `typeck`, si lo conoce.
    fn head_of_var(&self, name: &str) -> Option<String> {
        self.facts
            .heads
            .get(&(self.cur_fn.clone(), name.to_string()))
            .filter(|h| h.as_str() != "?")
            .cloned()
    }

    fn check_active_loan_access(&mut self, expr: &Expr, access: Access, env: &Env) {
        let place = match place_path(expr) {
            Some(place) => place,
            None => return,
        };
        let conflicts: Vec<LoanKind> = env
            .loans
            .iter()
            .filter_map(|loan| {
                // El binding titular puede acceder a través de su propio préstamo.
                if loan.holder.as_deref() == Some(place.root.as_str())
                    || !places_overlap(&loan.place, &place)
                {
                    return None;
                }
                let conflict = match access {
                    Access::Read => loan.kind == LoanKind::Mutable,
                    Access::Mut | Access::Own => true,
                };
                if conflict {
                    Some(loan.kind)
                } else {
                    None
                }
            })
            .collect();
        for kind in conflicts {
            let description = match kind {
                LoanKind::Shared => "compartido",
                LoanKind::Mutable => "mutable",
                LoanKind::Owned => "de propiedad",
            };
            self.err(format!(
                "no se puede acceder a `{}` mientras exista un préstamo {} activo que se solapa",
                place.root, description
            ));
        }
    }
    fn release_dead_loans(&self, line: usize, env: &mut Env) {
        if let Some(live) = self.live_after.get(&line) {
            env.loans.retain(|loan| match &loan.holder {
                Some(holder) => live.contains(holder),
                None => true,
            });
        }
    }

    fn external_sig(&self, contract: &ExternalContract) -> FnSig {
        let (from, from_self) = match &contract.from {
            Some(ContractOrigin::Param(index)) => (Some(*index), false),
            Some(ContractOrigin::SelfValue) => (None, true),
            None => (None, false),
        };
        FnSig {
            params: contract.modes.clone(),
            self_mode: contract.self_mode,
            ret: self.ty_of(&contract.ret),
            ret_head: Some(contract.ret.name.clone()),
            from,
            from_self,
        }
    }

    fn check_frozen(&mut self, n: &str) {
        if self.frozen.iter().any(|f| f == n) {
            self.err(format!(
                "`{}` está congelada mientras se itera sobre ella: no se puede mover ni modificar",
                n
            ));
        }
    }

    // ---------- sentencias ----------

    /// Devuelve true si el bloque siempre termina en return/break/continue.
    fn block(&mut self, stmts: &[Stmt], env: &mut Env) -> bool {
        let before: HashSet<String> = env.vars.keys().cloned().collect();
        let mut diverged = false;
        for s in stmts {
            let terminates = self.stmt(s, env);
            self.release_dead_loans(s.line, env);
            if terminates {
                diverged = true;
                break;
            }
        }
        env.vars.retain(|k, _| before.contains(k));
        env.callables.retain(|k, _| before.contains(k));
        env.places.retain(|place, _| before.contains(&place.root));
        env.loans.retain(|loan| {
            loan.holder
                .as_ref()
                .is_none_or(|holder| before.contains(holder))
        });
        diverged
    }

    fn stmt(&mut self, s: &Stmt, env: &mut Env) -> bool {
        self.cur_line = s.line;
        match &s.kind {
            StmtKind::Let {
                name,
                mutable,
                ty,
                value,
            } => {
                self.eval(value, Ctx::Move, env);
                let t = match ty {
                    Some(t) => self.ty_of(t),
                    None => self.infer(value, env),
                };
                let inferred = if t == Ty::View {
                    Ty::View
                } else {
                    self.fact_ty(name).unwrap_or(t)
                };
                env.vars.insert(
                    name.clone(),
                    Var {
                        mutable: *mutable,
                        ty: inferred,
                        borrowed: inferred == Ty::View,
                        state: State::Live,
                    },
                );
                env.places.retain(|place, _| place.root != *name);
                env.callables.remove(name);
                if let Expr::Name(function) = value {
                    if let Some(sig) = self.fns.get(function).cloned() {
                        env.callables.insert(name.clone(), sig);
                    }
                }
                if inferred == Ty::View {
                    let sources = self.view_sources(value, env);
                    if sources.is_empty() {
                        self.err(format!(
                            "no se puede demostrar el origen de la vista `{}`",
                            name
                        ));
                    } else {
                        env.loans
                            .retain(|loan| loan.holder.as_deref() != Some(name.as_str()));
                        for place in sources {
                            env.loans.push(Loan {
                                place,
                                kind: LoanKind::Shared,
                                holder: Some(name.clone()),
                            });
                        }
                    }
                }
                false
            }
            StmtKind::Assign { target, value } => {
                if matches!(target, Expr::Field { .. }) && self.infer(value, env) == Ty::View {
                    self.err("no se puede almacenar una vista en un campo propietario".to_string());
                }
                self.eval(value, Ctx::Move, env);
                self.record_expression_access(target, OwnershipAccess::Mut);
                self.check_active_loan_access(target, Access::Mut, env);
                match target {
                    Expr::Name(n) => {
                        let existing = env.vars.get(n).map(|v| v.mutable);
                        match existing {
                            Some(mutable) => {
                                if !mutable {
                                    self.err(format!(
                                        "`{}` no es mutable: declárala con `var` para poder reasignarla",
                                        n
                                    ));
                                }
                                self.check_frozen(n);
                                if let Some(v) = env.vars.get_mut(n) {
                                    v.state = State::Live;
                                }
                                env.places.retain(|place, _| place.root != *n);
                            }
                            None => {
                                let t = self.infer(value, env);
                                env.vars.insert(
                                    n.clone(),
                                    Var {
                                        mutable: false,
                                        ty: self.fact_ty(n).unwrap_or(t),
                                        borrowed: false,
                                        state: State::Live,
                                    },
                                );
                            }
                        }
                    }
                    Expr::Field { .. } => {
                        if let Some(path) = place_path(target) {
                            self.eval_place_base(target, env);
                            let mutable = env.vars.get(&path.root).map(|v| v.mutable);
                            if mutable == Some(false) {
                                self.err(format!(
                                    "no puedes modificar `{}`: no es mutable (usa var o un parámetro mut)",
                                    path.root
                                ));
                            }
                            self.check_frozen(&path.root);
                            if self.place_ancestors_live(&path, env) {
                                env.places.retain(|candidate, _| {
                                    !(candidate.root == path.root
                                        && candidate.projections.starts_with(&path.projections))
                                });
                            }
                        } else {
                            self.err(
                                "no se puede demostrar el lugar del campo reasignado".to_string(),
                            );
                        }
                    }
                    other => {
                        self.eval(other, Ctx::Read, env);
                        if let Some(root) = root_name(other) {
                            let mutable = env.vars.get(&root).map(|v| v.mutable);
                            if mutable == Some(false) {
                                self.err(format!(
                                    "no puedes modificar {}: no es mutable (usa var o un parámetro mut)",
                                    root
                                ));
                            }
                            self.check_frozen(&root);
                        }
                    }
                }
                if let Expr::Name(n) = target {
                    if let Expr::Name(function) = value {
                        if let Some(sig) = self.fns.get(function).cloned() {
                            env.callables.insert(n.clone(), sig);
                        } else {
                            env.callables.remove(n);
                        }
                    } else {
                        env.callables.remove(n);
                    }
                    if env.vars.get(n).is_some_and(|var| var.ty == Ty::View) {
                        let sources = self.view_sources(value, env);
                        env.loans
                            .retain(|loan| loan.holder.as_deref() != Some(n.as_str()));
                        if sources.is_empty() {
                            self.err(format!(
                                "no se puede demostrar el nuevo origen de la vista `{}`",
                                n
                            ));
                        } else {
                            for place in sources {
                                env.loans.push(Loan {
                                    place,
                                    kind: LoanKind::Shared,
                                    holder: Some(n.clone()),
                                });
                            }
                        }
                    }
                }
                false
            }
            StmtKind::Return(v) => {
                if let Some(e) = v {
                    if self.cur_return_view {
                        let expected = self.cur_return_from.clone();
                        let sources = self.view_sources(e, env);
                        match expected {
                            Some(name)
                                if !sources.is_empty()
                                    && sources.iter().all(|place| place.root == name) =>
                            {
                                self.eval(e, Ctx::Read, env)
                            }
                            Some(name) => self.err(format!(
                                "todas las rutas de la vista retornada deben provenir del parámetro declarado en `from {}`",
                                name
                            )),
                            None => self.err(
                                "una función que retorna una vista debe declarar su origen con `from`"
                                    .to_string(),
                            ),
                        }
                    } else {
                        if self.infer(e, env) == Ty::View {
                            self.err(
                                "una vista no puede escapar mediante un retorno propietario"
                                    .to_string(),
                            );
                        }
                        self.eval(e, Ctx::Move, env);
                    }
                }
                true
            }
            StmtKind::Break | StmtKind::Continue => true,
            StmtKind::Expr(e) => {
                self.eval(e, Ctx::Read, env);
                false
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut cur = env.clone();
                let mut outs: Vec<Env> = Vec::new();
                for (cond, body) in branches {
                    self.eval(cond, Ctx::Read, &mut cur);
                    let mut b = cur.clone();
                    if !self.block(body, &mut b) {
                        outs.push(b);
                    }
                }
                let mut e = cur.clone();
                let else_diverged = match else_body {
                    Some(body) => self.block(body, &mut e),
                    None => false,
                };
                if !else_diverged {
                    outs.push(e);
                }
                if outs.is_empty() {
                    return true;
                }
                let merged = merge(&cur, &outs);
                *env = merged;
                false
            }
            StmtKind::While { cond, body } => {
                self.run_loop(env, Some(cond), &[], None, body);
                false
            }
            StmtKind::For {
                pattern,
                mutable,
                iter,
                body,
            } => {
                self.eval(iter, Ctx::Read, env);
                let root = root_name(iter).filter(|r| env.vars.contains_key(r));
                if *mutable {
                    if let Some(r) = &root {
                        if env.vars.get(r).map(|v| v.mutable) == Some(false) {
                            self.err(format!(
                                "no puedes iterar con `mut` sobre `{}`: no es mutable",
                                r
                            ));
                        }
                    }
                }
                let borrowed = root.is_some();
                let mut names = Vec::new();
                pattern_names(pattern, &mut names);
                let binds: Vec<(String, Var)> = names
                    .into_iter()
                    .map(|n| {
                        let ty = self.fact_ty(&n).unwrap_or(Ty::Unknown);
                        (
                            n,
                            Var {
                                mutable: *mutable,
                                ty,
                                borrowed,
                                state: State::Live,
                            },
                        )
                    })
                    .collect();
                self.run_loop(env, None, &binds, root, body);
                false
            }
            StmtKind::Match { scrutinee, arms } => {
                self.eval(scrutinee, Ctx::Read, env);
                let mut outs: Vec<Env> = Vec::new();
                for arm in arms {
                    let mut a = env.clone();
                    let mut names = Vec::new();
                    pattern_names(&arm.pattern, &mut names);
                    for n in &names {
                        a.vars.insert(
                            n.clone(),
                            Var {
                                mutable: false,
                                ty: self.fact_ty(n).unwrap_or(Ty::Unknown),
                                borrowed: false,
                                state: State::Live,
                            },
                        );
                    }
                    let diverged = self.block(&arm.body, &mut a);
                    for n in &names {
                        match env.vars.get(n) {
                            Some(v) => {
                                a.vars.insert(n.clone(), v.clone());
                            }
                            None => {
                                a.vars.remove(n);
                            }
                        }
                    }
                    if !diverged {
                        outs.push(a);
                    }
                }
                if outs.is_empty() {
                    return !arms.is_empty();
                }
                let merged = merge(env, &outs);
                *env = merged;
                false
            }
        }
    }

    /// Analiza el bucle hasta alcanzar un punto fijo del estado de entrada.
    /// La salida une la ruta de cero iteraciones con todas las rutas de vuelta.
    fn run_loop(
        &mut self,
        env: &mut Env,
        cond: Option<&Expr>,
        binds: &[(String, Var)],
        frozen: Option<String>,
        body: &[Stmt],
    ) {
        if let Some(f) = &frozen {
            self.frozen.push(f.clone());
        }
        let entry = env.clone();
        let mut head = entry.clone();

        loop {
            let mut backedge = head.clone();
            if let Some(c) = cond {
                self.eval(c, Ctx::Read, &mut backedge);
            }
            for (n, v) in binds {
                backedge.vars.insert(n.clone(), v.clone());
            }
            let diverged = self.block(body, &mut backedge);

            for (n, _) in binds {
                match entry.vars.get(n) {
                    Some(v) => {
                        backedge.vars.insert(n.clone(), v.clone());
                    }
                    None => {
                        backedge.vars.remove(n);
                    }
                }
            }

            let next = if diverged {
                entry.clone()
            } else {
                merge(&entry, &[entry.clone(), backedge])
            };
            if next == head {
                break;
            }
            head = next;
        }

        *env = head;
        if frozen.is_some() {
            self.frozen.pop();
        }
    }

    // ---------- expresiones ----------

    fn eval(&mut self, e: &Expr, ctx: Ctx, env: &mut Env) {
        self.record_expression_access(
            e,
            match ctx {
                Ctx::Read => OwnershipAccess::Read,
                Ctx::Move => OwnershipAccess::Own,
            },
        );
        match e {
            Expr::Lit(_) => {}
            Expr::Name(n) => {
                let path = PlacePath {
                    root: n.clone(),
                    projections: Vec::new(),
                };
                if self.place_available(&path, env) {
                    self.use_name(n, ctx, env);
                }
            }
            Expr::Unary { expr, .. } => self.eval(expr, Ctx::Read, env),
            Expr::Binary { lhs, rhs, .. } => {
                self.eval(lhs, Ctx::Read, env);
                self.eval(rhs, Ctx::Read, env);
            }
            Expr::Field { obj, .. } => {
                if ctx == Ctx::Move {
                    self.move_place(e, env);
                } else if let Some(path) = place_path(e) {
                    self.place_available(&path, env);
                    self.eval_place_base(obj, env);
                } else {
                    self.eval(obj, Ctx::Read, env);
                }
            }
            Expr::Index { obj, index } => {
                if ctx == Ctx::Move {
                    self.err("no se puede mover un elemento por índice desconocido".to_string());
                    self.eval_place_base(obj, env);
                    self.eval(index, Ctx::Read, env);
                } else {
                    if let Some(path) = place_path(e) {
                        self.place_available(&path, env);
                    }
                    self.eval_place_base(obj, env);
                    self.eval(index, Ctx::Read, env);
                }
            }
            Expr::Try(inner) => self.eval(inner, ctx, env),
            Expr::Await(inner) => {
                let active_view = env.loans.iter().any(|loan| {
                    loan.holder
                        .as_ref()
                        .and_then(|holder| env.vars.get(holder))
                        .is_some_and(|var| var.ty == Ty::View)
                });
                if active_view {
                    self.err(
                        "no se puede suspender con una vista viva en el estado de la tarea"
                            .to_string(),
                    );
                }
                self.eval(inner, ctx, env);
            }
            Expr::Lambda { params, body } => {
                let mut captured = HashSet::new();
                expr_uses(body, &mut captured);
                for param in params {
                    captured.remove(param);
                }
                for name in captured {
                    if env.vars.get(&name).is_some_and(|var| var.ty == Ty::View) {
                        self.err(format!(
                            "una vista no puede escapar capturada por una función: {}",
                            name
                        ));
                    }
                }
                let mut inner = env.clone();
                for p in params {
                    inner.vars.insert(
                        p.clone(),
                        Var {
                            mutable: false,
                            ty: Ty::Unknown,
                            borrowed: false,
                            state: State::Live,
                        },
                    );
                }
                self.eval(body, Ctx::Read, &mut inner);
            }
            Expr::List(items) => {
                for item in items {
                    if self.infer(item, env) == Ty::View {
                        self.err("una vista no puede almacenarse en una List".to_string());
                        self.eval(item, Ctx::Read, env);
                    } else {
                        self.eval(item, Ctx::Move, env);
                    }
                }
            }
            Expr::Map(pairs) => {
                for (key, value) in pairs {
                    if self.infer(key, env) == Ty::View || self.infer(value, env) == Ty::View {
                        self.err("una vista no puede almacenarse en una Map".to_string());
                    }
                    self.eval(
                        key,
                        if self.infer(key, env) == Ty::View {
                            Ctx::Read
                        } else {
                            Ctx::Move
                        },
                        env,
                    );
                    self.eval(
                        value,
                        if self.infer(value, env) == Ty::View {
                            Ctx::Read
                        } else {
                            Ctx::Move
                        },
                        env,
                    );
                }
            }
            Expr::Call { callee, args } => self.call(callee, args, env),
        }
    }

    fn place_available(&mut self, path: &PlacePath, env: &Env) -> bool {
        let conflict = env.places.iter().find(|(candidate, state)| {
            **state != State::Live
                && candidate.root == path.root
                && (path.projections.starts_with(&candidate.projections)
                    || candidate.projections.starts_with(&path.projections))
        });
        if let Some((candidate, state)) = conflict {
            let place = format_place(candidate);
            let message = if *state == State::Moved {
                format!("el campo {} se usa después de haberse movido", place)
            } else {
                format!(
                    "el campo {} pudo haberse movido en una rama o iteración",
                    place
                )
            };
            self.err(message);
            false
        } else {
            true
        }
    }

    fn place_ancestors_live(&mut self, path: &PlacePath, env: &Env) -> bool {
        let conflict = env.places.iter().find(|(candidate, state)| {
            **state != State::Live
                && candidate.root == path.root
                && candidate.projections.len() < path.projections.len()
                && path.projections.starts_with(&candidate.projections)
        });
        if let Some((candidate, _)) = conflict {
            self.err(format!(
                "no se puede reinicializar {} porque su campo contenedor {} está movido",
                format_place(path),
                format_place(candidate)
            ));
            false
        } else {
            true
        }
    }

    fn move_place(&mut self, expr: &Expr, env: &mut Env) {
        let path = match place_path(expr) {
            Some(path) if !path.projections.is_empty() => path,
            _ => {
                self.err(
                    "no se puede demostrar el origen del campo que se intenta mover".to_string(),
                );
                return;
            }
        };
        if path
            .projections
            .iter()
            .any(|p| matches!(p, Projection::IndexUnknown))
        {
            self.err("no se puede mover un elemento por índice desconocido".to_string());
            return;
        }
        match self.infer_place_ty(expr, env) {
            Ty::Copy => {
                self.eval_place_base(expr, env);
                return;
            }
            Ty::Owned => {}
            Ty::View => {
                self.err("no se puede mover una vista almacenada en un campo".to_string());
                return;
            }
            Ty::Unknown => {
                self.err(
                    "no se puede demostrar el tipo del campo que se intenta mover".to_string(),
                );
                return;
            }
        }
        let root = match env.vars.get(&path.root) {
            Some(var) => var.clone(),
            None => {
                self.err("no se puede mover un campo cuyo propietario no es una variable local verificable".to_string());
                return;
            }
        };
        self.use_name(&path.root, Ctx::Read, env);
        if !self.place_available(&path, env) {
            return;
        }
        if root.borrowed {
            // Una proyección tomada de un parámetro prestado se clona al
            // consumirla; el campo original sigue inicializado.
            self.eval_place_base(expr, env);
            return;
        }
        self.check_active_loan_access(expr, Access::Own, env);
        self.check_frozen(&path.root);
        env.places.insert(path, State::Moved);
    }

    fn eval_place_base(&mut self, expr: &Expr, env: &mut Env) {
        match expr {
            Expr::Name(name) => self.use_name(name, Ctx::Read, env),
            Expr::Field { obj, .. } => self.eval_place_base(obj, env),
            Expr::Index { obj, index } => {
                self.eval_place_base(obj, env);
                self.eval(index, Ctx::Read, env);
            }
            other => self.eval(other, Ctx::Read, env),
        }
    }

    fn use_name(&mut self, n: &str, ctx: Ctx, env: &mut Env) {
        let var = match env.vars.get(n) {
            Some(v) => v.clone(),
            None => return, // función, módulo o global
        };
        match var.state {
            State::Moved => {
                self.err(format!("`{}` se usa después de haberse movido", n));
                return;
            }
            State::MaybeMoved => {
                self.err(format!(
                    "`{}` pudo haberse movido en una rama o iteración anterior",
                    n
                ));
                return;
            }
            State::Live => {}
        }
        if ctx == Ctx::Move && var.ty == Ty::View {
            self.err(format!(
                "no se puede mover ni almacenar la vista `{}`; su vida está ligada al origen",
                n
            ));
            return;
        }
        if ctx == Ctx::Move && var.ty == Ty::Owned {
            self.check_active_loan_access(&Expr::Name(n.to_string()), Access::Own, env);
            if var.borrowed {
                self.err(format!(
                    "no se puede mover `{}` porque es un préstamo; usa .clone() o recíbelo como `own`",
                    n
                ));
                return;
            }
            self.check_frozen(n);
            if let Some(v) = env.vars.get_mut(n) {
                v.state = State::Moved;
            }
        }
    }

    fn call(&mut self, callee: &Expr, args: &[Arg], env: &mut Env) {
        let resolved = self.resolve(callee, env);
        if matches!(resolved, Callee::Unknown) {
            let message = if matches!(callee, Expr::Name(n) if env.vars.contains_key(n)) {
                "llamada indirecta sin firma de ownership verificable"
            } else {
                "llamada sin contrato verificable; no se puede asumir que sea de solo lectura"
            };
            self.err(message.to_string());
        }
        let mut uses: Vec<ArgUse> = Vec::new();

        // Receptor del método
        if let Expr::Field { obj, .. } = callee {
            match &resolved {
                Callee::Method(sig) => {
                    let access = match sig.self_mode {
                        Some(Mode::Mut) => Access::Mut,
                        Some(Mode::Own) => Access::Own,
                        _ => Access::Read,
                    };
                    uses.push(ArgUse { expr: obj, access });
                }
                Callee::Unknown => {
                    self.eval(obj, Ctx::Read, env);
                }
                _ => {}
            }
        } else if !matches!(callee, Expr::Name(_)) {
            self.eval(callee, Ctx::Read, env);
        }

        // La firma verificable también fija la aridad; no se completa una
        // firma parcial suponiendo parámetros de lectura.
        if let Callee::Func(sig) | Callee::Method(sig) = &resolved {
            if sig.params.len() != args.len() {
                self.err(format!(
                    "la llamada espera {} argumento(s), pero recibió {}",
                    sig.params.len(),
                    args.len()
                ));
            }
        }

        // Argumentos y su modo de acceso
        for (i, a) in args.iter().enumerate() {
            let access = match &resolved {
                Callee::Func(sig) | Callee::Method(sig) => match sig.params.get(i) {
                    Some(Mode::Mut) => Access::Mut,
                    Some(Mode::Own) => Access::Own,
                    _ => Access::Read,
                },
                Callee::Ctor(_) => Access::Own,
                Callee::Unknown => Access::Read,
            };
            if a.mutable
                && matches!(
                    resolved,
                    Callee::Func(_) | Callee::Method(_) | Callee::Ctor(_)
                )
                && access != Access::Mut
            {
                self.err(format!(
                    "el argumento {} se pasa con `mut` pero el parámetro no es `mut`",
                    i + 1
                ));
            }
            uses.push(ArgUse {
                expr: &a.value,
                access,
            });
        }

        // Construye préstamos temporales para toda la llamada antes de
        // evaluar argumentos. Así el orden de evaluación no oculta aliasing.
        let loans: Vec<Loan> = uses
            .iter()
            .filter_map(|use_| {
                let place = place_path(use_.expr)?;
                let kind = match use_.access {
                    Access::Read => LoanKind::Shared,
                    Access::Mut => LoanKind::Mutable,
                    Access::Own => LoanKind::Owned,
                };
                Some(Loan {
                    place,
                    kind,
                    holder: None,
                })
            })
            .collect();

        let mut conflicts = HashSet::new();
        for i in 0..loans.len() {
            for j in (i + 1)..loans.len() {
                let compatible =
                    loans[i].kind == LoanKind::Shared && loans[j].kind == LoanKind::Shared;
                if !compatible
                    && places_overlap(&loans[i].place, &loans[j].place)
                    && conflicts.insert(loans[i].place.root.clone())
                {
                    self.err(format!(
                        "`{}` aparece varias veces en la misma llamada y al menos una vez como `mut` o `own`",
                        loans[i].place.root
                    ));
                }
            }
        }

        // Evaluación en orden
        for u in &uses {
            self.eval_use(u.expr, u.access, env);
        }
    }

    fn eval_use(&mut self, expr: &Expr, access: Access, env: &mut Env) {
        self.record_expression_access(
            expr,
            match access {
                Access::Read => OwnershipAccess::Read,
                Access::Mut => OwnershipAccess::Mut,
                Access::Own => OwnershipAccess::Own,
            },
        );
        if access != Access::Read && self.infer(expr, env) == Ty::View {
            self.err("una vista solo puede pasarse por lectura y durante la llamada".to_string());
            return;
        }
        self.check_active_loan_access(expr, access, env);
        match access {
            Access::Read => self.eval(expr, Ctx::Read, env),
            Access::Mut => {
                self.eval(expr, Ctx::Read, env);
                if let Some(root) = root_name(expr) {
                    let mutable = env.vars.get(&root).map(|v| v.mutable);
                    if mutable == Some(false) {
                        self.err(format!(
                            "`{}` no es mutable: declárala con `var` (o como parámetro `mut`) para pasarla como `mut`",
                            root
                        ));
                    }
                    self.check_frozen(&root);
                }
            }
            Access::Own => self.eval(expr, Ctx::Move, env),
        }
    }

    fn resolve(&self, callee: &Expr, env: &Env) -> Callee {
        match callee {
            Expr::Name(function) => {
                if let Some(sig) = env.callables.get(function) {
                    return Callee::Func(sig.clone());
                }
                if let Some(sig) = self.fns.get(function) {
                    return Callee::Func(sig.clone());
                }
                if let Some(sig) = builtin_fn_sig(function) {
                    return Callee::Func(sig);
                }
                if is_upper(function) {
                    return Callee::Ctor(function.clone());
                }
                Callee::Unknown
            }
            Expr::Field { obj, name } => {
                if let Expr::Name(module_or_type) = &**obj {
                    if let Some(sig) = self
                        .external_fns
                        .get(&(module_or_type.clone(), name.clone()))
                    {
                        return Callee::Func(sig.clone());
                    }
                    if let Some(contract) = self
                        .contracts
                        .function(&format!("{}.{}", module_or_type, name))
                    {
                        return Callee::Func(self.external_sig(contract));
                    }
                    if is_upper(module_or_type) {
                        if is_upper(name) {
                            return Callee::Ctor(name.clone());
                        }
                        return Callee::Unknown;
                    }
                }

                if let Some(root) = root_name(obj) {
                    if env.vars.contains_key(&root) {
                        if let Expr::Name(receiver) = &**obj {
                            if let Some(head) = self.head_of_var(&root) {
                                if let Some(sig) =
                                    self.methods_by_type.get(&(head.clone(), name.clone()))
                                {
                                    return Callee::Method(sig.clone());
                                }
                                if let Some(contract) = self.contracts.method(&head, name) {
                                    return Callee::Method(self.external_sig(contract));
                                }
                                if let Some(sig) = builtin_method_sig(&head, name) {
                                    return Callee::Method(sig);
                                }
                                if let Some(traits) =
                                    self.generic_traits.get(&(self.cur_fn.clone(), head))
                                {
                                    for trait_name in traits {
                                        if let Some(sig) = self
                                            .trait_methods
                                            .get(&(trait_name.clone(), name.clone()))
                                        {
                                            return Callee::Method(sig.clone());
                                        }
                                    }
                                }
                            } else if receiver == "self" {
                                if let Some((trait_name, _)) = self.cur_fn.split_once('.') {
                                    if let Some(sig) = self
                                        .trait_methods
                                        .get(&(trait_name.to_string(), name.clone()))
                                    {
                                        return Callee::Method(sig.clone());
                                    }
                                }
                            }
                        }
                    }
                } else if let Some(head) = self.head_of_expr(obj, env) {
                    if let Some(contract) = self.contracts.method(&head, name) {
                        return Callee::Method(self.external_sig(contract));
                    }
                    if let Some(sig) = builtin_method_sig(&head, name) {
                        return Callee::Method(sig);
                    }
                }
                Callee::Unknown
            }
            _ => Callee::Unknown,
        }
    }

    fn head_of_expr(&self, expr: &Expr, env: &Env) -> Option<String> {
        match expr {
            Expr::Name(name) => self.head_of_var(name),
            Expr::Lit(Literal::Str(_)) => Some("String".to_string()),
            Expr::Call { callee, .. } => match self.resolve(callee, env) {
                Callee::Func(sig) | Callee::Method(sig) => sig.ret_head,
                Callee::Ctor(name) => Some(name),
                Callee::Unknown => None,
            },
            _ => None,
        }
    }

    fn view_sources(&self, expr: &Expr, env: &Env) -> Vec<PlacePath> {
        match expr {
            Expr::Call { callee, args } => {
                let sig = match self.resolve(callee, env) {
                    Callee::Func(sig) | Callee::Method(sig) => sig,
                    _ => return Vec::new(),
                };
                if sig.from_self {
                    if let Expr::Field { obj, .. } = &**callee {
                        place_path(obj).into_iter().collect()
                    } else {
                        Vec::new()
                    }
                } else {
                    sig.from
                        .and_then(|index| args.get(index))
                        .and_then(|arg| place_path(&arg.value))
                        .into_iter()
                        .collect()
                }
            }
            Expr::Name(name) => env
                .loans
                .iter()
                .filter(|loan| loan.holder.as_deref() == Some(name.as_str()))
                .map(|loan| loan.place.clone())
                .collect(),
            Expr::Field { .. } | Expr::Index { .. } => place_path(expr).into_iter().collect(),
            _ => Vec::new(),
        }
    }

    fn infer_place_ty(&self, expr: &Expr, _env: &Env) -> Ty {
        let path = match place_path(expr) {
            Some(path) => path,
            None => return Ty::Unknown,
        };
        let mut head = match self
            .facts
            .heads
            .get(&(self.cur_fn.clone(), path.root.clone()))
        {
            Some(head) if head != "?" => head.clone(),
            _ => return Ty::Unknown,
        };
        let mut result = Ty::Unknown;
        for projection in &path.projections {
            match projection {
                Projection::Field(name) => {
                    let field_ty = match self.field_types.get(&(head.clone(), name.clone())) {
                        Some(field_ty) => field_ty,
                        None => return Ty::Unknown,
                    };
                    result = self.ty_of(field_ty);
                    head = field_ty.name.clone();
                }
                Projection::IndexUnknown => return Ty::Unknown,
            }
        }
        result
    }

    fn infer(&self, e: &Expr, env: &Env) -> Ty {
        match e {
            Expr::Lit(_) => Ty::Copy,
            Expr::Unary { .. } => Ty::Copy,
            Expr::Binary { op, .. } => match op {
                BinOp::Add => Ty::Unknown, // podría ser concatenación de strings
                _ => Ty::Copy,
            },
            Expr::Name(n) => env.vars.get(n).map(|v| v.ty).unwrap_or(Ty::Unknown),
            Expr::List(_) | Expr::Map(_) => Ty::Owned,
            Expr::Field { .. } => self.infer_place_ty(e, env),
            Expr::Call { callee, .. } => match self.resolve(callee, env) {
                Callee::Func(sig) | Callee::Method(sig) => sig.ret,
                Callee::Ctor(n) => {
                    if self.copy_types.contains(&n) {
                        Ty::Copy
                    } else {
                        Ty::Owned
                    }
                }
                Callee::Unknown => Ty::Unknown,
            },
            _ => Ty::Unknown,
        }
    }
}

fn expr_uses(expr: &Expr, out: &mut HashSet<String>) {
    match expr {
        Expr::Lit(_) => {}
        Expr::Name(name) => {
            out.insert(name.clone());
        }
        Expr::Unary { expr, .. } | Expr::Try(expr) | Expr::Await(expr) => expr_uses(expr, out),
        Expr::Binary { lhs, rhs, .. } => {
            expr_uses(lhs, out);
            expr_uses(rhs, out);
        }
        Expr::Call { callee, args } => {
            expr_uses(callee, out);
            for arg in args {
                expr_uses(&arg.value, out);
            }
        }
        Expr::Field { obj, .. } => expr_uses(obj, out),
        Expr::Index { obj, index } => {
            expr_uses(obj, out);
            expr_uses(index, out);
        }
        Expr::Lambda { params, body } => {
            let mut captured = HashSet::new();
            expr_uses(body, &mut captured);
            for param in params {
                captured.remove(param);
            }
            out.extend(captured);
        }
        Expr::List(items) => {
            for item in items {
                expr_uses(item, out);
            }
        }
        Expr::Map(items) => {
            for (key, value) in items {
                expr_uses(key, out);
                expr_uses(value, out);
            }
        }
    }
}

fn pattern_bound_names(pattern: &Pattern) -> HashSet<String> {
    let mut names = Vec::new();
    pattern_names(pattern, &mut names);
    names.into_iter().collect()
}

/// Calcula live-in y registra live-out por línea. Las ramas unen sus
/// necesidades; los bucles resuelven su ecuación hasta estabilizarse.
fn compute_live_after(
    stmts: &[Stmt],
    live_out: &HashSet<String>,
    after: &mut HashMap<usize, HashSet<String>>,
) -> HashSet<String> {
    let mut live = live_out.clone();
    for stmt in stmts.iter().rev() {
        after.insert(stmt.line, live.clone());
        live = match &stmt.kind {
            StmtKind::Let { name, value, .. } => {
                let mut uses = HashSet::new();
                expr_uses(value, &mut uses);
                live.remove(name);
                live.extend(uses);
                live
            }
            StmtKind::Assign { target, value } => {
                let mut uses = HashSet::new();
                expr_uses(value, &mut uses);
                if let Expr::Name(name) = target {
                    live.remove(name);
                } else {
                    expr_uses(target, &mut uses);
                }
                live.extend(uses);
                live
            }
            StmtKind::Return(value) => {
                let mut uses = HashSet::new();
                if let Some(value) = value {
                    expr_uses(value, &mut uses);
                }
                uses
            }
            StmtKind::Expr(expr) => {
                let mut uses = HashSet::new();
                expr_uses(expr, &mut uses);
                live.extend(uses);
                live
            }
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut incoming = live.clone();
                if let Some(body) = else_body {
                    incoming.extend(compute_live_after(body, &live, after));
                }
                for (condition, body) in branches {
                    incoming.extend(compute_live_after(body, &live, after));
                    expr_uses(condition, &mut incoming);
                }
                incoming
            }
            StmtKind::While { cond, body } => {
                let mut head = live.clone();
                loop {
                    let body_in = compute_live_after(body, &head, after);
                    let mut next = live.clone();
                    next.extend(body_in);
                    expr_uses(cond, &mut next);
                    if next == head {
                        break;
                    }
                    head = next;
                }
                head
            }
            StmtKind::For {
                pattern,
                iter,
                body,
                ..
            } => {
                let bound = pattern_bound_names(pattern);
                let mut head = live.clone();
                loop {
                    let mut body_out = head.clone();
                    for name in &bound {
                        body_out.remove(name);
                    }
                    let mut body_in = compute_live_after(body, &body_out, after);
                    for name in &bound {
                        body_in.remove(name);
                    }
                    let mut next = live.clone();
                    next.extend(body_in);
                    expr_uses(iter, &mut next);
                    if next == head {
                        break;
                    }
                    head = next;
                }
                head
            }
            StmtKind::Match { scrutinee, arms } => {
                let mut incoming = live.clone();
                expr_uses(scrutinee, &mut incoming);
                for arm in arms {
                    let bound = pattern_bound_names(&arm.pattern);
                    let mut arm_out = live.clone();
                    for name in &bound {
                        arm_out.remove(name);
                    }
                    let mut arm_in = compute_live_after(&arm.body, &arm_out, after);
                    for name in &bound {
                        arm_in.remove(name);
                    }
                    incoming.extend(arm_in);
                }
                incoming
            }
            StmtKind::Break | StmtKind::Continue => live,
        };
    }
    live
}

// ---------- utilidades ----------

fn merge(base: &Env, envs: &[Env]) -> Env {
    let mut out = base.clone();
    if envs.is_empty() {
        return out;
    }
    out.loans.clear();
    out.callables.clear();
    if let Some(first) = envs.first() {
        for (name, sig) in &first.callables {
            if envs.iter().all(|e| e.callables.get(name) == Some(sig)) {
                out.callables.insert(name.clone(), sig.clone());
            }
        }
    }
    for e in envs {
        for loan in &e.loans {
            if !out.loans.contains(loan) {
                out.loans.push(loan.clone());
            }
        }
    }
    out.places.clear();
    let mut place_keys = HashSet::new();
    for env in envs {
        place_keys.extend(env.places.keys().cloned());
    }
    for place in place_keys {
        let states: Vec<State> = envs
            .iter()
            .map(|env| env.places.get(&place).copied().unwrap_or(State::Live))
            .collect();
        let state = if states.iter().all(|state| *state == State::Moved) {
            State::Moved
        } else if states.iter().all(|state| *state == State::Live) {
            State::Live
        } else {
            State::MaybeMoved
        };
        if state != State::Live {
            out.places.insert(place, state);
        }
    }
    for (name, var) in out.vars.iter_mut() {
        let mut live = false;
        let mut moved = false;
        for e in envs {
            match e.vars.get(name).map(|v| v.state) {
                Some(State::Moved) => moved = true,
                Some(State::MaybeMoved) => {
                    live = true;
                    moved = true;
                }
                _ => live = true,
            }
        }
        var.state = match (live, moved) {
            (true, false) => State::Live,
            (false, true) => State::Moved,
            _ => State::MaybeMoved,
        };
    }
    out
}

fn is_upper(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_uppercase())
}

fn derives_copy(attrs: &[Attr]) -> bool {
    attrs
        .iter()
        .any(|a| a.name == "derive" && a.args.iter().any(|x| x == "Copy"))
}

/// Variable raíz de un lugar: `a`, `a.b`, `a[i].c` → "a".
fn root_name(e: &Expr) -> Option<String> {
    match e {
        Expr::Name(n) => Some(n.clone()),
        Expr::Field { obj, .. } => root_name(obj),
        Expr::Index { obj, .. } => root_name(obj),
        _ => None,
    }
}

/// Descompone un lugar en raíz y proyecciones. Los índices se consideran
/// potencialmente aliasados hasta disponer de una prueba de disjunción.
fn format_place(place: &PlacePath) -> String {
    let mut value = place.root.clone();
    for projection in &place.projections {
        match projection {
            Projection::Field(field) => value.push_str(&format!(".{}", field)),
            Projection::IndexUnknown => value.push_str("[_]"),
        }
    }
    value
}

fn place_path(e: &Expr) -> Option<PlacePath> {
    match e {
        Expr::Name(n) => Some(PlacePath {
            root: n.clone(),
            projections: Vec::new(),
        }),
        Expr::Field { obj, name } => {
            let mut place = place_path(obj)?;
            place.projections.push(Projection::Field(name.clone()));
            Some(place)
        }
        Expr::Index { obj, .. } => {
            let mut place = place_path(obj)?;
            place.projections.push(Projection::IndexUnknown);
            Some(place)
        }
        _ => None,
    }
}

/// Nombres que introduce un patrón (los nombres con mayúscula inicial se
/// consideran variantes sin datos, no variables).
fn pattern_names(p: &Pattern, out: &mut Vec<String>) {
    match p {
        Pattern::Bind(n) => {
            if !is_upper(n) {
                out.push(n.clone());
            }
        }
        Pattern::Variant { args, .. } => {
            for a in args {
                pattern_names(a, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn errores(src: &str) -> Vec<String> {
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let programa = Parser::new(tokens).parse_program().expect("parser");
        check_program(&programa)
            .into_iter()
            .map(|e| e.msg)
            .collect()
    }

    fn contiene(errs: &[String], trozo: &str) -> bool {
        errs.iter().any(|e| e.contains(trozo))
    }

    const CONSUMIR: &str = "fn consumir(b: own Buffer):\n    return\n\n";

    #[test]
    fn los_prestamos_se_liberan_despues_del_ultimo_uso() {
        let src = "fn f(a: Buffer):\n    print(a)\n    print(1)\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        let body = match &program.items[0] {
            Item::Fn(f) => f.body.as_ref().expect("body"),
            _ => panic!("función"),
        };
        let (_, facts) = crate::typeck::analyze(&program);
        let mut checker = Checker::new(&program, facts);
        checker.cur_fn = "f".into();
        compute_live_after(body, &HashSet::new(), &mut checker.live_after);
        let mut env = Env::default();
        env.loans.push(Loan {
            place: PlacePath {
                root: "a".into(),
                projections: vec![],
            },
            kind: LoanKind::Shared,
            holder: Some("a".into()),
        });
        checker.block(body, &mut env);
        assert!(
            env.loans.is_empty(),
            "el préstamo debe terminar tras print(a)"
        );
    }

    #[test]
    fn el_ultimo_uso_se_calcula_a_traves_de_ramas() {
        let src = "fn f(a: Buffer, c: Bool):\n    if c:\n        print(a)\n    print(a)\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        let body = match &program.items[0] {
            Item::Fn(f) => f.body.as_ref().expect("body"),
            _ => panic!("función"),
        };
        let mut after = HashMap::new();
        compute_live_after(body, &HashSet::new(), &mut after);
        let if_line = body[0].line;
        assert!(
            after[&if_line].contains("a"),
            "el uso posterior a la rama mantiene vivo el préstamo"
        );
        let branch_body = match &body[0].kind {
            StmtKind::If { branches, .. } => &branches[0].1,
            _ => panic!("if"),
        };
        assert!(after[&branch_body[0].line].contains("a"));
    }

    #[test]
    fn bucle_se_analiza_hasta_estabilizar_estado_maybe_moved() {
        let src = format!(
            "{}fn f(c: Bool, d: Bool):\n    x = Buffer(1)\n    while c:\n        if d:\n            consumir(x)\n",
            CONSUMIR
        );
        let e = errores(&src);
        assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
    }

    #[test]
    fn un_prestamo_activo_bloquea_acceso_mutable_solapado() {
        let src = "fn f(data: Buffer):\n    return\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        let (_, facts) = crate::typeck::analyze(&program);
        let mut checker = Checker::new(&program, facts);
        checker.cur_fn = "f".into();
        let env = Env {
            vars: HashMap::new(),
            loans: vec![Loan {
                place: PlacePath {
                    root: "data".into(),
                    projections: vec![],
                },
                kind: LoanKind::Shared,
                holder: Some("vista".into()),
            }],
            callables: HashMap::new(),
            places: HashMap::new(),
        };
        checker.check_active_loan_access(&Expr::Name("data".into()), Access::Mut, &env);
        assert!(
            checker
                .errors
                .iter()
                .any(|e| e.msg.contains("préstamo compartido")),
            "{:?}",
            checker.errors
        );
    }

    #[test]
    fn vista_rust_from_param_conserva_prestamo_hasta_el_ultimo_uso() {
        let source = r#"
import rust_math
extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text
    fn append(text: mut String) -> Unit
fn main():
    var text = "Vega"
    view = rust_math.prefix(text)
    rust_math.append(mut text)
    print(view)
"#;
        let errors = errores(source);
        assert!(contiene(&errors, "préstamo compartido"), "{:?}", errors);
    }

    #[test]
    fn vista_rust_from_param_libera_prestamo_tras_el_ultimo_uso() {
        let source = r#"
import rust_math
extern "Rust" rust_math:
    fn prefix(text: read String) -> str from text
    fn append(text: mut String) -> Unit
fn main():
    var text = "Vega"
    view = rust_math.prefix(text)
    print(view)
    rust_math.append(mut text)
"#;
        let errors = errores(source);
        assert!(errors.is_empty(), "{:?}", errors);
    }

    #[test]
    fn rutas_de_lugares_respetan_campos_y_prefijos() {
        let root = PlacePath {
            root: "p".into(),
            projections: vec![],
        };
        let a = PlacePath {
            root: "p".into(),
            projections: vec![Projection::Field("a".into())],
        };
        let b = PlacePath {
            root: "p".into(),
            projections: vec![Projection::Field("b".into())],
        };
        assert!(places_overlap(&root, &a));
        assert!(places_overlap(&a, &root));
        assert!(!places_overlap(&a, &b));
    }

    #[test]
    fn indices_desconocidos_se_consideran_potencialmente_aliasados() {
        let a = PlacePath {
            root: "xs".into(),
            projections: vec![Projection::IndexUnknown],
        };
        let b = a.clone();
        assert!(places_overlap(&a, &b));
        let campo = PlacePath {
            root: "xs".into(),
            projections: vec![Projection::Field("items".into())],
        };
        assert!(!places_overlap(&a, &campo));
    }

    #[test]
    fn varios_prestamos_de_lectura_en_una_llamada_son_validos() {
        let src = "fn leer(a: Buffer, b: Buffer):\n    return\n\nfn f():\n    x = Buffer(1)\n    leer(x, x)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn campos_disjuntos_admiten_prestamos_mutables_simultaneos() {
        let src = "struct Par:\n    a: Buffer\n    b: Buffer\n\nfn intercambiar(a: mut Buffer, b: mut Buffer):\n    return\n\nfn f():\n    var p = Par(Buffer(1), Buffer(2))\n    intercambiar(mut p.a, mut p.b)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn raiz_y_campo_no_admiten_prestamos_mutables_simultaneos() {
        let src = "struct Caja:\n    valor: Buffer\n\nfn usar(a: mut Caja, b: Buffer):\n    return\n\nfn f():\n    var c = Caja(Buffer(1))\n    usar(mut c, c.valor)\n";
        let e = errores(src);
        assert!(contiene(&e, "varias veces"), "{:?}", e);
    }

    #[test]
    fn uso_despues_de_mover() {
        let e = errores("fn f():\n    a = Buffer(8)\n    b = a\n    print(a)\n");
        assert!(
            contiene(&e, "`a` se usa después de haberse movido"),
            "{:?}",
            e
        );
    }

    #[test]
    fn usar_varias_veces_sin_mover_es_valido() {
        let e = errores("fn f():\n    a = Buffer(8)\n    print(a)\n    print(a)\n");
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn mut_y_lectura_en_la_misma_llamada() {
        let e = errores("fn g(a: mut Buffer, b: Buffer):\n    return\n\nfn f():\n    var x = Buffer(1)\n    g(mut x, x)\n");
        assert!(contiene(&e, "varias veces"), "{:?}", e);
    }

    #[test]
    fn campos_distintos_no_se_consideran_alias_mutable() {
        let src = "struct Par:\n    a: Buffer\n    b: Buffer\n\nfn crear(p: Par) -> Par:\n    return Par(p.a, p.b)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn el_mismo_campo_sigue_siendo_alias_mutable() {
        let src = "struct Par:\n    a: Buffer\n\nfn usar(a: mut Buffer, b: Buffer):\n    return\n\nfn f():\n    var p = Par(Buffer(1))\n    usar(mut p.a, p.a)\n";
        let e = errores(src);
        assert!(contiene(&e, "varias veces"), "{:?}", e);
    }

    #[test]
    fn tal_vez_movido_tras_if() {
        let src = format!(
            "{}fn f(c: Bool):\n    x = Buffer(1)\n    if c:\n        consumir(x)\n    print(x)\n",
            CONSUMIR
        );
        let e = errores(&src);
        assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
    }

    #[test]
    fn rama_que_termina_en_return_no_cuenta() {
        let src = format!(
            "{}fn f(c: Bool):\n    x = Buffer(1)\n    if c:\n        consumir(x)\n        return\n    print(x)\n",
            CONSUMIR
        );
        let e = errores(&src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn mover_dentro_de_un_bucle() {
        let src = format!(
            "{}fn f():\n    x = Buffer(1)\n    while true:\n        consumir(x)\n",
            CONSUMIR
        );
        let e = errores(&src);
        assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
    }

    #[test]
    fn reasignar_variable_inmutable() {
        let e = errores("fn f():\n    x = 1\n    x = 2\n");
        assert!(contiene(&e, "no es mutable"), "{:?}", e);
        let ok = errores("fn f():\n    var y = 1\n    y = 2\n");
        assert!(ok.is_empty(), "{:?}", ok);
    }

    #[test]
    fn no_se_mueve_un_prestamo() {
        let e = errores("fn g(b: Buffer):\n    c = b\n    return\n");
        assert!(contiene(&e, "préstamo"), "{:?}", e);
        let ok = errores("fn g(n: Int):\n    c = n\n    d = n\n    return\n");
        assert!(ok.is_empty(), "{:?}", ok);
    }

    #[test]
    fn mut_requiere_variable_mutable() {
        let pre = "fn llenar(b: mut Buffer):\n    return\n\n";
        let e = errores(&format!(
            "{}fn f():\n    x = Buffer(1)\n    llenar(mut x)\n",
            pre
        ));
        assert!(contiene(&e, "no es mutable"), "{:?}", e);
        let ok = errores(&format!(
            "{}fn f():\n    var x = Buffer(1)\n    llenar(mut x)\n",
            pre
        ));
        assert!(ok.is_empty(), "{:?}", ok);
    }

    #[test]
    fn mut_sobrante_en_la_llamada() {
        let src =
            "fn leer(b: Buffer):\n    return\n\nfn f():\n    var x = Buffer(1)\n    leer(mut x)\n";
        let e = errores(src);
        assert!(contiene(&e, "el parámetro no es `mut`"), "{:?}", e);
    }

    #[test]
    fn lista_congelada_durante_el_for() {
        let e = errores(
            "fn f():\n    var lista: List[Int] = []\n    for x in lista:\n        lista.push(x)\n",
        );
        assert!(contiene(&e, "congelada"), "{:?}", e);
    }

    #[test]
    fn modificar_campo_de_self_exige_mut_self() {
        let mal =
            errores("impl User:\n    fn renombrar(self, n: own String):\n        self.name = n\n");
        assert!(contiene(&mal, "no puedes modificar `self`"), "{:?}", mal);
        let bien = errores(
            "impl User:\n    fn renombrar(mut self, n: own String):\n        self.name = n\n",
        );
        assert!(bien.is_empty(), "{:?}", bien);
    }

    #[test]
    fn metodo_own_self_mueve_el_receptor() {
        let src = "struct Cuenta:\n    id: Int\n\nimpl Cuenta:\n    fn cerrar(own self):\n        return\n\nfn f():\n    c = Cuenta(1)\n    c.cerrar()\n    c.cerrar()\n";
        let e = errores(src);
        assert!(
            contiene(&e, "`c` se usa después de haberse movido"),
            "{:?}",
            e
        );
    }

    fn completos(src: &str) -> Vec<CheckError> {
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let programa = Parser::new(tokens).parse_program().expect("parser");
        check_program(&programa)
    }

    #[test]
    fn los_errores_llevan_la_linea() {
        let e = completos("fn f():\n    a = Buffer(8)\n    b = a\n    print(a)\n");
        assert_eq!(e.len(), 1, "{:?}", e);
        assert_eq!(e[0].line, 4);
        assert!(e[0].to_string().contains("línea 4"), "{}", e[0]);
    }

    #[test]
    fn copy_se_deduce_de_los_tipos_inferidos() {
        let src = "fn g() -> Option[Int]:\n    return None\n\nfn f():\n    a = g()\n    b = a\n    c = a\n    print(b)\n    print(c)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn metodos_con_el_mismo_nombre_en_tipos_distintos() {
        let src = "struct A:\n    x: Int\n\nstruct B:\n    x: Int\n\nimpl A:\n    fn cerrar(own self):\n        return\n\nimpl B:\n    fn cerrar(self):\n        return\n\nfn f():\n    a = A(1)\n    a.cerrar()\n    a.cerrar()\n    b = B(1)\n    b.cerrar()\n    b.cerrar()\n";
        let e = errores(src);
        assert!(
            contiene(&e, "`a` se usa después de haberse movido"),
            "{:?}",
            e
        );
        assert!(!contiene(&e, "`b`"), "{:?}", e);
    }

    #[test]
    fn elemento_de_un_for_no_se_puede_mover() {
        let src = "struct Buf:\n    n: Int\n\nfn consumir(b: own Buf):\n    return\n\nfn f(items: List[Buf]):\n    for it in items:\n        consumir(it)\n";
        let e = errores(src);
        assert!(contiene(&e, "préstamo"), "{:?}", e);
    }

    #[test]
    fn push_mueve_el_argumento_a_la_lista() {
        let src = "fn f():\n    var xs: List[String] = []\n    s = \"a\" + \"b\"\n    xs.push(s)\n    print(s)\n";
        let e = errores(src);
        assert!(
            contiene(&e, "`s` se usa después de haberse movido"),
            "{:?}",
            e
        );
    }

    #[test]
    fn vista_from_congela_origen_hasta_ultimo_uso() {
        let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f():\n    var texto = \"hola\"\n    v = vista(texto)\n    texto.push(\"!\")\n    print(v)\n";
        let e = errores(src);
        assert!(contiene(&e, "préstamo compartido"), "{:?}", e);
    }

    #[test]
    fn vista_from_permite_mutar_origen_despues_del_ultimo_uso() {
        let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f():\n    var texto = \"hola\"\n    v = vista(texto)\n    print(v)\n    texto.push(\"!\")\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn las_vistas_asignadas_en_ramas_conservan_todos_los_origenes_posibles() {
        let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f(c: Bool):\n    var a = \"a\"\n    var b = \"b\"\n    var v = vista(a)\n    if c:\n        v = vista(b)\n    a.push(\"!\")\n    b.push(\"!\")\n    print(v)\n";
        let e = errores(src);
        assert!(contiene(&e, "préstamo compartido"), "{:?}", e);
        assert!(e.iter().any(|m| m.contains("`a`")), "{:?}", e);
        assert!(e.iter().any(|m| m.contains("`b`")), "{:?}", e);
    }

    #[test]
    fn llamada_indirecta_con_alias_a_funcion_conserva_su_firma() {
        let src = "fn leer(x: Buffer):\n    return\n\nfn f():\n    x = Buffer(1)\n    g = leer\n    g(x)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn llamada_indirecta_con_firma_detecta_alias_mutable() {
        let src = "fn usar(a: mut Buffer, b: Buffer):\n    return\n\nfn f():\n    var x = Buffer(1)\n    g = usar\n    g(mut x, x)\n";
        let e = errores(src);
        assert!(contiene(&e, "varias veces"), "{:?}", e);
    }

    #[test]
    fn llamada_indirecta_sin_firma_de_ownership_se_rechaza() {
        let src = "fn f(g: Fn):\n    g()\n";
        let e = errores(src);
        assert!(contiene(&e, "llamada indirecta"), "{:?}", e);
    }

    #[test]
    fn contrato_externo_verifica_tipos_y_mueve_argumento_own() {
        let src = "import db\n\nstruct Caja:\n    valor: Int\n\nfn f(conn: db.Conn, caja: own Caja):\n    conn.consume(caja)\n    print(caja.valor)\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        let contracts =
            ContractRegistry::parse("method db.Conn.consume(Caja) -> Unit ; self=read ; modes=own")
                .expect("contrato");
        let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
        assert!(type_errors.is_empty(), "{:?}", type_errors);
        let errors = check_program_with(&program, facts);
        assert!(
            errors
                .iter()
                .any(|e| e.msg.contains("se usa después de haberse movido")),
            "{:?}",
            errors
        );
    }

    #[test]
    fn contrato_externo_de_vista_congela_receptor_hasta_ultimo_uso() {
        let src = "import db\n\nfn f(req: mut db.Request):\n    v = req.param(\"id\")\n    req.touch()\n    print(v)\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        let contracts = ContractRegistry::parse(
            "method db.Request.param(String) -> str ; self=read ; modes=read ; from=self\nmethod db.Request.touch() -> Unit ; self=mut ; modes=",
        ).expect("contratos");
        let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
        assert!(type_errors.is_empty(), "{:?}", type_errors);
        let errors = check_program_with(&program, facts);
        assert!(
            errors.iter().any(|e| e.msg.contains("préstamo compartido")),
            "{:?}",
            errors
        );
    }

    #[test]
    fn contrato_externo_de_vista_libera_receptor_despues_del_ultimo_uso() {
        let src = "import db\n\nfn f(req: mut db.Request):\n    v = req.param(\"id\")\n    print(v)\n    req.touch()\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        let contracts = ContractRegistry::parse(
            "method db.Request.param(String) -> str ; self=read ; modes=read ; from=self\nmethod db.Request.touch() -> Unit ; self=mut ; modes=",
        ).expect("contratos");
        let (type_errors, facts) = crate::typeck::analyze_with_contracts(&program, contracts);
        assert!(type_errors.is_empty(), "{:?}", type_errors);
        let errors = check_program_with(&program, facts);
        assert!(errors.is_empty(), "{:?}", errors);
    }

    #[test]
    fn mover_un_campo_copy_no_mueve_el_campo() {
        let src = "struct Pair:\n    id: Int\n    name: String\n\nfn f(p: own Pair):\n    id = p.id\n    print(p.id)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn mover_un_campo_anidado_preserva_el_campo_hermano() {
        let src = "struct Buffer:\n    value: Int\n\nstruct Inner:\n    left: Buffer\n    right: Buffer\n\nstruct Outer:\n    inner: Inner\n    other: Buffer\n\nfn f(p: own Outer):\n    left = p.inner.left\n    print(p.inner.right.value)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn mover_un_campo_no_invalida_sus_hermanos() {
        let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair):\n    left = p.left\n    print(p.right.value)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn leer_un_campo_movido_se_rechaza() {
        let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair):\n    left = p.left\n    print(p.left.value)\n";
        let e = errores(src);
        assert!(contiene(&e, "campo p.left"), "{:?}", e);
    }

    #[test]
    fn reinicializar_un_campo_movido_restablece_su_estado() {
        let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair):\n    left = p.left\n    p.left = Buffer(9)\n    print(p.left.value)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn consumir_un_campo_prestado_lo_clona_y_no_mueve_el_origen() {
        let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n\nfn f(p: Pair):\n    left = p.left\n    print(p.left.value)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn mover_un_campo_no_permite_mover_luego_la_raiz_completa() {
        let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair):\n    left = p.left\n    whole = p\n";
        let e = errores(src);
        assert!(contiene(&e, "campo p.left"), "{:?}", e);
    }

    #[test]
    fn movimiento_parcial_en_una_rama_se_une_como_maybe_moved() {
        let src = "struct Buffer:\n    value: Int\n\nstruct Pair:\n    left: Buffer\n    right: Buffer\n\nfn f(p: own Pair, cond: Bool):\n    if cond:\n        left = p.left\n    print(p.left.value)\n";
        let e = errores(src);
        assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
    }

    #[test]
    fn no_se_mueve_un_elemento_con_indice_dinamico_o_desconocido() {
        let src = "struct Buffer:\n    value: Int\n\nfn f(xs: own List[Buffer]):\n    x = xs[0]\n";
        let e = errores(src);
        assert!(contiene(&e, "índice desconocido"), "{:?}", e);
    }

    #[test]
    fn una_vista_no_escapa_capturada_por_lambda() {
        let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f():\n    var texto = \"hola\"\n    v = vista(texto)\n    captura = |x| v\n";
        let e = errores(src);
        assert!(contiene(&e, "vista no puede escapar capturada"), "{:?}", e);
    }

    #[test]
    fn una_vista_no_se_almacena_en_una_lista() {
        let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f():\n    var texto = \"hola\"\n    xs = [vista(texto)]\n";
        let e = errores(src);
        assert!(contiene(&e, "no puede almacenarse en una List"), "{:?}", e);
    }

    #[test]
    fn una_vista_viva_no_cruza_await() {
        let src = "fn vista(s: String) -> str from s:\n    return s\n\nasync fn pendiente() -> Int:\n    return 1\n\nfn f():\n    var texto = \"hola\"\n    v = vista(texto)\n    n = await pendiente()\n    print(v)\n";
        let e = errores(src);
        assert!(contiene(&e, "vista viva"), "{:?}", e);
    }

    #[test]
    fn todas_las_rutas_de_un_alias_de_vista_deben_respetar_from() {
        let src = "fn vista(s: String) -> str from s:\n    return s\n\nfn f(cond: Bool, a: String, b: String) -> str from a:\n    var v = vista(a)\n    if cond:\n        v = vista(b)\n    return v\n";
        let e = errores(src);
        assert!(
            contiene(&e, "todas las rutas de la vista retornada"),
            "{:?}",
            e
        );
    }

    #[test]
    fn api_con_declaraciones_extern_pasa_typeck_y_ownership() {
        let src = include_str!("../ejemplos/api.lang");
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn llamada_a_funcion_externa_desconocida_se_rechaza() {
        let e = errores("fn f():\n    guardar_en_bd(1)\n");
        assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
    }

    #[test]
    fn metodo_desconocido_no_se_infiere_por_su_nombre() {
        let src = "struct Caja:\n    valor: Int\n\nfn f(c: Caja):\n    c.clear()\n";
        let e = errores(src);
        assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
    }

    #[test]
    fn metodo_de_otro_tipo_no_se_hereda_por_nombre() {
        let src = "struct A:\n    x: Int\n\nstruct B:\n    x: Int\n\nimpl A:\n    fn cerrar(own self):\n        return\n\nfn f(b: B):\n    b.cerrar()\n";
        let e = errores(src);
        assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
    }

    #[test]
    fn metodos_intrinsecos_con_contrato_explicito_siguen_funcionando() {
        let src = "fn f():\n    var xs: List[String] = []\n    s = \"texto\"\n    xs.push(s)\n    print(xs.len())\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn contratos_externos_own_rechazan_transferir_un_prestamo() {
        let src = "import store\n\nextern store:\n    type Buffer\n    fn consume(value: own store.Buffer) -> Unit\n\nfn bad(value: store.Buffer):\n    store.consume(value)\n";
        let e = errores(src);
        assert!(contiene(&e, "préstamo"), "{:?}", e);
    }

    #[test]
    fn contratos_externos_own_aceptan_transferir_el_dueno() {
        let src = "import store\n\nextern store:\n    type Buffer\n    fn consume(value: own store.Buffer) -> Unit\n\nfn good(value: own store.Buffer):\n    store.consume(value)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn metodo_externo_aplica_ownership_del_receptor() {
        let src = "import device\n\nextern device:\n    type Handle\n    fn create() -> device.Handle\n    fn close(self: own device.Handle) -> Unit\n\nfn bad():\n    handle = device.create()\n    handle.close()\n    handle.close()\n";
        let e = errores(src);
        assert!(contiene(&e, "se usa después de haberse movido"), "{:?}", e);
    }
}
