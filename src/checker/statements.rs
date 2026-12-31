use super::analysis_helpers::{merge, pattern_names, place_path, root_name};
use super::{Access, Checker, Ctx, Env, Loan, LoanKind, OwnershipAccess, State, Ty, Var};
use crate::ast::{Expr, Stmt, StmtKind};

impl Checker {
    pub(super) fn stmt(&mut self, s: &Stmt, env: &mut Env) -> bool {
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
            } => self.if_stmt(branches, else_body.as_deref(), env),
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
}
