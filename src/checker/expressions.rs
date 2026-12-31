use super::analysis_helpers::place_path;
use super::liveness_support::expr_uses;
use super::{Checker, Ctx, Env, OwnershipAccess, PlacePath, State, Ty, Var};
use crate::ast::Expr;
use std::collections::HashSet;

impl Checker {
    pub(super) fn eval(&mut self, e: &Expr, ctx: Ctx, env: &mut Env) {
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
}
