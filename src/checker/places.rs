use super::analysis_helpers::{format_place, place_path};
use super::{Access, Checker, Ctx, Env, PlacePath, Projection, State, Ty};
use crate::ast::Expr;

impl Checker {
    pub(super) fn place_available(&mut self, path: &PlacePath, env: &Env) -> bool {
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

    pub(super) fn place_ancestors_live(&mut self, path: &PlacePath, env: &Env) -> bool {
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

    pub(super) fn move_place(&mut self, expr: &Expr, env: &mut Env) {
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

    pub(super) fn eval_place_base(&mut self, expr: &Expr, env: &mut Env) {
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

    pub(super) fn use_name(&mut self, n: &str, ctx: Ctx, env: &mut Env) {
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
}
