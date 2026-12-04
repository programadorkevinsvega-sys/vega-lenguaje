//! Verificador de ownership (v0), sobre el AST.
//!
//! Reglas que comprueba:
//! - Uso después de mover, y "pudo haberse movido" al unir ramas (if/match) y
//!   en bucles (se recorre el cuerpo dos veces).
//! - Mover: `b = a`, pasar a un parámetro `own`, argumentos de constructores,
//!   `return a`, elementos de listas/mapas, receptor de métodos `own self`.
//! - No se puede mover un préstamo (parámetros de lectura o `mut`).
//! - Mutabilidad: reasignar, modificar campos o pasar `mut` exige `var`
//!   (o un parámetro `mut`/`own`).
//! - Exclusividad en una llamada: una variable pasada más de una vez, y al
//!   menos una como `mut` o `own`, es error.
//! - Un `mut` en la llamada cuyo parámetro no es `mut` es error.
//! - Durante `for x in lista` la `lista` queda congelada (sin mover ni mutar).
//!
//! Usa los tipos que infiere `typeck` (clase Copy/Owned de cada variable y tipo
//! del receptor de un método). Cuando `typeck` no los conoce, cae en heurísticas.
//!
//! LIMITACIONES:
//! - Ninguna llamada sin una firma local o un contrato integrado explícito se
//!   acepta suponiendo que sus argumentos son de solo lectura.
//! - Los módulos y tipos externos siguen siendo opacos hasta declarar contratos
//!   verificables; sus llamadas se rechazan en ownership.
//! - No cubre todavía vistas (`slice`, `from`), `Shared`/hilos (`Send`) ni
//!   movimiento parcial de campos.
//! - Los mensajes no llevan línea: el AST aún no guarda posiciones.

use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::ast::*;
use crate::typeck::{builtin_param_modes, builtin_self_mode, TypeFacts, VarKind};

