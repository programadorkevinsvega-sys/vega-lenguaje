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

fn type_ref_contains_view(ty: &TypeRef) -> bool {
    ty.name == "str" || ty.name == "Slice" || ty.args.iter().any(type_ref_contains_view)
}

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
pub enum Type {
    Con(String, Vec<Type>),
    Fn(Vec<Type>, Box<Type>),
    Var(usize),
    /// Tipo de una expresión que no termina (`return`, `break`).
    Never,
    /// Valor de origen externo o aún no tipado; unifica con todo.
    Dyn,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeError {
    pub func: String,
    pub line: usize,
    pub msg: String,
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
pub enum VarKind {
    Copy,
    Owned,
    Unknown,
}

/// Hechos que `typeck` le entrega al verificador de ownership. Se indexan por
/// (función, variable); la función es `nombre` o `Tipo.método`. Si una misma
/// variable se declara con tipos distintos en una función, queda `Unknown`.
#[derive(Default, Debug, Clone)]
pub struct TypeFacts {
    pub kinds: HashMap<(String, String), VarKind>,
    /// Nombre del tipo ("List", "User", ...) o "?" si no se conoce.
    pub heads: HashMap<(String, String), String>,
    /// Tipo concreto final por variable. Conserva argumentos genéricos además
    /// del head/kind, con Dyn cuando distintos bindings del mismo nombre se mezclan.
    pub variable_types: HashMap<(String, String), Type>,
    /// Tipo ya resuelto de cada Expr del AST actual. La clave es la identidad
    /// del nodo dentro del Program inmutable durante esta compilación; nunca se
    /// serializa ni se conserva después de destruir el AST.
    pub expression_types: HashMap<usize, Type>,
    /// Clasificación Copy/Owned ya calculada por typeck para cada expresión.
    pub expression_kinds: HashMap<usize, VarKind>,
    /// Clasificación del tipo de retorno de cada función/método.
    pub return_kinds: HashMap<String, VarKind>,
    /// Implementaciones From concretas resueltas por el análisis semántico:
    /// (head del origen, head del destino) -> etiqueta verificada del método.
    /// Las claves son nombres de tipos Vega, no decisiones reconstruidas por
    /// los backends.
    pub from_conversions: HashMap<(Type, Type), String>,
    /// Tipos esperados y su clasificación Copy/Owned, resueltos por typeck.
    pub expected_argument_types: HashMap<usize, Type>,
    pub expected_argument_kinds: HashMap<usize, VarKind>,
    /// Contratos exactos usados para verificar las llamadas externas.
    pub contracts: ContractRegistry,
}

pub fn analyze(program: &Program) -> (Vec<TypeError>, TypeFacts) {
    analyze_with_contracts(program, ContractRegistry::standard())
}

pub fn analyze_with_contracts(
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
pub fn check_types(program: &Program) -> Vec<TypeError> {
    analyze(program).0
}

// ---------- utilidades de tipos ----------

fn con(n: &str, args: Vec<Type>) -> Type {
    Type::Con(n.to_string(), args)
}

fn con0(n: &str) -> Type {
    Type::Con(n.to_string(), Vec::new())
}

fn unit() -> Type {
    con0("Unit")
}

fn is_upper(s: &str) -> bool {
    s.chars().next().is_some_and(|c| c.is_uppercase())
}

fn derives_copy(attrs: &[Attr]) -> bool {
    attrs
        .iter()
        .any(|a| a.name == "derive" && a.args.iter().any(|x| x == "Copy"))
}

fn is_std_trait(s: &str) -> bool {
    STD_TRAITS.contains(&s)
}

fn names_of(gs: &[GenericParam]) -> Vec<String> {
    gs.iter().map(|g| g.name.clone()).collect()
}

/// Reemplaza genéricos rígidos (`Con("T", [])`) por los tipos del mapa.
fn subst_names(t: &Type, map: &HashMap<String, Type>) -> Type {
    match t {
        Type::Con(n, args) => {
            if args.is_empty() {
                if let Some(r) = map.get(n) {
                    return r.clone();
                }
            }
            Type::Con(
                n.clone(),
                args.iter().map(|a| subst_names(a, map)).collect(),
            )
        }
        Type::Fn(ps, r) => Type::Fn(
            ps.iter().map(|p| subst_names(p, map)).collect(),
            Box::new(subst_names(r, map)),
        ),
        other => other.clone(),
    }
}

/// Funciones tipadas de los módulos de la librería estándar de confianza.
/// Un módulo importado que no esté aquí sigue siendo opaco (`dyn`).
fn std_module_fn(module: &str, name: &str) -> Option<(Vec<Type>, Type)> {
    match (module, name) {
        ("fs", "read_to_string") => Some((
            vec![con0("String")],
            con("Result", vec![con0("String"), con0("Error")]),
        )),
        ("fs", "write") => Some((
            vec![con0("String"), con0("String")],
            con("Result", vec![unit(), con0("Error")]),
        )),
        ("fs", "exists") => Some((vec![con0("String")], con0("Bool"))),
        ("net", "listen") => Some((
            vec![con0("String"), con0("Int")],
            con("Result", vec![con0("Listener"), con0("Error")]),
        )),
        _ => None,
    }
}

fn builtin_fn_type(name: &str) -> Option<Type> {
    match name {
        "print" => Some(Type::Fn(vec![Type::Dyn], Box::new(unit()))),
        "env" => Some(Type::Fn(vec![con0("String")], Box::new(con0("String")))),
        "to_string" => Some(Type::Fn(vec![Type::Dyn], Box::new(con0("String")))),
        "error" => Some(Type::Fn(vec![con0("String")], Box::new(con0("Error")))),
        _ => None,
    }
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

impl Tc {
    fn new(contracts: ContractRegistry) -> Self {
        let mut tc = Tc {
            subst: Vec::new(),
            type_names: HashSet::new(),
            structs: HashMap::new(),
            enums: HashMap::new(),
            variants: HashMap::new(),
            fns: HashMap::new(),
            external_fns: HashMap::new(),
            external_types: HashSet::new(),
            external_opaque_types: HashSet::new(),
            external_rust_types: HashSet::new(),
            traits: HashMap::new(),
            methods: HashMap::new(),
            trait_impls: HashSet::new(),
            from_impls: HashMap::new(),
            modules: HashSet::new(),
            errors: Vec::new(),
            cur_fn: String::new(),
            cur_line: 0,
            cur_generics: Vec::new(),
            ret: unit(),
            decls: Vec::new(),
            facts: TypeFacts::default(),
            copy_types: HashSet::new(),
            bounds: HashMap::new(),
            scopes: vec![HashMap::new()],
            contracts,
        };
        for n in BUILTIN_TYPES.iter() {
            tc.type_names.insert(n.to_string());
        }
        tc.type_names.insert("Error".to_string());
        tc.type_names.insert("Future".to_string());
        // Tipos de la librería estándar de red: dos manejadores opacos (sin campos
        // ni constructor) y la petición HTTP, un struct normal de textos.
        tc.type_names.insert("Listener".to_string());
        tc.type_names.insert("Conn".to_string());
        tc.type_names.insert("Request".to_string());
        tc.structs.insert(
            "Request".to_string(),
            StructInfo {
                generics: Vec::new(),
                fields: vec![
                    ("method".to_string(), con0("String")),
                    ("path".to_string(), con0("String")),
                    ("body".to_string(), con0("String")),
                    ("headers".to_string(), con0("String")),
                ],
            },
        );
        tc.add_enum(
            "Option",
            vec!["T"],
            vec![("Some", vec![con0("T")]), ("None", vec![])],
        );
        tc.add_enum(
            "Result",
            vec!["T", "E"],
            vec![("Ok", vec![con0("T")]), ("Err", vec![con0("E")])],
        );
        tc
    }

    fn add_enum(&mut self, name: &str, generics: Vec<&str>, variants: Vec<(&str, Vec<Type>)>) {
        for (v, _) in &variants {
            self.variants
                .entry(v.to_string())
                .or_default()
                .push(name.to_string());
        }
        self.enums.insert(
            name.to_string(),
            EnumInfo {
                generics: generics.into_iter().map(|g| g.to_string()).collect(),
                variants: variants
                    .into_iter()
                    .map(|(v, t)| (v.to_string(), t))
                    .collect(),
            },
        );
    }

    fn err(&mut self, msg: String) {
        let e = TypeError {
            func: self.cur_fn.clone(),
            line: self.cur_line,
            msg,
        };
        if !self.errors.contains(&e) {
            self.errors.push(e);
        }
    }

    // ---------- unificación ----------

    fn fresh(&mut self) -> Type {
        self.subst.push(None);
        Type::Var(self.subst.len() - 1)
    }

    fn resolve(&self, t: &Type) -> Type {
        let mut cur = t.clone();
        while let Type::Var(i) = cur {
            match &self.subst[i] {
                Some(next) => cur = next.clone(),
                None => break,
            }
        }
        cur
    }

    /// Resuelve también variables que aparecen dentro de contenedores y
    /// funciones. Los hechos exportados al lowering deben ser snapshots finales,
    /// no conservar variables que ya se unificaron en el contexto de retorno.
    fn resolve_deep(&self, ty: &Type) -> Type {
        match self.resolve(ty) {
            Type::Con(name, args) => Type::Con(
                name,
                args.iter().map(|arg| self.resolve_deep(arg)).collect(),
            ),
            Type::Fn(params, result) => Type::Fn(
                params
                    .iter()
                    .map(|param| self.resolve_deep(param))
                    .collect(),
                Box::new(self.resolve_deep(&result)),
            ),
            other => other,
        }
    }

    fn occurs(&self, v: usize, t: &Type) -> bool {
        match self.resolve(t) {
            Type::Var(i) => i == v,
            Type::Con(_, a) => a.iter().any(|x| self.occurs(v, x)),
            Type::Fn(ps, r) => ps.iter().any(|x| self.occurs(v, x)) || self.occurs(v, &r),
            _ => false,
        }
    }

    fn unify(&mut self, a: &Type, b: &Type) -> bool {
        let a = self.resolve(a);
        let b = self.resolve(b);
        match (&a, &b) {
            (Type::Dyn, _) | (_, Type::Dyn) => true,
            (Type::Never, _) | (_, Type::Never) => true,
            (Type::Var(i), Type::Var(j)) if i == j => true,
            (Type::Var(i), t) | (t, Type::Var(i)) => {
                if self.occurs(*i, t) {
                    false
                } else {
                    self.subst[*i] = Some(t.clone());
                    true
                }
            }
            (Type::Con(n1, a1), Type::Con(n2, a2)) => {
                if n1 != n2 || a1.len() != a2.len() {
                    return false;
                }
                for (x, y) in a1.iter().zip(a2.iter()) {
                    if !self.unify(x, y) {
                        return false;
                    }
                }
                true
            }
            (Type::Fn(p1, r1), Type::Fn(p2, r2)) => {
                if p1.len() != p2.len() {
                    return false;
                }
                for (x, y) in p1.iter().zip(p2.iter()) {
                    if !self.unify(x, y) {
                        return false;
                    }
                }
                self.unify(r1, r2)
            }
            _ => false,
        }
    }

    fn show(&self, t: &Type) -> String {
        match self.resolve(t) {
            Type::Con(n, a) => {
                if a.is_empty() {
                    n
                } else {
                    let parts: Vec<String> = a.iter().map(|x| self.show(x)).collect();
                    format!("{}[{}]", n, parts.join(", "))
                }
            }
            Type::Fn(ps, r) => {
                let parts: Vec<String> = ps.iter().map(|x| self.show(x)).collect();
                format!("fn({}) -> {}", parts.join(", "), self.show(&r))
            }
            Type::Var(_) => "?".to_string(),
            Type::Never => "Never".to_string(),
            Type::Dyn => "dyn".to_string(),
        }
    }

    fn expect(&mut self, actual: &Type, expected: &Type, what: &str) -> bool {
        if self.unify(actual, expected) {
            true
        } else {
            let msg = format!(
                "{}: se esperaba `{}`, pero es `{}`",
                what,
                self.show(expected),
                self.show(actual)
            );
            self.err(msg);
            false
        }
    }

    fn is_unit(&self, t: &Type) -> bool {
        matches!(self.resolve(t), Type::Con(n, a) if n == "Unit" && a.is_empty())
    }

    fn head(&self, t: &Type) -> String {
        match self.resolve(t) {
            Type::Con(n, _) => n,
            _ => "?".to_string(),
        }
    }

    // ---------- ámbitos ----------

    fn push(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop(&mut self) {
        self.scopes.pop();
    }

    fn declare(&mut self, name: &str, t: Type) {
        self.decls.push((name.to_string(), t.clone()));
        if let Some(s) = self.scopes.last_mut() {
            s.insert(name.to_string(), t);
        }
    }

    /// Clase de un tipo para el verificador de ownership.
    fn classify(&self, t: &Type) -> VarKind {
        match self.resolve(t) {
            Type::Con(n, args) => {
                if COPY_NAMES.contains(&n.as_str()) || self.copy_types.contains(&n) {
                    return VarKind::Copy;
                }
                if n == "Option" || n == "Result" {
                    let kinds: Vec<VarKind> = args.iter().map(|a| self.classify(a)).collect();
                    if kinds.iter().all(|k| *k == VarKind::Copy) {
                        return VarKind::Copy;
                    }
                    if kinds.contains(&VarKind::Unknown) {
                        return VarKind::Unknown;
                    }
                    return VarKind::Owned;
                }
                if self.external_types.contains(&n) {
                    return VarKind::Owned;
                }
                if n.contains('.') {
                    return VarKind::Unknown;
                }
                if args.is_empty() && self.cur_generics.contains(&n) {
                    let is_copy = self
                        .bounds
                        .get(&n)
                        .is_some_and(|b| b.iter().any(|x| x == "Copy"));
                    return if is_copy {
                        VarKind::Copy
                    } else {
                        VarKind::Owned
                    };
                }
                VarKind::Owned
            }
            _ => VarKind::Unknown,
        }
    }

    /// Vuelca al resultado final los tipos de las variables de una función.
    fn flush_facts(&mut self, label: &str) {
        let decls = std::mem::take(&mut self.decls);
        for (name, ty) in decls {
            let resolved_type = self.resolve_deep(&ty);
            let kind = self.classify(&resolved_type);
            let head = match &resolved_type {
                Type::Con(n, _) => n.clone(),
                _ => "?".to_string(),
            };
            let key = (label.to_string(), name);
            match self.facts.kinds.get(&key).copied() {
                Some(old) if old != kind => {
                    self.facts.kinds.insert(key.clone(), VarKind::Unknown);
                }
                Some(_) => {}
                None => {
                    self.facts.kinds.insert(key.clone(), kind);
                }
            }
            match self.facts.heads.get(&key).cloned() {
                Some(old) if old != head => {
                    self.facts.heads.insert(key.clone(), "?".to_string());
                }
                Some(_) => {}
                None => {
                    self.facts.heads.insert(key.clone(), head);
                }
            }
            match self.facts.variable_types.get(&key) {
                Some(old) if old != &resolved_type => {
                    self.facts.variable_types.insert(key, Type::Dyn);
                }
                Some(_) => {}
                None => {
                    self.facts.variable_types.insert(key, resolved_type);
                }
            }
        }
    }

    fn resolve_expression_facts(&mut self) {
        let resolved = self
            .facts
            .expression_types
            .iter()
            .map(|(key, ty)| (*key, self.resolve_deep(ty)))
            .collect();
        self.facts.expression_types = resolved;

        let resolved = self
            .facts
            .expected_argument_types
            .iter()
            .map(|(key, ty)| (*key, self.resolve_deep(ty)))
            .collect();
        self.facts.expected_argument_types = resolved;

        self.facts.expression_kinds = self
            .facts
            .expression_types
            .iter()
            .map(|(key, ty)| (*key, self.classify(ty)))
            .collect();
        self.facts.expected_argument_kinds = self
            .facts
            .expected_argument_types
            .iter()
            .map(|(key, ty)| (*key, self.classify(ty)))
            .collect();
    }

    fn lookup(&self, name: &str) -> Option<Type> {
        for s in self.scopes.iter().rev() {
            if let Some(t) = s.get(name) {
                return Some(t.clone());
            }
        }
        None
    }

    fn ffi_has_owned_resources(
        &self,
        ty: &Type,
        generics: &[String],
        seen: &mut HashSet<String>,
    ) -> bool {
        match ty {
            Type::Con(name, args) => {
                if args.is_empty() && generics.iter().any(|g| g == name) {
                    return false;
                }
                match name.as_str() {
                    "Int" | "Int8" | "Int16" | "Int32" | "Int64" | "UInt" | "UInt8" | "UInt16"
                    | "UInt32" | "UInt64" | "Float" | "Float32" | "Float64" | "Bool" | "Char"
                    | "Unit" => false,
                    "String" | "str" | "Error" | "List" | "Map" => true,
                    "Option" | "Result" => args
                        .iter()
                        .any(|arg| self.ffi_has_owned_resources(arg, generics, seen)),
                    _ => {
                        if self.external_opaque_types.contains(name) {
                            return true;
                        }
                        if let Some(info) = self.structs.get(name) {
                            if !seen.insert(name.clone()) {
                                return true;
                            }
                            let found = info.fields.iter().any(|(_, field)| {
                                self.ffi_has_owned_resources(field, generics, seen)
                            });
                            seen.remove(name);
                            return found;
                        }
                        if let Some(info) = self.enums.get(name) {
                            if !seen.insert(name.clone()) {
                                return true;
                            }
                            let found = info.variants.iter().any(|(_, fs)| {
                                fs.iter().any(|field| {
                                    self.ffi_has_owned_resources(field, generics, seen)
                                })
                            });
                            seen.remove(name);
                            return found;
                        }
                        true
                    }
                }
            }
            Type::Fn(_, _) | Type::Var(_) | Type::Dyn => true,
            Type::Never => false,
        }
    }

    fn validate_external_ffi_params(&mut self, external: &ExternDecl) {
        for function in &external.functions {
            self.cur_fn = format!("{}::{}", external.module, function.name);
            let generics = names_of(&function.generics);
            for param in &function.params {
                let Some(type_ref) = &param.ty else {
                    continue;
                };
                let ty = self.lower(type_ref, &generics);
                let direct_string = matches!(&ty, Type::Con(name, args) if args.is_empty() && (name == "String" || name == "str"));
                let opaque = matches!(&ty, Type::Con(name, args) if args.is_empty() && self.external_opaque_types.contains(name));
                let rust_mut_string = external.abi == ExternAbi::Rust
                    && param.mode == Mode::Mut
                    && matches!(&ty, Type::Con(name, args) if name == "String" && args.is_empty());
                if (param.mode == Mode::Read && (direct_string || opaque))
                    || (param.mode == Mode::Mut && opaque)
                    || rust_mut_string
                {
                    continue;
                }
                let mut seen = HashSet::new();
                if matches!(param.mode, Mode::Read | Mode::Mut)
                    && self.ffi_has_owned_resources(&ty, &generics, &mut seen)
                {
                    self.err(format!("el parámetro externo `{}` usa {:?} sobre un tipo con recursos; no existe una vista ABI no propietaria recursiva para esa firma", param.name, param.mode));
                }
            }
        }
    }

    // ---------- declaraciones ----------

    fn lower(&mut self, t: &TypeRef, generics: &[String]) -> Type {
        if t.args.iter().any(type_ref_contains_view) {
            self.err(format!(
                "una vista no puede almacenarse dentro del tipo propietario {}",
                t.name
            ));
            return Type::Dyn;
        }
        let args: Vec<Type> = t.args.iter().map(|a| self.lower(a, generics)).collect();
        if args.is_empty() && generics.contains(&t.name) {
            return con0(&t.name);
        }
        if t.name.contains('.') {
            let head = t.name.split('.').next().unwrap_or("").to_string();
            if !self.modules.contains(&head)
                || (!self.external_types.contains(&t.name)
                    && !self.contracts.has_receiver_type(&t.name))
            {
                self.err(format!(
                    "tipo externo `{}` sin declaración verificable en un bloque `extern`",
                    t.name
                ));
                return Type::Dyn;
            }
            return Type::Con(t.name.clone(), args);
        }
        if !self.type_names.contains(&t.name) {
            self.err(format!("tipo desconocido `{}`", t.name));
            return Type::Dyn;
        }
        Type::Con(t.name.clone(), args)
    }

    fn lower_here(&mut self, t: &TypeRef) -> Type {
        let g = self.cur_generics.clone();
        self.lower(t, &g)
    }

    fn fn_info(&mut self, f: &FnDecl) -> FnInfo {
        self.cur_fn = f.name.clone();
        if f.is_async
            && (f.ret.as_ref().is_some_and(type_ref_contains_view)
                || f.params
                    .iter()
                    .any(|param| param.ty.as_ref().is_some_and(type_ref_contains_view)))
        {
            self.err("una función async no puede recibir ni retornar vistas".to_string());
        }
        let returns_view = f
            .ret
            .as_ref()
            .is_some_and(|ret| ret.name == "str" || ret.name == "Slice");
        match (returns_view, f.from.as_deref()) {
            (true, None) => self.err(
                "una función que retorna una vista debe declarar su origen con `from`".to_string(),
            ),
            (true, Some("self")) => {
                let receiver = f.params.first().filter(|param| param.name == "self");
                if !receiver.is_some_and(|param| param.mode == Mode::Read) {
                    self.err("una vista `from self` requiere un receptor `read`".to_string());
                }
            }
            (true, Some(origin)) => {
                let source = f.params.iter().find(|param| param.name == origin);
                let requires_text_source = f.ret.as_ref().is_some_and(|ret| ret.name == "str");
                if !source.is_some_and(|param| {
                    param.mode == Mode::Read
                        && param.ty.as_ref().is_some_and(|ty| {
                            !requires_text_source || ty.name == "String" || ty.name == "str"
                        })
                }) {
                    let expected = if requires_text_source {
                        "read String o read str"
                    } else {
                        "un parámetro read"
                    };
                    self.err(format!("el origen `from {}` debe ser {}", origin, expected));
                }
            }
            (false, Some(_)) => self.err(
                "`from` solo puede declararse cuando la función retorna una vista".to_string(),
            ),
            (false, None) => {}
        }
        let generics = names_of(&f.generics);
        let mut bounds = Vec::new();
        for g in &f.generics {
            let bs: Vec<String> = g.bounds.iter().map(|b| b.name.clone()).collect();
            for b in &bs {
                if !self.traits.contains_key(b) && !is_std_trait(b) {
                    self.err(format!("trait desconocido `{}`", b));
                }
            }
            bounds.push((g.name.clone(), bs));
        }
        let mut params = Vec::new();
        for p in f.params.iter().filter(|p| p.name != "self") {
            let t = match &p.ty {
                Some(t) => self.lower(t, &generics),
                None => Type::Dyn,
            };
            params.push(t);
        }
        let ret = match &f.ret {
            Some(t) => self.lower(t, &generics),
            None => unit(),
        };
        FnInfo {
            generics,
            bounds,
            params,
            ret,
            is_async: f.is_async,
        }
    }

    fn run(&mut self, program: &Program) {
        // Pasada 0: nombres de tipos, traits y módulos
        for item in &program.items {
            match item {
                Item::Import(path) => {
                    if let Some(h) = path.first() {
                        self.modules.insert(h.clone());
                    }
                }
                Item::Struct(s) => {
                    self.type_names.insert(s.name.clone());
                    if derives_copy(&s.attrs) {
                        self.copy_types.insert(s.name.clone());
                    }
                }
                Item::Enum(e) => {
                    self.type_names.insert(e.name.clone());
                    if derives_copy(&e.attrs) {
                        self.copy_types.insert(e.name.clone());
                    }
                }
                Item::Trait(t) => {
                    self.traits.entry(t.name.clone()).or_default();
                }
                Item::Extern(external) => {
                    if !self.modules.contains(&external.module) {
                        self.err(format!("el módulo externo `{}` debe importarse antes de declarar sus contratos", external.module));
                    }
                    for external_type in &external.types {
                        let full_name = format!("{}.{}", external.module, external_type.name);
                        if !self.external_types.insert(full_name.clone()) {
                            self.err(format!("tipo externo duplicado `{}`", full_name));
                        }
                        if external_type.fields.is_empty() {
                            self.external_opaque_types.insert(full_name.clone());
                        }
                        if external.abi == ExternAbi::Rust {
                            self.external_rust_types.insert(full_name.clone());
                        }
                        self.type_names.insert(full_name);
                    }
                }
                _ => {}
            }
        }

        // Las vistas son de segunda clase: no se almacenan en campos de
        // structs/enums, ni directa ni indirectamente en tipos propietarios.
        for item in &program.items {
            match item {
                Item::Struct(structure) => {
                    for field in &structure.fields {
                        if type_ref_contains_view(&field.ty) {
                            self.errors.push(TypeError {
                                func: structure.name.clone(),
                                line: 0,
                                msg: format!(
                                    "el campo {} no puede almacenar una vista",
                                    field.name
                                ),
                            });
                        }
                    }
                }
                Item::Enum(enumeration) => {
                    for variant in &enumeration.variants {
                        for field in &variant.fields {
                            if type_ref_contains_view(&field.ty) {
                                self.errors.push(TypeError {
                                    func: enumeration.name.clone(),
                                    line: 0,
                                    msg: format!(
                                        "la variante {} no puede almacenar vistas",
                                        variant.name
                                    ),
                                });
                            }
                        }
                    }
                }
                _ => {}
            }
        }

        // Pasada 1: firmas y campos
        for item in &program.items {
            match item {
                Item::Struct(s) => {
                    self.cur_fn = s.name.clone();
                    let g = names_of(&s.generics);
                    let mut fields = Vec::new();
                    for f in &s.fields {
                        let t = self.lower(&f.ty, &g);
                        fields.push((f.name.clone(), t));
                    }
                    self.structs.insert(
                        s.name.clone(),
                        StructInfo {
                            generics: g,
                            fields,
                        },
                    );
                }
                Item::Enum(e) => {
                    self.cur_fn = e.name.clone();
                    let g = names_of(&e.generics);
                    let mut variants = Vec::new();
                    for v in &e.variants {
                        let mut ts = Vec::new();
                        for vf in &v.fields {
                            ts.push(self.lower(&vf.ty, &g));
                        }
                        self.variants
                            .entry(v.name.clone())
                            .or_default()
                            .push(e.name.clone());
                        variants.push((v.name.clone(), ts));
                    }
                    self.enums.insert(
                        e.name.clone(),
                        EnumInfo {
                            generics: g,
                            variants,
                        },
                    );
                }
                Item::Fn(f) => {
                    let info = self.fn_info(f);
                    self.fns.insert(f.name.clone(), info);
                }
                Item::Trait(t) => {
                    for f in &t.fns {
                        let info = self.fn_info(f);
                        self.traits
                            .entry(t.name.clone())
                            .or_default()
                            .insert(f.name.clone(), (info, f.body.is_some()));
                    }
                }
                Item::Impl(i) => {
                    self.cur_fn = format!("impl {}", i.target.name);
                    let self_ref = i.for_type.as_ref().unwrap_or(&i.target);
                    let self_ty = self.lower(self_ref, &[]);
                    let head = match &self_ty {
                        Type::Con(n, _) => n.clone(),
                        _ => continue,
                    };
                    if i.for_type.is_some() {
                        let tname = i.target.name.clone();
                        if !self.traits.contains_key(&tname) && !is_std_trait(&tname) {
                            self.err(format!("trait desconocido `{}`", tname));
                        }
                        self.trait_impls.insert((tname.clone(), head.clone()));
                        if tname == "From" {
                            if let Some(a) = i.target.args.first() {
                                let source_type = self.lower(a, &[]);
                                if matches!(source_type, Type::Con(_, _)) {
                                    let conversions = i
                                        .fns
                                        .iter()
                                        .filter(|function| function.name == "from")
                                        .collect::<Vec<_>>();
                                    match conversions.as_slice() {
                                        [function]
                                            if function.generics.is_empty()
                                                && function.params.len() == 1 =>
                                        {
                                            let info = self.fn_info(function);
                                            let valid = info.params.first()
                                                == Some(&source_type)
                                                && info.ret == self_ty
                                                && function.params[0].mode != Mode::Mut;
                                            if !valid {
                                                self.err(format!(
                                                    "`impl From[{:?}] for {}` requiere `fn from({:?}) -> {:?}`",
                                                    source_type, head, source_type, self_ty
                                                ));
                                            } else if self
                                                .from_impls
                                                .insert(
                                                    (source_type.clone(), self_ty.clone()),
                                                    i.method_identity(function),
                                                )
                                                .is_some()
                                            {
                                                self.err(format!(
                                                    "implementación From ambigua para `{:?}` -> `{:?}`",
                                                    source_type, self_ty
                                                ));
                                            }
                                        }
                                        _ => self.err(format!(
                                            "`impl From[{:?}] for {}` requiere un único `fn from` no genérico con un parámetro",
                                            source_type, head
                                        )),
                                    }
                                }
                            }
                        }
                    }
                    for f in &i.fns {
                        if i.for_type.is_some() && i.target.name == "From" && f.name == "from" {
                            continue;
                        }
                        let info = self.fn_info(f);
                        self.methods
                            .entry(head.clone())
                            .or_default()
                            .insert(f.name.clone(), info);
                    }
                }
                Item::Extern(external) => {
                    for external_type in &external.types {
                        let full_name = format!("{}.{}", external.module, external_type.name);
                        let mut fields = Vec::new();
                        for field in &external_type.fields {
                            fields.push((field.name.clone(), self.lower(&field.ty, &[])));
                        }
                        self.structs.insert(
                            full_name,
                            StructInfo {
                                generics: Vec::new(),
                                fields,
                            },
                        );
                    }
                    for function in &external.functions {
                        let info = self.fn_info(function);
                        if let Some(receiver) = function.params.iter().find(|p| p.name == "self") {
                            let Some(receiver_ty) = &receiver.ty else {
                                self.err(format!(
                                    "el receptor externo `self` de `{}` requiere tipo explícito",
                                    function.name
                                ));
                                continue;
                            };
                            match self.lower(receiver_ty, &[]) {
                                Type::Con(head, _) => {
                                    self.methods
                                        .entry(head)
                                        .or_default()
                                        .insert(function.name.clone(), info);
                                }
                                _ => self.err(format!(
                                    "receptor no válido en el contrato externo `{}::{}`",
                                    external.module, function.name
                                )),
                            }
                        } else if self
                            .external_fns
                            .insert((external.module.clone(), function.name.clone()), info)
                            .is_some()
                        {
                            self.err(format!(
                                "función externa duplicada `{}::{}`",
                                external.module, function.name
                            ));
                        }
                    }
                }
                Item::Import(_) => {}
            }
        }

        for item in &program.items {
            if let Item::Extern(external) = item {
                self.validate_external_ffi_params(external);
            }
        }

        // Pasada 1b: los impls de traits deben ser completos
        for item in &program.items {
            if let Item::Impl(i) = item {
                if let Some(ft) = &i.for_type {
                    self.cur_fn = format!("impl {} for {}", i.target.name, ft.name);
                    let required = self.traits.get(&i.target.name).cloned();
                    if let Some(tm) = required {
                        for (mname, (info, has_default)) in &tm {
                            let defined = i.fns.iter().find(|f| &f.name == mname);
                            match defined {
                                None => {
                                    if !*has_default {
                                        self.err(format!("falta el método `{}`", mname));
                                    }
                                }
                                Some(f) => {
                                    let n = f.params.iter().filter(|p| p.name != "self").count();
                                    if n != info.params.len() {
                                        self.err(format!(
                                            "el método `{}` debe tener {} parámetro(s), pero tiene {}",
                                            mname,
                                            info.params.len(),
                                            n
                                        ));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // Pasada 2: cuerpos
        for item in &program.items {
            match item {
                Item::Fn(f) => self.check_fn(f, None, f.name.clone()),
                Item::Impl(i) => {
                    let self_ref = i.for_type.as_ref().unwrap_or(&i.target);
                    let st = self.lower(self_ref, &[]);
                    for f in &i.fns {
                        let label = i.method_identity(f);
                        self.check_fn(f, Some(st.clone()), label);
                    }
                    if let Some(trait_type) = &i.for_type {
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
                                    let concrete_self = self.lower(trait_type, &[]);
                                    self.check_fn(
                                        method,
                                        Some(concrete_self),
                                        format!("{}.{}", trait_type.name, method.name),
                                    );
                                }
                            }
                        }
                    }
                }
                Item::Trait(t) => {
                    for f in &t.fns {
                        if f.body.is_some() {
                            let label = format!("{}.{}", t.name, f.name);
                            self.check_fn(f, Some(Type::Dyn), label);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn check_fn(&mut self, f: &FnDecl, self_ty: Option<Type>, label: String) {
        let body = match &f.body {
            Some(b) => b,
            None => return,
        };
        self.cur_fn = label.clone();
        self.cur_line = 0;
        self.decls.clear();
        self.cur_generics = names_of(&f.generics);
        self.bounds = f
            .generics
            .iter()
            .map(|g| {
                (
                    g.name.clone(),
                    g.bounds
                        .iter()
                        .map(|b| b.name.clone())
                        .collect::<Vec<String>>(),
                )
            })
            .collect();
        let generics = self.cur_generics.clone();
        self.ret = match &f.ret {
            Some(t) => self.lower(t, &generics),
            None => unit(),
        };
        self.scopes = vec![HashMap::new()];
        for p in &f.params {
            let t = if p.name == "self" {
                self_ty.clone().unwrap_or(Type::Dyn)
            } else {
                match &p.ty {
                    Some(t) => self.lower(t, &generics),
                    None => Type::Dyn,
                }
            };
            self.declare(&p.name, t);
        }
        let tail = self.block(body);
        let ret = self.ret.clone();
        self.facts
            .return_kinds
            .insert(label.clone(), self.classify(&ret));
        if !self.is_unit(&ret) && !self.unify(&tail, &ret) {
            let msg = if self.is_unit(&tail) {
                format!(
                    "la función debe devolver `{}`, pero no termina devolviendo un valor (falta `return` o una expresión final)",
                    self.show(&ret)
                )
            } else {
                format!(
                    "la función debe devolver `{}`, pero su último valor es `{}`",
                    self.show(&ret),
                    self.show(&tail)
                )
            };
            self.err(msg);
        }
        self.flush_facts(&label);
    }

    // ---------- sentencias ----------

    fn block(&mut self, stmts: &[Stmt]) -> Type {
        self.push();
        let mut tail = unit();
        let mut diverged = false;
        for s in stmts {
            let t = self.stmt(s);
            if t == Type::Never {
                diverged = true;
            }
            tail = t;
        }
        self.pop();
        if diverged {
            Type::Never
        } else {
            tail
        }
    }

    fn merge_tails(&mut self, tails: Vec<Type>) -> Type {
        let mut result: Option<Type> = None;
        for t in tails {
            if t == Type::Never {
                continue;
            }
            if let Some(r) = result.clone() {
                if !self.unify(&r, &t) {
                    return unit();
                }
            } else {
                result = Some(t);
            }
        }
        result.unwrap_or(Type::Never)
    }

    fn stmt(&mut self, s: &Stmt) -> Type {
        self.cur_line = s.line;
        match &s.kind {
            StmtKind::Let {
                name, ty, value, ..
            } => {
                let vt = self.infer(value);
                let t = match ty {
                    Some(a) => {
                        let l = self.lower_here(a);
                        self.expect(&vt, &l, &format!("declaración de `{}`", name));
                        l
                    }
                    None => vt,
                };
                self.declare(name, t);
                unit()
            }
            StmtKind::Assign { target, value } => {
                let vt = self.infer(value);
                match target {
                    Expr::Name(n) => match self.lookup(n) {
                        Some(t) => {
                            self.expect(&vt, &t, &format!("asignación a `{}`", n));
                        }
                        None => self.declare(n, vt),
                    },
                    other => {
                        let tt = self.infer(other);
                        self.expect(&vt, &tt, "asignación");
                    }
                }
                unit()
            }
            StmtKind::Return(v) => {
                let vt = match v {
                    Some(e) => self.infer(e),
                    None => unit(),
                };
                let r = self.ret.clone();
                self.expect(&vt, &r, "valor de `return`");
                Type::Never
            }
            StmtKind::Break | StmtKind::Continue => Type::Never,
            StmtKind::Expr(e) => self.infer(e),
            StmtKind::If {
                branches,
                else_body,
            } => {
                let mut tails = Vec::new();
                for (cond, body) in branches {
                    let ct = self.infer(cond);
                    self.expect(&ct, &con0("Bool"), "condición del `if`");
                    tails.push(self.block(body));
                }
                match else_body {
                    Some(b) => {
                        tails.push(self.block(b));
                        self.merge_tails(tails)
                    }
                    None => unit(),
                }
            }
            StmtKind::While { cond, body } => {
                let ct = self.infer(cond);
                self.expect(&ct, &con0("Bool"), "condición del `while`");
                self.block(body);
                unit()
            }
            StmtKind::For {
                pattern,
                iter,
                body,
                ..
            } => {
                let it = self.infer(iter);
                let elem = match self.resolve(&it) {
                    Type::Con(n, args) if n == "List" && args.len() == 1 => args[0].clone(),
                    _ => Type::Dyn,
                };
                self.push();
                self.check_pattern(pattern, &elem);
                self.block(body);
                self.pop();
                unit()
            }
            StmtKind::Match { scrutinee, arms } => {
                let st = self.infer(scrutinee);
                let mut tails = Vec::new();
                for arm in arms {
                    self.push();
                    self.check_pattern(&arm.pattern, &st);
                    tails.push(self.block(&arm.body));
                    self.pop();
                }
                self.check_exhaustive(&st, arms);
                self.merge_tails(tails)
            }
        }
    }

    // ---------- patrones ----------

    fn check_pattern(&mut self, p: &Pattern, ty: &Type) {
        match p {
            Pattern::Wildcard => {}
            Pattern::Bind(n) => {
                if is_upper(n) {
                    self.check_variant_pattern(n, &[], ty);
                } else {
                    self.declare(n, ty.clone());
                }
            }
            Pattern::Lit(l) => {
                let lt = match l {
                    Literal::Int(_) => con0("Int"),
                    Literal::Float(_) => con0("Float"),
                    Literal::Str(_) => con0("String"),
                    Literal::Bool(_) => con0("Bool"),
                };
                self.expect(&lt, ty, "patrón literal");
            }
            Pattern::Variant { name, args } => self.check_variant_pattern(name, args, ty),
        }
    }

    fn check_variant_pattern(&mut self, name: &str, args: &[Pattern], ty: &Type) {
        let hint = match self.resolve(ty) {
            Type::Con(n, _) => Some(n),
            _ => None,
        };
        let found = self.find_variant(name, hint.as_deref());
        let (en, idx) = match found {
            Some(x) => x,
            None => {
                self.err(format!(
                    "variante desconocida o ambigua en el patrón: `{}`",
                    name
                ));
                for a in args {
                    self.check_pattern(a, &Type::Dyn);
                }
                return;
            }
        };
        let info = match self.enums.get(&en).cloned() {
            Some(i) => i,
            None => return,
        };
        let mut map = HashMap::new();
        let mut vars = Vec::new();
        for g in &info.generics {
            let v = self.fresh();
            map.insert(g.clone(), v.clone());
            vars.push(v);
        }
        let payload: Vec<Type> = info.variants[idx]
            .1
            .iter()
            .map(|t| subst_names(t, &map))
            .collect();
        let et = Type::Con(en.clone(), vars);
        if !self.unify(&et, ty) {
            let msg = format!(
                "el patrón `{}` es de tipo `{}`, pero se compara con `{}`",
                name,
                self.show(&et),
                self.show(ty)
            );
            self.err(msg);
        }
        if payload.len() != args.len() {
            self.err(format!(
                "la variante `{}` tiene {} campo(s), pero el patrón usa {}",
                name,
                payload.len(),
                args.len()
            ));
            for a in args {
                self.check_pattern(a, &Type::Dyn);
            }
        } else {
            for (a, pt) in args.iter().zip(payload.iter()) {
                self.check_pattern(a, pt);
            }
        }
    }

    fn find_variant(&self, name: &str, hint: Option<&str>) -> Option<(String, usize)> {
        let owners = self.variants.get(name)?;
        let en = match hint {
            Some(h) if owners.iter().any(|o| o == h) => h.to_string(),
            _ => {
                if owners.len() == 1 {
                    owners[0].clone()
                } else {
                    return None;
                }
            }
        };
        let idx = self
            .enums
            .get(&en)?
            .variants
            .iter()
            .position(|(v, _)| v == name)?;
        Some((en, idx))
    }

    fn check_exhaustive(&mut self, st: &Type, arms: &[Arm]) {
        let catch_all = arms.iter().any(|a| match &a.pattern {
            Pattern::Wildcard => true,
            Pattern::Bind(n) => !is_upper(n),
            _ => false,
        });
        if catch_all {
            return;
        }
        let (n, _) = match self.resolve(st) {
            Type::Con(n, a) => (n, a),
            _ => return,
        };
        if let Some(info) = self.enums.get(&n).cloned() {
            let mut covered: HashSet<String> = HashSet::new();
            for a in arms {
                match &a.pattern {
                    Pattern::Variant { name, .. } => {
                        covered.insert(name.clone());
                    }
                    Pattern::Bind(b) if is_upper(b) => {
                        covered.insert(b.clone());
                    }
                    _ => {}
                }
            }
            let missing: Vec<String> = info
                .variants
                .iter()
                .map(|(v, _)| v.clone())
                .filter(|v| !covered.contains(v))
                .collect();
            if !missing.is_empty() {
                self.err(format!(
                    "`match` no exhaustivo sobre `{}`: faltan {}",
                    n,
                    missing.join(", ")
                ));
            }
        } else if n == "Bool" {
            let mut vals: HashSet<bool> = HashSet::new();
            for a in arms {
                if let Pattern::Lit(Literal::Bool(b)) = &a.pattern {
                    vals.insert(*b);
                }
            }
            if vals.len() < 2 {
                self.err(
                    "`match` sobre `Bool` debe cubrir `true` y `false` o tener un brazo `_`"
                        .to_string(),
                );
            }
        } else if !arms.is_empty() {
            self.err(format!("`match` sobre `{}` necesita un brazo `_`", n));
        }
    }

    // ---------- expresiones ----------

    fn infer_args(&mut self, args: &[Arg]) {
        for a in args {
            self.infer(&a.value);
        }
    }

    fn infer(&mut self, e: &Expr) -> Type {
        let inferred = self.infer_inner(e);
        let key = e as *const Expr as usize;
        self.facts.expression_types.insert(key, inferred.clone());
        self.facts
            .expression_kinds
            .insert(key, self.classify(&inferred));
        inferred
    }

    fn infer_inner(&mut self, e: &Expr) -> Type {
        match e {
            Expr::Lit(l) => match l {
                Literal::Int(_) => con0("Int"),
                Literal::Float(_) => con0("Float"),
                Literal::Str(_) => con0("String"),
                Literal::Bool(_) => con0("Bool"),
            },
            Expr::Name(n) => self.name_type(n),
            Expr::Unary { op, expr } => {
                let t = self.infer(expr);
                match op {
                    UnOp::Not => {
                        self.expect(&t, &con0("Bool"), "operando de `not`");
                        con0("Bool")
                    }
                    UnOp::Neg => {
                        self.require_numeric(&t, "negación");
                        t
                    }
                }
            }
            Expr::Binary { op, lhs, rhs } => self.binary(*op, lhs, rhs),
            Expr::Call { callee, args } => self.call(callee, args),
            Expr::Field { obj, name } => self.field(obj, name),
            Expr::Index { obj, index } => {
                let ot = self.infer(obj);
                let it = self.infer(index);
                match self.resolve(&ot) {
                    Type::Con(n, a) if n == "List" && a.len() == 1 => {
                        self.expect(&it, &con0("Int"), "índice de lista");
                        a[0].clone()
                    }
                    Type::Con(n, a) if n == "Map" && a.len() == 2 => {
                        self.expect(&it, &a[0], "clave del mapa");
                        a[1].clone()
                    }
                    Type::Dyn | Type::Var(_) | Type::Never => Type::Dyn,
                    other => {
                        let s = self.show(&other);
                        self.err(format!("no se puede indexar un valor de tipo `{}`", s));
                        Type::Dyn
                    }
                }
            }
            Expr::Try(inner) => self.try_expr(inner),
            Expr::Await(inner) => {
                let t = self.infer(inner);
                match self.resolve(&t) {
                    Type::Con(n, a) if n == "Future" && a.len() == 1 => a[0].clone(),
                    Type::Dyn | Type::Var(_) | Type::Never => Type::Dyn,
                    other => {
                        let s = self.show(&other);
                        self.err(format!(
                            "`await` solo se aplica a llamadas de funciones `async`, pero el valor es `{}`",
                            s
                        ));
                        other
                    }
                }
            }
            Expr::Lambda { params, body } => {
                self.push();
                let mut pts = Vec::new();
                for p in params {
                    let v = self.fresh();
                    self.declare(p, v.clone());
                    pts.push(v);
                }
                let bt = self.infer(body);
                self.pop();
                Type::Fn(pts, Box::new(bt))
            }
            Expr::List(items) => {
                let elem = self.fresh();
                for it in items {
                    let t = self.infer(it);
                    self.expect(&t, &elem, "elemento de la lista");
                }
                con("List", vec![elem])
            }
            Expr::Map(pairs) => {
                let k = self.fresh();
                let v = self.fresh();
                for (ke, ve) in pairs {
                    let kt = self.infer(ke);
                    self.expect(&kt, &k, "clave del mapa");
                    let vt = self.infer(ve);
                    self.expect(&vt, &v, "valor del mapa");
                }
                con("Map", vec![k, v])
            }
        }
    }

    fn require_numeric(&mut self, t: &Type, what: &str) {
        match self.resolve(t) {
            Type::Con(n, a) if a.is_empty() && (n == "Int" || n == "Float") => {}
            Type::Var(_) | Type::Dyn | Type::Never => {}
            other => {
                let s = self.show(&other);
                self.err(format!("{}: se esperaba un número, pero es `{}`", what, s));
            }
        }
    }

    fn binary(&mut self, op: BinOp, lhs: &Expr, rhs: &Expr) -> Type {
        let lt = self.infer(lhs);
        let rt = self.infer(rhs);
        match op {
            BinOp::And | BinOp::Or => {
                self.expect(&lt, &con0("Bool"), "operando izquierdo de `and`/`or`");
                self.expect(&rt, &con0("Bool"), "operando derecho de `and`/`or`");
                con0("Bool")
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                self.expect(&rt, &lt, "comparación");
                con0("Bool")
            }
            BinOp::Add => {
                let l = self.resolve(&lt);
                if matches!(&l, Type::Con(n, a) if a.is_empty() && (n == "String" || n == "str")) {
                    self.expect(&rt, &lt, "suma de textos");
                    return con0("String");
                }
                self.expect(&rt, &lt, "suma");
                self.require_numeric(&lt, "suma");
                lt
            }
            _ => {
                self.expect(&rt, &lt, "operación aritmética");
                self.require_numeric(&lt, "operación aritmética");
                lt
            }
        }
    }

    fn name_type(&mut self, n: &str) -> Type {
        if let Some(t) = self.lookup(n) {
            return t;
        }
        if let Some(info) = self.fns.get(n).cloned() {
            let (ps, r, _) = self.instantiate(&info);
            let r = if info.is_async {
                con("Future", vec![r])
            } else {
                r
            };
            return Type::Fn(ps, Box::new(r));
        }
        if let Some(t) = self.variant_value(n, None) {
            return t;
        }
        if self.modules.contains(n) {
            return Type::Dyn;
        }
        if let Some(t) = builtin_fn_type(n) {
            return t;
        }
        if n == "unit" {
            return unit();
        }
        if let Some((ps, st)) = self.struct_ctor(n) {
            return Type::Fn(ps, Box::new(st));
        }
        self.err(format!("nombre no definido: `{}`", n));
        Type::Dyn
    }

    fn field(&mut self, obj: &Expr, name: &str) -> Type {
        if let Expr::Name(o) = obj {
            if self.lookup(o).is_none() {
                if self.enums.contains_key(o) {
                    return match self.variant_value(name, Some(o.as_str())) {
                        Some(t) => t,
                        None => {
                            self.err(format!("el enum `{}` no tiene la variante `{}`", o, name));
                            Type::Dyn
                        }
                    };
                }
                if self.modules.contains(o) {
                    return Type::Dyn;
                }
            }
        }
        let t = self.infer(obj);
        match self.resolve(&t) {
            Type::Dyn | Type::Var(_) | Type::Never => Type::Dyn,
            Type::Con(n, args) => match self.structs.get(&n).cloned() {
                Some(info) => match info.fields.iter().find(|(f, _)| f == name) {
                    Some((_, ft)) => {
                        let map: HashMap<String, Type> = info
                            .generics
                            .iter()
                            .cloned()
                            .zip(args.iter().cloned())
                            .collect();
                        subst_names(ft, &map)
                    }
                    None => {
                        self.err(format!("el struct `{}` no tiene el campo `{}`", n, name));
                        Type::Dyn
                    }
                },
                None => {
                    if n.contains('.') {
                        Type::Dyn
                    } else {
                        self.err(format!(
                            "el tipo `{}` no tiene campos (se accedió a `{}`)",
                            n, name
                        ));
                        Type::Dyn
                    }
                }
            },
            Type::Fn(..) => {
                self.err(format!(
                    "una función no tiene campos (se accedió a `{}`)",
                    name
                ));
                Type::Dyn
            }
        }
    }

    fn try_expr(&mut self, inner: &Expr) -> Type {
        let t = self.infer(inner);
        let ret = self.resolve(&self.ret.clone());
        match self.resolve(&t) {
            Type::Con(n, a) if n == "Result" && a.len() == 2 => match ret {
                Type::Con(rn, ra) if rn == "Result" && ra.len() == 2 => {
                    if !self.unify(&a[1], &ra[1]) {
                        let src = self.head(&a[1]);
                        let dst = self.head(&ra[1]);
                        let rustc_must_verify_from = self.external_rust_types.contains(&src)
                            && self.external_rust_types.contains(&dst);
                        let source_type = self.resolve(&a[1]);
                        let destination_type = self.resolve(&ra[1]);
                        if !self
                            .from_impls
                            .contains_key(&(source_type, destination_type))
                            && !rustc_must_verify_from
                        {
                            self.err(format!(
                                "`?` no puede convertir el error `{}` en `{}`: falta `impl From[{}] for {}`",
                                src, dst, src, dst
                            ));
                        }
                    }
                    a[0].clone()
                }
                Type::Dyn | Type::Var(_) => a[0].clone(),
                other => {
                    let s = self.show(&other);
                    self.err(format!(
                        "`?` solo se puede usar en funciones que devuelven Result, pero esta devuelve `{}`",
                        s
                    ));
                    a[0].clone()
                }
            },
            Type::Con(n, a) if n == "Option" && a.len() == 1 => match ret {
                Type::Con(rn, _) if rn == "Option" => a[0].clone(),
                Type::Dyn | Type::Var(_) => a[0].clone(),
                other => {
                    let s = self.show(&other);
                    self.err(format!(
                        "`?` sobre un Option solo se puede usar en funciones que devuelven Option, pero esta devuelve `{}`",
                        s
                    ));
                    a[0].clone()
                }
            },
            Type::Dyn | Type::Var(_) | Type::Never => Type::Dyn,
            other => {
                let s = self.show(&other);
                self.err(format!(
                    "`?` se aplica a un Result o un Option, pero el valor es `{}`",
                    s
                ));
                Type::Dyn
            }
        }
    }

    // ---------- llamadas ----------

    fn instantiate(&mut self, info: &FnInfo) -> (Vec<Type>, Type, HashMap<String, Type>) {
        let mut map = HashMap::new();
        for g in &info.generics {
            let v = self.fresh();
            map.insert(g.clone(), v);
        }
        let ps = info.params.iter().map(|p| subst_names(p, &map)).collect();
        let r = subst_names(&info.ret, &map);
        (ps, r, map)
    }

    fn is_send_type(&mut self, ty: &Type, seen: &mut HashSet<String>) -> bool {
        match self.resolve(ty) {
            Type::Fn(_, _) | Type::Never => true,
            Type::Con(name, args) => {
                if matches!(
                    name.as_str(),
                    "str" | "Slice" | "Shared" | "Weak" | "Mutex" | "Future"
                ) {
                    return false;
                }
                if matches!(
                    name.as_str(),
                    "Int"
                        | "Int8"
                        | "Int16"
                        | "Int32"
                        | "Int64"
                        | "UInt"
                        | "UInt8"
                        | "UInt16"
                        | "UInt32"
                        | "UInt64"
                        | "Float"
                        | "Float32"
                        | "Float64"
                        | "Bool"
                        | "Char"
                        | "Unit"
                        | "String"
                        | "Error"
                ) {
                    return true;
                }
                let key = format!("{}<{:?}>", name, args);
                if !seen.insert(key.clone()) {
                    return true;
                }
                let result = match name.as_str() {
                    "List" | "Option" => args.len() == 1 && self.is_send_type(&args[0], seen),
                    "Map" | "Result" => {
                        args.len() == 2
                            && self.is_send_type(&args[0], seen)
                            && self.is_send_type(&args[1], seen)
                    }
                    _ => {
                        if let Some(info) = self.structs.get(&name).cloned() {
                            let substitutions: HashMap<String, Type> = info
                                .generics
                                .iter()
                                .cloned()
                                .zip(args.iter().cloned())
                                .collect();
                            let fields: Vec<Type> = info
                                .fields
                                .iter()
                                .map(|(_, field)| subst_names(field, &substitutions))
                                .collect();
                            fields.iter().all(|field| self.is_send_type(field, seen))
                        } else if let Some(info) = self.enums.get(&name).cloned() {
                            let substitutions: HashMap<String, Type> = info
                                .generics
                                .iter()
                                .cloned()
                                .zip(args.iter().cloned())
                                .collect();
                            let fields: Vec<Type> = info
                                .variants
                                .iter()
                                .flat_map(|(_, fields)| fields.iter())
                                .map(|field| subst_names(field, &substitutions))
                                .collect();
                            fields.iter().all(|field| self.is_send_type(field, seen))
                        } else {
                            // Tipos externos u opacos no son Send sin contrato explícito.
                            false
                        }
                    }
                };
                seen.remove(&key);
                result
            }
            Type::Var(_) | Type::Dyn => false,
        }
    }

    fn check_bounds(&mut self, what: &str, info: &FnInfo, map: &HashMap<String, Type>) {
        for (generic, traits) in &info.bounds {
            let ty = match map.get(generic) {
                Some(ty) => ty.clone(),
                None => continue,
            };
            for tr in traits {
                if tr == "Send" {
                    if !self.is_send_type(&ty, &mut HashSet::new()) {
                        let resolved = self.resolve(&ty);
                        self.err(format!(
                            "el tipo {:?} no implementa Send y no puede transferirse entre hilos en {}",
                            resolved, what
                        ));
                    }
                    continue;
                }
                if let Type::Con(name, _) = self.resolve(&ty) {
                    if !self.traits.contains_key(tr) {
                        continue;
                    }
                    let own = self
                        .bounds
                        .get(&name)
                        .is_some_and(|bounds| bounds.contains(tr));
                    if !own && !self.trait_impls.contains(&(tr.clone(), name.clone())) {
                        self.err(format!(
                            "el tipo `{}` no implementa el trait `{}` requerido por `{}`",
                            name, tr, what
                        ));
                    }
                }
            }
        }
    }

    fn apply(&mut self, what: &str, params: &[Type], ret: Type, args: &[Arg]) -> Type {
        if params.len() != args.len() {
            self.err(format!(
                "`{}` espera {} argumento(s), pero recibió {}",
                what,
                params.len(),
                args.len()
            ));
            self.infer_args(args);
            return ret;
        }
        for (i, (p, a)) in params.iter().zip(args.iter()).enumerate() {
            let key = &a.value as *const Expr as usize;
            self.facts.expected_argument_types.insert(key, p.clone());
            let at = self.infer(&a.value);
            self.expect(&at, p, &format!("argumento {} de `{}`", i + 1, what));
            self.facts
                .expected_argument_kinds
                .insert(key, self.classify(p));
        }
        ret
    }

    fn apply_value(&mut self, what: &str, t: Type, args: &[Arg]) -> Type {
        match self.resolve(&t) {
            Type::Fn(ps, r) => self.apply(what, &ps, *r, args),
            Type::Dyn | Type::Var(_) | Type::Never => {
                self.infer_args(args);
                Type::Dyn
            }
            other => {
                let s = self.show(&other);
                self.err(format!("`{}` no es una función (es `{}`)", what, s));
                self.infer_args(args);
                Type::Dyn
            }
        }
    }

    fn call_fn(&mut self, name: &str, info: &FnInfo, args: &[Arg]) -> Type {
        let (ps, ret, map) = self.instantiate(info);
        let ret = if info.is_async {
            con("Future", vec![ret])
        } else {
            ret
        };
        let result = self.apply(name, &ps, ret, args);
        self.check_bounds(name, info, &map);
        result
    }

    fn struct_ctor(&mut self, name: &str) -> Option<(Vec<Type>, Type)> {
        let info = self.structs.get(name)?.clone();
        let mut map = HashMap::new();
        let mut vars = Vec::new();
        for g in &info.generics {
            let v = self.fresh();
            map.insert(g.clone(), v.clone());
            vars.push(v);
        }
        let ps = info
            .fields
            .iter()
            .map(|(_, t)| subst_names(t, &map))
            .collect();
        Some((ps, Type::Con(name.to_string(), vars)))
    }

    fn variant_value(&mut self, name: &str, hint: Option<&str>) -> Option<Type> {
        let (en, idx) = self.find_variant(name, hint)?;
        let info = self.enums.get(&en)?.clone();
        let mut map = HashMap::new();
        let mut vars = Vec::new();
        for g in &info.generics {
            let v = self.fresh();
            map.insert(g.clone(), v.clone());
            vars.push(v);
        }
        let payload: Vec<Type> = info.variants[idx]
            .1
            .iter()
            .map(|t| subst_names(t, &map))
            .collect();
        let et = Type::Con(en, vars);
        Some(if payload.is_empty() {
            et
        } else {
            Type::Fn(payload, Box::new(et))
        })
    }

    fn call(&mut self, callee: &Expr, args: &[Arg]) -> Type {
        match callee {
            Expr::Name(f) => {
                if let Some(t) = self.lookup(f) {
                    return self.apply_value(f, t, args);
                }
                if let Some(info) = self.fns.get(f).cloned() {
                    return self.call_fn(f, &info, args);
                }
                if let Some((ps, st)) = self.struct_ctor(f) {
                    return self.apply(f, &ps, st, args);
                }
                if let Some(t) = self.variant_value(f, None) {
                    return match t {
                        Type::Fn(ps, r) => self.apply(f, &ps, *r, args),
                        other => {
                            self.err(format!(
                                "la variante `{}` no tiene datos y no se puede llamar",
                                f
                            ));
                            self.infer_args(args);
                            other
                        }
                    };
                }
                if let Some(Type::Fn(ps, r)) = builtin_fn_type(f) {
                    return self.apply(f, &ps, *r, args);
                }
                self.err(format!("función no definida: `{}`", f));
                self.infer_args(args);
                Type::Dyn
            }
            Expr::Field { obj, name } => self.method_call(obj, name, args),
            other => {
                let t = self.infer(other);
                self.apply_value("<expresión>", t, args)
            }
        }
    }

    fn method_call(&mut self, obj: &Expr, name: &str, args: &[Arg]) -> Type {
        if let Expr::Name(o) = obj {
            if self.lookup(o).is_none() {
                if self.enums.contains_key(o) {
                    return match self.variant_value(name, Some(o.as_str())) {
                        Some(Type::Fn(ps, r)) => self.apply(name, &ps, *r, args),
                        Some(other) => {
                            self.err(format!(
                                "la variante `{}` no tiene datos y no se puede llamar",
                                name
                            ));
                            self.infer_args(args);
                            other
                        }
                        None => {
                            self.err(format!("el enum `{}` no tiene la variante `{}`", o, name));
                            self.infer_args(args);
                            Type::Dyn
                        }
                    };
                }
                if self.modules.contains(o) {
                    if let Some(info) = self
                        .external_fns
                        .get(&(o.clone(), name.to_string()))
                        .cloned()
                    {
                        return self.call_fn(name, &info, args);
                    }
                    if let Some(contract) =
                        self.contracts.function(&format!("{}.{}", o, name)).cloned()
                    {
                        let params = contract
                            .params
                            .iter()
                            .map(|param| self.lower_here(param))
                            .collect::<Vec<_>>();
                        let ret = self.lower_here(&contract.ret);
                        return self.apply(name, &params, ret, args);
                    }
                    if let Some((ps, ret)) = std_module_fn(o, name) {
                        return self.apply(name, &ps, ret, args);
                    }
                    self.infer_args(args);
                    return Type::Dyn;
                }
                if self.structs.contains_key(o) {
                    let info = self.methods.get(o).and_then(|m| m.get(name)).cloned();
                    return match info {
                        Some(i) => self.call_fn(name, &i, args),
                        None => {
                            self.err(format!("el tipo `{}` no tiene la función `{}`", o, name));
                            self.infer_args(args);
                            Type::Dyn
                        }
                    };
                }
                if self.type_names.contains(o) {
                    self.infer_args(args);
                    return Type::Dyn;
                }
            }
        }

        let rt = self.infer(obj);
        let r = self.resolve(&rt);
        match &r {
            Type::Con(n, targs) => {
                if let Some(contract) = self.contracts.method(n, name).cloned() {
                    let params = contract
                        .params
                        .iter()
                        .map(|param| self.lower_here(param))
                        .collect::<Vec<_>>();
                    let ret = self.lower_here(&contract.ret);
                    return self.apply(name, &params, ret, args);
                }
                if let Some(info) = self.methods.get(n).and_then(|m| m.get(name)).cloned() {
                    return self.call_fn(name, &info, args);
                }
                // Cotas del genérico actual y traits implementados por el tipo
                let mut candidates: Vec<String> = self.bounds.get(n).cloned().unwrap_or_default();
                for (tr, ty) in &self.trait_impls {
                    if ty == n {
                        candidates.push(tr.clone());
                    }
                }
                for tr in candidates {
                    let found = self
                        .traits
                        .get(&tr)
                        .and_then(|m| m.get(name))
                        .map(|(info, _)| info.clone());
                    if let Some(info) = found {
                        return self.call_fn(name, &info, args);
                    }
                }
                if let Some((ps, ret)) = builtin_method(n, targs, name) {
                    return self.apply(name, &ps, ret, args);
                }
                if BUILTIN_TYPES.contains(&n.as_str()) || n.contains('.') || n == "Error" {
                    self.infer_args(args);
                    return Type::Dyn;
                }
                self.err(format!("el tipo `{}` no tiene el método `{}`", n, name));
                self.infer_args(args);
                Type::Dyn
            }
            _ => {
                self.infer_args(args);
                Type::Dyn
            }
        }
    }
}

/// Métodos conocidos de los tipos de la librería estándar. Los que no están
/// aquí se tratan como `dyn` (sin error) hasta tener la stdlib tipada.
fn builtin_method(n: &str, targs: &[Type], name: &str) -> Option<(Vec<Type>, Type)> {
    let t0 = targs.first().cloned().unwrap_or(Type::Dyn);
    let t1 = targs.get(1).cloned().unwrap_or(Type::Dyn);
    let selfty = Type::Con(n.to_string(), targs.to_vec());
    match (n, name) {
        ("List", "len") => Some((vec![], con0("Int"))),
        ("List", "is_empty") => Some((vec![], con0("Bool"))),
        ("List", "push") => Some((vec![t0], unit())),
        ("List", "pop") => Some((vec![], con("Option", vec![t0]))),
        ("List", "get") => Some((vec![con0("Int")], con("Option", vec![t0]))),
        ("List", "contains") => Some((vec![t0], con0("Bool"))),
        ("List", "clear") => Some((vec![], unit())),
        ("Map", "len") => Some((vec![], con0("Int"))),
        ("Map", "get") => Some((vec![t0], con("Option", vec![t1]))),
        ("Map", "insert") => Some((vec![t0, t1], unit())),
        ("Map", "contains_key") => Some((vec![t0], con0("Bool"))),
        ("Map", "remove") => Some((vec![t0], con("Option", vec![t1]))),
        ("Map", "keys") => Some((vec![], con("List", vec![t0]))),
        ("Map", "values") => Some((vec![], con("List", vec![t1]))),
        ("Map", "is_empty") => Some((vec![], con0("Bool"))),
        ("Map", "clear") => Some((vec![], unit())),
        ("String", "len") | ("str", "len") => Some((vec![], con0("Int"))),
        ("String", "is_empty") | ("str", "is_empty") => Some((vec![], con0("Bool"))),
        ("String", "to_int") | ("str", "to_int") => {
            Some((vec![], con("Result", vec![con0("Int"), con0("Error")])))
        }
        ("Option", "is_some") | ("Option", "is_none") => Some((vec![], con0("Bool"))),
        ("Option", "unwrap") => Some((vec![], t0)),
        ("Result", "is_ok") | ("Result", "is_err") => Some((vec![], con0("Bool"))),
        ("Result", "unwrap") => Some((vec![], t0)),
        ("Listener", "accept") => Some((vec![], con("Result", vec![con0("Conn"), con0("Error")]))),
        ("Conn", "read_request") => {
            Some((vec![], con("Result", vec![con0("Request"), con0("Error")])))
        }
        ("Conn", "respond") => Some((
            vec![con0("Int"), con0("String")],
            con("Result", vec![unit(), con0("Error")]),
        )),
        ("Conn", "respond_with") => Some((
            vec![con0("Int"), con0("String"), con0("String")],
            con("Result", vec![unit(), con0("Error")]),
        )),
        ("Request", "header") => Some((vec![con0("String")], con("Option", vec![con0("String")]))),
        (_, "clone") => Some((vec![], selfty)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lexer::Lexer;
    use crate::parser::Parser;

    fn tipos(src: &str) -> Vec<String> {
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let programa = Parser::new(tokens).parse_program().expect("parser");
        check_types(&programa).into_iter().map(|e| e.msg).collect()
    }

    fn contiene(errs: &[String], trozo: &str) -> bool {
        errs.iter().any(|e| e.contains(trozo))
    }

    #[test]
    fn rechaza_vistas_en_campos_de_struct_y_enum() {
        let src = "struct Caja:\n    texto: str\n\nenum Dato:\n    Vacio\n    Texto(str)\n";
        let errs = tipos(src);
        assert!(
            contiene(&errs, "no puede almacenar una vista"),
            "{:?}",
            errs
        );
        assert!(contiene(&errs, "no puede almacenar vistas"), "{:?}", errs);
    }

    #[test]
    fn rechaza_vistas_anidadas_en_contenedores_propietarios() {
        let src =
            "struct Caja:\n    textos: List[str]\n\nfn f(xs: Option[Slice[Int]]):\n    return\n";
        let errs = tipos(src);
        assert!(contiene(&errs, "vista"), "{:?}", errs);
    }

    #[test]
    fn send_se_calcula_estructuralmente_para_tipos_propietarios() {
        let src = "struct Wrapper:\n    value: String\n\nfn exigir_send[T: Send](value: T):\n    return\n\nfn f(value: Wrapper, xs: List[String]):\n    exigir_send(value)\n    exigir_send(xs)\n";
        let errs = tipos(src);
        assert!(errs.is_empty(), "{:?}", errs);
    }

    #[test]
    fn tipos_externos_opacos_no_son_send_sin_contrato() {
        let src = "import db\n\nfn exigir_send[T: Send](value: T):\n    return\n\nfn f(conn: db.Conn):\n    exigir_send(conn)\n";
        let errs = tipos(src);
        assert!(contiene(&errs, "no implementa Send"), "{:?}", errs);
    }

    #[test]
    fn rechaza_parametros_y_retornos_de_vista_en_async() {
        let src = "async fn tarea(texto: str) -> str:\n    return texto\n";
        let errs = tipos(src);
        assert!(
            contiene(&errs, "async no puede recibir ni retornar vistas"),
            "{:?}",
            errs
        );
    }

    #[test]
    fn los_errores_llevan_la_linea() {
        let tokens = Lexer::new("fn f():\n    x = 1\n    y = z\n")
            .tokenize()
            .expect("lexer");
        let programa = Parser::new(tokens).parse_program().expect("parser");
        let errs = check_types(&programa);
        assert_eq!(errs.len(), 1, "{:?}", errs);
        assert_eq!(errs[0].line, 3);
        assert!(errs[0].to_string().contains("línea 3"), "{}", errs[0]);
    }

    #[test]
    fn los_hechos_clasifican_las_variables() {
        let src = "fn g() -> Option[Int]:\n    return None\n\nfn f(s: String, n: Int):\n    a = g()\n    b = s\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let programa = Parser::new(tokens).parse_program().expect("parser");
        let (errs, facts) = analyze(&programa);
        assert!(errs.is_empty(), "{:?}", errs);
        let k = |v: &str| facts.kinds[&("f".to_string(), v.to_string())];
        assert_eq!(k("n"), VarKind::Copy);
        assert_eq!(k("s"), VarKind::Owned);
        assert_eq!(k("a"), VarKind::Copy);
        assert_eq!(facts.heads[&("f".to_string(), "s".to_string())], "String");
    }

    #[test]
    fn string_y_str_son_tipos_distintos_y_no_se_convierten_implicitamente() {
        let owner_to_view = tipos(
            "fn needs_view(value: str):\n    return\n\nfn f(value: String):\n    needs_view(value)\n"
        );
        assert!(
            contiene(&owner_to_view, "se esperaba `str`, pero es `String`"),
            "{:?}",
            owner_to_view
        );

        let view_to_owner = tipos(
            "fn needs_owner(value: String):\n    return\n\nfn f(value: str):\n    needs_owner(value)\n"
        );
        assert!(
            contiene(&view_to_owner, "se esperaba `String`, pero es `str`"),
            "{:?}",
            view_to_owner
        );
    }

    #[test]
    fn el_ejemplo_de_la_api_no_da_errores() {
        let e = tipos(include_str!("../ejemplos/api.lang"));
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn return_con_tipo_incorrecto() {
        let e = tipos("fn f() -> Int:\n    return \"hola\"\n");
        assert!(contiene(&e, "valor de `return`"), "{:?}", e);
    }

    #[test]
    fn falta_devolver_un_valor() {
        let e = tipos("fn f() -> Int:\n    x = 1\n");
        assert!(contiene(&e, "debe devolver `Int`"), "{:?}", e);
    }

    #[test]
    fn la_ultima_expresion_es_el_valor() {
        let e = tipos("fn f() -> Int:\n    1 + 2\n");
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn aridad_y_tipos_de_argumentos() {
        let src = "fn suma(a: Int, b: Int) -> Int:\n    return a + b\n\nfn f():\n    suma(1)\n    suma(1, \"x\")\n";
        let e = tipos(src);
        assert!(
            contiene(&e, "espera 2 argumento(s), pero recibió 1"),
            "{:?}",
            e
        );
        assert!(contiene(&e, "argumento 2 de `suma`"), "{:?}", e);
    }

    #[test]
    fn nombre_no_definido() {
        let e = tipos("fn f():\n    x = y\n");
        assert!(contiene(&e, "nombre no definido: `y`"), "{:?}", e);
    }

    #[test]
    fn interrogacion_exige_funcion_con_result() {
        let src = "fn g() -> Result[Int, Error]:\n    return Ok(1)\n\nfn f():\n    x = g()?\n";
        let e = tipos(src);
        assert!(
            contiene(&e, "solo se puede usar en funciones que devuelven Result"),
            "{:?}",
            e
        );
    }

    #[test]
    fn interrogacion_convierte_errores_con_from() {
        let base = "enum DbError:\n    Falla\n\nenum ApiError:\n    Db(DbError)\n\nfn a() -> Result[Int, DbError]:\n    return Ok(1)\n\nfn b() -> Result[Int, ApiError]:\n    x = a()?\n    return Ok(x)\n";
        let mal = tipos(base);
        assert!(
            contiene(&mal, "falta `impl From[DbError] for ApiError`"),
            "{:?}",
            mal
        );
        let con_from = format!(
            "{}\nimpl From[DbError] for ApiError:\n    fn from(e: DbError) -> ApiError:\n        return ApiError.Db(e)\n",
            base
        );
        let bien = tipos(&con_from);
        assert!(bien.is_empty(), "{:?}", bien);
    }

    #[test]
    fn from_incompatible_se_rechaza_antes_de_codegen() {
        let source = "struct Source:\n    value: String\n\nstruct Destination:\n    value: String\n\nimpl From[Source] for Destination:\n    fn from(value: Int) -> Destination:\n        return Destination(\"wrong source\")\n";
        let errors = tipos(source);
        assert!(
            contiene(&errors, "requiere `fn from"),
            "una firma From con origen incompatible debe rechazarse: {:?}",
            errors
        );

        let wrong_destination = "struct Source:\n    value: String\n\nstruct Destination:\n    value: String\n\nstruct Other:\n    value: String\n\nimpl From[Source] for Destination:\n    fn from(value: Source) -> Other:\n        return Other(\"wrong destination\")\n";
        let errors = tipos(wrong_destination);
        assert!(
            contiene(&errors, "requiere `fn from"),
            "una firma From con destino incompatible debe rechazarse: {:?}",
            errors
        );

        let missing_method = "struct Source:\n    value: String\n\nstruct Destination:\n    value: String\n\nimpl From[Source] for Destination:\n    fn other(value: Source) -> Destination:\n        return Destination(\"missing from\")\n";
        let errors = tipos(missing_method);
        assert!(
            contiene(&errors, "requiere un único `fn from` no genérico"),
            "una impl From sin el método from debe rechazarse: {:?}",
            errors
        );

        let generic_method = "struct Source:\n    value: String\n\nstruct Destination:\n    value: String\n\nimpl From[Source] for Destination:\n    fn from[T](value: Source) -> Destination:\n        return Destination(\"generic from unsupported\")\n";
        let errors = tipos(generic_method);
        assert!(
            contiene(&errors, "requiere un único `fn from` no genérico"),
            "un método From genérico debe rechazarse mientras impls genéricas no estén soportadas: {:?}",
            errors
        );
    }

    #[test]
    fn match_no_exhaustivo_sobre_enum() {
        let base = "enum Pago:\n    Efectivo\n    Tarjeta(String)\n\n";
        let mal = tipos(&format!(
            "{}fn f(p: Pago) -> Int:\n    match p:\n        Efectivo -> 1\n",
            base
        ));
        assert!(contiene(&mal, "faltan Tarjeta"), "{:?}", mal);
        let bien = tipos(&format!(
            "{}fn f(p: Pago) -> Int:\n    match p:\n        Efectivo -> 1\n        Tarjeta(n) -> 2\n",
            base
        ));
        assert!(bien.is_empty(), "{:?}", bien);
    }

    #[test]
    fn campos_y_constructores_de_structs() {
        let base = "struct User:\n    id: Int\n\n";
        let e1 = tipos(&format!("{}fn f(u: User):\n    x = u.nombre\n", base));
        assert!(contiene(&e1, "no tiene el campo `nombre`"), "{:?}", e1);
        let e2 = tipos(&format!("{}fn f():\n    u = User(\"a\")\n", base));
        assert!(contiene(&e2, "argumento 1 de `User`"), "{:?}", e2);
        let ok = tipos(&format!(
            "{}fn f():\n    u = User(1)\n    x: Int = u.id\n",
            base
        ));
        assert!(ok.is_empty(), "{:?}", ok);
    }

    #[test]
    fn genericos_se_instancian_por_llamada() {
        let src = "fn primero[T](xs: List[T]) -> T:\n    return xs[0]\n\nfn f():\n    a: Int = primero([1, 2])\n    b: String = primero([1, 2])\n";
        let e = tipos(src);
        assert!(contiene(&e, "declaración de `b`"), "{:?}", e);
        assert!(!contiene(&e, "declaración de `a`"), "{:?}", e);
    }

    #[test]
    fn cotas_de_traits() {
        let src = "trait Describible:\n    fn describir(self) -> String\n\nstruct User:\n    name: String\n\nimpl Describible for User:\n    fn describir(self) -> String:\n        return self.name\n\nstruct Otro:\n    x: Int\n\nfn imprimir[T: Describible](x: T) -> String:\n    return x.describir()\n\nfn f(u: User, o: Otro):\n    imprimir(u)\n    imprimir(o)\n";
        let e = tipos(src);
        assert_eq!(e.len(), 1, "{:?}", e);
        assert!(
            contiene(&e, "`Otro` no implementa el trait `Describible`"),
            "{:?}",
            e
        );
    }

    #[test]
    fn impl_de_trait_incompleto() {
        let src = "trait T2:\n    fn a(self) -> Int\n    fn b(self) -> Int\n\nstruct S:\n    x: Int\n\nimpl T2 for S:\n    fn a(self) -> Int:\n        return 1\n";
        let e = tipos(src);
        assert!(contiene(&e, "falta el método `b`"), "{:?}", e);
    }

    #[test]
    fn condicion_debe_ser_bool() {
        let e = tipos("fn f():\n    if 1:\n        return\n");
        assert!(contiene(&e, "condición del `if`"), "{:?}", e);
    }

    #[test]
    fn option_y_texto() {
        let e = tipos("fn f() -> Option[Int]:\n    return None\n\nfn g(a: String) -> String:\n    return \"hola \" + a\n\nfn h() -> Option[Int]:\n    return Some(1)\n");
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn async_y_await() {
        let base = "async fn g() -> Int:\n    return 1\n\n";
        let bien = tipos(&format!(
            "{}async fn f() -> Int:\n    x = await g()\n    return x\n",
            base
        ));
        assert!(bien.is_empty(), "{:?}", bien);
        let mal = tipos(&format!(
            "{}async fn f() -> Int:\n    x: Int = g()\n    return x\n",
            base
        ));
        assert!(contiene(&mal, "declaración de `x`"), "{:?}", mal);
    }

    #[test]
    fn contratos_externos_tipan_funciones_metodos_y_campos() {
        let src = "import store\n\nextern store:\n    type Handle\n    type Row:\n        value: String\n    fn connect(url: String) -> store.Handle\n    fn read(self: mut store.Handle, key: String) -> Result[store.Row, Error]\n\nfn use_store(handle: mut store.Handle) -> Result[String, Error]:\n    row = handle.read(\"name\")?\n    return Ok(row.value)\n";
        let errors = tipos(src);
        assert!(errors.is_empty(), "{:?}", errors);
    }

    #[test]
    fn typeck_rechaza_read_de_registro_externo_con_string() {
        let errors = tipos("import store\n\nextern store:\n    type Row:\n        name: String\n    fn inspect(value: store.Row) -> Int\n");
        assert!(
            contiene(&errors, "vista ABI no propietaria recursiva"),
            "{:?}",
            errors
        );
    }

    #[test]
    fn typeck_rechaza_mut_string_en_contrato_externo() {
        let errors =
            tipos("import store\n\nextern store:\n    fn mutate(value: mut String) -> Unit\n");
        assert!(
            contiene(&errors, "vista ABI no propietaria recursiva"),
            "{:?}",
            errors
        );
    }

    #[test]
    fn contratos_rust_admiten_string_str_result_y_from() {
        let src = r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    type OtherFailure
    fn prefix(text: read String) -> str from text
    fn append(text: mut String) -> Unit
    fn consume(text: own String) -> Int
    fn checked(text: read String) -> Result[Int, rust_math.Failure]
    fn fail() -> Result[Unit, rust_math.Failure]

fn main() -> Result[Unit, rust_math.OtherFailure]:
    var text = "Vega"
    view = rust_math.prefix(text)
    print(view)
    rust_math.append(mut text)
    length = rust_math.consume(text)
    checked = rust_math.checked("input")?
    rust_math.fail()?
    print(length + checked)
    return Ok(unit)
"#;
        let errors = tipos(src);
        assert!(errors.is_empty(), "{:?}", errors);
    }

    #[test]
    fn rechaza_from_rust_que_no_es_un_prestamo_read_del_origen() {
        let missing = tipos(
            "import rust_math\nextern \"Rust\" rust_math:\n    fn prefix(text: read String) -> str\n"
        );
        assert!(
            contiene(&missing, "debe declarar su origen"),
            "{:?}",
            missing
        );

        let moved_origin = tipos(
            "import rust_math\nextern \"Rust\" rust_math:\n    fn prefix(text: own String) -> str from text\n"
        );
        assert!(contiene(&moved_origin, "origen"), "{:?}", moved_origin);
    }

    #[test]
    fn result_rust_difiere_from_se_verifica_en_rustc_y_no_por_supocision() {
        let accepted = tipos(
            r#"
import rust_math
extern "Rust" rust_math:
    type Failure
    type OtherFailure
    fn fail() -> Result[Unit, rust_math.Failure]
fn main() -> Result[Unit, rust_math.OtherFailure]:
    rust_math.fail()?
    return Ok(unit)
"#,
        );
        assert!(accepted.is_empty(), "{:?}", accepted);
    }

    #[test]
    fn tipo_cualificado_sin_declaracion_externa_es_error() {
        let src = "import store\n\nfn bad(handle: store.Handle):\n    return\n";
        let tokens = Lexer::new(src).tokenize().expect("lexer");
        let program = Parser::new(tokens).parse_program().expect("parser");
        let errors = check_types(&program);
        assert!(
            errors
                .iter()
                .any(|e| e.msg.contains("sin declaración verificable")),
            "{:?}",
            errors
        );
    }
}
