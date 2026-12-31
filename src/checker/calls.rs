use super::analysis_helpers::{place_path, places_overlap, root_name};
use super::{Access, ArgUse, Callee, Checker, Ctx, Env, Loan, LoanKind, OwnershipAccess, Ty};
use crate::ast::{Arg, Expr, Mode};
use std::collections::HashSet;

impl Checker {
    pub(super) fn call(&mut self, callee: &Expr, args: &[Arg], env: &mut Env) {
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
}
