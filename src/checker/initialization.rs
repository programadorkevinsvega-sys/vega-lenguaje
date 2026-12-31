use super::analysis_helpers::derives_copy;
use super::liveness::compute_live_after;
use super::{
    Checker, Env, FnSig, Loan, LoanKind, OwnershipFacts, PlacePath, State, Ty, Var, COPY_BUILTINS,
};
use crate::ast::{FnDecl, Item, Mode, Program, TypeRef};
use crate::typeck::TypeFacts;
use std::collections::{HashMap, HashSet};

impl Checker {
    pub(super) fn new(program: &Program, facts: TypeFacts) -> Self {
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

    pub(super) fn ty_of(&self, t: &TypeRef) -> Ty {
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

    pub(super) fn run(&mut self, program: &Program) {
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
}
