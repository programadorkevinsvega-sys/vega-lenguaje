use super::analysis_helpers::{place_path, places_overlap};
use super::{Access, CheckError, Checker, Env, FnSig, LoanKind, OwnershipAccess, Ty};
use crate::ast::Expr;
use crate::contracts::{ContractOrigin, ExternalContract};
use crate::typeck::VarKind;

impl Checker {
    pub(super) fn record_expression_access(&mut self, expr: &Expr, access: OwnershipAccess) {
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

    pub(super) fn err(&mut self, msg: String) {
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
    pub(super) fn fact_ty(&self, name: &str) -> Option<Ty> {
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
    pub(super) fn head_of_var(&self, name: &str) -> Option<String> {
        self.facts
            .heads
            .get(&(self.cur_fn.clone(), name.to_string()))
            .filter(|h| h.as_str() != "?")
            .cloned()
    }

    pub(super) fn check_active_loan_access(&mut self, expr: &Expr, access: Access, env: &Env) {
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
    pub(super) fn release_dead_loans(&self, line: usize, env: &mut Env) {
        if let Some(live) = self.live_after.get(&line) {
            env.loans.retain(|loan| match &loan.holder {
                Some(holder) => live.contains(holder),
                None => true,
            });
        }
    }

    pub(super) fn external_sig(&self, contract: &ExternalContract) -> FnSig {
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

    pub(super) fn check_frozen(&mut self, n: &str) {
        if self.frozen.iter().any(|f| f == n) {
            self.err(format!(
                "`{}` está congelada mientras se itera sobre ella: no se puede mover ni modificar",
                n
            ));
        }
    }
}
