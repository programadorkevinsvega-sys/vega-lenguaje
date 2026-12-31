use std::collections::BTreeSet;

use super::{
    Builder, FrontendStatement, LoanId, LocalId, OwnershipCfg, OwnershipEvent, OwnershipTerminator,
    PlacePath,
};

impl<'a> Builder<'a> {
    pub(super) fn lower(mut self) -> Result<OwnershipCfg, Vec<String>> {
        let body = self.function.body.clone();
        self.lower_statements(&body);
        if self.current.is_some() {
            self.cleanup_from(0);
            self.terminate(OwnershipTerminator::Return(None));
        }

        self.insert_last_use_end_borrows();
        self.prune_unreachable_blocks();
        if self.errors.is_empty() {
            Ok(self.cfg)
        } else {
            Err(self.errors)
        }
    }

    fn lower_statements(&mut self, statements: &[FrontendStatement]) {
        for statement in statements {
            if self.current.is_none() {
                break;
            }
            self.lower_statement(statement);
        }
    }

    pub(super) fn lower_scope(
        &mut self,
        statements: &[FrontendStatement],
        extra_locals: &[LocalId],
    ) {
        self.scopes.push(extra_locals.to_vec());
        self.lower_statements(statements);
        if self.current.is_some() {
            let depth = self.scopes.len() - 1;
            self.cleanup_from(depth);
        }
        self.scopes.pop();
    }

    /// Cierra los préstamos de iteradores de todos los bucles activos cuando
    /// un camino abandona la función. La ruta normal conserva cada préstamo
    /// hasta el bloque de salida de su bucle.
    pub(super) fn end_active_loop_loans(&mut self) {
        let mut seen = BTreeSet::new();
        let loans: Vec<LoanId> = self
            .loops
            .iter()
            .rev()
            .flat_map(|targets| targets.end_loans.iter().rev().copied())
            .filter(|loan| seen.insert(*loan))
            .collect();
        for loan in loans {
            self.emit(OwnershipEvent::EndBorrow { loan });
        }
    }

    pub(super) fn cleanup_from(&mut self, depth: usize) {
        let cleanup: Vec<LocalId> = self
            .scopes
            .iter()
            .skip(depth)
            .rev()
            .flat_map(|scope| scope.iter().rev().copied())
            .collect();

        // Las vistas locales terminan antes de destruir cualquier origen que
        // pueda estar en los mismos ámbitos que abandonamos.
        let mut ended = BTreeSet::new();
        for holder in &cleanup {
            if let Some(loan) = self.holder_loan_ids.get(holder).copied() {
                if ended.insert(loan) {
                    self.emit(OwnershipEvent::EndBorrowIfActive { loan });
                }
            }
        }

        for local in cleanup {
            if let Some(decl) = self
                .function
                .locals
                .get(local.0 as usize)
                .filter(|decl| decl.ty.is_resource())
            {
                self.emit(OwnershipEvent::Drop {
                    place: PlacePath::root(local),
                    ty: decl.ty.clone(),
                });
            }
        }
    }
}