const COPY_BUILTINS: [&str; 16] = [
    "Int", "Int8", "Int16", "Int32", "Int64", "UInt", "UInt8", "UInt16", "UInt32", "UInt64",
    "Float", "Float32", "Float64", "Bool", "Char", "str",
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

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ty {
    Copy,
    Owned,
    Unknown,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Live,
    Moved,
    MaybeMoved,
}

#[derive(Clone, Debug)]
struct Var {
    mutable: bool,
    ty: Ty,
    borrowed: bool,
    state: State,
    /// Estados independientes de los campos movidos de este valor.
    fields: HashMap<Vec<String>, State>,
}

#[derive(Clone, Default)]
struct Env {
    vars: HashMap<String, Var>,
}

#[derive(Clone, Debug)]
struct FnSig {
    params: Vec<Mode>,
    self_mode: Option<Mode>,
    ret: Ty,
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

#[derive(Clone, Copy, PartialEq)]
enum Access {
    Read,
    Mut,
    Own,
}

struct ArgUse<'a> {
    expr: &'a Expr,
    access: Access,
}

/// Verifica el ownership usando los hechos de tipos ya calculados.
pub fn check_program_with(program: &Program, facts: TypeFacts) -> Vec<CheckError> {
    let mut c = Checker::new(program, facts);
    c.run(program);
    c.errors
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
    methods: HashMap<String, Vec<FnSig>>,
    methods_by_type: HashMap<(String, String), FnSig>,
    field_types: HashMap<(String, String), TypeRef>,
    copy_types: HashSet<String>,
    errors: Vec<CheckError>,
    cur_fn: String,
    cur_line: usize,
    frozen: Vec<String>,
    facts: TypeFacts,
}

impl Checker {
    fn new(program: &Program, facts: TypeFacts) -> Self {
        let mut copy_types: HashSet<String> =
            COPY_BUILTINS.iter().map(|s| s.to_string()).collect();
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
        let mut c = Checker {
            fns: HashMap::new(),
            external_fns: HashMap::new(),
            methods: HashMap::new(),
            methods_by_type: HashMap::new(),
            field_types: HashMap::new(),
            copy_types,
            errors: Vec::new(),
            cur_fn: String::new(),
            cur_line: 0,
            frozen: Vec::new(),
            facts,
        };
        for item in &program.items {
            if let Item::Struct(s) = item {
                for field in &s.fields {
                    c.field_types.insert(
                        (s.name.clone(), field.name.clone()),
                        field.ty.clone(),
                    );
                }
            }
        }
        for item in &program.items {
            match item {
                Item::Fn(f) => {
                    let sig = c.sig_of(f);
                    c.fns.insert(f.name.clone(), sig);
                }
                Item::Impl(i) => {
                    let head = i.for_type.as_ref().unwrap_or(&i.target).name.clone();
                    for f in &i.fns {
                        let sig = c.sig_of(f);
                        c.methods_by_type
                            .insert((head.clone(), f.name.clone()), sig.clone());
                        c.methods.entry(f.name.clone()).or_default().push(sig);
                    }
                }
                Item::Trait(t) => {
                    for f in &t.fns {
                        let sig = c.sig_of(f);
                        c.methods_by_type
                            .insert((t.name.clone(), f.name.clone()), sig.clone());
                        c.methods.entry(f.name.clone()).or_default().push(sig);
                    }
                }
                Item::Extern(ex) => {
                    for f in &ex.functions {
                        let sig = c.sig_of(f);
                        if let Some(receiver) = f.params.iter().find(|p| p.name == "self") {
                            if let Some(receiver_ty) = &receiver.ty {
                                c.methods_by_type.insert(
                                    (receiver_ty.name.clone(), f.name.clone()),
                                    sig.clone(),
                                );
                                c.methods.entry(f.name.clone()).or_default().push(sig);
                            }
                        } else {
                            c.external_fns
                                .insert((ex.module.clone(), f.name.clone()), sig);
                        }
                    }
                }
                _ => {}
            }
        }
        c
    }

    fn ty_of(&self, t: &TypeRef) -> Ty {
        if self.copy_types.contains(&t.name) {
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
        }
    }

    fn run(&mut self, program: &Program) {
        for item in &program.items {
            match item {
                Item::Fn(f) => self.check_fn(f, Ty::Unknown, f.name.clone()),
                Item::Impl(i) => {
                    let head = i.for_type.as_ref().unwrap_or(&i.target).name.clone();
                    let self_ty = self.ty_of(i.for_type.as_ref().unwrap_or(&i.target));
                    for f in &i.fns {
                        let label = format!("{}.{}", head, f.name);
                        self.check_fn(f, self_ty, label);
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
            env.vars.insert(
                p.name.clone(),
                Var {
                    mutable: p.mode != Mode::Read,
                    ty: self.fact_ty(&p.name).unwrap_or(ty),
                    borrowed: p.mode != Mode::Own,
                    state: State::Live,
                    fields: HashMap::new(),
                },
            );
        }
        self.block(body, &mut env);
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
            if self.stmt(s, env) {
                diverged = true;
                break;
            }
        }
        env.vars.retain(|k, _| before.contains(k));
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
                env.vars.insert(
                    name.clone(),
                    Var {
                        mutable: *mutable,
                        ty: self.fact_ty(name).unwrap_or(t),
                        borrowed: false,
                        state: State::Live,
                        fields: HashMap::new(),
                    },
                );
                false
            }
            StmtKind::Assign { target, value } => {
                self.eval(value, Ctx::Move, env);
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
                                    v.fields.clear();
                                }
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
                                        fields: HashMap::new(),
                                    },
                                );
                            }
                        }
                    }
                    field @ Expr::Field { .. } => {
                        if let Some((root, path)) = place_path(field) {
                            self.reinitialize_field(&root, &path, env);
                        } else {
                            self.eval(field, Ctx::Read, env);
                        }
                    }
                    other => {
                        self.eval(other, Ctx::Read, env);
                        if let Some(root) = root_name(other) {
                            let mutable = env.vars.get(&root).map(|v| v.mutable);
                            if mutable == Some(false) {
                                self.err(format!(
                                    "no puedes modificar `{}`: no es mutable (usa `var` o un parámetro `mut`)",
                                    root
                                ));
                            }
                            self.check_frozen(&root);
                        }
                    }
                }
                false
            }
            StmtKind::Return(v) => {
                if let Some(e) = v {
                    self.eval(e, Ctx::Move, env);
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
                                fields: HashMap::new(),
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
                                fields: HashMap::new(),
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

    /// Recorre el cuerpo dos veces: la segunda parte del estado unido de la
    /// primera, así un movimiento dentro del bucle se detecta en la vuelta.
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
        let base = env.clone();
        let mut cur = env.clone();
        for _ in 0..2 {
            let mut inner = cur.clone();
            if let Some(c) = cond {
                self.eval(c, Ctx::Read, &mut inner);
            }
            for (n, v) in binds {
                inner.vars.insert(n.clone(), v.clone());
            }
            let diverged = self.block(body, &mut inner);
            for (n, _) in binds {
                match base.vars.get(n) {
                    Some(v) => {
                        inner.vars.insert(n.clone(), v.clone());
                    }
                    None => {
                        inner.vars.remove(n);
                    }
                }
            }
            if !diverged {
                cur = merge(&base, &[base.clone(), inner]);
            }
        }
        *env = cur;
        if frozen.is_some() {
            self.frozen.pop();
        }
    }

    // ---------- expresiones ----------

    fn eval(&mut self, e: &Expr, ctx: Ctx, env: &mut Env) {
        match e {
            Expr::Lit(_) => {}
            Expr::Name(n) => self.use_name(n, ctx, env),
            Expr::Unary { expr, .. } => self.eval(expr, Ctx::Read, env),
            Expr::Binary { lhs, rhs, .. } => {
                self.eval(lhs, Ctx::Read, env);
                self.eval(rhs, Ctx::Read, env);
            }
            Expr::Field { .. } => self.use_field(e, ctx, env),
            Expr::Index { obj, index } => {
                self.eval(obj, Ctx::Read, env);
                self.eval(index, Ctx::Read, env);
            }
            Expr::Try(inner) | Expr::Await(inner) => self.eval(inner, ctx, env),
            Expr::Lambda { params, body } => {
                let mut inner = env.clone();
                for p in params {
                    inner.vars.insert(
                        p.clone(),
                        Var {
                            mutable: false,
                            ty: Ty::Unknown,
                            borrowed: false,
                            state: State::Live,
                            fields: HashMap::new(),
                        },
                    );
                }
                self.eval(body, Ctx::Read, &mut inner);
            }
            Expr::List(items) => {
                for it in items {
                    self.eval(it, Ctx::Move, env);
                }
            }
            Expr::Map(pairs) => {
                for (k, v) in pairs {
                    self.eval(k, Ctx::Move, env);
                    self.eval(v, Ctx::Move, env);
                }
            }
            Expr::Call { callee, args } => self.call(callee, args, env),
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
        if let Some(state) = field_state(&var.fields, &[]) {
            match state {
                State::Moved => {
                    self.err(format!(
                        "`{}` está parcialmente movida: uno o más campos ya fueron transferidos",
                        n
                    ));
                    return;
                }
                State::MaybeMoved => {
                    self.err(format!(
                        "`{}` tiene campos que pudieron moverse en una rama o iteración",
                        n
                    ));
                    return;
                }
                State::Live => {}
            }
        }
        if ctx == Ctx::Move && var.ty == Ty::Owned {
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

    fn field_head(&self, expr: &Expr) -> Option<String> {
        match expr {
            Expr::Name(name) => self.head_of_var(name),
            Expr::Field { obj, name } => {
                let parent = self.field_head(obj)?;
                self.field_types
                    .get(&(parent, name.clone()))
                    .map(|ty| ty.name.clone())
            }
            _ => None,
        }
    }

    fn field_ty(&self, expr: &Expr) -> Ty {
        match expr {
            Expr::Field { obj, name } => self
.field_head(obj)
                .and_then(|head| self.field_types.get(&(head, name.clone())))
                .map(|ty| self.ty_of(ty))
                .unwrap_or(Ty::Unknown),
            _ => Ty::Unknown,
        }
    }

    fn use_field(&mut self, expr: &Expr, ctx: Ctx, env: &mut Env) {
        let Some((root, path)) = place_path(expr) else {
            if let Expr::Field { obj, .. } = expr {
                self.eval(obj, Ctx::Read, env);
            }
            return;
        };
        if path.is_empty() {
            self.use_name(&root, ctx, env);
            return;
        }
        let Some(var) = env.vars.get(&root).cloned() else {
            return;
        };
        match var.state {
            State::Moved => {
                self.err(format!("`{}` se usa después de haberse movido", root));
                return;
            }
            State::MaybeMoved => {
                self.err(format!(
                    "`{}` pudo haberse movido en una rama o iteración anterior",
                    root
                ));
                return;
            }
            State::Live => {}
        }
        if let Some(state) = field_state(&var.fields, &path) {
            match state {
                State::Moved => {
                    self.err(format!(
                        "el campo `{}` de `{}` ya fue movido o contiene un campo movido",
                        path.join("."),
                        root
                    ));
                    return;
                }
                State::MaybeMoved => {
                    self.err(format!(
                        "el campo `{}` de `{}` pudo haberse movido en una rama o iteración",
                        path.join("."),
                        root
                    ));
                    return;
                }
                State::Live => {}
            }
        }

        if ctx == Ctx::Move && self.field_ty(expr) != Ty::Copy {
            if var.borrowed {
                self.err(format!(
                    "no se puede mover el campo `{}` de `{}` porque el struct es un préstamo; usa .clone() o recibe el struct como `own`",
                    path.join("."),
                    root
                ));
                return;
            }
            self.check_frozen(&root);
            if let Some(v) = env.vars.get_mut(&root) {
                v.fields.insert(path, State::Moved);
            }
        }
    }

    /// Reinicializa un campo movido y limpia su estado y el de sus subcampos.
    fn reinitialize_field(&mut self, root: &str, path: &[String], env: &mut Env) {
        let Some(var) = env.vars.get(root).cloned() else {
            return;
        };
        match var.state {
            State::Moved => {
                self.err(format!(
                    "no se puede reinicializar un campo de `{}` porque el struct completo fue movido",
                    root
                ));
                return;
            }
            State::MaybeMoved => {
                self.err(format!(
                    "no se puede reinicializar un campo de `{}` porque el struct pudo haberse movido",
                    root
                ));
                return;
            }
            State::Live => {}
        }
        let parent = &path[..path.len().saturating_sub(1)];
        if let Some(state) = field_ancestor_state(&var.fields, parent) {
            if state != State::Live {
                self.err(format!(
                    "no se puede reinicializar `{}` porque un campo contenedor ya fue movido",
                    root
                ));
                return;
            }
        }
        if !var.mutable {
            self.err(format!(
                "no puedes modificar `{}`: no es mutable (usa `var` o un parámetro `mut`)",
                root
            ));
            return;
        }
        self.check_frozen(root);
        if let Some(v) = env.vars.get_mut(root) {
            v.fields.retain(|stored, _| {
                !path_is_prefix(path, stored) && !path_is_prefix(stored, path)
            });
        }
    }

    fn call(&mut self, callee: &Expr, args: &[Arg], env: &mut Env) {
        let resolved = self.resolve(callee, env);

        // Fail closed: una llamada opaca no puede presumir que los argumentos
        // son préstamos de lectura. Se analiza su interior sin mover valores,
        // pero el programa queda rechazado por falta de contrato verificable.
        if matches!(&resolved, Callee::Unknown) {
            let label = match callee {
                Expr::Name(name) => name.clone(),
                Expr::Field { name, .. } => name.clone(),
                _ => "<expresión>".to_string(),
            };
            self.err(format!(
                "llamada a `{}` sin contrato verificable: no se pueden asumir modos de ownership para sus argumentos",
                label
            ));
            self.eval(callee, Ctx::Read, env);
            for arg in args {
                self.eval(&arg.value, Ctx::Read, env);
            }
            return;
        }

        let mut uses: Vec<ArgUse> = Vec::new();

        // Receptor del método. Las llamadas estáticas y a módulos no tienen
        // receptor prestado; sus nombres de módulo no son valores locales.
        if let Expr::Field { obj, .. } = callee {
            match &resolved {
                Callee::Method(sig) => {
                    let access = match sig.self_mode {
                        Some(Mode::Mut) => Access::Mut,
                        Some(Mode::Own) => Access::Own,
                        _ => Access::Read,
                    };
                    uses.push(ArgUse {
                        expr: obj,
                        access,
                    });
                }
                Callee::Func(_) => self.eval(obj, Ctx::Read, env),
                Callee::Ctor(_) => self.eval(obj, Ctx::Read, env),
                Callee::Unknown => unreachable!("las llamadas sin contrato se rechazaron arriba"),
            }
        } else if !matches!(callee, Expr::Name(_)) {
            self.eval(callee, Ctx::Read, env);
        }

        // Argumentos y su modo de acceso, siempre derivado de una firma
        // local o de un contrato integrado declarado explícitamente.
        for (i, arg) in args.iter().enumerate() {
            let access = match &resolved {
                Callee::Func(sig) | Callee::Method(sig) => match sig.params.get(i) {
                    Some(Mode::Mut) => Access::Mut,
                    Some(Mode::Own) => Access::Own,
                    _ => Access::Read,
                },
                Callee::Ctor(_) => Access::Own,
                Callee::Unknown => unreachable!("las llamadas sin contrato se rechazaron arriba"),
            };
            if arg.mutable
                && matches!(&resolved, Callee::Func(_) | Callee::Method(_))
                && access != Access::Mut
            {
                self.err(format!(
                    "el argumento {} se pasa con `mut` pero el parámetro no es `mut`",
                    i + 1
                ));
            }
            uses.push(ArgUse {
                expr: &arg.value,
                access,
            });
        }

        // Exclusividad dentro de la misma llamada. Dos campos distintos de
        // un mismo struct no se solapan (p. ej. Par(p.a, p.b)); el mismo
        // campo, el valor completo y cualquiera de sus campos sí se solapan.
        let mut conflicts = HashSet::new();
        for i in 0..uses.len() {
            for j in (i + 1)..uses.len() {
                if uses[i].access == Access::Read && uses[j].access == Access::Read {
                    continue;
                }
                if let (Some(a), Some(b)) =
                    (place_path(uses[i].expr), place_path(uses[j].expr))
                {
                    if places_overlap(&a, &b) && conflicts.insert(a.0.clone()) {
                        self.err(format!(
                            "`{}` aparece varias veces en la misma llamada y al menos una vez como `mut` o `own`",
                            a.0
                        ));
                    }
                }
            }
        }

        // Evaluación en orden, después de detectar aliasing entre todos los
        // argumentos y el receptor.
        for usage in &uses {
            self.eval_use(usage.expr, usage.access, env);
        }
    }

    fn eval_use(&mut self, expr: &Expr, access: Access, env: &mut Env) {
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
            Access::Own => {
                if matches!(expr, Expr::Name(_) | Expr::Field { .. }) {
                    self.eval(expr, Ctx::Move, env);
                } else {
                    // No hay estado independiente de elementos indexados todavía.
                    self.eval(expr, Ctx::Read, env);
                }
            }
        }
    }

    fn builtin_function_signature(name: &str) -> Option<FnSig> {
        let params = match name {
            "print" | "env" | "to_string" | "error" => vec![Mode::Read],
            _ => return None,
        };
        Some(FnSig {
            params,
            self_mode: None,
            ret: Ty::Unknown,
        })
    }

    fn builtin_module_signature(module: &str, name: &str) -> Option<FnSig> {
        let params = match (module, name) {
            ("fs", "read_to_string" | "exists") => vec![Mode::Read],
            ("fs", "write") => vec![Mode::Read, Mode::Read],
            ("net", "listen") => vec![Mode::Read, Mode::Read],
            _ => return None,
        };
        Some(FnSig {
            params,
            self_mode: None,
            ret: Ty::Unknown,
        })
    }

    fn builtin_method_signature(head: &str, name: &str) -> Option<FnSig> {
        let self_mode = builtin_self_mode(head, name)?;
        Some(FnSig {
            params: builtin_param_modes(head, name).unwrap_or_default(),
            self_mode: Some(self_mode),
            ret: Ty::Unknown,
        })
    }

    fn resolve(&self, callee: &Expr, env: &Env) -> Callee {
        match callee {
            Expr::Name(f) => {
                if let Some(sig) = self.fns.get(f) {
                    return Callee::Func(sig.clone());
                }
                if let Some(sig) = Self::builtin_function_signature(f) {
                    return Callee::Func(sig);
                }
                if is_upper(f) {
                    return Callee::Ctor(f.clone());
                }
                Callee::Unknown
            }
            Expr::Field { obj, name } => {
                if let Expr::Name(o) = &**obj {
                    if is_upper(o) {
                        if is_upper(name) {
                            return Callee::Ctor(name.clone());
                        }
                        if let Some(candidates) = self.methods.get(name) {
                            if candidates.len() == 1 {
                                return Callee::Func(candidates[0].clone());
                            }
                        }
                        return Callee::Unknown;
                    }

                    // Los módulos estándar solo se aceptan con firmas y modos
                    // explícitos. Los módulos externos siguen siendo opacos.
                    if !env.vars.contains_key(o) {
                        if let Some(sig) = self.external_fns.get(&(o.clone(), name.clone())) {
                            return Callee::Func(sig.clone());
                        }
                        return Self::builtin_module_signature(o, name)
                            .map(Callee::Func)
                            .unwrap_or(Callee::Unknown);
                    }

                    if o == "self" {
                        if let Some((trait_name, _)) = self.cur_fn.split_once('.') {
                            if let Some(sig) = self
                                .methods_by_type
                                .get(&(trait_name.to_string(), name.clone()))
                            {
                                return Callee::Method(sig.clone());
                            }
                        }
                    }
                }

                // Resolver también métodos sobre campos, no solo sobre nombres
                // simples. El tipo proviene de la definición del campo, nunca
                // del nombre del método por sí solo.
                if let Some(head) = self.field_head(obj) {
                    if let Some(sig) = self
                        .methods_by_type
                        .get(&(head.clone(), name.clone()))
                    {
                        return Callee::Method(sig.clone());
                    }
                    if !head.contains('.') {
                        if let Some(sig) = Self::builtin_method_signature(&head, name) {
                            return Callee::Method(sig);
                        }
                        // Los parámetros genéricos con cotas pueden resolver
                        // métodos declarados en traits del programa.
                        if let Some(candidates) = self.methods.get(name) {
                            if candidates.len() == 1 {
                                return Callee::Method(candidates[0].clone());
                            }
                        }
                    }
                }

                if matches!(&**obj, Expr::Lit(Literal::Str(_))) {
                    return Self::builtin_method_signature("String", name)
                        .map(Callee::Method)
                        .unwrap_or(Callee::Unknown);
                }

                Callee::Unknown
            }
            _ => Callee::Unknown,
        }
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

// ---------- utilidades ----------

fn merge(base: &Env, envs: &[Env]) -> Env {
    let mut out = base.clone();
    if envs.is_empty() {
        return out;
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

        let paths: HashSet<Vec<String>> = envs
            .iter()
            .filter_map(|e| e.vars.get(name))
            .flat_map(|v| v.fields.keys().cloned())
            .collect();
        var.fields.clear();
        for path in paths {
            let mut field_live = false;
            let mut field_moved = false;
            for e in envs {
                match e
                    .vars
                    .get(name)
                    .and_then(|v| v.fields.get(&path))
                    .copied()
                    .unwrap_or(State::Live)
                {
                    State::Moved => field_moved = true,
                    State::MaybeMoved => {
                        field_live = true;
                        field_moved = true;
                    }
                    State::Live => field_live = true,
                }
            }
            let state = match (field_live, field_moved) {
                (true, false) => State::Live,
                (false, true) => State::Moved,
                _ => State::MaybeMoved,
            };
            if state != State::Live {
                var.fields.insert(path, state);
            }
        }
    }
    out
}

fn path_is_prefix(prefix: &[String], path: &[String]) -> bool {
    prefix.len() <= path.len() && prefix.iter().zip(path).all(|(a, b)| a == b)
}

/// Solo consulta ancestros del lugar; permite reinicializar un hermano de
/// otro campo movido sin permitir escribir dentro de un campo padre movido.
fn field_ancestor_state(
    fields: &HashMap<Vec<String>, State>,
    path: &[String],
) -> Option<State> {
    let mut moved = false;
    let mut maybe_moved = false;
    for (stored, state) in fields {
        if path_is_prefix(stored, path) {
            match state {
                State::Moved => moved = true,
                State::MaybeMoved => maybe_moved = true,
                State::Live => {}
            }
        }
    }
    if moved {
        Some(State::Moved)
    } else if maybe_moved {
        Some(State::MaybeMoved)
    } else {
        None
    }
}

/// Devuelve el estado de un lugar considerando movimientos de sus ancestros o
/// descendientes. Leer un struct completo también observa los campos movidos.
fn field_state(fields: &HashMap<Vec<String>, State>, path: &[String]) -> Option<State> {
    let mut moved = false;
    let mut maybe_moved = false;
    for (stored, state) in fields {
        if path.is_empty()
            || path_is_prefix(path, stored)
            || path_is_prefix(stored, path)
        {
            match state {
                State::Moved => moved = true,
                State::MaybeMoved => maybe_moved = true,
                State::Live => {}
            }
        }
    }
    if moved {
        Some(State::Moved)
    } else if maybe_moved {
        Some(State::MaybeMoved)
    } else {
        None
    }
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

/// Descompone un lugar en variable raíz y proyecciones. Los índices se
/// consideran conservadoramente iguales porque el checker no prueba que dos
/// expresiones de índice sean distintas.
fn place_path(e: &Expr) -> Option<(String, Vec<String>)> {
    match e {
        Expr::Name(n) => Some((n.clone(), Vec::new())),
        Expr::Field { obj, name } => {
            let (root, mut path) = place_path(obj)?;
            path.push(format!("field:{}", name));
            Some((root, path))
        }
        Expr::Index { obj, .. } => {
            let (root, mut path) = place_path(obj)?;
            path.push("index:*".to_string());
            Some((root, path))
        }
        _ => None,
    }
}

/// Dos lugares se solapan si comparten raíz y una proyección es prefijo de la
/// otra. Los campos distintos son disjuntos; los índices se tratan como alias.
fn places_overlap(a: &(String, Vec<String>), b: &(String, Vec<String>)) -> bool {
    if a.0 != b.0 {
        return false;
    }
    for (left, right) in a.1.iter().zip(&b.1) {
        if left != right {
            return false;
        }
    }
    true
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
    fn uso_despues_de_mover() {
        let e = errores("fn f():\n    a = Buffer(8)\n    b = a\n    print(a)\n");
        assert!(contiene(&e, "`a` se usa después de haberse movido"), "{:?}", e);
    }

    #[test]
    fn usar_varias_veces_sin_mover_es_valido() {
        let e = errores("fn f():\n    a = Buffer(8)\n    print(a)\n    print(a)\n");
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn mut_y_lectura_en_la_misma_llamada() {
        let src = "fn g(a: mut Buffer, b: Buffer):\n    return\n\nfn f():\n    var x = Buffer(1)\n    g(mut x, x)\n";
        let e = errores(src);
        assert!(contiene(&e, "varias veces"), "{:?}", e);
    }

    #[test]
    fn campos_distintos_no_se_consideran_alias_mutable() {
        let src = "struct Par:\n    a: Buffer\n    b: Buffer\n\nfn crear(p: own Par) -> Par:\n    return Par(p.a, p.b)\n";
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
        let e = errores(&format!("{}fn f():\n    x = Buffer(1)\n    llenar(mut x)\n", pre));
        assert!(contiene(&e, "no es mutable"), "{:?}", e);
        let ok = errores(&format!("{}fn f():\n    var x = Buffer(1)\n    llenar(mut x)\n", pre));
        assert!(ok.is_empty(), "{:?}", ok);
    }

    #[test]
    fn mut_sobrante_en_la_llamada() {
        let src = "fn leer(b: Buffer):\n    return\n\nfn f():\n    var x = Buffer(1)\n    leer(mut x)\n";
        let e = errores(src);
        assert!(contiene(&e, "el parámetro no es `mut`"), "{:?}", e);
    }

    #[test]
    fn lista_congelada_durante_el_for() {
        let e = errores("fn f():\n    var lista: List[Int] = []\n    for x in lista:\n        lista.push(x)\n");
        assert!(contiene(&e, "congelada"), "{:?}", e);
    }

    #[test]
    fn modificar_campo_de_self_exige_mut_self() {
        let mal = errores("impl User:\n    fn renombrar(self, n: own String):\n        self.name = n\n");
        assert!(contiene(&mal, "no puedes modificar `self`"), "{:?}", mal);
        let bien = errores("impl User:\n    fn renombrar(mut self, n: own String):\n        self.name = n\n");
        assert!(bien.is_empty(), "{:?}", bien);
    }

    #[test]
    fn metodo_own_self_mueve_el_receptor() {
        let src = "struct Cuenta:\n    id: Int\n\nimpl Cuenta:\n    fn cerrar(own self):\n        return\n\nfn f():\n    c = Cuenta(1)\n    c.cerrar()\n    c.cerrar()\n";
        let e = errores(src);
        assert!(contiene(&e, "`c` se usa después de haberse movido"), "{:?}", e);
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
        assert!(contiene(&e, "`a` se usa después de haberse movido"), "{:?}", e);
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
        assert!(contiene(&e, "`s` se usa después de haberse movido"), "{:?}", e);
    }

    #[test]
    fn el_ejemplo_de_la_api_pasa_con_contratos_externos_verificables() {
        let src = include_str!("../ejemplos/api.lang");
        let e = errores(src);
        assert!(e.is_empty(), "API debe satisfacer tipos y ownership: {:?}", e);
    }

    #[test]
    fn contrato_externo_own_rechaza_transferir_un_prestamo() {
        let src = "import store\n\nextern store:\n    type Buffer\n    fn consume(value: own store.Buffer) -> Unit\n\nfn bad(value: store.Buffer):\n    store.consume(value)\n";
        let e = errores(src);
        assert!(contiene(&e, "préstamo"), "{:?}", e);
    }

    #[test]
    fn contrato_externo_own_acepta_un_valor_del_dueno() {
        let src = "import store\n\nextern store:\n    type Buffer\n    fn consume(value: own store.Buffer) -> Unit\n\nfn good(value: own store.Buffer):\n    store.consume(value)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn contrato_externo_de_metodo_aplica_ownership_del_receptor() {
        let src = "import device\n\nextern device:\n    type Handle\n    fn create() -> device.Handle\n    fn close(self: own device.Handle) -> Unit\n\nfn bad():\n    handle = device.create()\n    handle.close()\n    handle.close()\n";
        let e = errores(src);
        assert!(contiene(&e, "se usa después de haberse movido"), "{:?}", e);
    }

    #[test]
    fn funcion_externa_sin_firma_sigue_rechazada() {
        let src = "import store\n\nextern store:\n    type Buffer\n\nfn bad(value: store.Buffer):\n    store.consume(value)\n";
        let e = errores(src);
        assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
    }

    #[test]
    fn los_campos_tienen_estado_de_movimiento_independiente() {
        let src = "struct Buffer:\n    n: Int\n\nstruct Par:\n    a: Buffer\n    b: Buffer\n\nfn consumir(b: own Buffer):\n    return\n\nfn f():\n    var p = Par(Buffer(1), Buffer(2))\n    consumir(p.a)\n    consumir(p.b)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn usar_un_campo_movido_se_rechaza() {
        let src = "struct Buffer:\n    n: Int\n\nstruct Par:\n    a: Buffer\n\nfn consumir(b: own Buffer):\n    return\n\nfn f():\n    var p = Par(Buffer(1))\n    consumir(p.a)\n    print(p.a)\n";
        let e = errores(src);
        assert!(contiene(&e, "campo"), "{:?}", e);
    }

    #[test]
    fn reinicializar_un_campo_movido_restaura_su_estado() {
        let src = "struct Buffer:\n    n: Int\n\nstruct Par:\n    a: Buffer\n\nfn consumir(b: own Buffer):\n    return\n\nfn f():\n    var p = Par(Buffer(1))\n    consumir(p.a)\n    p.a = Buffer(2)\n    consumir(p.a)\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn no_se_puede_mover_un_campo_de_un_struct_prestado() {
        let src = "struct Buffer:\n    n: Int\n\nstruct Par:\n    a: Buffer\n\nfn consumir(b: own Buffer):\n    return\n\nfn f(p: Par):\n    consumir(p.a)\n";
        let e = errores(src);
        assert!(contiene(&e, "struct es un préstamo"), "{:?}", e);
    }

    #[test]
    fn movimiento_de_campo_en_una_rama_se_une_como_posible() {
        let src = "struct Buffer:\n    n: Int\n\nstruct Par:\n    a: Buffer\n\nfn consumir(b: own Buffer):\n    return\n\nfn f(c: Bool):\n    var p = Par(Buffer(1))\n    if c:\n        consumir(p.a)\n    consumir(p.a)\n";
        let e = errores(src);
        assert!(contiene(&e, "pudo haberse movido"), "{:?}", e);
    }

    #[test]
    fn metodos_de_texto_sobre_literales_tienen_contrato() {
        let src = "fn f():\n    numero = \"42\".to_int()\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn llamada_a_funcion_desconocida_no_se_asume_de_lectura() {
        let src = "fn f(b: Buffer):\n    externo(b)\n";
        let e = errores(src);
        assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
    }

    #[test]
    fn metodo_de_tipo_externo_sin_firma_se_rechaza() {
        let src = "import proveedor\n\nfn f(b: Buffer):\n    proveedor.consumir(b)\n";
        let e = errores(src);
        assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
    }

    #[test]
    fn funciones_integradas_tienen_contratos_explicitos() {
        let src = "import fs\n\nfn f():\n    ruta = \"/tmp/vega\"\n    existe = fs.exists(ruta)\n    print(to_string(existe))\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn vista_str_usa_contrato_de_metodos_de_texto() {
        let src = "fn f(texto: str):\n    numero = texto.to_int()\n";
        let e = errores(src);
        assert!(e.is_empty(), "{:?}", e);
    }

    #[test]
    fn metodo_integrado_desconocido_no_se_asume_de_lectura() {
        let src = "fn f():\n    texto = \"hola\"\n    texto.metodo_opaco()\n";
        let e = errores(src);
        assert!(contiene(&e, "sin contrato verificable"), "{:?}", e);
    }
}