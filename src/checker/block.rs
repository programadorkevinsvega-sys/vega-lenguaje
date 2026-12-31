impl Checker {
    /// Devuelve true si el bloque siempre termina en return/break/continue.
    pub(super) fn block(&mut self, stmts: &[Stmt], env: &mut Env) -> bool {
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
}
use super::{Checker, Env};
use crate::ast::Stmt;
use std::collections::HashSet;
